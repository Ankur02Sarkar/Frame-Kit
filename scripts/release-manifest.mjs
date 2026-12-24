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
  let target = "unknown";
  if (lower.includes("macos-arm64")) target = "macos-arm64";
  else if (lower.includes("macos-x64")) target = "macos-x64";
  else if (lower.includes("windows-x64")) target = "windows-x64";
  else if (lower.includes("linux-arm64")) target = "linux-arm64";
  else if (lower.includes("linux-x64")) target = "linux-x64";
  let format = "file";
  for (const [suffix, kind] of [
    [".dmg", "dmg"],
    [".app-zip", "app-zip"],
    [".zip", "zip"],
    [".msix", "msix"],
    [".deb", "deb"],
    [".tar.gz", "tar-gz"],
    [".exe", "setup"],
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
