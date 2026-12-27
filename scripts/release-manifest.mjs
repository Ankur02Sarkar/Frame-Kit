#!/usr/bin/env node
// Computes SHA-256 checksums for bundle artifacts and writes release-manifest.json.
// Usage: node scripts/release-manifest.mjs --dir target/release-artifacts --tag v0.1.0 --out target/release-manifest.json
import { createHash } from "node:crypto";
import { readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { basename, join, resolve } from "node:path";

function args() {
  const argv = process.argv.slice(2);
  const out = { dir: null, tag: null, out: null, version: null };
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === "--dir") out.dir = argv[++i];
    else if (arg === "--tag") out.tag = argv[++i];
    else if (arg === "--out") out.out = argv[++i];
    else if (arg === "--version") out.version = argv[++i];
  }
  return out;
}

function sha256(path) {
  return createHash("sha256").update(readFileSync(path)).digest("hex");
}

function classify(name) {
  const lower = name.toLowerCase();
  const arm = /aarch64|arm64/.test(lower);
  const x64 = /x86_64|x64|amd64/.test(lower);
  let target = "unknown";
  if (lower.includes("macos") || lower.includes("darwin")) {
    target = arm ? "macos-arm64" : x64 ? "macos-x64" : target;
  } else if (lower.includes("windows")) {
    target = x64 ? "windows-x64" : target;
  } else if (lower.includes("linux")) {
    target = arm ? "linux-arm64" : x64 ? "linux-x64" : target;
  } else if (lower.endsWith(".deb")) {
    target = /_arm64\.deb$/.test(lower)
      ? "linux-arm64"
      : /_amd64\.deb$/.test(lower)
        ? "linux-x64"
        : target;
  }
  let format = "file";
  for (const [suffix, kind] of [
    [".app.zip", "app-zip"],
    [".dmg", "dmg"],
    [".msix", "msix"],
    [".deb", "deb"],
    [".tar.gz", "tar-gz"],
    [".appimage", "appimage"],
    ["-setup.exe", "setup"],
    [".zip", "zip"],
  ]) {
    if (lower.endsWith(suffix)) {
      format = kind;
      break;
    }
  }
  return { target, format };
}

const opts = args();
if (!opts.dir || !opts.tag || !opts.out) {
  console.error(
    "usage: node scripts/release-manifest.mjs --dir <artifacts> --tag <tag> --out <manifest.json>",
  );
  process.exit(2);
}
const dir = resolve(opts.dir);
const version = (opts.version ?? opts.tag).replace(/^v/, "");
const artifacts = [];
for (const entry of readdirSync(dir).sort()) {
  const path = join(dir, entry);
  if (!statSync(path).isFile()) continue;
  if (entry === "release-manifest.json" || entry.endsWith(".sha256")) continue;
  const digest = sha256(path);
  const bytes = statSync(path).size;
  writeFileSync(`${path}.sha256`, `${digest}  ${basename(path)}\n`);
  const { target, format } = classify(entry);
  artifacts.push({ name: entry, target, format, bytes, sha256: digest });
}
if (artifacts.length === 0) {
  console.error(`no release artifacts found in ${dir}`);
  process.exit(1);
}
const manifest = {
  schemaVersion: 1,
  tag: opts.tag,
  version,
  generatedAt: new Date().toISOString(),
  artifacts,
};
writeFileSync(resolve(opts.out), `${JSON.stringify(manifest, null, 2)}\n`);
console.log(`wrote ${opts.out} (${artifacts.length} artifacts)`);
