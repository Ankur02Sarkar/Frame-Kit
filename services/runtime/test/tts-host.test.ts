import assert from "node:assert/strict";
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
  loadCatalogFromResources,
  resolveVoice,
  type VoiceCatalog,
} from "../src/tts/catalog.ts";
import { chunkScript, validateScript } from "../src/tts/chunks.ts";
import type { KokoroEngine } from "../src/tts/kokoro.ts";
import { float32ToWav, joinWithPause, parseWavInfo } from "../src/tts/wav.ts";
import { TtsHost, TtsHostError } from "../src/tts-host.ts";

const runtimeRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const repoRoot = resolve(runtimeRoot, "../..");
const resourcesDir = join(repoRoot, "apps", "desktop", "resources");

function tempDir(label: string): string {
  return mkdtempSync(join(tmpdir(), `framekit-tts-${label}-`));
}

function catalog(): VoiceCatalog {
  const loaded = loadCatalogFromResources(resourcesDir);
  assert.ok(loaded, "bundled kokoro-voices.json loads");
  assert.equal(loaded.voices.length, 28);
  return loaded;
}

/** Creates a stub component layout (model + voice files exist) for fake-engine host tests. */
function stubComponent(
  root: string,
  voices: string[],
): { dir: string; files: string[] } {
  const dir = join(root, "component");
  const files: string[] = [];
  for (const file of [
    "config.json",
    "tokenizer.json",
    "tokenizer_config.json",
    "onnx/model_quantized.onnx",
  ]) {
    const path = join(dir, "models", "kokoro", file);
    mkdirSync(dirname(path), { recursive: true });
    writeFileSync(path, "stub");
    files.push(`models/kokoro/${file}`);
  }
  for (const voice of voices) {
    const path = join(dir, "voices", `${voice}.bin`);
    mkdirSync(dirname(path), { recursive: true });
    writeFileSync(path, "voice");
    files.push(`voices/${voice}.bin`);
  }
  return { dir, files };
}

class FakeEngine implements KokoroEngine {
  loads = 0;
  calls: Array<{ text: string; voice: string; speed: number }> = [];
  failLoad = false;
  delayMs = 0;
  constructor(options: { failLoad?: boolean; delayMs?: number } = {}) {
    this.failLoad = options.failLoad ?? false;
    this.delayMs = options.delayMs ?? 0;
  }
  async load(): Promise<void> {
    this.loads += 1;
    if (this.failLoad) throw new Error("model file is corrupt");
  }
  async synthesize(
    text: string,
    options: { voice: string; speed: number },
  ): Promise<Float32Array> {
    this.calls.push({ text, ...options });
    if (this.delayMs > 0) {
      await new Promise((resolvePromise) =>
        setTimeout(resolvePromise, this.delayMs),
      );
    }
    const samples = Math.max(
      240,
      Math.round((text.length / options.speed) * 180),
    );
    const out = new Float32Array(samples);
    for (let index = 0; index < samples; index += 1) {
      out[index] = Math.sin(index / 10) * 0.25;
    }
    return out;
  }
}

function makeHost(
  root: string,
  options: {
    voices?: string[];
    engine?: FakeEngine;
    extra?: Record<string, unknown>;
  } = {},
) {
  const loadedCatalog = catalog();
  const voices =
    options.voices ?? loadedCatalog.voices.map((voice) => voice.id);
  const stub = stubComponent(root, voices);
  const events: Array<Record<string, unknown>> = [];
  const engine = options.engine ?? new FakeEngine();
  const host = new TtsHost(
    (message) => events.push(message as unknown as Record<string, unknown>),
    { engineFactory: () => engine },
  );
  return {
    host,
    events,
    engine,
    stub,
    catalog: loadedCatalog,
    initParams: (override: Record<string, unknown> = {}) => ({
      dataDir: join(root, "data"),
      dir: stub.dir,
      expectedFiles: stub.files,
      catalog: loadedCatalog,
      cacheDir: join(root, "cache"),
      defaultVoice: "af_heart",
      ...override,
    }),
  };
}

test("T6-tts-chunking: chunks stay under limits and preserve text order", () => {
  const long = Array.from(
    { length: 40 },
    (_, index) =>
      `Sentence number ${index + 1} explains a detail of the product.`,
  ).join(" ");
  const chunks = chunkScript(long);
  assert.ok(chunks.length > 1, "long text splits into multiple chunks");
  for (const chunk of chunks) {
    assert.ok(chunk.length <= 600, `chunk too long: ${chunk.length}`);
    assert.ok(chunk.trim().split(/\s+/).length <= 120, "chunk word count");
  }
  assert.equal(
    chunks.join(" ").replace(/\s+/g, " "),
    long.replace(/\s+/g, " "),
  );
  const paragraphs =
    "First paragraph.\n\nSecond paragraph has two sentences. It ends here.";
  const paragraphChunks = chunkScript(paragraphs);
  assert.equal(
    paragraphChunks.join(" ").replace(/\s+/g, " "),
    paragraphs.replace(/\s+/g, " "),
  );
  assert.ok(paragraphChunks.every((chunk) => chunk.length <= 600));
  assert.deepEqual(chunkScript("   \n\n  "), []);
  const giant = "word ".repeat(300).trim();
  const split = chunkScript(giant);
  assert.ok(split.length >= 3);
  assert.ok(split.every((chunk) => chunk.split(/\s+/).length <= 120));
  assert.throws(() => validateScript("   "), /empty/);
  assert.throws(() => validateScript("x".repeat(20001)), /too long/);
  assert.equal(validateScript("  hello  "), "hello");
  assert.throws(() => validateScript(null as unknown), /string/);
  assert.throws(() => validateScript(42 as unknown), /string/);
});

test("WAV encoding round-trips PCM16 structure and pauses", () => {
  const a = new Float32Array([0, 0.5, -0.5, 2, -2]);
  const wav = float32ToWav(a);
  const info = parseWavInfo(wav);
  assert.equal(info.sampleRate, 24000);
  assert.equal(info.channels, 1);
  assert.equal(info.bitsPerSample, 16);
  assert.equal(info.dataBytes, 10);
  assert.equal(info.durationSeconds, 10 / 2 / 24000);
  // Clamp check on the first three samples.
  assert.equal(wav.readInt16LE(44), 0);
  assert.equal(wav.readInt16LE(46), Math.round(0.5 * 32767));
  assert.equal(wav.readInt16LE(48), Math.round(-0.5 * 32768));
  const joined = joinWithPause(
    [new Float32Array(10), new Float32Array(20)],
    0.1,
  );
  assert.equal(joined.length, 10 + 20 + 2400);
});

test("T6-kokoro-offline-load: host reports install/repair state and curated voices", async () => {
  const root = tempDir("status");
  try {
    const {
      host,
      catalog: loaded,
      initParams,
    } = makeHost(root, {
      voices: catalog()
        .voices.filter((voice) => voice.id !== "bm_lewis")
        .map((voice) => voice.id),
    });
    const init = (await host.handle("initialize", initParams())) as Record<
      string,
      unknown
    >;
    assert.equal(init.voicesCount, 28);
    const status = (await host.handle("tts.status", {})) as Record<
      string,
      unknown
    >;
    assert.equal(status.installed, false, "missing voice file is reported");
    assert.match(
      String(status.reason),
      /missing 1 file\(s\): voices\/bm_lewis\.bin/,
    );
    assert.equal(status.defaultVoice, "af_heart");

    // Repair: add the missing voice file.
    writeFileSync(join(root, "component", "voices", "bm_lewis.bin"), "voice");
    const repaired = (await host.handle("tts.status", {})) as Record<
      string,
      unknown
    >;
    assert.equal(repaired.installed, true);
    assert.equal(repaired.voicesCount, 28);
    const voices = (await host.handle("tts.voices", {})) as {
      voices: Array<{
        id: string;
        installed: boolean;
        isDefault: boolean;
        languageLabel: string;
        description: string;
        recommended: boolean;
      }>;
      defaultVoice: string;
    };
    assert.equal(voices.voices.length, 28);
    assert.equal(voices.defaultVoice, "af_heart");
    assert.equal(
      voices.voices.find((voice) => voice.id === "af_heart")?.isDefault,
      true,
    );
    const emma = voices.voices.find((voice) => voice.id === "bf_emma");
    assert.equal(emma?.languageLabel, "British English");
    assert.match(emma?.description ?? "", /bf_emma \(Emma/);
    assert.equal(
      voices.voices.every((voice) => voice.installed),
      true,
    );
    assert.equal(loaded.defaultVoice, "af_heart");
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test("model load failure reports NotInstalled and unknown voices list valid ids", async () => {
  const root = tempDir("fail");
  try {
    const engine = new FakeEngine({ failLoad: true });
    const { host, initParams } = makeHost(root, { engine });
    await host.handle("initialize", initParams());
    await assert.rejects(
      host.handle("tts.synthesize", {
        text: "Hello",
        voice: "af_heart",
        outputPath: join(root, "out.wav"),
      }),
      (error: unknown) =>
        error instanceof TtsHostError &&
        error.code === -32011 &&
        /failed to load/.test(error.message),
    );
    assert.equal(existsSync(join(root, "out.wav")), false);
    const readyEngine = new FakeEngine();
    const ok = makeHost(root, { engine: readyEngine });
    await ok.host.handle("initialize", ok.initParams());
    await assert.rejects(
      ok.host.handle("tts.synthesize", {
        text: "Hello",
        voice: "jf_alpha",
        outputPath: join(root, "out.wav"),
      }),
      (error: unknown) =>
        error instanceof TtsHostError &&
        error.code === -32602 &&
        /af_heart/.test(error.message) &&
        /bm_lewis/.test(error.message),
    );
    await assert.rejects(
      ok.host.handle("tts.synthesize", {
        text: "   ",
        outputPath: join(root, "out.wav"),
      }),
      /empty/,
    );
    await assert.rejects(
      ok.host.handle("tts.synthesize", {
        text: "Hello",
        speed: 3.2,
        outputPath: join(root, "out.wav"),
      }),
      /speed must be between/,
    );
    await assert.rejects(
      ok.host.handle("nope/method", {}),
      (error: unknown) =>
        error instanceof TtsHostError && error.code === -32601,
    );
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test("T6-tts-synthesis: fake engine writes canonical WAV, metadata, progress and cleans temp", async () => {
  const root = tempDir("synth");
  try {
    const engine = new FakeEngine();
    const { host, initParams, events } = makeHost(root, { engine });
    await host.handle("initialize", initParams());
    const output = join(root, "out", "hello.wav");
    const result = (await host.handle("tts.synthesize", {
      text: "Hello from Framekit. This voice runs locally.",
      voice: "default",
      speed: 1,
      outputPath: output,
      jobId: "job-1",
    })) as Record<string, unknown>;
    assert.equal(result.path, output);
    assert.equal(result.voice, "af_heart");
    assert.equal(result.sampleRate, 24000);
    assert.equal(result.channels, 1);
    assert.equal(result.bitsPerSample, 16);
    assert.ok(Number(result.durationSeconds) > 0.1);
    assert.equal(result.chunks, 1);
    assert.equal(engine.loads, 1, "model loaded once");
    assert.equal(engine.calls.length, 1);
    assert.equal(engine.calls[0].voice, "af_heart");
    const wav = readFileSync(output);
    const info = parseWavInfo(wav);
    assert.equal(info.sampleRate, 24000);
    assert.equal(info.channels, 1);
    assert.equal(info.bitsPerSample, 16);
    assert.ok(
      Math.abs(info.durationSeconds - Number(result.durationSeconds)) < 0.01,
    );
    assert.equal(Number(result.bytes), wav.length);
    const leftovers = readdirSync(join(root, "out")).filter((name) =>
      name.includes(".part-"),
    );
    assert.deepEqual(leftovers, [], "no temp files remain");
    const phases = events
      .filter((event) => event.method === "tts.progress")
      .map((event) => (event.params as { phase: string }).phase);
    assert.ok(phases.includes("loading"));
    assert.ok(phases.includes("synthesizing"));
    assert.ok(phases.includes("writing"));
    // Second job reuses the loaded model.
    await host.handle("tts.synthesize", {
      text: "Second run.",
      outputPath: join(root, "out", "second.wav"),
    });
    assert.equal(engine.loads, 1);
    // Unknown speed / voice errors keep the host usable.
    const speedError = await host
      .handle("tts.synthesize", {
        text: "Hi",
        speed: 3,
        outputPath: join(root, "out", "x.wav"),
      })
      .catch((error: unknown) => error);
    assert.ok(speedError instanceof TtsHostError);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test("T6-tts-chunking: long script concatenates chunks with pauses and cancel removes partials", async () => {
  const root = tempDir("chunk");
  try {
    const engine = new FakeEngine({ delayMs: 15 });
    const { host, initParams, events } = makeHost(root, { engine });
    await host.handle("initialize", initParams());
    const long = Array.from(
      { length: 24 },
      (_, index) =>
        `Point ${index + 1}: the local voice engine keeps every word on your machine.`,
    ).join(" ");
    const expectedChunks = chunkScript(long).length;
    assert.ok(
      expectedChunks >= 2,
      `expected multiple chunks, got ${expectedChunks}`,
    );
    const output = join(root, "long.wav");
    const result = (await host.handle("tts.synthesize", {
      text: long,
      voice: "bf_emma",
      speed: 1.25,
      outputPath: output,
    })) as Record<string, unknown>;
    assert.equal(result.chunks, expectedChunks);
    assert.equal(engine.calls.length, expectedChunks);
    assert.ok(
      engine.calls.every(
        (call) => call.voice === "bf_emma" && call.speed === 1.25,
      ),
    );
    const info = parseWavInfo(readFileSync(output));
    const single = new Float32Array(Math.round((long.length / 1.25) * 180));
    void single;
    assert.ok(
      info.durationSeconds > 0.18 * (expectedChunks - 1),
      "pauses were inserted",
    );
    const chunkEvents = events.filter(
      (event) =>
        event.method === "tts.progress" &&
        (event.params as { phase: string }).phase === "synthesizing",
    );
    assert.ok(chunkEvents.length >= expectedChunks * 2);
    const last = chunkEvents[chunkEvents.length - 1].params as {
      pct: number;
      chunk: number;
      chunkTotal: number;
    };
    assert.equal(last.chunk, expectedChunks);
    assert.equal(last.chunkTotal, expectedChunks);

    // Cancel mid-run: set cancelled as soon as the first chunk starts.
    const cancelOutput = join(root, "cancelled.wav");
    const slow = new FakeEngine({ delayMs: 25 });
    const cancelled = makeHost(root, { engine: slow });
    await cancelled.host.handle("initialize", cancelled.initParams());
    const cancelPromise = cancelled.host.handle("tts.synthesize", {
      text: long,
      outputPath: cancelOutput,
    });
    // Wait for the first load event, then cancel while chunks are in flight.
    await new Promise((resolvePromise) => setTimeout(resolvePromise, 5));
    const cancelResult = (await cancelled.host.handle("tts.cancel", {})) as {
      cancelled: boolean;
    };
    assert.equal(cancelResult.cancelled, true);
    await assert.rejects(
      cancelPromise,
      (error: unknown) =>
        error instanceof TtsHostError &&
        error.code === -32012 &&
        /cancelled/.test(error.message),
    );
    assert.equal(
      existsSync(cancelOutput),
      false,
      "cancelled job leaves no output",
    );
    assert.deepEqual(
      readdirSync(root).filter((name) => name.includes(".part-")),
      [],
    );
    // The host is usable for the next job after cancel (fresh engine).
    const retry = makeHost(root, { engine: new FakeEngine() });
    await retry.host.handle("initialize", retry.initParams());
    const ok = (await retry.host.handle("tts.synthesize", {
      text: "Recovered.",
      outputPath: join(root, "retry.wav"),
    })) as Record<string, unknown>;
    assert.equal(ok.voice, "af_heart");
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test("T6-voice-selection-default: preview cache, speed keys and default resolution", async () => {
  const root = tempDir("preview");
  try {
    const engine = new FakeEngine();
    const { host, initParams } = makeHost(root, { engine });
    await host.handle("initialize", initParams({ defaultVoice: "am_michael" }));
    const status = (await host.handle("tts.status", {})) as Record<
      string,
      unknown
    >;
    assert.equal(status.defaultVoice, "am_michael");
    const first = (await host.handle("tts.preview", {
      voice: "bf_emma",
    })) as Record<string, unknown>;
    assert.equal(first.cached, false);
    assert.equal(first.voice, "bf_emma");
    assert.ok(existsSync(String(first.path)));
    const wavInfo = parseWavInfo(readFileSync(String(first.path)));
    assert.equal(wavInfo.sampleRate, 24000);
    const second = (await host.handle("tts.preview", {
      voice: "bf_emma",
    })) as Record<string, unknown>;
    assert.equal(second.cached, true);
    assert.equal(second.path, first.path);
    const faster = (await host.handle("tts.preview", {
      voice: "bf_emma",
      speed: 1.25,
    })) as Record<string, unknown>;
    assert.equal(faster.cached, false);
    assert.notEqual(faster.path, first.path);
    assert.equal(engine.calls.length, 2);
    assert.equal(host.previewCachePath("bf_emma"), String(first.path));
    await assert.rejects(
      host.handle("tts.preview", { voice: "nope" }),
      /Valid voices/,
    );
    // Default resolution precedence: explicit → project → app → catalog default.
    const loaded = catalog();
    assert.equal(
      resolveVoice(loaded, "bf_emma", "am_michael", "af_bella"),
      "bf_emma",
    );
    assert.equal(
      resolveVoice(loaded, "default", "am_michael", "af_bella"),
      "am_michael",
    );
    assert.equal(resolveVoice(loaded, null, "missing", "af_bella"), "af_bella");
    assert.equal(resolveVoice(loaded, null, null, null), "af_heart");
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test("real Kokoro offline synthesis works from component voices dir with network blocked", async (context) => {
  const modelCache = join(runtimeRoot, ".cache", "kokoro", "models", "kokoro");
  const packageVoices = join(
    runtimeRoot,
    "node_modules",
    "kokoro-js",
    "voices",
  );
  const patchMarker = readFileSync(
    join(runtimeRoot, "node_modules", "kokoro-js", "dist", "kokoro.js"),
    "utf8",
  );
  if (
    !existsSync(join(modelCache, "onnx", "model_quantized.onnx")) ||
    !existsSync(packageVoices)
  ) {
    context.skip("cached Kokoro model/voices not available on this machine");
    return;
  }
  assert.ok(
    patchMarker.includes("FRAMEKIT_KOKORO_VOICES_DIR"),
    "kokoro-js voices-dir patch is applied (bun install)",
  );
  const root = tempDir("real");
  const realFetch = globalThis.fetch;
  globalThis.fetch = (async (input: unknown) => {
    throw new Error(
      `network access disabled during TTS test: ${String(input)}`,
    );
  }) as typeof fetch;
  try {
    // Symlink model cache and package voices into a temp component dir (no 92 MB copy).
    mkdirSync(join(root, "models"), { recursive: true });
    symlinkSync(modelCache, join(root, "models", "kokoro"));
    symlinkSync(packageVoices, join(root, "voices"));
    const events: Array<Record<string, unknown>> = [];
    const host = new TtsHost((message) =>
      events.push(message as unknown as Record<string, unknown>),
    );
    await host.handle("initialize", {
      dir: root,
      catalog: catalog(),
      cacheDir: join(root, "cache"),
      defaultVoice: "af_heart",
    });
    const output = join(root, "real.wav");
    const result = (await host.handle("tts.synthesize", {
      text: "Hello from Framekit. This voice runs locally, with no cloud service.",
      voice: "af_heart",
      speed: 1,
      outputPath: output,
    })) as Record<string, unknown>;
    assert.equal(result.voice, "af_heart");
    assert.equal(result.sampleRate, 24000);
    assert.equal(result.channels, 1);
    assert.equal(result.bitsPerSample, 16);
    assert.equal(result.chunks, 1);
    assert.ok(
      Number(result.durationSeconds) > 1.0,
      `duration ${result.durationSeconds}`,
    );
    assert.ok(Number(result.bytes) > 10_000);
    const info = parseWavInfo(readFileSync(output));
    assert.equal(info.sampleRate, 24000);
    assert.equal(info.channels, 1);
    assert.equal(info.bitsPerSample, 16);
    assert.ok(info.durationSeconds > 1.0);
    const status = (await host.handle("tts.status", {})) as Record<
      string,
      unknown
    >;
    assert.equal(status.installed, true);
    assert.equal(status.modelLoaded, true);
  } finally {
    globalThis.fetch = realFetch;
    rmSync(root, { recursive: true, force: true });
  }
});
