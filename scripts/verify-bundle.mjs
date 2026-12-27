#!/usr/bin/env node
// Launches a packaged Framekit bundle headlessly from a clean FRAMEKIT_HOME and verifies
// resource discovery plus the bundled Node runtime + `framekit` CLI.
// Usage: node scripts/verify-bundle.mjs --app <path-to-app-or-unpacked-dir> [--target <id>] [--skip-headless]
// Release-profile bundles omit headless tooling; pass --skip-headless for them and verify a
// debug-profile bundle separately with the headless launch check.
import { spawnSync } from "node:child_process";
import {
  existsSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync,
  statSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

function parseArgs() {
  const argv = process.argv.slice(2);
  const out = { app: null, target: null, skipHeadless: false };
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === "--app") out.app = argv[++i];
    else if (arg.startsWith("--app=")) out.app = arg.slice(6);
    else if (arg === "--target") out.target = argv[++i];
    else if (arg.startsWith("--target=")) out.target = arg.slice(8);
    else if (arg === "--skip-headless") out.skipHeadless = true;
  }
  return out;
}

function hostTarget() {
  const os = process.platform === "darwin" ? "macos" : process.platform;
  const arch = process.arch === "arm64" ? "arm64" : "x64";
  return `${os}-${arch}`;
}

function findPaths(app, target) {
  const abs = resolve(app);
  const isWindows = target.startsWith("windows");
  const isMac = target.startsWith("macos");
  if (isMac && abs.endsWith(".app")) {
    return {
      binary: join(abs, "Contents/MacOS/framekit-desktop"),
      resources: join(abs, "Contents/Resources/resources"),
      display: join(abs, "Contents/Resources"),
    };
  }
  if (isWindows) {
    return {
      binary: join(abs, "framekit-desktop.exe"),
      resources: join(abs, "resources"),
      display: abs,
    };
  }
  return {
    binary: join(abs, "usr", "bin", "framekit-desktop"),
    resources: join(abs, "usr", "share", "framekit-desktop", "resources"),
    display: join(abs, "usr", "share", "framekit-desktop"),
  };
}

function check(condition, message, failures) {
  if (!condition) failures.push(message);
}

const opts = parseArgs();
if (!opts.app) {
  console.error(
    "usage: node scripts/verify-bundle.mjs --app <path> [--target macos-x64] [--skip-headless]",
  );
  process.exit(2);
}
const target = opts.target ?? hostTarget();
const paths = findPaths(opts.app, target);
const failures = [];
check(
  existsSync(paths.binary),
  `missing app binary: ${paths.binary}`,
  failures,
);
check(
  existsSync(paths.resources),
  `missing resources dir: ${paths.resources}`,
  failures,
);

if (failures.length === 0) {
  for (const rel of [
    "templates/launch-promo/template.json",
    "skills/framekit/core/SKILL.md",
    "skills/hyperframes/hyperframes/SKILL.md",
    "prompts/system.md",
    "licenses/notices.json",
    "fonts/Outfit-Variable.ttf",
    "kokoro-voices.json",
    "music/music.json",
  ]) {
    check(
      existsSync(join(paths.resources, rel)),
      `missing bundled resource: ${rel}`,
      failures,
    );
  }

  const runtime = join(paths.resources, "runtime");
  const nodeName = target.startsWith("windows") ? "node.exe" : "node";
  const node = join(runtime, "node", nodeName);
  for (const rel of [
    "dist/media-host.js",
    "dist/agent-host.js",
    "dist/tts-host.js",
    "bin/framekit.mjs",
    "node_modules/hyperframes/package.json",
    "node_modules/kokoro-js/package.json",
  ]) {
    check(
      existsSync(join(runtime, rel)),
      `missing bundled runtime file: ${rel}`,
      failures,
    );
  }
  check(existsSync(node), `missing bundled Node binary: ${node}`, failures);

  if (existsSync(node)) {
    const version = spawnSync(node, ["--version"], { encoding: "utf8" });
    check(
      version.status === 0 && version.stdout.trim().startsWith("v24."),
      `bundled Node is not v24: ${version.stdout || version.stderr}`,
      failures,
    );
    for (const host of ["media-host.js", "agent-host.js", "tts-host.js"]) {
      const entry = join(runtime, "dist", host);
      if (!existsSync(entry)) continue;
      const imported = spawnSync(
        node,
        [
          "--input-type=module",
          "-e",
          `await import(${JSON.stringify(pathToFileURL(entry).href)}); console.log("import-ok")`,
        ],
        {
          cwd: runtime,
          encoding: "utf8",
          env: {
            ...process.env,
            FRAMEKIT_HOME: join(tmpdir(), "framekit-bundle-import-home"),
          },
        },
      );
      check(
        imported.status === 0 && imported.stdout.includes("import-ok"),
        `bundled ${host} failed to import with bundled dependencies: ${(imported.stderr || imported.stdout).slice(0, 800)}`,
        failures,
      );
    }
  }

  const home = mkdtempSync(join(tmpdir(), "framekit-bundle-verify-"));
  try {
    if (existsSync(paths.binary) && !opts.skipHeadless) {
      const snapPng = join(home, "home.png");
      const snapTree = join(home, "home.json");
      const env = {
        ...process.env,
        FRAMEKIT_HOME: join(home, "home"),
        // Ensure packaged discovery, not the developer override, is exercised.
        FRAMEKIT_APP_RESOURCES: "",
        FRAMEKIT_NODE: "",
        FRAMEKIT_MEDIA_HOST_ENTRY: "",
        FRAMEKIT_AGENT_HOST_ENTRY: "",
        FRAMEKIT_TTS_HOST_ENTRY: "",
      };
      const snap = spawnSync(
        paths.binary,
        [
          "--snap",
          snapPng,
          "--tree",
          snapTree,
          "--scene",
          "home-projects",
          "--theme",
          "dark",
          "--size",
          "1440x900",
        ],
        { encoding: "utf8", env, timeout: 120_000 },
      );
      check(
        snap.status === 0,
        `packaged headless launch failed: ${snap.stderr || snap.stdout}`,
        failures,
      );
      check(
        existsSync(snapPng),
        "packaged headless snapshot was not written",
        failures,
      );
      if (existsSync(snapTree)) {
        const tree = readFileSync(snapTree, "utf8");
        check(
          tree.includes("Framekit"),
          "snapshot tree missing app chrome",
          failures,
        );
        check(
          tree.includes("Projects"),
          "snapshot tree missing projects screen",
          failures,
        );
        check(
          tree.includes("Outfit"),
          "snapshot tree does not use bundled Outfit font",
          failures,
        );
      }
    }

    if (existsSync(node) && existsSync(join(runtime, "bin", "framekit.mjs"))) {
      const cli = spawnSync(
        node,
        [join(runtime, "bin", "framekit.mjs"), "skill", "list", "--json"],
        {
          encoding: "utf8",
          env: {
            ...process.env,
            FRAMEKIT_HOME: join(home, "cli-home"),
            FRAMEKIT_APP_RESOURCES: paths.resources,
            FRAMEKIT_NODE: node,
          },
        },
      );
      let ok = false;
      try {
        const payload = JSON.parse(cli.stdout);
        ok = payload.ok === true && payload.count >= 5;
      } catch {
        ok = false;
      }
      check(
        ok,
        `bundled framekit CLI failed: ${cli.stderr || cli.stdout}`,
        failures,
      );
    }
  } finally {
    rmSync(home, { recursive: true, force: true });
  }
}

if (failures.length > 0) {
  console.error("bundle verification failed:");
  for (const failure of failures) console.error(` - ${failure}`);
  process.exit(1);
}
const runtimeBytes = existsSync(join(paths.resources, "runtime"))
  ? dirSize(join(paths.resources, "runtime"))
  : 0;
const resourcesBytes = existsSync(paths.resources)
  ? dirSize(paths.resources)
  : 0;
console.log(
  `bundle verified: ${resolve(opts.app)} (${target})${opts.skipHeadless ? " · headless skipped (release profile)" : ""} · resources ${(resourcesBytes / 1024 / 1024).toFixed(1)} MB · runtime ${(runtimeBytes / 1024 / 1024).toFixed(1)} MB`,
);

function dirSize(path) {
  let total = 0;
  for (const entry of readdirSync(path)) {
    const child = join(path, entry);
    const stat = statSync(child);
    total += stat.isDirectory() ? dirSize(child) : stat.size;
  }
  return total;
}
