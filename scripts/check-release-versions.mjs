#!/usr/bin/env node
// Verifies that the app version is consistent across Rust, runtime and packaging manifests.
// Usage: node scripts/check-release-versions.mjs [--print-tag] [--verify-tag vX.Y.Z]
import { readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");

function read(path) {
  return readFileSync(join(root, path), "utf8");
}

function extract(pattern, text, label) {
  const match = pattern.exec(text);
  if (!match) throw new Error(`could not find version in ${label}`);
  return match[1];
}

const appVersion = extract(
  /pub const APP_VERSION:\s*&str\s*=\s*"([^"]+)"/,
  read("crates/framekit-core/src/lib.rs"),
  "crates/framekit-core/src/lib.rs",
);
const coreVersion = extract(
  /^version\s*=\s*"([^"]+)"/m,
  read("crates/framekit-core/Cargo.toml"),
  "crates/framekit-core/Cargo.toml",
);
const desktopVersion = extract(
  /^version\s*=\s*"([^"]+)"/m,
  read("apps/desktop/Cargo.toml"),
  "apps/desktop/Cargo.toml",
);
const runtimeVersion = JSON.parse(
  read("services/runtime/package.json"),
).version;
const licenses = JSON.parse(read("packaging/licenses.json"));
const appLicenseEntry =
  licenses.artifacts?.find((entry) => entry.id === "framekit") ??
  licenses.sections
    ?.flatMap((section) => section.entries ?? [])
    .find((entry) => entry.name === "Framekit");
const licenseVersion = appLicenseEntry?.version;

const versions = [
  ["APP_VERSION", appVersion],
  ["crates/framekit-core/Cargo.toml", coreVersion],
  ["apps/desktop/Cargo.toml", desktopVersion],
  ["services/runtime/package.json", runtimeVersion],
  ["packaging/licenses.json", licenseVersion],
];

const mismatches = versions.filter(([, version]) => version !== appVersion);
if (mismatches.length > 0) {
  for (const [label, version] of mismatches) {
    console.error(
      `${label}: expected ${appVersion}, got ${version ?? "(missing)"}`,
    );
  }
  console.error("release version check failed");
  process.exit(1);
}

const verifyIndex = process.argv.indexOf("--verify-tag");
if (verifyIndex >= 0) {
  const tag = process.argv[verifyIndex + 1] ?? "";
  const expected = `v${appVersion}`;
  if (tag !== expected) {
    console.error(
      `release tag mismatch: got ${tag || "(empty)"}, expected ${expected}`,
    );
    process.exit(1);
  }
}
if (process.argv.includes("--print-tag")) {
  console.log(`v${appVersion}`);
} else if (!process.argv.includes("--verify-tag")) {
  console.log(`release versions ok (${appVersion})`);
}
