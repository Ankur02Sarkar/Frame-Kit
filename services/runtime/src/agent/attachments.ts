// Builds ACP prompt content blocks from composer text and project references.
// Safety: local files must resolve inside the project folder; URLs must be http(s).

import { existsSync, readFileSync, statSync } from "node:fs";
import { extname, isAbsolute, relative, resolve } from "node:path";
import { pathToFileURL } from "node:url";

import type { AttachmentRequest } from "./types.ts";

export const MAX_ATTACHMENT_BYTES = 25 * 1024 * 1024;

export interface PromptCapabilities {
  image?: boolean;
  audio?: boolean;
  embeddedContext?: boolean;
}

export interface PromptBlock {
  type: string;
  text?: string;
  data?: string;
  mimeType?: string;
  uri?: string;
  name?: string;
  size?: number | null;
}

export interface BuiltPrompt {
  blocks: PromptBlock[];
  transcriptAttachments: Array<{
    kind: string;
    name: string;
    path?: string;
    url?: string;
    mimeType?: string;
    size?: number;
  }>;
}

const MIME_BY_EXT: Record<string, string> = {
  ".png": "image/png",
  ".jpg": "image/jpeg",
  ".jpeg": "image/jpeg",
  ".gif": "image/gif",
  ".webp": "image/webp",
  ".svg": "image/svg+xml",
  ".mp4": "video/mp4",
  ".mov": "video/quicktime",
  ".webm": "video/webm",
  ".mp3": "audio/mpeg",
  ".wav": "audio/wav",
  ".ogg": "audio/ogg",
  ".m4a": "audio/mp4",
  ".md": "text/markdown",
  ".txt": "text/plain",
  ".json": "application/json",
  ".html": "text/html",
  ".css": "text/css",
  ".js": "text/javascript",
  ".ts": "text/typescript",
};

export function guessMimeType(name: string): string {
  return MIME_BY_EXT[extname(name).toLowerCase()] ?? "application/octet-stream";
}

function isInside(root: string, target: string): boolean {
  const rel = relative(root, target);
  return rel === "" || (!rel.startsWith("..") && !isAbsolute(rel));
}

export function buildPromptBlocks(
  text: string,
  attachments: AttachmentRequest[],
  projectDir: string,
  capabilities: PromptCapabilities = {},
): BuiltPrompt {
  const blocks: PromptBlock[] = [];
  const transcriptAttachments: BuiltPrompt["transcriptAttachments"] = [];
  const trimmed = text.trim();
  if (trimmed) blocks.push({ type: "text", text: trimmed });
  const root = resolve(projectDir);
  for (const attachment of attachments) {
    if (attachment.kind === "url") {
      const raw = (attachment.url ?? "").trim();
      let parsed: URL;
      try {
        parsed = new URL(raw);
      } catch {
        throw new Error(`Invalid attachment URL: ${raw}`);
      }
      if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
        throw new Error(`Only http(s) links are supported: ${raw}`);
      }
      blocks.push({
        type: "text",
        text: `Reference URL: ${parsed.href}\nFetch and review this page if it helps you complete the request.`,
      });
      transcriptAttachments.push({
        kind: "url",
        name: parsed.hostname,
        url: parsed.href,
      });
      continue;
    }
    const rawPath = attachment.path ?? "";
    if (!rawPath) throw new Error("Attachment is missing a path");
    const abs = resolve(root, rawPath);
    if (!isInside(root, abs)) {
      throw new Error(
        `Attachment must stay inside the project folder: ${rawPath}`,
      );
    }
    if (!existsSync(abs) || !statSync(abs).isFile()) {
      throw new Error(`Attachment not found: ${rawPath}`);
    }
    const stat = statSync(abs);
    if (stat.size > MAX_ATTACHMENT_BYTES) {
      throw new Error(
        `Attachment is larger than ${Math.round(MAX_ATTACHMENT_BYTES / (1024 * 1024))} MB: ${rawPath}`,
      );
    }
    const name = attachment.name ?? abs.split(/[\\/]/).pop() ?? "file";
    const mimeType = attachment.mimeType ?? guessMimeType(name);
    const relPath = relative(root, abs).split("\\").join("/");
    if (
      attachment.kind === "image" &&
      capabilities.image === true &&
      mimeType.startsWith("image/") &&
      mimeType !== "image/svg+xml"
    ) {
      blocks.push({
        type: "image",
        data: readFileSync(abs).toString("base64"),
        mimeType,
        uri: pathToFileURL(abs).href,
      });
    } else {
      blocks.push({
        type: "resource_link",
        uri: pathToFileURL(abs).href,
        name,
        mimeType,
        size: stat.size,
      });
      blocks.push({
        type: "text",
        text: `Referenced project file: ${relPath} (${mimeType}, ${stat.size} bytes)`,
      });
    }
    transcriptAttachments.push({
      kind: attachment.kind,
      name,
      path: relPath,
      mimeType,
      size: stat.size,
    });
  }
  return { blocks, transcriptAttachments };
}
