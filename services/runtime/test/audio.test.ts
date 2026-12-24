// Phase 7 runtime tests: shared audio clip goldens, lane selection, probe normalization, CLI
// `framekit audio add`, and agent-context audio parsing/diff lines.

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import {
  contextChangeLines,
  parseAgentContext,
  renderContextBlock,
} from "../src/agent/context.ts";
import {
  chooseMusicLane,
  insertAudioClip,
  listRootAudioClips,
  ProbeUnavailableError,
  probeAudio,
} from "../src/audio/audio.ts";

const runtimeRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const repoRoot = resolve(runtimeRoot, "../..");
const cli = join(runtimeRoot, "bin", "framekit.mjs");
const resources = join(repoRoot, "apps/desktop/resources");
const fixtures = join(repoRoot, "test-fixtures");

function tempDir(label: string): string {
  return mkdtempSync(join(tmpdir(), `framekit-audio-${label}-`));
}

function findBinary(name: string): string | undefined {
  for (const dir of ["/usr/local/bin", "/opt/homebrew/bin", "/usr/bin"]) {
    const candidate = join(dir, name);
    if (existsSync(candidate)) return candidate;
  }
  return undefined;
}

function runCli(home: string, args: string[], options: { cwd?: string } = {}) {
  return spawnSync(process.execPath, [cli, ...args], {
    cwd: options.cwd ?? repoRoot,
    encoding: "utf8",
    env: {
      ...process.env,
      FRAMEKIT_HOME: home,
      FRAMEKIT_APP_RESOURCES: resources,
    },
  });
}

function makeProject(root: string): string {
  const dir = join(root, "proj");
  mkdirSync(join(dir, ".framekit"), { recursive: true });
  writeFileSync(
    join(dir, ".framekit", "project.json"),
    JSON.stringify({
      id: "proj-audio-1",
      name: "Audio Project",
      slug: "audio-project",
      aspect: "16:9",
      fps: 30,
      duration: 2,
      schemaVersion: 1,
    }),
  );
  writeFileSync(
    join(dir, "index.html"),
    '<!doctype html>\n<html lang="en">\n  <body>\n    <div id="root" data-composition-id="main" data-width="1920" data-height="1080" data-fps="30" data-duration="2" data-no-timeline>\n      <div id="scene" class="clip" data-start="0" data-duration="2" data-track-index="0">Hi</div>\n    </div>\n  </body>\n</html>\n',
  );
  return dir;
}

function writeFfmpegReceipt(home: string, ffprobe: string) {
  const dir = join(home, "runtime", "components", "ffmpeg", "test");
  mkdirSync(dir, { recursive: true });
  symlinkSync(ffprobe, join(dir, "ffprobe"));
  writeFileSync(
    join(dir, ".framekit-component.json"),
    JSON.stringify({
      schemaVersion: 1,
      component: "ffmpeg",
      version: "test",
      installedAt: "2026-01-01T00:00:00Z",
      totalBytes: 1,
      artifacts: [],
      executables: [{ name: "ffprobe", relPath: "ffprobe" }],
    }),
  );
}

test("audio add HTML matches shared Rust/TS golden fixtures", () => {
  const dir = join(fixtures, "audio", "html");
  const files = readdirSync(dir)
    .filter((name) => name.endsWith(".json"))
    .sort();
  assert.ok(files.length >= 3);
  for (const name of files) {
    const golden = JSON.parse(readFileSync(join(dir, name), "utf8")) as {
      input: string;
      spec: {
        id: string;
        src: string;
        start: number;
        duration: number;
        mediaStart: number;
        trackIndex: number;
        volume: number;
        name: string | null;
        muted: boolean;
      };
      expected: string;
    };
    const actual = insertAudioClip(golden.input, golden.spec);
    assert.equal(actual, golden.expected, `golden mismatch for ${name}`);
  }
});

test("music lane selection reuses non-overlapping music lanes and avoids voice lanes", () => {
  const html = `<div data-composition-id="main" data-duration="10">
  <audio id="voice-a" class="clip" src="assets/voice/a.wav" data-start="0" data-duration="2" data-track-index="1" data-volume="1"></audio>
  <audio id="music-a" class="clip" src="assets/music/a.wav" data-start="0" data-duration="3" data-track-index="2" data-volume="1"></audio>
</div>`;
  const clips = listRootAudioClips(html);
  assert.equal(clips.length, 2);
  assert.equal(chooseMusicLane(clips, 3.5, 5), 2);
  const lane = chooseMusicLane(clips, 1, 4);
  assert.notEqual(lane, 1);
  assert.notEqual(lane, 2);
  assert.equal(lane, 0);
  // Inserting a new clip keeps the same shape as the Rust helper.
  const next = insertAudioClip(html, {
    id: "music-b",
    src: "assets/music/b.mp3",
    start: 3.5,
    duration: 2,
    trackIndex: 2,
    volume: 0.8,
    name: "Second",
  });
  const clips2 = listRootAudioClips(next);
  assert.equal(clips2.length, 3);
  assert.equal(clips2[2].trackIndex, 2);
});

test("probeAudio returns normalized metadata and actionable missing-binary errors", () => {
  const ffprobe = findBinary("ffprobe");
  if (ffprobe) {
    const probe = probeAudio(ffprobe, join(fixtures, "media", "tone.wav"));
    assert.equal(probe.hasAudio, true);
    assert.ok(probe.duration > 0.9 && probe.duration < 1.1);
    assert.ok(probe.sampleRate > 0);
    assert.ok(probe.channels > 0);
    assert.ok(probe.bitRate > 0);
    assert.ok(probe.formatName.length > 0);
    assert.ok(probe.codecName.length > 0);
  }
  assert.throws(
    () =>
      probeAudio(
        "/nonexistent/framekit-ffprobe",
        join(fixtures, "media", "tone.wav"),
      ),
    (error: unknown) => {
      assert.ok(error instanceof ProbeUnavailableError);
      assert.match(error.message, /ffprobe/);
      assert.match(error.message, /Settings → Components/);
      return true;
    },
  );
});

test("framekit audio add imports, inserts a root clip, updates metadata and passes lint", () => {
  const ffprobe = findBinary("ffprobe");
  if (!ffprobe) {
    console.log("skipping CLI audio add test: ffprobe not found");
    return;
  }
  const home = tempDir("cli");
  const project = makeProject(home);
  try {
    writeFfmpegReceipt(home, ffprobe);
    const result = runCli(
      home,
      [
        "audio",
        "add",
        "--file",
        join(fixtures, "media", "tone.wav"),
        "--name",
        "Tone Bed",
        "--start",
        "1",
        "--volume",
        "0.5",
        "--json",
      ],
      { cwd: project },
    );
    assert.equal(result.status, 0, result.stderr || result.stdout);
    const payload = JSON.parse(result.stdout) as {
      ok: boolean;
      clipId: string;
      file: string;
      title: string;
      start: number;
      duration: number;
      trackIndex: number;
      volume: number;
      metadataPath: string;
      extendedDuration: number | null;
      projectDir: string;
    };
    assert.equal(payload.ok, true);
    assert.match(payload.clipId, /^music-/);
    assert.equal(payload.file, "assets/music/tone.wav");
    assert.equal(payload.title, "Tone Bed");
    assert.equal(payload.start, 1);
    assert.ok(payload.duration > 0.9);
    assert.equal(payload.volume, 0.5);
    assert.equal(payload.metadataPath, ".framekit/audio.json");
    // 1 s start + ~1 s tone stays inside the 2 s project.
    assert.equal(payload.extendedDuration, null);
    assert.ok(existsSync(join(project, "assets/music/tone.wav")));
    const html = readFileSync(join(project, "index.html"), "utf8");
    assert.match(
      html,
      /<audio id="music-[a-f0-9]{8}" class="clip" data-name="Tone Bed" src="assets\/music\/tone\.wav"/,
    );
    assert.match(html, /data-start="1"/);
    assert.match(html, /data-volume="0\.5"/);
    const library = JSON.parse(
      readFileSync(join(project, ".framekit/audio.json"), "utf8"),
    ) as {
      entries: Array<{
        file: string;
        title: string;
        durationSeconds: number;
        origin: string;
      }>;
    };
    assert.equal(library.entries.length, 1);
    assert.equal(library.entries[0].file, "assets/music/tone.wav");
    assert.equal(library.entries[0].title, "Tone Bed");
    assert.equal(library.entries[0].origin, "imported");
    assert.ok(library.entries[0].durationSeconds > 0.9);

    // The generated HTML passes HyperFrames lint offline.
    const lint = runCli(home, ["hf", "lint", "--json"], { cwd: project });
    assert.equal(lint.status, 0, lint.stderr || lint.stdout);
    const lintJson = JSON.parse(lint.stdout) as {
      errorCount: number;
      warningCount: number;
    };
    assert.equal(lintJson.errorCount, 0);
    assert.equal(lintJson.warningCount, 0);

    // Same file again reuses the library asset (no -2 file).
    const again = runCli(
      home,
      [
        "audio",
        "add",
        "--file",
        join(fixtures, "media", "tone.wav"),
        "--start",
        "0",
        "--json",
      ],
      { cwd: project },
    );
    assert.equal(again.status, 0, again.stderr);
    const musicFiles = readdirSync(join(project, "assets/music"));
    assert.equal(musicFiles.length, 1);
    const html2 = readFileSync(join(project, "index.html"), "utf8");
    assert.equal((html2.match(/<audio /g) ?? []).length, 2);

    // Duration validation fails cleanly without modifying the file.
    const invalid = runCli(
      home,
      [
        "audio",
        "add",
        "--file",
        join(fixtures, "media", "tone.wav"),
        "--duration",
        "5",
        "--json",
      ],
      { cwd: project },
    );
    assert.equal(invalid.status, 1);
    const error = JSON.parse(invalid.stdout) as {
      ok: boolean;
      error: { code: string };
    };
    assert.equal(error.ok, false);
    assert.equal(error.error.code, "validation_error");
    assert.equal(readFileSync(join(project, "index.html"), "utf8"), html2);
  } finally {
    rmSync(home, { recursive: true, force: true });
  }
});

test("framekit audio add reports missing engine and validation errors", () => {
  const home = tempDir("cli-errors");
  const project = makeProject(home);
  try {
    const missing = runCli(
      home,
      ["audio", "add", "--file", join(fixtures, "media", "tone.wav"), "--json"],
      { cwd: project },
    );
    assert.equal(missing.status, 2, missing.stderr || missing.stdout);
    const parsed = JSON.parse(missing.stdout) as {
      ok: boolean;
      error: { code: string; hint: string };
    };
    assert.equal(parsed.error.code, "component_missing");
    assert.match(parsed.error.hint, /Settings → Components/);
    const noFile = runCli(home, ["audio", "add", "--json"], { cwd: project });
    assert.equal(noFile.status, 1);
    const unknown = runCli(home, ["audio", "bogus", "--json"], {
      cwd: project,
    });
    assert.equal(unknown.status, 1);
    const outside = runCli(
      home,
      ["audio", "add", "--file", join(fixtures, "media", "tone.wav"), "--json"],
      { cwd: tmpdir() },
    );
    assert.equal(outside.status, 1);
  } finally {
    rmSync(home, { recursive: true, force: true });
  }
});

test("agent context parses and renders audio files with change notes", () => {
  const base = {
    projectId: "p1",
    name: "Film",
    aspect: "16:9",
    width: 1920,
    height: 1080,
    fps: 30,
    duration: 10,
    skills: [],
    tts: { installed: false, status: "not installed" },
    references: [],
    audio: [],
    selection: null,
    model: null,
  };
  const first = parseAgentContext({
    version: 1,
    fingerprint: "a",
    snapshot: base,
    block: "<framekit_context></framekit_context>",
  });
  assert.ok(first);
  assert.equal(first.snapshot.audio.length, 0);
  assert.doesNotMatch(renderContextBlock(first.snapshot), /Audio files/);
  const second = parseAgentContext({
    version: 1,
    fingerprint: "b",
    snapshot: {
      ...base,
      audio: [
        {
          file: "assets/music/launch.mp3",
          kind: "music",
          origin: "imported",
          durationSeconds: 12.4,
          clips: [
            {
              id: "music-abc",
              start: 0.5,
              duration: 12.4,
              sourceIn: 0,
              volume: 0.6,
              muted: false,
              trackIndex: 2,
            },
          ],
        },
      ],
    },
    block: "<framekit_context></framekit_context>",
  });
  assert.ok(second);
  const block = renderContextBlock(second.snapshot);
  assert.match(block, /Audio files \(do not remove, overwrite/);
  assert.match(
    block,
    /assets\/music\/launch\.mp3 \(music · 12\.4 s, imported\)/,
  );
  assert.match(
    block,
    /music-abc start 0\.5 s, duration 12\.4 s, volume 60%, lane 2/,
  );
  const lines = contextChangeLines(first.snapshot, second.snapshot);
  assert.ok(
    lines.some(
      (line) => line === "Audio added: assets/music/launch.mp3 (music)",
    ),
  );
  const edited = parseAgentContext({
    ...second,
    snapshot: {
      ...second.snapshot,
      audio: [
        {
          ...second.snapshot.audio[0],
          clips: [
            {
              ...second.snapshot.audio[0].clips[0],
              volume: 0.25,
              muted: true,
              sourceIn: 0.5,
            },
          ],
        },
      ],
    },
  });
  assert.ok(edited);
  const editLines = contextChangeLines(second.snapshot, edited.snapshot);
  assert.ok(
    editLines.some(
      (line) =>
        line.includes("Audio clip updated: music-abc") &&
        line.includes("trim in 0 → 0.5 s") &&
        line.includes("volume 60% → 25%") &&
        line.includes("muted"),
    ),
    editLines.join("\n"),
  );
});
