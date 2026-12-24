#!/usr/bin/env node
// Dev tool: renders each bundled template, writes a short scaled preview.mp4 loop and a cover.png
// from the real composition. Requires a headless Chrome build and ffmpeg/ffprobe (system or
// Framekit-managed). Run from the repo root: node scripts/render-template-previews.mjs [--only id]

import { spawnSync } from "node:child_process";
import { cpSync, existsSync, mkdtempSync, rmSync, statSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const repoRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const templatesRoot = join(repoRoot, "apps/desktop/resources/templates");
const hyperframesCli = join(
  repoRoot,
  "services/runtime/node_modules/hyperframes/bin/hyperframes.mjs",
);

const COVER_TIME = {
  "launch-promo": 6.4,
  "social-reel": 1.8,
  "kinetic-title": 2.6,
  "list-explainer": 6.8,
};
const PREVIEW_FPS = 15;
const MAX_EDGE = 640;

function firstExisting(paths) {
  for (const path of paths) {
    if (path && existsSync(path)) return path;
  }
  return null;
}

function findChrome() {
  // biome-ignore lint/suspicious/noUndeclaredEnvVars: dev script accepts an optional environment override
  if (process.env.FRAMEKIT_CHROME_PATH) return process.env.FRAMEKIT_CHROME_PATH;
  const home = homedir();
  const cache = join(home, ".cache/hyperframes/chrome/chrome-headless-shell");
  const candidates = [];
  for (const platform of ["mac-158.0.8127.107", "mac-arm64-158.0.8127.107"]) {
    candidates.push(
      join(
        cache,
        platform,
        "chrome-headless-shell-mac-x64/chrome-headless-shell",
      ),
      join(
        cache,
        platform,
        "chrome-headless-shell-mac-arm64/chrome-headless-shell",
      ),
    );
  }
  candidates.push(
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/usr/bin/chromium",
    "/usr/bin/google-chrome",
  );
  return firstExisting(candidates);
}

function findBinary(name) {
  const fromPath = spawnSync("which", [name], { encoding: "utf8" });
  if (fromPath.status === 0 && fromPath.stdout.trim())
    return fromPath.stdout.trim();
  const candidates = [
    // biome-ignore lint/suspicious/noUndeclaredEnvVars: dev script accepts an optional environment override
    process.env.FRAMEKIT_FFMPEG_PATH,
    `/opt/homebrew/bin/${name}`,
    `/usr/local/bin/${name}`,
  ];
  return firstExisting(candidates);
}

function run(command, args, options = {}) {
  const result = spawnSync(command, args, {
    cwd: repoRoot,
    encoding: "utf8",
    stdio: ["ignore", "pipe", "pipe"],
    ...options,
  });
  if (result.status !== 0) {
    throw new Error(
      `${command} ${args.join(" ")} failed (${result.status})\n${result.stdout ?? ""}\n${result.stderr ?? ""}`,
    );
  }
  return result.stdout ?? "";
}

const chrome = findChrome();
const ffmpeg = findBinary("ffmpeg");
const ffprobe = findBinary("ffprobe");
if (!chrome || !ffmpeg || !ffprobe) {
  console.error(
    "Missing tool: set FRAMEKIT_CHROME_PATH or install Chrome/ffmpeg/ffprobe.",
  );
  process.exit(1);
}

const onlyIndex = process.argv.indexOf("--only");
const only = onlyIndex >= 0 ? process.argv[onlyIndex + 1] : null;
const ids = Object.keys(COVER_TIME).filter((id) => !only || id === only);
const env = {
  ...process.env,
  HYPERFRAMES_BROWSER_PATH: chrome,
  HYPERFRAMES_FFMPEG_PATH: ffmpeg,
  HYPERFRAMES_FFPROBE_PATH: ffprobe,
  HYPERFRAMES_NO_UPDATE_CHECK: "1",
  HYPERFRAMES_NO_TELEMETRY: "1",
  HYPERFRAMES_NO_AUTO_INSTALL: "1",
  HYPERFRAMES_NO_PREVIEW_DISCOVERY: "1",
  HYPERFRAMES_SKIP_SKILLS: "1",
};

const work = mkdtempSync(join(tmpdir(), "framekit-template-previews-"));
try {
  for (const id of ids) {
    const dir = join(templatesRoot, id);
    if (!existsSync(join(dir, "template.json"))) continue;
    const coverTime = COVER_TIME[id];
    const copy = join(work, `${id}-source`);
    cpSync(dir, copy, {
      recursive: true,
      filter: (source) => !source.includes("/.hyperframes"),
    });
    console.log(`[${id}] lint + render`);
    run(process.execPath, [hyperframesCli, "lint", copy, "--json"], { env });
    const rawRender = join(work, `${id}.mp4`);
    run(
      process.execPath,
      [
        hyperframesCli,
        "render",
        copy,
        "--fps",
        String(PREVIEW_FPS),
        "--quality",
        "draft",
        "--workers",
        "2",
        "--no-wait",
        "--quiet",
        "--output",
        rawRender,
      ],
      { env },
    );
    if (!statSync(rawRender).size) throw new Error(`${id}: empty render`);
    const probe = run(ffprobe, [
      "-v",
      "error",
      "-show_entries",
      "format=duration",
      "-of",
      "default=nw=1:nk=1",
      rawRender,
    ]).trim();
    run(ffmpeg, [
      "-y",
      "-loglevel",
      "error",
      "-i",
      rawRender,
      "-an",
      "-vf",
      `scale='if(gte(iw,ih),${MAX_EDGE},-2)':'if(gte(iw,ih),-2,${MAX_EDGE})'`,
      "-c:v",
      "libx264",
      "-preset",
      "medium",
      "-crf",
      "24",
      "-pix_fmt",
      "yuv420p",
      "-movflags",
      "+faststart",
      join(dir, "preview.mp4"),
    ]);
    run(ffmpeg, [
      "-y",
      "-loglevel",
      "error",
      "-ss",
      String(coverTime),
      "-i",
      rawRender,
      "-frames:v",
      "1",
      "-vf",
      `scale='if(gte(iw,ih),${MAX_EDGE},-2)':'if(gte(iw,ih),-2,${MAX_EDGE})'`,
      join(dir, "cover.png"),
    ]);
    console.log(
      `[${id}] preview.mp4 (${probe}s, ${statSync(join(dir, "preview.mp4")).size} bytes) + cover.png`,
    );
  }
} finally {
  rmSync(work, { recursive: true, force: true });
}
