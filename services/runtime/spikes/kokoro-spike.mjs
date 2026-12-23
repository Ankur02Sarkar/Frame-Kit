#!/usr/bin/env node
// Phase 0 Kokoro TTS spike: loads the pinned q8 ONNX model fully offline through kokoro-js
// (Transformers.js + onnxruntime-node) and synthesizes a short WAV with the default voice.
//
// Model files are cached under services/runtime/.cache/kokoro/models/kokoro (git-ignored).
// Run with --download to fetch missing pinned files from Hugging Face first.

import {
  createWriteStream,
  existsSync,
  mkdirSync,
  readFileSync,
  statSync,
} from "node:fs";
import { dirname, join, resolve } from "node:path";
import { Readable } from "node:stream";
import { pipeline } from "node:stream/promises";
import { fileURLToPath } from "node:url";

const runtimeRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const cacheRoot = process.env.FRAMEKIT_KOKORO_CACHE
  ? resolve(process.env.FRAMEKIT_KOKORO_CACHE)
  : join(runtimeRoot, ".cache", "kokoro");
const modelsRoot = join(cacheRoot, "models");
const modelId = "kokoro";
const modelDir = join(modelsRoot, modelId);
const outDir = join(cacheRoot, "out");
const outWav = join(outDir, "kokoro-spike.wav");
const REVISION = "1939ad2a8e416c0acfeecc08a694d14ef25f2231";
const FILES = [
  ["config.json", "config.json"],
  ["tokenizer.json", "tokenizer.json"],
  ["tokenizer_config.json", "tokenizer_config.json"],
  ["onnx/model_quantized.onnx", "onnx/model_quantized.onnx"],
];

const wantDownload = process.argv.includes("--download");

async function downloadFile(remotePath, localPath) {
  mkdirSync(dirname(localPath), { recursive: true });
  const url = `https://huggingface.co/onnx-community/Kokoro-82M-v1.0-ONNX/resolve/${REVISION}/${remotePath}`;
  console.error(`downloading ${remotePath}...`);
  const response = await fetch(url, { redirect: "follow" });
  if (!response.ok || !response.body) {
    throw new Error(
      `download failed ${response.status} ${response.statusText}: ${url}`,
    );
  }
  await pipeline(
    Readable.fromWeb(response.body),
    createWriteStream(`${localPath}.part`),
  );
  const { renameSync, rmSync } = await import("node:fs");
  try {
    rmSync(localPath, { force: true });
    renameSync(`${localPath}.part`, localPath);
  } catch (error) {
    rmSync(`${localPath}.part`, { force: true });
    throw error;
  }
}

async function ensureFiles() {
  const missing = FILES.filter(
    ([, local]) => !existsSync(join(modelDir, local)),
  );
  if (!missing.length) return;
  if (!wantDownload) {
    throw new Error(
      `Kokoro model files missing in ${modelDir}. Run: node spikes/kokoro-spike.mjs --download (files: ${missing
        .map(([remote]) => remote)
        .join(", ")})`,
    );
  }
  for (const [remote, local] of FILES) {
    const target = join(modelDir, local);
    if (!existsSync(target) || statSync(target).size === 0) {
      await downloadFile(remote, target);
    }
  }
}

function wavInfo(path) {
  const buffer = readFileSync(path);
  const riff = buffer.toString("ascii", 0, 4);
  const wave = buffer.toString("ascii", 8, 12);
  if (riff !== "RIFF" || wave !== "WAVE")
    throw new Error("output is not a RIFF/WAVE file");
  let offset = 12;
  let format = null;
  let dataBytes = 0;
  while (offset + 8 <= buffer.length) {
    const id = buffer.toString("ascii", offset, offset + 4);
    const size = buffer.readUInt32LE(offset + 4);
    if (id === "fmt ") {
      format = {
        audioFormat: buffer.readUInt16LE(offset + 8),
        channels: buffer.readUInt16LE(offset + 10),
        sampleRate: buffer.readUInt32LE(offset + 12),
        bitsPerSample: buffer.readUInt16LE(offset + 22),
      };
    } else if (id === "data") {
      dataBytes = size;
      break;
    }
    offset += 8 + size + (size % 2);
  }
  return { bytes: buffer.length, dataBytes, ...format };
}

async function main() {
  await ensureFiles();
  mkdirSync(outDir, { recursive: true });

  // Prove offline behavior: any remote fetch attempt fails immediately.
  const realFetch = globalThis.fetch;
  globalThis.fetch = async (input) => {
    throw new Error(
      `network access disabled during Kokoro offline spike: ${String(input)}`,
    );
  };
  try {
    const { env } = await import("@huggingface/transformers");
    const { KokoroTTS } = await import("kokoro-js");
    env.allowRemoteModels = false;
    env.allowLocalModels = true;
    env.localModelPath = `${modelsRoot}/`;
    env.useFSCache = false;
    env.cacheDir = join(cacheRoot, "transformers-cache");

    const loadStart = Date.now();
    const tts = await KokoroTTS.from_pretrained(modelId, {
      dtype: "q8",
      device: "cpu",
    });
    const loadMs = Date.now() - loadStart;
    const voiceIds = Object.keys(tts.voices ?? {});
    if (!voiceIds.includes("af_heart"))
      throw new Error("default voice af_heart is missing");

    const synthStart = Date.now();
    const text =
      "Hello from Framekit. This voice runs locally, with no cloud service.";
    const audio = await tts.generate(text, { voice: "af_heart", speed: 1 });
    const synthMs = Date.now() - synthStart;
    await audio.save(outWav);
    const info = wavInfo(outWav);
    if (info.sampleRate !== 24000)
      throw new Error(`unexpected sample rate ${info.sampleRate}`);
    if (!(info.dataBytes > 10000))
      throw new Error(`WAV audio data too small: ${info.dataBytes}`);

    const summary = {
      ok: true,
      offline: true,
      model: "onnx-community/Kokoro-82M-v1.0-ONNX",
      revision: REVISION,
      dtype: "q8",
      device: "cpu",
      modelDir,
      loadMs,
      synthMs,
      text,
      voice: "af_heart",
      voiceCount: voiceIds.length,
      voicesSample: ["af_heart", "am_michael", "bf_emma", "jf_alpha"].filter(
        (id) => voiceIds.includes(id),
      ),
      samples: audio.audio?.length ?? null,
      samplingRate: audio.sampling_rate ?? info.sampleRate,
      durationSeconds:
        info.dataBytes /
        (info.sampleRate * (info.bitsPerSample / 8) * info.channels),
      wav: { path: outWav, ...info },
    };
    console.log(JSON.stringify(summary, null, 2));
  } finally {
    globalThis.fetch = realFetch;
  }
}

main().catch((error) => {
  console.error(
    `kokoro-spike: ${error instanceof Error ? (error.stack ?? error.message) : String(error)}`,
  );
  process.exit(1);
});
