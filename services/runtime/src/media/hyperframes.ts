// Shared managed HyperFrames invocation helpers for the CLI and tests: component discovery,
// managed env, look/render argument builders and offline subcommand guards.

import {
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const runtimeRoot = resolve(dirname(fileURLToPath(import.meta.url)), "../..");

export interface ManagedComponents {
  chromePath: string | null;
  ffmpegPath: string | null;
  ffprobePath: string | null;
  chromiumVersion: string | null;
  ffmpegVersion: string | null;
}

interface Receipt {
  component?: string;
  version?: string;
  executables?: Array<{ name?: string; relPath?: string }>;
}

function findComponent(
  dataDir: string,
  id: string,
): { version: string; executables: Map<string, string> } | null {
  const root = join(dataDir, "runtime", "components", id);
  if (!existsSync(root)) return null;
  let versions: string[] = [];
  try {
    versions = readdirSync(root).sort();
  } catch {
    return null;
  }
  for (const version of versions.reverse()) {
    const dir = join(root, version);
    const receiptPath = join(dir, ".framekit-component.json");
    if (!existsSync(receiptPath)) continue;
    try {
      const receipt = JSON.parse(readFileSync(receiptPath, "utf8")) as Receipt;
      if (receipt.component !== id) continue;
      const executables = new Map<string, string>();
      for (const exe of receipt.executables ?? []) {
        if (typeof exe.name !== "string" || typeof exe.relPath !== "string")
          continue;
        const full = join(dir, exe.relPath);
        if (existsSync(full) && statSync(full).isFile())
          executables.set(exe.name, full);
      }
      return { version: String(receipt.version ?? version), executables };
    } catch {
      // try the next version folder
    }
  }
  return null;
}

export function resolveManagedComponents(dataDir: string): ManagedComponents {
  const chromium = findComponent(dataDir, "chromium");
  const ffmpeg = findComponent(dataDir, "ffmpeg");
  return {
    chromePath: chromium?.executables.get("chrome-headless-shell") ?? null,
    ffmpegPath: ffmpeg?.executables.get("ffmpeg") ?? null,
    ffprobePath: ffmpeg?.executables.get("ffprobe") ?? null,
    chromiumVersion: chromium?.version ?? null,
    ffmpegVersion: ffmpeg?.version ?? null,
  };
}

export interface KokoroComponentInfo {
  version: string;
  dir: string;
  /** Relative file paths recorded in the install receipt. */
  files: string[];
  missing: string[];
  present: boolean;
}

/** Resolves the installed Kokoro component directory and checks its receipt files exist. */
export function resolveKokoroComponent(
  dataDir: string,
): KokoroComponentInfo | null {
  const root = join(dataDir, "runtime", "components", "kokoro");
  if (!existsSync(root)) return null;
  let versions: string[] = [];
  try {
    versions = readdirSync(root).sort();
  } catch {
    return null;
  }
  for (const version of versions.reverse()) {
    const dir = join(root, version);
    const receiptPath = join(dir, ".framekit-component.json");
    if (!existsSync(receiptPath)) continue;
    try {
      const receipt = JSON.parse(readFileSync(receiptPath, "utf8")) as {
        component?: string;
        version?: string;
        files?: Array<{ path?: string }>;
      };
      if (receipt.component !== "kokoro") continue;
      const files = (receipt.files ?? [])
        .map((file) => file.path)
        .filter((path): path is string => typeof path === "string");
      const missing = files.filter((path) => {
        const full = join(dir, path);
        return !existsSync(full) || !statSync(full).isFile();
      });
      return {
        version: String(receipt.version ?? version),
        dir,
        files,
        missing,
        present: missing.length === 0 && files.length > 0,
      };
    } catch {
      // try the next version folder
    }
  }
  return null;
}

export function hyperframesCliPath(): string {
  return (
    process.env.FRAMEKIT_HYPERFRAMES_CLI ??
    join(runtimeRoot, "node_modules", "hyperframes", "bin", "hyperframes.mjs")
  );
}

export function cliRuntimeRoot(): string {
  return runtimeRoot;
}

/**
 * Creates an isolated HyperFrames config directory with an already-present empty config so the
 * CLI never seeds cached update/skills metadata from the user's ~/.hyperframes folder.
 */
export function ensureIsolatedHyperframesConfig(configDir: string): string {
  mkdirSync(configDir, { recursive: true, mode: 0o700 });
  const configFile = join(configDir, "config.json");
  if (!existsSync(configFile)) {
    writeFileSync(configFile, "{}\n");
  }
  const installState = join(configDir, "install-state.json");
  if (!existsSync(installState)) {
    writeFileSync(
      installState,
      JSON.stringify({ markerAt: new Date().toISOString() }),
    );
  }
  return configDir;
}

export function hyperframesConfigDirFor(dataDir: string): string {
  return ensureIsolatedHyperframesConfig(
    join(dataDir, "runtime", "hyperframes-config"),
  );
}

export function managedEnv(
  dataDir: string,
  components: ManagedComponents,
  base: NodeJS.ProcessEnv = process.env,
): NodeJS.ProcessEnv {
  const env: NodeJS.ProcessEnv = { ...base };
  env.FRAMEKIT_HOME = dataDir;
  if (components.chromePath)
    env.HYPERFRAMES_BROWSER_PATH = components.chromePath;
  if (components.ffmpegPath)
    env.HYPERFRAMES_FFMPEG_PATH = components.ffmpegPath;
  if (components.ffprobePath)
    env.HYPERFRAMES_FFPROBE_PATH = components.ffprobePath;
  env.HYPERFRAMES_CACHE_DIR = join(dataDir, "runtime", "hyperframes-cache");
  env.HYPERFRAMES_EXTRACT_CACHE_DIR = join(dataDir, "runtime", "frames-cache");
  // Offline guarantee: no update checks, telemetry beacons, auto-installs or preview discovery.
  env.HYPERFRAMES_CONFIG_DIR = hyperframesConfigDirFor(dataDir);
  env.HYPERFRAMES_NO_UPDATE_CHECK = "1";
  env.HYPERFRAMES_NO_TELEMETRY = "1";
  env.HYPERFRAMES_NO_AUTO_INSTALL = "1";
  env.HYPERFRAMES_NO_PREVIEW_DISCOVERY = "1";
  env.HYPERFRAMES_SKIP_SKILLS = "1";
  if (components.ffmpegPath) {
    const bin = dirname(components.ffmpegPath);
    env.PATH = `${bin}${process.platform === "win32" ? ";" : ":"}${env.PATH ?? ""}`;
  }
  return env;
}

export function lookArgs(
  projectDir: string,
  outDir: string,
  times: number[],
): string[] {
  return [
    "snapshot",
    projectDir,
    "--at",
    times.join(","),
    "--no-end",
    "--output",
    outDir,
    "--json",
    "--no-browser-gpu",
  ];
}

export function renderArgs(options: {
  projectDir: string;
  outputPath: string;
  fps: number;
  quality: "draft" | "looks" | "delivery";
  workers?: number;
}): string[] {
  return [
    "render",
    options.projectDir,
    "--output",
    options.outputPath,
    "--fps",
    String(Math.round(options.fps)),
    "--quality",
    options.quality,
    "--format",
    "mp4",
    "--workers",
    String(options.workers ?? 1),
    "--no-wait",
  ];
}

const BROWSER_COMMANDS = new Set([
  "render",
  "snapshot",
  "check",
  "validate",
  "keyframes",
  "layout",
  "inspect",
  "preview",
  "play",
  "present",
  "measure",
  "benchmark",
  "compare",
  "diff",
  "grade-compare",
  "capture",
  "media-treatment",
  "remove-background",
]);

const MEDIA_COMMANDS = new Set([
  "render",
  "check",
  "validate",
  "preview",
  "audio",
  "beats",
  "normalize-audio",
  "tts",
  "transcribe",
]);

const OFFLINE_BLOCKED = new Set([
  "cloud",
  "lambda",
  "cloudrun",
  "share",
  "publish",
  "upgrade",
  "update",
  "usage",
  "events",
  "feedback",
  "skills",
  "open",
  "catch-up",
  "login",
  "auth",
]);

export interface HfPreflight {
  ok: boolean;
  code?: string;
  message?: string;
  hint?: string;
}

export function preflightHfArgs(
  args: string[],
  components: ManagedComponents,
): HfPreflight {
  const command = args.find((arg) => !arg.startsWith("-")) ?? "";
  const subcommand = args[1];
  if (
    OFFLINE_BLOCKED.has(command) ||
    (command === "browser" && subcommand === "install")
  ) {
    return {
      ok: false,
      code: "offline_command",
      message: `\`framekit hf ${command}\` is not available in offline Framekit sessions`,
      hint: "Use local HyperFrames commands only (lint, check, snapshot, render, timeline, info).",
    };
  }
  if (command === "tts") {
    return {
      ok: false,
      code: "offline_command",
      message: "`framekit hf tts` is not available — use `framekit tts`",
      hint: 'Run `framekit tts "text" --output assets/voice/<name>.wav` (Framekit\'s local Kokoro engine). Python kokoro-onnx is never used.',
    };
  }
  if (BROWSER_COMMANDS.has(command) && !components.chromePath) {
    return {
      ok: false,
      code: "component_missing",
      message: "Chrome headless shell is not installed",
      hint: "Install the video engine in Framekit → Settings → Components, then retry.",
    };
  }
  if (
    MEDIA_COMMANDS.has(command) &&
    (!components.ffmpegPath || !components.ffprobePath)
  ) {
    return {
      ok: false,
      code: "component_missing",
      message: "FFmpeg/FFprobe are not installed",
      hint: "Install the video engine in Framekit → Settings → Components, then retry.",
    };
  }
  return { ok: true };
}
