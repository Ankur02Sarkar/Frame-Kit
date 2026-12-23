import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { existsSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const runtimeRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const repoRoot = resolve(runtimeRoot, "..", "..");

function runScript(
  relativePath: string,
  args: string[] = [],
  timeout = 240_000,
) {
  const result = spawnSync(
    process.execPath,
    [join(runtimeRoot, relativePath), ...args],
    {
      cwd: runtimeRoot,
      encoding: "utf8",
      timeout,
    },
  );
  if (result.error) throw result.error;
  return result;
}

function parseJsonOutput(stdout: string) {
  const start = stdout.indexOf("{");
  const end = stdout.lastIndexOf("}");
  assert.ok(start >= 0 && end > start, `expected JSON output, got:\n${stdout}`);
  return JSON.parse(stdout.slice(start, end + 1));
}

test("design tokens are in sync with design/tokens.json", () => {
  const result = spawnSync(
    process.execPath,
    [join(repoRoot, "scripts", "design-tokens.mjs"), "--check"],
    {
      cwd: repoRoot,
      encoding: "utf8",
    },
  );
  assert.equal(result.status, 0, `${result.stdout}\n${result.stderr}`);
  assert.match(result.stdout, /crates\/framekit-core\/src\/tokens\.rs/);
  assert.match(result.stdout, /apps\/web\/app\/generated\/tokens\.css/);
});

test("ACP spike: fake agent covers initialize, options, models, streaming, permissions and cancel", () => {
  const result = runScript("spikes/acp-spike.mjs", [], 60_000);
  assert.equal(
    result.status,
    0,
    `stderr:\n${result.stderr}\nstdout:\n${result.stdout}`,
  );
  const summary = parseJsonOutput(result.stdout);
  assert.equal(summary.ok, true);
  assert.deepEqual(Object.values(summary.fake.checks), Array(8).fill(true));
  assert.equal(summary.fake.switchedModel, "model-pro");
  assert.equal(summary.fake.promptResult.stopReason, "end_turn");
  assert.equal(summary.fake.cancelResult.stopReason, "cancelled");
  assert.ok(summary.fake.permissionCount >= 2);
  assert.ok(summary.fake.updateKinds.includes("usage_update"));
  assert.equal(
    result.stderr.trim(),
    "",
    `unexpected protocol errors on stderr:\n${result.stderr}`,
  );
});

test("HyperFrames spike: lint, draft render, snapshot and ffprobe validation", {
  skip:
    process.env.FRAMEKIT_SKIP_RENDER_SPIKE === "1"
      ? "render spike skipped by env"
      : false,
}, () => {
  const ffprobe = spawnSync("ffprobe", ["-version"], { encoding: "utf8" });
  if (ffprobe.error || ffprobe.status !== 0) {
    return; // No ffprobe on this machine: covered by Phase 2 component tests.
  }
  const result = runScript("spikes/hyperframes-spike.mjs", [], 300_000);
  assert.equal(
    result.status,
    0,
    `stderr:\n${result.stderr}\nstdout:\n${result.stdout}`,
  );
  const summary = parseJsonOutput(result.stdout);
  assert.equal(summary.ok, true);
  assert.match(summary.version, /^0\.10\.63$/);
  assert.equal(summary.lint.errorCount, 0);
  assert.equal(summary.lint.warningCount, 0);
  assert.ok(summary.render.bytes > 1000);
  assert.ok(
    summary.render.ffprobe.duration > 0.85 &&
      summary.render.ffprobe.duration < 1.15,
  );
  assert.equal(summary.render.ffprobe.width, 640);
  assert.equal(summary.render.ffprobe.height, 360);
  assert.ok(summary.render.ffprobe.streams.includes("video"));
  assert.ok(
    summary.snapshot.files.filter(
      (file: { bytes: number }) => file.bytes > 1000,
    ).length >= 2,
  );
});

test("Kokoro spike: offline q8 model loads and synthesizes a 24 kHz WAV", {
  skip:
    process.env.FRAMEKIT_SKIP_KOKORO_SPIKE === "1"
      ? "kokoro spike skipped by env"
      : false,
}, () => {
  const cacheRoot = process.env.FRAMEKIT_KOKORO_CACHE
    ? resolve(process.env.FRAMEKIT_KOKORO_CACHE)
    : join(runtimeRoot, ".cache", "kokoro");
  const modelFile = join(
    cacheRoot,
    "models",
    "kokoro",
    "onnx",
    "model_quantized.onnx",
  );
  if (!existsSync(modelFile)) {
    return; // Model not downloaded locally; run `node spikes/kokoro-spike.mjs --download`.
  }
  const result = runScript("spikes/kokoro-spike.mjs", [], 300_000);
  assert.equal(
    result.status,
    0,
    `stderr:\n${result.stderr}\nstdout:\n${result.stdout}`,
  );
  const summary = parseJsonOutput(result.stdout);
  assert.equal(summary.ok, true);
  assert.equal(summary.offline, true);
  assert.equal(summary.voice, "af_heart");
  assert.equal(summary.samplingRate, 24000);
  assert.equal(summary.wav.sampleRate, 24000);
  assert.equal(summary.wav.channels, 1);
  assert.ok(summary.wav.dataBytes > 10_000);
  assert.ok(summary.durationSeconds > 1 && summary.durationSeconds < 15);
  // kokoro-js 1.2.1 ships 54 voice files but exposes/validates 28 English voices.
  assert.ok(summary.voiceCount >= 28);
});
