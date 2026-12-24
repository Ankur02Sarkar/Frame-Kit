import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  realpathSync,
  rmSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

import { parseWavInfo } from "../src/tts/wav.ts";

const runtimeRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const repoRoot = resolve(runtimeRoot, "../..");
const cli = join(runtimeRoot, "bin", "framekit.mjs");
const resources = join(repoRoot, "apps", "desktop", "resources");
const fakeHost = join(runtimeRoot, "test", "fixtures", "fake-tts-host.mjs");

function tempDir(label: string): string {
  return mkdtempSync(join(tmpdir(), `framekit-tts-cli-${label}-`));
}

function runCli(
  home: string,
  args: string[],
  options: { cwd?: string; env?: Record<string, string> } = {},
) {
  return spawnSync(process.execPath, [cli, ...args], {
    cwd: options.cwd ?? repoRoot,
    encoding: "utf8",
    env: {
      ...process.env,
      FRAMEKIT_HOME: home,
      FRAMEKIT_APP_RESOURCES: resources,
      ...(options.env ?? {}),
    },
  });
}

function makeProject(
  root: string,
  extra: Record<string, unknown> = {},
): string {
  const dir = join(root, "proj");
  mkdirSync(join(dir, ".framekit"), { recursive: true });
  writeFileSync(
    join(dir, ".framekit", "project.json"),
    JSON.stringify({
      id: "proj-tts",
      name: "TTS Project",
      slug: "tts-project",
      aspect: "16:9",
      fps: 30,
      duration: 10,
      schemaVersion: 1,
      ...extra,
    }),
  );
  writeFileSync(
    join(dir, "index.html"),
    '<!doctype html><html><body><div id="root" data-composition-id="main" data-width="1920" data-height="1080" data-fps="30" data-duration="10"></div></body></html>',
  );
  return dir;
}

const catalog = JSON.parse(
  readFileSync(join(resources, "kokoro-voices.json"), "utf8"),
) as {
  voices: Array<{ id: string; file: string }>;
};

/** Stub Kokoro component (tiny files) so CLI preflight passes with the fake host. */
function writeStubKokoro(home: string): string {
  const dir = join(home, "runtime", "components", "kokoro", "1.0.0");
  mkdirSync(join(dir, "models", "kokoro", "onnx"), { recursive: true });
  const files: string[] = [];
  for (const file of [
    "config.json",
    "tokenizer.json",
    "tokenizer_config.json",
    "onnx/model_quantized.onnx",
  ]) {
    writeFileSync(join(dir, "models", "kokoro", file), "stub");
    files.push(`models/kokoro/${file}`);
  }
  mkdirSync(join(dir, "voices"), { recursive: true });
  for (const voice of catalog.voices) {
    writeFileSync(join(dir, "voices", `${voice.id}.bin`), "voice");
    files.push(`voices/${voice.id}.bin`);
  }
  writeFileSync(
    join(dir, ".framekit-component.json"),
    JSON.stringify({
      schemaVersion: 1,
      component: "kokoro",
      version: "1.0.0",
      installedAt: "2026-01-01T00:00:00Z",
      totalBytes: 1024,
      artifacts: [],
      executables: [],
      files: files.map((path) => ({
        id: path,
        path,
        sizeBytes: 4,
        sha256: "0".repeat(64),
      })),
    }),
  );
  return dir;
}

/** Real Kokoro component layout (symlinks to the cached model + patched package voices). */
function writeRealKokoro(home: string): boolean {
  const modelCache = join(runtimeRoot, ".cache", "kokoro", "models", "kokoro");
  const packageVoices = join(
    runtimeRoot,
    "node_modules",
    "kokoro-js",
    "voices",
  );
  if (
    !existsSync(join(modelCache, "onnx", "model_quantized.onnx")) ||
    !existsSync(packageVoices)
  ) {
    return false;
  }
  const dir = join(home, "runtime", "components", "kokoro", "1.0.0");
  mkdirSync(join(dir, "models"), { recursive: true });
  symlinkSync(modelCache, join(dir, "models", "kokoro"));
  symlinkSync(packageVoices, join(dir, "voices"));
  const files = [
    "models/kokoro/config.json",
    "models/kokoro/tokenizer.json",
    "models/kokoro/tokenizer_config.json",
    "models/kokoro/onnx/model_quantized.onnx",
    ...catalog.voices.map((voice) => `voices/${voice.id}.bin`),
  ];
  for (const path of files) {
    assert.ok(existsSync(join(dir, path)), `${path} resolves`);
  }
  writeFileSync(
    join(dir, ".framekit-component.json"),
    JSON.stringify({
      schemaVersion: 1,
      component: "kokoro",
      version: "1.0.0",
      installedAt: "2026-01-01T00:00:00Z",
      totalBytes: 1,
      artifacts: [],
      executables: [],
      files: files.map((path) => ({
        id: path,
        path,
        sizeBytes: 1,
        sha256: "0".repeat(64),
      })),
    }),
  );
  return true;
}

function wavFiles(dir: string): string[] {
  if (!existsSync(dir)) return [];
  return readdirSync(dir)
    .filter((name) => name.endsWith(".wav"))
    .sort();
}

test("T6-voice-selection-default: framekit tts --list-voices lists catalog and install state", () => {
  const home = tempDir("list");
  try {
    const missing = runCli(home, ["tts", "--list-voices", "--json"]);
    assert.equal(missing.status, 0, missing.stderr);
    const missingJson = JSON.parse(missing.stdout) as {
      installed: boolean;
      defaultVoice: string;
      voices: Array<{ id: string; isDefault: boolean }>;
    };
    assert.equal(missingJson.installed, false);
    assert.equal(missingJson.defaultVoice, "af_heart");
    assert.equal(missingJson.voices.length, 28);
    assert.equal(
      missingJson.voices.find((voice) => voice.isDefault)?.id,
      "af_heart",
    );

    writeStubKokoro(home);
    writeFileSync(
      join(home, "settings.json"),
      JSON.stringify({ defaultVoice: "am_michael", ttsSpeed: 1.25 }),
    );
    const installed = runCli(home, ["tts", "--list-voices", "--json"]);
    assert.equal(installed.status, 0, installed.stderr);
    const json = JSON.parse(installed.stdout) as {
      installed: boolean;
      defaultVoice: string;
      voices: Array<{ id: string; installed: boolean; isDefault: boolean }>;
    };
    assert.equal(json.installed, true);
    assert.equal(json.defaultVoice, "am_michael");
    assert.equal(
      json.voices.every((voice) => voice.installed),
      true,
    );
    assert.equal(
      json.voices.find((voice) => voice.isDefault)?.id,
      "am_michael",
    );
    const human = runCli(home, ["tts", "--list-voices"]);
    assert.equal(human.status, 0);
    assert.match(
      human.stdout,
      /Kokoro voices \(#28\) · installed · default am_michael/,
    );
  } finally {
    rmSync(home, { recursive: true, force: true });
  }
});

test("T6-tts-synthesis validation: empty text, unknown voice, bad speed and missing component", () => {
  const home = tempDir("validate");
  try {
    const empty = runCli(home, ["tts", "   ", "--json"]);
    assert.equal(empty.status, 1);
    assert.equal(
      (JSON.parse(empty.stdout) as { error: { code: string } }).error.code,
      "validation_error",
    );

    const voice = runCli(home, [
      "tts",
      "Hello",
      "--voice",
      "jf_alpha",
      "--json",
    ]);
    assert.equal(voice.status, 1);
    const voiceError = JSON.parse(voice.stdout) as {
      error: { message: string };
    };
    assert.match(voiceError.error.message, /af_heart/);
    assert.match(voiceError.error.message, /bm_lewis/);

    const speed = runCli(home, ["tts", "Hello", "--speed", "9", "--json"]);
    assert.equal(speed.status, 1);
    assert.match(speed.stdout, /speed must be between/);

    const missing = runCli(home, ["tts", "Hello", "--json"]);
    assert.equal(missing.status, 2);
    const missingError = JSON.parse(missing.stdout) as {
      ok: boolean;
      error: { code: string; hint: string };
    };
    assert.equal(missingError.ok, false);
    assert.equal(missingError.error.code, "component_missing");
    assert.match(missingError.error.hint, /Voices/);

    const noOutput = runCli(
      home,
      ["tts", "Hello", "--output", join(home, "x.wav"), "--json"],
      {
        env: { FRAMEKIT_TTS_HOST_ENTRY: "" },
      },
    );
    assert.equal(
      noOutput.status,
      2,
      "still missing component before spawning the host",
    );
  } finally {
    rmSync(home, { recursive: true, force: true });
  }
});

test("T6-tts-synthesis: framekit tts writes project voiceover WAV + metadata via host protocol", () => {
  const home = tempDir("synth");
  try {
    writeStubKokoro(home);
    const project = makeProject(home);
    const result = runCli(
      home,
      ["tts", "Hello from the CLI voiceover test.", "--json"],
      {
        cwd: project,
        env: { FRAMEKIT_TTS_HOST_ENTRY: fakeHost },
      },
    );
    assert.equal(result.status, 0, result.stderr + result.stdout);
    const json = JSON.parse(result.stdout) as {
      ok: boolean;
      path: string;
      voice: string;
      speed: number;
      sampleRate: number;
      channels: number;
      bitsPerSample: number;
      durationSeconds: number;
      metadataPath: string;
      projectDir: string;
    };
    assert.equal(json.ok, true);
    assert.equal(json.voice, "af_heart");
    assert.equal(json.speed, 1);
    assert.equal(json.projectDir, realpathSync(project));
    assert.ok(
      json.path.startsWith(join(realpathSync(project), "assets", "voice")),
      json.path,
    );
    assert.ok(json.path.endsWith(".wav"));
    assert.ok(existsSync(json.path));
    const info = parseWavInfo(readFileSync(json.path));
    assert.equal(info.sampleRate, 24000);
    assert.equal(info.channels, 1);
    assert.equal(info.bitsPerSample, 16);
    const metadata = JSON.parse(
      readFileSync(json.metadataPath, "utf8"),
    ) as Record<string, unknown>;
    assert.equal(metadata.voice, "af_heart");
    assert.equal(metadata.clipId, null);
    assert.equal(metadata.startSeconds, 0);
    assert.equal(metadata.text, "Hello from the CLI voiceover test.");
    assert.equal(metadata.file, `assets/voice/${json.path.split("/").pop()}`);
    assert.equal(metadata.source, "framekit tts");
    const log = JSON.parse(readFileSync(`${json.path}.log`, "utf8")) as {
      voice: string;
      speed: number;
    };
    assert.equal(log.voice, "af_heart");
    assert.equal(log.speed, 1);
    assert.match(result.stderr, /Synthesizing chunk 1\//);
    // A second call gets a unique file name.
    const second = runCli(
      home,
      ["tts", "Hello from the CLI voiceover test.", "--json"],
      {
        cwd: project,
        env: { FRAMEKIT_TTS_HOST_ENTRY: fakeHost },
      },
    );
    assert.equal(second.status, 0, second.stderr);
    const secondJson = JSON.parse(second.stdout) as { path: string };
    assert.notEqual(secondJson.path, json.path);
  } finally {
    rmSync(home, { recursive: true, force: true });
  }
});

test("voice resolution uses settings speed/voice and project default override", () => {
  const home = tempDir("resolve");
  try {
    writeStubKokoro(home);
    writeFileSync(
      join(home, "settings.json"),
      JSON.stringify({ defaultVoice: "am_michael", ttsSpeed: 1.25 }),
    );
    const project = makeProject(home, { defaultVoice: "bf_emma" });
    const result = runCli(home, ["tts", "Resolve my voice.", "--json"], {
      cwd: project,
      env: { FRAMEKIT_TTS_HOST_ENTRY: fakeHost },
    });
    assert.equal(result.status, 0, result.stderr);
    const json = JSON.parse(result.stdout) as {
      voice: string;
      speed: number;
      path: string;
    };
    assert.equal(
      json.voice,
      "bf_emma",
      "project default overrides app default",
    );
    assert.equal(json.speed, 1.25, "speed defaults from settings.ttsSpeed");
    const explicit = runCli(
      home,
      [
        "tts",
        "Override.",
        "--voice",
        "af_bella",
        "--speed",
        "0.75",
        "--output",
        "custom.wav",
        "--json",
      ],
      { cwd: project, env: { FRAMEKIT_TTS_HOST_ENTRY: fakeHost } },
    );
    assert.equal(explicit.status, 0, explicit.stderr);
    const explicitJson = JSON.parse(explicit.stdout) as {
      voice: string;
      speed: number;
      path: string;
      metadataPath: string | null;
    };
    assert.equal(explicitJson.voice, "af_bella");
    assert.equal(explicitJson.speed, 0.75);
    assert.equal(explicitJson.path, join(realpathSync(project), "custom.wav"));
    assert.equal(
      explicitJson.metadataPath,
      null,
      "no sidecar outside assets/voice",
    );
    // Text file and -o alias; --metadata writes metadata explicitly.
    writeFileSync(join(home, "script.txt"), "Read from a file.");
    const fromFile = runCli(
      home,
      [
        "tts",
        "--text-file",
        join(home, "script.txt"),
        "-o",
        "file.wav",
        "--metadata",
        "file.json",
        "--json",
      ],
      { cwd: project, env: { FRAMEKIT_TTS_HOST_ENTRY: fakeHost } },
    );
    assert.equal(fromFile.status, 0, fromFile.stderr);
    const fromFileJson = JSON.parse(fromFile.stdout) as {
      path: string;
      metadataPath: string;
    };
    assert.ok(existsSync(fromFileJson.metadataPath));
    const meta = JSON.parse(
      readFileSync(fromFileJson.metadataPath, "utf8"),
    ) as { text: string };
    assert.equal(meta.text, "Read from a file.");
    // Outside a project without --output → validation error.
    const noProject = runCli(home, ["tts", "Standalone"], {
      env: { FRAMEKIT_TTS_HOST_ENTRY: fakeHost },
    });
    assert.equal(noProject.status, 1);
    assert.match(noProject.stderr, /--output/);
  } finally {
    rmSync(home, { recursive: true, force: true });
  }
});

test("T6-tts-chunking: cancelled synthesis exits non-zero and leaves no partial output", () => {
  const home = tempDir("cancel");
  try {
    writeStubKokoro(home);
    const project = makeProject(home);
    const result = runCli(home, ["tts", "Cancel me.", "--json"], {
      cwd: project,
      env: { FRAMEKIT_TTS_HOST_ENTRY: fakeHost, FAKE_TTS_CANCEL: "1" },
    });
    assert.equal(result.status, 1, result.stdout);
    const json = JSON.parse(result.stdout) as {
      ok: boolean;
      error: { code: string };
    };
    assert.equal(json.ok, false);
    assert.equal(json.error.code, "cancelled");
    assert.deepEqual(wavFiles(join(project, "assets", "voice")), []);
  } finally {
    rmSync(home, { recursive: true, force: true });
  }
});

test("framekit hf tts is blocked with a framekit tts hint", () => {
  const home = tempDir("hf-tts");
  try {
    writeStubKokoro(home);
    const result = runCli(home, ["hf", "tts", "Hello", "--json"]);
    assert.equal(result.status, 1);
    assert.match(result.stdout, /offline_command|framekit tts/);
    const human = runCli(home, ["hf", "tts", "Hello"]);
    assert.notEqual(human.status, 0);
    assert.match(human.stderr + human.stdout, /framekit tts/);
  } finally {
    rmSync(home, { recursive: true, force: true });
  }
});

test("real framekit tts synthesis uses the cached model offline", (context) => {
  const home = tempDir("real");
  try {
    if (!writeRealKokoro(home)) {
      context.skip("cached Kokoro model/voices not available on this machine");
      return;
    }
    const project = makeProject(home);
    const started = Date.now();
    const result = runCli(
      home,
      ["tts", "Hello from the real local voice.", "--json"],
      {
        cwd: project,
      },
    );
    assert.equal(result.status, 0, result.stderr + result.stdout);
    const json = JSON.parse(result.stdout) as {
      path: string;
      voice: string;
      durationSeconds: number;
      bytes: number;
      metadataPath: string;
    };
    assert.equal(json.voice, "af_heart");
    assert.ok(json.durationSeconds > 0.8, `duration ${json.durationSeconds}`);
    assert.ok(json.bytes > 10_000);
    assert.ok(existsSync(json.metadataPath));
    const info = parseWavInfo(readFileSync(json.path));
    assert.equal(info.sampleRate, 24000);
    assert.equal(info.channels, 1);
    assert.equal(info.bitsPerSample, 16);
    assert.ok(info.durationSeconds > 0.8);
    assert.ok(Date.now() - started > 500);
  } finally {
    rmSync(home, { recursive: true, force: true });
  }
});
