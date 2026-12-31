#!/usr/bin/env node
// Generates THIRD_PARTY_NOTICES.md and the bundled licenses/notices.json.
// Usage: node scripts/build-third-party-notices.mjs [--check]
import { execFileSync } from "node:child_process";
import {
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  writeFileSync,
} from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, "..");
const check = process.argv.includes("--check");
const manifestPath = join(root, "packaging/licenses.json");
const markdownPath = join(root, "THIRD_PARTY_NOTICES.md");
const noticesPath = join(root, "apps/desktop/resources/licenses/notices.json");

const manifest = JSON.parse(readFileSync(manifestPath, "utf8"));
if (manifest.schemaVersion !== 1) {
  console.error("packaging/licenses.json must use schemaVersion 1");
  process.exit(1);
}
const failures = [];

// 1. Runtime package manifest: direct deps must have a matching license entry and version.
const runtimePkg = JSON.parse(
  readFileSync(join(root, "services/runtime/package.json"), "utf8"),
);
const runtimeDeps = Object.entries(runtimePkg.dependencies ?? {});
const runtimeEntries = new Map(
  (manifest.runtimePackages ?? []).map((entry) => [entry.name, entry]),
);
for (const [name] of runtimeDeps) {
  if (!runtimeEntries.has(name))
    failures.push(`runtime dependency missing from licenses.json: ${name}`);
}
for (const entry of manifest.runtimePackages ?? []) {
  if (!entry.name || !entry.version || !entry.license || !entry.source) {
    failures.push(`incomplete runtime package entry: ${JSON.stringify(entry)}`);
  }
  const installed = join(
    root,
    "services/runtime/node_modules",
    entry.name,
    "package.json",
  );
  if (existsSync(installed)) {
    const pkg = JSON.parse(readFileSync(installed, "utf8"));
    if (pkg.version !== entry.version) {
      failures.push(
        `runtime package version drift for ${entry.name}: licenses.json=${entry.version} installed=${pkg.version}`,
      );
    }
    if (pkg.license && pkg.license !== entry.license) {
      failures.push(
        `runtime package license drift for ${entry.name}: manifest=${entry.license} package=${pkg.license}`,
      );
    }
  } else if (
    !entry.name.startsWith("@agentclientprotocol/") ||
    entry.name !== "@agentclientprotocol/sdk"
  ) {
    // Direct dependency/installed check is only possible after bun install; CI runs after install.
    if (runtimeDeps.some(([dep]) => dep === entry.name)) {
      failures.push(
        `runtime package not installed for license verification: ${entry.name}`,
      );
    }
  }
}

// 2. Bundled skill families must carry a license file at family root or skill folder.
const skillsRoot = join(root, "apps/desktop/resources/skills");
for (const family of readdirSync(skillsRoot)) {
  const familyDir = join(skillsRoot, family);
  const candidates = [
    join(familyDir, "LICENSE"),
    join(familyDir, "LICENSE.txt"),
    join(familyDir, "LICENSE.md"),
  ];
  let found = candidates.find((file) => existsSync(file));
  if (!found) {
    for (const entry of readdirSync(familyDir)) {
      const dir = join(familyDir, entry);
      for (const name of ["LICENSE", "LICENSE.txt", "LICENSE.md"]) {
        if (existsSync(join(dir, name))) {
          found = join(dir, name);
          break;
        }
      }
      if (found) break;
    }
  }
  if (!found) {
    failures.push(`bundled skill family '${family}' has no LICENSE file`);
  }
}

// 3. Required artifact entries.
const requiredArtifacts = [
  "framekit",
  "rune",
  "node",
  "hyperframes",
  "hyperframes-skills",
  "kokoro-model",
  "chromium",
  "ffmpeg",
  "outfit",
  "ibm-plex-mono",
  "music",
  "templates",
  "mascot",
];
const artifactIds = new Set(
  (manifest.artifacts ?? []).map((entry) => entry.id),
);
for (const id of requiredArtifacts) {
  if (!artifactIds.has(id))
    failures.push(`missing required license artifact: ${id}`);
}
for (const entry of manifest.artifacts ?? []) {
  if (!entry.id || !entry.name || !entry.license || !entry.source) {
    failures.push(`incomplete artifact entry: ${JSON.stringify(entry)}`);
  }
}

// 4. Rust crates from Cargo.lock metadata (excluding path/workspace packages' registry-less duplicates).
let rustPackages = [];
try {
  const metadata = JSON.parse(
    execFileSync("cargo", ["metadata", "--locked", "--format-version", "1"], {
      cwd: root,
      encoding: "utf8",
      maxBuffer: 64 * 1024 * 1024,
    }),
  );
  rustPackages = (metadata.packages ?? [])
    .filter((pkg) => pkg.source && String(pkg.source).includes("registry+"))
    .map((pkg) => ({
      name: pkg.name,
      version: pkg.version,
      license: pkg.license ?? "see package",
      source: "crates.io",
    }))
    .sort(
      (a, b) =>
        a.name.localeCompare(b.name) || a.version.localeCompare(b.version),
    );
} catch (error) {
  failures.push(
    `could not read cargo metadata for Rust notices: ${String(error)}`,
  );
}

if (failures.length > 0) {
  console.error("third-party notices check failed:");
  for (const failure of failures) console.error(` - ${failure}`);
  process.exit(1);
}

const notices = {
  schemaVersion: 1,
  sections: [
    {
      title: "Framekit applications and bundled artifacts",
      entries: manifest.artifacts.map((entry) => ({
        name: entry.name,
        version: entry.version ?? "",
        license: entry.license,
        source: entry.source,
      })),
    },
    {
      title: "Bundled runtime packages",
      entries: (manifest.runtimePackages ?? []).map((entry) => ({
        name: entry.name,
        version: entry.version,
        license: entry.license,
        source: entry.source,
      })),
    },
    {
      title: "Rust crates",
      entries: rustPackages,
    },
  ],
};

const markdown = [
  "# Third-party notices",
  "",
  "Framekit bundles or downloads the following third-party components. Entries are generated by",
  "`node scripts/build-third-party-notices.mjs` from `packaging/licenses.json`, the runtime",
  "manifest, and `cargo metadata --locked`. Do not hand-edit this file.",
  "",
  ...notices.sections.flatMap((section) => [
    `## ${section.title}`,
    "",
    "| Name | Version | License | Source |",
    "| --- | --- | --- | --- |",
    ...section.entries.map(
      (entry) =>
        `| ${String(entry.name).replaceAll("|", "\\|")} | ${String(entry.version ?? "").replaceAll("|", "\\|")} | ${entry.license.replaceAll("|", "\\|")} | ${String(entry.source ?? "").replaceAll("|", "\\|")} |`,
    ),
    "",
  ]),
].join("\n");

if (check) {
  if (
    !existsSync(markdownPath) ||
    readFileSync(markdownPath, "utf8") !== markdown
  ) {
    failures.push(
      "THIRD_PARTY_NOTICES.md is out of date; run bun run licenses:generate",
    );
  }
  if (
    !existsSync(noticesPath) ||
    readFileSync(noticesPath, "utf8") !==
      `${JSON.stringify(notices, null, 2)}\n`
  ) {
    failures.push(
      "apps/desktop/resources/licenses/notices.json is out of date",
    );
  }
  if (failures.length > 0) {
    console.error(failures.join("\n"));
    process.exit(1);
  }
  console.log("third-party notices ok");
} else {
  writeFileSync(markdownPath, markdown);
  mkdirSync(dirname(noticesPath), { recursive: true });
  writeFileSync(noticesPath, `${JSON.stringify(notices, null, 2)}\n`);
  console.log(
    `wrote THIRD_PARTY_NOTICES.md and licenses/notices.json (${notices.sections.reduce((n, s) => n + s.entries.length, 0)} entries)`,
  );
}
