// Bundled HyperFrames skills lock/drift verification (T4-hyperframes-bundle-sync).

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const runtimeRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const repoRoot = resolve(runtimeRoot, "../..");

test("hyperframes skills lock matches bundled resources and offline patches", () => {
  const run = spawnSync(
    process.execPath,
    [join(repoRoot, "scripts/sync-hyperframes-skills.mjs"), "--check"],
    { cwd: repoRoot, encoding: "utf8" },
  );
  assert.equal(run.status, 0, run.stderr || run.stdout);
  assert.match(run.stdout, /hyperframes skills lock ok/);

  const lock = JSON.parse(
    readFileSync(
      join(repoRoot, "scripts/hyperframes-skills.lock.json"),
      "utf8",
    ),
  ) as {
    version: string;
    tag: string;
    commit: string;
    license: string;
    patches: Array<{ id: string }>;
    files: Record<string, string>;
  };
  assert.equal(lock.version, "0.10.63");
  assert.equal(lock.tag, "v0.10.63");
  assert.match(lock.commit, /^[0-9a-f]{40}$/);
  assert.equal(lock.license, "Apache-2.0");
  assert.ok(
    lock.patches.some((patch) => patch.id === "framekit-offline-cli-v1"),
  );
  for (const folder of [
    "hyperframes",
    "hyperframes-cli",
    "hyperframes-registry",
    "media-use",
  ]) {
    assert.ok(lock.files[`${folder}/SKILL.md`], `lock has ${folder}/SKILL.md`);
  }
  const license = join(
    repoRoot,
    "apps/desktop/resources/skills/hyperframes/LICENSE",
  );
  assert.ok(existsSync(license));
  assert.match(readFileSync(license, "utf8"), /Apache License/);
});

test("bundled core metadata and offline patches are present", () => {
  const root = join(repoRoot, "apps/desktop/resources/skills");
  const core = join(root, "framekit/core");
  const meta = JSON.parse(
    readFileSync(join(core, "framekit.json"), "utf8"),
  ) as {
    id: string;
    locked: boolean;
    priority: number;
  };
  assert.equal(meta.id, "framekit/core");
  assert.equal(meta.locked, true);
  assert.equal(meta.priority, 0);
  const coreText = readFileSync(join(core, "SKILL.md"), "utf8");
  assert.match(coreText, /framekit\/hyperframes/);
  assert.match(coreText, /Stay offline/);
  assert.match(coreText, /framekit tts/);
  assert.match(coreText, /## Local TTS and voiceovers/);
  const lockForTts = JSON.parse(
    readFileSync(
      join(repoRoot, "scripts/hyperframes-skills.lock.json"),
      "utf8",
    ),
  ) as { patches: Array<{ id: string }> };
  assert.ok(
    lockForTts.patches.some((patch) => patch.id === "framekit-tts-override-v1"),
    "lock records the TTS override patch",
  );
  const mediaUseText = readFileSync(
    join(root, "hyperframes/media-use/SKILL.md"),
    "utf8",
  );
  assert.match(mediaUseText, /\*\*Framekit TTS:\*\*/);
  assert.doesNotMatch(mediaUseText, /framekit hf tts/);
  assert.doesNotMatch(mediaUseText, /pip install kokoro-onnx/);
  for (const file of [
    "hyperframes/media-use/audio/references/tts.md",
    "hyperframes/media-use/audio/references/requirements.md",
  ]) {
    const text = readFileSync(join(root, file), "utf8");
    assert.match(text, /Framekit local TTS/);
    assert.doesNotMatch(text, /framekit hf tts|pip install kokoro-onnx/);
  }

  for (const folder of [
    "hyperframes",
    "hyperframes-cli",
    "hyperframes-registry",
    "media-use",
  ]) {
    const dir = join(root, "hyperframes", folder);
    const text = readFileSync(join(dir, "SKILL.md"), "utf8");
    assert.match(text, /\*\*Framekit CLI \(offline\):\*\*/);
    assert.doesNotMatch(text, /npx hyperframes/);
    assert.doesNotMatch(text, /events --skill=/);
    const bundleMeta = JSON.parse(
      readFileSync(join(dir, "framekit.json"), "utf8"),
    ) as { id: string; version: string; locked: boolean; license: string };
    assert.equal(bundleMeta.version, "0.10.63");
    assert.equal(bundleMeta.locked, true);
    assert.equal(bundleMeta.license, "Apache-2.0");
    assert.ok(bundleMeta.id.startsWith("framekit/"));
  }
});
