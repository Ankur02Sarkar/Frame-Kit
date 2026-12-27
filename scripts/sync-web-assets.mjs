#!/usr/bin/env node
// Syncs real Framekit captures, template previews, fonts and notices into apps/web.
// Usage: node scripts/sync-web-assets.mjs [--sync|--check]
import { createHash } from "node:crypto";
import {
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const webRoot = join(root, "apps", "web");
const check = process.argv.includes("--check");
const generatedDataDir = join(webRoot, "app", "data", "generated");

const templatesDir = join(root, "apps", "desktop", "resources", "templates");
const templateIds = [
  "launch-promo",
  "social-reel",
  "kinetic-title",
  "list-explainer",
];

const screenshots = [
  ["workspace", "docs/snapshots/phase-2/workspace-preview-dark-1440x900.png"],
  ["agent-dock", "docs/snapshots/phase-3/dock-chat-dark-1440x900.png"],
  ["agent-dock-light", "docs/snapshots/phase-3/dock-chat-light-1440x900.png"],
  ["skills", "docs/snapshots/phase-4/skills-dark-1440x900.png"],
  ["templates", "docs/snapshots/phase-5/templates-dark-1440x900.png"],
  [
    "template-detail",
    "docs/snapshots/phase-5/templates-detail-dark-1440x900.png",
  ],
  ["voices", "docs/snapshots/phase-6/voices-dark-1440x900.png"],
  [
    "timeline",
    "docs/snapshots/phase-8/timeline-clip-selected-dark-1440x900.png",
  ],
  ["live-preview", "docs/snapshots/phase-8b/live-stage-dark-1440x900.png"],
  [
    "diagnostics",
    "docs/snapshots/phase-9/diagnostics-dialog-dark-1440x900.png",
  ],
];

const fontFiles = [
  "IBMPlexMono-Regular.ttf",
  "IBMPlexMono-Medium.ttf",
  "OFL-IBMPlexMono.txt",
  "OFL-Outfit.txt",
];

/** @type {Map<string, Buffer>} */
const outputs = new Map();
const missing = [];

function put(relPath, content) {
  outputs.set(
    relPath,
    Buffer.isBuffer(content) ? content : Buffer.from(content),
  );
}

function copyFile(relPath, sourcePath) {
  if (!existsSync(sourcePath)) {
    missing.push(relative(root, sourcePath));
    return;
  }
  put(relPath, readFileSync(sourcePath));
}

// 1. Templates (real covers/previews + generated metadata).
const templates = [];
for (const id of templateIds) {
  const sourceDir = join(templatesDir, id);
  const manifestPath = join(sourceDir, "template.json");
  if (!existsSync(manifestPath)) {
    missing.push(relative(root, manifestPath));
    continue;
  }
  const manifest = JSON.parse(readFileSync(manifestPath, "utf8"));
  copyFile(
    `public/media/templates/${id}/cover.png`,
    join(sourceDir, manifest.cover ?? "cover.png"),
  );
  copyFile(
    `public/media/templates/${id}/preview.mp4`,
    join(sourceDir, manifest.preview ?? "preview.mp4"),
  );
  templates.push({
    id: manifest.id,
    name: manifest.name,
    tagline: manifest.tagline,
    description: manifest.description,
    version: manifest.version,
    aspect: manifest.aspect,
    fps: manifest.fps,
    duration: manifest.duration,
    tags: manifest.tags ?? [],
    cover: `/media/templates/${id}/cover.png`,
    preview: `/media/templates/${id}/preview.mp4`,
    variableCount: Array.isArray(manifest.variables)
      ? manifest.variables.length
      : 0,
    variableLabels: Array.isArray(manifest.variables)
      ? manifest.variables.map((variable) => variable.label ?? variable.id)
      : [],
    capabilities: (manifest.capabilities ?? []).map((capability) =>
      typeof capability === "string" ? capability : capability.id,
    ),
    license: manifest.license ?? "",
  });
}
put(
  "app/data/generated/templates.json",
  `${JSON.stringify({ schemaVersion: 1, templates }, null, 2)}\n`,
);

// 2. Real desktop captures.
for (const [name, source] of screenshots) {
  copyFile(`public/media/app/${name}.png`, join(root, source));
}

// 3. App icon + favicon.
copyFile("public/app-icon.png", join(root, "apps/desktop/icons/framekit.png"));
copyFile(
  "public/app-icon-512.png",
  join(root, "apps/desktop/icons/framekit-512.png"),
);
copyFile("public/favicon.ico", join(root, "apps/desktop/icons/framekit.ico"));

// 4. Fonts.
for (const file of fontFiles) {
  copyFile(
    `public/fonts/${file}`,
    join(root, "apps/desktop/resources/fonts", file),
  );
}

// 5. Bundled third-party notices.
const noticesPath = join(root, "apps/desktop/resources/licenses/notices.json");
if (existsSync(noticesPath)) {
  put("app/data/generated/notices.json", readFileSync(noticesPath, "utf8"));
} else {
  missing.push(relative(root, noticesPath));
}

if (missing.length > 0) {
  console.error("web asset sync failed — missing source files:");
  for (const file of missing) console.error(` - ${file}`);
  process.exit(1);
}

// Keep generated data directory tidy (only files written here).
if (!check && existsSync(generatedDataDir)) {
  const allowed = new Set(
    [...outputs.keys()]
      .filter((path) => path.startsWith("app/data/generated/"))
      .map((path) => path.split("/").pop()),
  );
  for (const entry of readdirNames(generatedDataDir)) {
    if (!allowed.has(entry))
      rmSync(join(generatedDataDir, entry), { force: true });
  }
}

const diffs = [];
for (const [relPath, content] of outputs) {
  const target = join(webRoot, relPath);
  if (check) {
    if (!existsSync(target) || !readFileSync(target).equals(content)) {
      diffs.push(relPath);
    }
  } else {
    mkdirSync(dirname(target), { recursive: true });
    writeFileSync(target, content);
  }
}

if (check) {
  if (diffs.length > 0) {
    console.error("web assets are out of date; run `bun run web:assets:sync`:");
    for (const diff of diffs) console.error(` - ${diff}`);
    process.exit(1);
  }
  console.log(`web assets ok (${outputs.size} files)`);
} else {
  const digest = createHash("sha256");
  for (const [relPath, content] of [...outputs.entries()].sort(([a], [b]) =>
    a.localeCompare(b),
  )) {
    digest.update(relPath);
    digest.update(content);
  }
  console.log(
    `synced ${outputs.size} web assets (${digest.digest("hex").slice(0, 12)})`,
  );
}

function readdirNames(path) {
  try {
    return readdirSync(path);
  } catch {
    return [];
  }
}
