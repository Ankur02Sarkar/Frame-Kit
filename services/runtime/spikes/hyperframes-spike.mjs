#!/usr/bin/env node
// Phase 0 HyperFrames spike: lint, draft render, snapshot ("look") and ffprobe validation
// against a tiny self-contained composition. Prints a JSON summary on stdout.

import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readdirSync, rmSync, statSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const runtimeRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const cli = join(
  runtimeRoot,
  "node_modules",
  "hyperframes",
  "bin",
  "hyperframes.mjs",
);
const project = join(runtimeRoot, "spikes", "fixtures", "hyperframes-minimal");
const cacheRoot = process.env.FRAMEKIT_SPIKE_CACHE
  ? resolve(process.env.FRAMEKIT_SPIKE_CACHE)
  : join(runtimeRoot, ".cache", "spikes", "hyperframes");
const outDir = join(cacheRoot, "out");
const outputMp4 = join(outDir, "hyperframes-minimal.mp4");
const snapshotDir = join(outDir, "snapshots");

function run(args, { allowExit = [0], timeout = 180_000 } = {}) {
  const started = Date.now();
  const result = spawnSync(process.execPath, [cli, ...args], {
    cwd: runtimeRoot,
    encoding: "utf8",
    timeout,
    env: {
      ...process.env,
      // Keep HyperFrames deterministic in the spike.
      PRODUCER_BROWSER_GPU_MODE:
        process.env.PRODUCER_BROWSER_GPU_MODE ?? "auto",
    },
  });
  const elapsedMs = Date.now() - started;
  if (result.error) throw result.error;
  if (!allowExit.includes(result.status)) {
    throw new Error(
      `hyperframes ${args.join(" ")} failed (exit ${result.status})\nstdout:\n${result.stdout}\nstderr:\n${result.stderr}`,
    );
  }
  return {
    status: result.status,
    elapsedMs,
    stdout: result.stdout,
    stderr: result.stderr,
  };
}

function parseJson(text) {
  const trimmed = text.trim();
  if (!trimmed) return null;
  try {
    return JSON.parse(trimmed);
  } catch {
    const start = trimmed.indexOf("{");
    const end = trimmed.lastIndexOf("}");
    if (start >= 0 && end > start) {
      try {
        return JSON.parse(trimmed.slice(start, end + 1));
      } catch {
        return null;
      }
    }
    return null;
  }
}

function ffprobe(file) {
  const result = spawnSync(
    "ffprobe",
    [
      "-v",
      "error",
      "-show_entries",
      "format=duration,size:stream=index,codec_type,codec_name,width,height,avg_frame_rate",
      "-of",
      "json",
      file,
    ],
    { encoding: "utf8", timeout: 30_000 },
  );
  if (result.error) throw result.error;
  if (result.status !== 0) throw new Error(`ffprobe failed: ${result.stderr}`);
  return JSON.parse(result.stdout);
}

function main() {
  if (!existsSync(cli)) throw new Error(`hyperframes CLI missing at ${cli}`);
  mkdirSync(outDir, { recursive: true });
  rmSync(snapshotDir, { recursive: true, force: true });
  rmSync(outputMp4, { force: true });

  const version = run(["--version"]).stdout.trim();
  const browserPath = run(["browser", "path"]).stdout.trim();
  const lintRun = run(["lint", project, "--json"], { allowExit: [0, 1] });
  const lint = parseJson(lintRun.stdout);
  if (lintRun.status !== 0 || lint?.errorCount > 0) {
    throw new Error(
      `fixture lint failed: ${lintRun.stdout}\n${lintRun.stderr}`,
    );
  }

  const renderRun = run([
    "render",
    project,
    "--output",
    outputMp4,
    "--fps",
    "24",
    "--quality",
    "draft",
    "--workers",
    "1",
    "--no-wait",
    "--quiet",
  ]);
  if (!existsSync(outputMp4) || statSync(outputMp4).size === 0) {
    throw new Error(
      `render produced no output\n${renderRun.stdout}\n${renderRun.stderr}`,
    );
  }
  const probe = ffprobe(outputMp4);
  const duration = Number(probe.format?.duration ?? 0);
  if (!(duration > 0.85 && duration < 1.15)) {
    throw new Error(`unexpected rendered duration: ${duration}`);
  }
  const video = (probe.streams ?? []).find(
    (stream) => stream.codec_type === "video",
  );
  if (!video) throw new Error("rendered MP4 has no video stream");

  const snapshotRun = run([
    "snapshot",
    project,
    "--at",
    "0.25,0.75",
    "--no-end",
    "--output",
    snapshotDir,
    "--json",
    "--no-browser-gpu",
  ]);
  const snapshotJson = parseJson(snapshotRun.stdout);
  const snapshots = existsSync(snapshotDir)
    ? readdirSync(snapshotDir)
        .filter((name) => name.endsWith(".png"))
        .map((name) => ({
          name,
          bytes: statSync(join(snapshotDir, name)).size,
        }))
    : [];
  const pngs = snapshots.filter((snap) => snap.bytes > 1000);
  if (pngs.length < 2) {
    throw new Error(
      `snapshot spike expected >=2 PNGs, got ${JSON.stringify(snapshots)}\nstdout:\n${snapshotRun.stdout}\nstderr:\n${snapshotRun.stderr}`,
    );
  }

  const summary = {
    ok: true,
    version,
    browserPath,
    fixture: project,
    lint: {
      errorCount: lint?.errorCount ?? null,
      warningCount: lint?.warningCount ?? null,
      elapsedMs: lintRun.elapsedMs,
    },
    render: {
      output: outputMp4,
      bytes: statSync(outputMp4).size,
      elapsedMs: renderRun.elapsedMs,
      ffprobe: {
        duration,
        width: video.width,
        height: video.height,
        codec: video.codec_name,
        frameRate: video.avg_frame_rate,
        streams: (probe.streams ?? []).map((stream) => stream.codec_type),
      },
    },
    snapshot: {
      dir: snapshotDir,
      elapsedMs: snapshotRun.elapsedMs,
      files: snapshots,
      envelope: snapshotJson?.ok ?? null,
    },
  };
  console.log(JSON.stringify(summary, null, 2));
}

try {
  main();
} catch (error) {
  console.error(
    `hyperframes-spike: ${error instanceof Error ? error.message : String(error)}`,
  );
  process.exit(1);
}
