// Canonical 24 kHz mono PCM16 WAV encoding, concatenation and header inspection.

import {
  existsSync,
  mkdirSync,
  readFileSync,
  renameSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { dirname } from "node:path";

export const WAV_SAMPLE_RATE = 24_000;
export const WAV_CHANNELS = 1;
export const WAV_BITS = 16;

export interface WavInfo {
  sampleRate: number;
  channels: number;
  bitsPerSample: number;
  dataBytes: number;
  bytes: number;
  durationSeconds: number;
}

export function float32ToPcm16(samples: Float32Array): Int16Array {
  const out = new Int16Array(samples.length);
  for (let index = 0; index < samples.length; index += 1) {
    let value = samples[index];
    if (!Number.isFinite(value)) value = 0;
    if (value > 1) value = 1;
    if (value < -1) value = -1;
    out[index] =
      value < 0 ? Math.round(value * 32768) : Math.round(value * 32767);
  }
  return out;
}

export function pcm16ToWav(
  pcm: Int16Array,
  sampleRate = WAV_SAMPLE_RATE,
): Buffer {
  const dataBytes = pcm.length * 2;
  const header = Buffer.alloc(44);
  header.write("RIFF", 0, "ascii");
  header.writeUInt32LE(36 + dataBytes, 4);
  header.write("WAVE", 8, "ascii");
  header.write("fmt ", 12, "ascii");
  header.writeUInt32LE(16, 16);
  header.writeUInt16LE(1, 20);
  header.writeUInt16LE(WAV_CHANNELS, 22);
  header.writeUInt32LE(sampleRate, 24);
  header.writeUInt32LE(sampleRate * WAV_CHANNELS * (WAV_BITS / 8), 28);
  header.writeUInt16LE(WAV_CHANNELS * (WAV_BITS / 8), 32);
  header.writeUInt16LE(WAV_BITS, 34);
  header.write("data", 36, "ascii");
  header.writeUInt32LE(dataBytes, 40);
  const body = Buffer.allocUnsafe(dataBytes);
  for (let index = 0; index < pcm.length; index += 1) {
    body.writeInt16LE(pcm[index], index * 2);
  }
  return Buffer.concat([header, body]);
}

export function float32ToWav(
  samples: Float32Array,
  sampleRate = WAV_SAMPLE_RATE,
): Buffer {
  return pcm16ToWav(float32ToPcm16(samples), sampleRate);
}

/** Concatenates float32 chunks with a short silence gap (no gap after the last chunk). */
export function joinWithPause(
  chunks: Float32Array[],
  pauseSeconds: number,
  sampleRate = WAV_SAMPLE_RATE,
): Float32Array {
  const pauseSamples = Math.max(0, Math.round(pauseSeconds * sampleRate));
  let total = 0;
  for (const chunk of chunks) total += chunk.length;
  if (chunks.length > 1) total += pauseSamples * (chunks.length - 1);
  const out = new Float32Array(total);
  let offset = 0;
  for (let index = 0; index < chunks.length; index += 1) {
    out.set(chunks[index], offset);
    offset += chunks[index].length;
    if (index < chunks.length - 1) {
      offset += pauseSamples; // zero-filled silence
    }
  }
  return out;
}

export function parseWavInfo(bytes: Buffer): WavInfo {
  if (
    bytes.length < 44 ||
    bytes.toString("ascii", 0, 4) !== "RIFF" ||
    bytes.toString("ascii", 8, 12) !== "WAVE"
  ) {
    throw new Error("file is not a RIFF/WAVE file");
  }
  let offset = 12;
  let sampleRate = 0;
  let channels = 0;
  let bitsPerSample = 0;
  let dataBytes = 0;
  while (offset + 8 <= bytes.length) {
    const id = bytes.toString("ascii", offset, offset + 4);
    const size = bytes.readUInt32LE(offset + 4);
    const body = offset + 8;
    if (id === "fmt ") {
      if (size < 16 || body + 16 > bytes.length) {
        throw new Error("WAV fmt chunk is truncated");
      }
      const format = bytes.readUInt16LE(body);
      if (format !== 1) throw new Error("WAV is not PCM");
      channels = bytes.readUInt16LE(body + 2);
      sampleRate = bytes.readUInt32LE(body + 4);
      bitsPerSample = bytes.readUInt16LE(body + 14);
    } else if (id === "data") {
      dataBytes = Math.min(size, bytes.length - body);
      break;
    }
    offset += 8 + size + (size % 2);
  }
  if (!sampleRate || !channels || bitsPerSample !== 16 || dataBytes <= 0) {
    throw new Error("WAV has an unsupported or empty layout");
  }
  return {
    sampleRate,
    channels,
    bitsPerSample,
    dataBytes,
    bytes: bytes.length,
    durationSeconds: dataBytes / (sampleRate * channels * (bitsPerSample / 8)),
  };
}

export function writeFileAtomic(path: string, bytes: Buffer): void {
  mkdirSync(dirname(path), { recursive: true });
  const temp = `${path}.part-${process.pid}-${Date.now()}`;
  try {
    writeFileSync(temp, bytes);
    renameSync(temp, path);
  } catch (error) {
    rmSync(temp, { force: true });
    throw error;
  }
}

export function wavExistsWithLayout(path: string): WavInfo | null {
  if (!existsSync(path)) return null;
  try {
    return parseWavInfo(readFileSync(path));
  } catch {
    return null;
  }
}
