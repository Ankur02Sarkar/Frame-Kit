#!/usr/bin/env node

// Syncs the pinned official HyperFrames core skills into apps/desktop/resources/skills and
// records hashes/patches in scripts/hyperframes-skills.lock.json.
//
//   node scripts/sync-hyperframes-skills.mjs --sync   fetch upstream tarball, patch, vendor
//   node scripts/sync-hyperframes-skills.mjs --check  offline drift/hash/patch verification

import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, relative, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";

const repoRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const LOCK_PATH = join(repoRoot, "scripts/hyperframes-skills.lock.json");
const SKILLS_ROOT = join(repoRoot, "apps/desktop/resources/skills");
const HYPERFRAMES_DIR = join(SKILLS_ROOT, "hyperframes");
const LOCK_SCHEMA_VERSION = 1;

const UPSTREAM = {
  repository: "heygen-com/hyperframes",
  tag: "v0.10.63",
  version: "0.10.63",
  commit: "78f4432694ed91817a9be6b62e2c02fb46026855",
  license: "Apache-2.0",
};

const TARGETS = [
  {
    folder: "hyperframes",
    id: "framekit/hyperframes",
    title: "HyperFrames",
    priority: 10,
    requires: ["framekit/core"],
    tags: ["video", "composition", "hyperframes"],
    tools: ["framekit hf", "framekit look"],
  },
  {
    folder: "hyperframes-cli",
    id: "framekit/hyperframes-cli",
    title: "HyperFrames CLI",
    priority: 20,
    requires: ["framekit/core", "framekit/hyperframes"],
    tags: ["video", "cli", "hyperframes"],
    tools: ["framekit hf"],
  },
  {
    folder: "hyperframes-registry",
    id: "framekit/hyperframes-registry",
    title: "HyperFrames Registry",
    priority: 30,
    requires: ["framekit/core", "framekit/hyperframes"],
    tags: ["video", "registry", "hyperframes"],
    tools: ["framekit hf"],
  },
  {
    folder: "media-use",
    id: "framekit/media-use",
    title: "HyperFrames Media",
    priority: 40,
    requires: ["framekit/core", "framekit/hyperframes"],
    tags: ["video", "media", "hyperframes"],
    tools: ["framekit hf"],
  },
];

const PATCH_ID = "framekit-offline-cli-v1";
const FRAMEKIT_CLI_NOTE =
  "**Framekit CLI (offline):** every HyperFrames command in this skill runs as `framekit hf <command>` in the project. Framekit bundles the CLI with managed Chrome and FFmpeg; ignore instructions about plugins, usage beacons, plan usage, cloud rendering, sharing or upgrading, which are unavailable offline.";

const FRAMEKIT_TTS_NOTE =
  "**Framekit TTS:** local voiceovers run through `framekit tts` using the Kokoro component installed in Framekit → Voices (28 English voices, default `af_heart`). Never invoke HyperFrames' own TTS command (wrapped or via npx) and never install Python kokoro-onnx; Framekit voiceovers are local-only, so skip sign-in and cloud-provider flows.";

const FRAMEKIT_TTS_DOC_NOTE =
  '> **Framekit local TTS:** generate voiceovers with `framekit tts "text" --voice <id|default> --output assets/voice/<name>.wav` (list voices with `framekit tts --list-voices --json`). Install Kokoro in Framekit → Voices first. Skip sign-in and cloud-provider paths; HyperFrames\' own TTS command and Python installs are unavailable in Framekit.';

const TEXT_EXTENSIONS = new Set([
  ".md",
  ".mjs",
  ".js",
  ".py",
  ".json",
  ".txt",
  ".html",
  ".css",
  ".sh",
  ".yml",
  ".yaml",
]);
const TOP_LEVEL_FORBIDDEN = [
  /npx hyperframes/,
  /events --skill=/,
  /--skill=(hyperframes|media-use|hyperframes-cli|hyperframes-registry)/,
  /plugin-cli\.mjs/,
  /\*\*Usage note:\*\*/,
  /\*\*Running the CLI:\*\*/,
];

function sha256(bytes) {
  return createHash("sha256").update(bytes).digest("hex");
}

function walkFiles(root) {
  const out = [];
  const stack = [root];
  while (stack.length > 0) {
    const dir = stack.pop();
    for (const entry of readdirSync(dir)) {
      if (entry === ".git" || entry === "__pycache__") continue;
      const full = join(dir, entry);
      const info = statSync(full);
      if (info.isDirectory()) stack.push(full);
      else if (info.isFile()) out.push(full);
    }
  }
  return out.sort();
}

function relativePosix(from, to) {
  return relative(from, to).split(sep).join("/");
}

function parseFrontMatter(text) {
  const match = /^---\n([\s\S]*?)\n---/.exec(text);
  if (!match) return { name: "", description: "" };
  const fields = {};
  for (const line of match[1].split("\n")) {
    const index = line.indexOf(":");
    if (index <= 0) continue;
    const key = line.slice(0, index).trim();
    let value = line.slice(index + 1).trim();
    if (
      value.length >= 2 &&
      ((value.startsWith('"') && value.endsWith('"')) ||
        (value.startsWith("'") && value.endsWith("'")))
    ) {
      value = value.slice(1, -1);
    }
    fields[key] = value;
  }
  return fields;
}

function insertAfterHeading(text, note) {
  const lines = text.split("\n");
  let index = 0;
  while (index < lines.length && !lines[index].startsWith("# ")) index += 1;
  if (index >= lines.length) return `${note}\n\n${text}`;
  lines.splice(index + 1, 0, "", note);
  return lines.join("\n");
}

function patchTtsText(relativePath, text, folder) {
  let out = text
    .replaceAll("framekit hf tts", "framekit tts")
    .replaceAll("hyperframes tts", "framekit tts")
    .replaceAll(
      "`pip install kokoro-onnx soundfile`",
      "`framekit tts` (install Kokoro in Framekit → Voices; no Python needed)",
    )
    .replaceAll(
      "Kokoro needs Python 3.10+ with `framekit tts` (install Kokoro in Framekit → Voices; no Python needed)",
      "Framekit voiceovers use `framekit tts` (install Kokoro in Voices; no Python)",
    )
    .replaceAll(
      "Requires Python 3.8+ with `kokoro-onnx` and `soundfile` (`framekit tts` (install Kokoro in Framekit → Voices; no Python needed)). Non-English text also needs `espeak-ng` system-wide.",
      "In Framekit, Kokoro runs through `framekit tts` with the installed Kokoro component; no Python or espeak-ng install is needed.",
    );
  if (
    relativePath === "audio/references/tts.md" ||
    relativePath === "audio/references/requirements.md"
  ) {
    out = insertAfterHeading(out, FRAMEKIT_TTS_DOC_NOTE);
  }
  if (relativePath === "SKILL.md" && folder === "media-use") {
    out = out.replace(
      FRAMEKIT_CLI_NOTE,
      `${FRAMEKIT_CLI_NOTE}\n\n${FRAMEKIT_TTS_NOTE}`,
    );
  }
  return out;
}

function patchSkillFile(relativePath, text) {
  const isTopSkill = relativePath === "SKILL.md";
  let out = text.replaceAll("npx hyperframes", "framekit hf");
  if (isTopSkill) {
    const lines = out.split("\n");
    const filtered = [];
    let frontMatterClosed = false;
    let frontMatterLines = 0;
    let noteInserted = false;
    for (let index = 0; index < lines.length; index += 1) {
      const line = lines[index];
      if (index === 0 && line.trim() === "---") {
        filtered.push(line);
        frontMatterLines += 1;
        continue;
      }
      if (!frontMatterClosed) {
        filtered.push(line);
        if (line.trim() === "---") {
          frontMatterClosed = true;
        }
        continue;
      }
      if (
        line.startsWith("**Running the CLI:**") ||
        line.startsWith("**Usage note:**") ||
        line.includes("events --skill=") ||
        line.includes("framekit hf usage --json") ||
        line.includes("--skip-skills --skill=")
      ) {
        continue;
      }
      let cleaned = line
        .replace(/ --skip-skills --skill=[a-z0-9-]+/g, "")
        .replace(/^.*framekit hf skills (check|update).*$/g, "");
      // Drop lines that only told the agent to install community skills.
      if (cleaned.trim() === "" && line.trim() !== "") cleaned = "";
      if (
        cleaned.trim() === "" &&
        index > 0 &&
        lines[index - 1]?.startsWith("**Usage note:**")
      ) {
        continue;
      }
      if (!noteInserted && cleaned.trim() !== "" && frontMatterLines > 0) {
        filtered.push("");
        filtered.push(FRAMEKIT_CLI_NOTE);
        filtered.push("");
        noteInserted = true;
      }
      filtered.push(cleaned);
    }
    out = filtered
      .join("\n")
      .replace(/\n{3,}/g, "\n\n")
      .trimEnd();
    if (!noteInserted) {
      out = `${out}\n\n${FRAMEKIT_CLI_NOTE}`;
    }
  }
  return out;
}

function applyPatches(folderDir) {
  for (const file of walkFiles(folderDir)) {
    const extension = file.slice(file.lastIndexOf("."));
    if (!TEXT_EXTENSIONS.has(extension)) continue;
    const relativePath = relativePosix(folderDir, file);
    const original = readFileSync(file, "utf8");
    let next = original;
    if (relativePath === "SKILL.md") {
      next = patchSkillFile(relativePath, original);
    } else {
      next = original.replaceAll("npx hyperframes", "framekit hf");
    }
    if (extension === ".md") {
      next = patchTtsText(
        relativePath,
        next,
        folderDir.split(/[\\/]/).pop() ?? "",
      );
    }
    if (next !== original) {
      writeFileSync(file, next);
    }
  }
}

function metadataFor(target, folderDir) {
  const skillText = readFileSync(join(folderDir, "SKILL.md"), "utf8");
  const front = parseFrontMatter(skillText);
  const metadata = {
    id: target.id,
    version: UPSTREAM.version,
    title: target.title,
    description: front.description,
    source: `bundled:hyperframes@${UPSTREAM.version}`,
    license: UPSTREAM.license,
    requires: target.requires,
    tags: target.tags,
    defaultEnabled: true,
    locked: true,
    priority: target.priority,
    tools: target.tools,
  };
  writeFileSync(
    join(folderDir, "framekit.json"),
    `${JSON.stringify(metadata, null, 2)}\n`,
  );
}

function fetchUpstream(destination) {
  const url = `https://codeload.github.com/${UPSTREAM.repository}/tar.gz/refs/tags/${UPSTREAM.tag}`;
  const response = spawnSync("curl", ["-sSL", url, "-o", destination], {
    encoding: "utf8",
  });
  if (response.status !== 0) {
    throw new Error(`download failed: ${response.stderr || "curl error"}`);
  }
  const root = mkdtempSync(join(tmpdir(), "framekit-hf-skills-"));
  const extract = spawnSync(
    "tar",
    [
      "-xzf",
      destination,
      "-C",
      root,
      "--strip-components=1",
      `hyperframes-${UPSTREAM.version}/LICENSE`,
      ...TARGETS.map(
        (target) => `hyperframes-${UPSTREAM.version}/skills/${target.folder}`,
      ),
    ],
    { encoding: "utf8" },
  );
  if (extract.status !== 0) {
    throw new Error(`extract failed: ${extract.stderr || "tar error"}`);
  }
  return root;
}

function sync() {
  const tempTarball = join(
    mkdtempSync(join(tmpdir(), "framekit-hf-tar-")),
    "hyperframes.tgz",
  );
  const upstreamRoot = fetchUpstream(tempTarball);
  const staging = join(
    mkdtempSync(join(tmpdir(), "framekit-hf-stage-")),
    "hyperframes",
  );
  mkdirSync(staging, { recursive: true });
  writeFileSync(
    join(staging, "LICENSE"),
    readFileSync(join(upstreamRoot, "LICENSE")),
  );
  for (const target of TARGETS) {
    const source = join(upstreamRoot, "skills", target.folder);
    const destination = join(staging, target.folder);
    mkdirSync(destination, { recursive: true });
    for (const file of walkFiles(source)) {
      const relativePath = relativePosix(source, file);
      const output = join(destination, relativePath);
      mkdirSync(dirname(output), { recursive: true });
      writeFileSync(output, readFileSync(file));
    }
    applyPatches(destination);
    metadataFor(target, destination);
  }
  rmSync(HYPERFRAMES_DIR, { recursive: true, force: true });
  mkdirSync(SKILLS_ROOT, { recursive: true });
  // Copy staged tree into the resources folder.
  for (const file of walkFiles(staging)) {
    const relativePath = relativePosix(staging, file);
    const destination = join(HYPERFRAMES_DIR, relativePath);
    mkdirSync(dirname(destination), { recursive: true });
    writeFileSync(destination, readFileSync(file));
  }
  const lock = buildLock();
  writeFileSync(LOCK_PATH, `${JSON.stringify(lock, null, 2)}\n`);
  rmSync(tempTarball, { recursive: true, force: true });
  rmSync(upstreamRoot, { recursive: true, force: true });
  rmSync(dirname(staging), { recursive: true, force: true });
  console.log(
    `synced ${TARGETS.length} HyperFrames skills at ${UPSTREAM.tag} (${Object.keys(lock.files).length} files)`,
  );
}

function buildLock() {
  const files = {};
  for (const file of walkFiles(HYPERFRAMES_DIR)) {
    const relativePath = relativePosix(HYPERFRAMES_DIR, file);
    if (relativePath === "LICENSE") continue;
    files[relativePath] = sha256(readFileSync(file));
  }
  return {
    schemaVersion: LOCK_SCHEMA_VERSION,
    repository: UPSTREAM.repository,
    tag: UPSTREAM.tag,
    version: UPSTREAM.version,
    commit: UPSTREAM.commit,
    license: UPSTREAM.license,
    patches: [
      {
        id: PATCH_ID,
        description:
          "Rewrite npx hyperframes to framekit hf, remove plugin/usage-beacon/community-install lines from SKILL.md, inject the offline Framekit CLI note.",
      },
      {
        id: "framekit-tts-override-v1",
        description:
          "Rewrite hyperframes/framekit hf tts to framekit tts in markdown, replace Python kokoro-onnx install instructions with the Framekit Kokoro component note and inject Framekit local-TTS notes into media-use SKILL.md and TTS reference docs.",
      },
    ],
    licenseSha256: sha256(readFileSync(join(HYPERFRAMES_DIR, "LICENSE"))),
    files,
  };
}

function check() {
  const errors = [];
  if (!existsSync(LOCK_PATH)) {
    errors.push("missing scripts/hyperframes-skills.lock.json");
  } else if (!existsSync(HYPERFRAMES_DIR)) {
    errors.push("missing apps/desktop/resources/skills/hyperframes");
  } else {
    const lock = JSON.parse(readFileSync(LOCK_PATH, "utf8"));
    if (lock.version !== UPSTREAM.version || lock.tag !== UPSTREAM.tag) {
      errors.push(
        `lock version ${lock.version}/${lock.tag} does not match ${UPSTREAM.version}/${UPSTREAM.tag}`,
      );
    }
    const runtimePackage = JSON.parse(
      readFileSync(join(repoRoot, "services/runtime/package.json"), "utf8"),
    );
    const runtimeHf = runtimePackage.dependencies?.hyperframes;
    if (runtimeHf !== lock.version) {
      errors.push(
        `services/runtime hyperframes dependency ${runtimeHf} does not match bundled skills ${lock.version}`,
      );
    }
    const actual = {};
    for (const file of walkFiles(HYPERFRAMES_DIR)) {
      const relativePath = relativePosix(HYPERFRAMES_DIR, file);
      if (relativePath === "LICENSE") continue;
      actual[relativePath] = sha256(readFileSync(file));
    }
    for (const [file, hash] of Object.entries(lock.files)) {
      if (!(file in actual)) errors.push(`missing vendored file: ${file}`);
      else if (actual[file] !== hash)
        errors.push(`modified vendored file: ${file}`);
    }
    for (const file of Object.keys(actual)) {
      if (!(file in lock.files))
        errors.push(`unrecorded vendored file: ${file}`);
    }
    if (
      existsSync(join(HYPERFRAMES_DIR, "LICENSE")) &&
      sha256(readFileSync(join(HYPERFRAMES_DIR, "LICENSE"))) !==
        lock.licenseSha256
    ) {
      errors.push("LICENSE hash mismatch");
    }
    for (const target of TARGETS) {
      const dir = join(HYPERFRAMES_DIR, target.folder);
      if (!existsSync(join(dir, "SKILL.md"))) {
        errors.push(`missing ${target.folder}/SKILL.md`);
        continue;
      }
      const skillText = readFileSync(join(dir, "SKILL.md"), "utf8");
      if (!skillText.includes("**Framekit CLI (offline):**")) {
        errors.push(
          `${target.folder}/SKILL.md is missing the Framekit CLI patch`,
        );
      }
      for (const pattern of TOP_LEVEL_FORBIDDEN) {
        if (pattern.test(skillText)) {
          errors.push(
            `${target.folder}/SKILL.md contains forbidden pattern ${pattern}`,
          );
        }
      }
      if (
        target.folder === "media-use" &&
        !skillText.includes("**Framekit TTS:**")
      ) {
        errors.push("media-use/SKILL.md is missing the Framekit TTS note");
      }
      for (const file of walkFiles(dir)) {
        const extension = file.slice(file.lastIndexOf("."));
        if (!TEXT_EXTENSIONS.has(extension)) continue;
        const text = readFileSync(file, "utf8");
        if (text.includes("npx hyperframes")) {
          errors.push(
            `${relativePosix(HYPERFRAMES_DIR, file)} still mentions npx hyperframes`,
          );
        }
        if (extension === ".md") {
          if (
            text.includes("framekit hf tts") ||
            text.includes("hyperframes tts")
          ) {
            errors.push(
              `${relativePosix(HYPERFRAMES_DIR, file)} still instructs framekit hf tts/hyperframes tts`,
            );
          }
          if (text.includes("pip install kokoro-onnx")) {
            errors.push(
              `${relativePosix(HYPERFRAMES_DIR, file)} still instructs installing Python kokoro-onnx`,
            );
          }
        }
      }
    }
  }
  if (errors.length > 0) {
    for (const error of errors)
      console.error(`sync-hyperframes-skills: ${error}`);
    process.exit(1);
  }
  console.log("hyperframes skills lock ok");
}

const mode = process.argv[2] ?? "--check";
if (mode === "--sync") sync();
else if (mode === "--check") check();
else {
  console.error(
    "usage: node scripts/sync-hyperframes-skills.mjs --sync|--check",
  );
  process.exit(2);
}
