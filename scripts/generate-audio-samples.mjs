// Deterministically synthesizes the two bundled original CC0 music loops shipped with the app.
// Usage: node scripts/generate-audio-samples.mjs
import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const outDir = join(root, "apps/desktop/resources/music");
const SAMPLE_RATE = 24000;

function writeWav(path, samples) {
  const dataBytes = samples.length * 2;
  const buffer = Buffer.alloc(44 + dataBytes);
  buffer.write("RIFF", 0, "latin1");
  buffer.writeUInt32LE(36 + dataBytes, 4);
  buffer.write("WAVE", 8, "latin1");
  buffer.write("fmt ", 12, "latin1");
  buffer.writeUInt32LE(16, 16);
  buffer.writeUInt16LE(1, 20);
  buffer.writeUInt16LE(1, 22);
  buffer.writeUInt32LE(SAMPLE_RATE, 24);
  buffer.writeUInt32LE(SAMPLE_RATE * 2, 28);
  buffer.writeUInt16LE(2, 32);
  buffer.writeUInt16LE(16, 34);
  buffer.write("data", 36, "latin1");
  buffer.writeUInt32LE(dataBytes, 40);
  for (let i = 0; i < samples.length; i += 1) {
    const value = Math.max(-1, Math.min(1, samples[i]));
    buffer.writeInt16LE(Math.round(value * 32767), 44 + i * 2);
  }
  writeFileSync(path, buffer);
}

function envelope(t, duration, attack = 0.02, release = 0.2) {
  const a = Math.min(1, t / attack);
  const r = Math.min(1, (duration - t) / release);
  return Math.max(0, Math.min(a, r));
}

function emberPulse() {
  const duration = 8;
  const n = SAMPLE_RATE * duration;
  const out = new Float32Array(n);
  const chord = [110, 164.81, 220, 329.63];
  for (let i = 0; i < n; i += 1) {
    const t = i / SAMPLE_RATE;
    const beat = (t * 2) % 1; // 120 bpm
    let sample = 0;
    for (let c = 0; c < chord.length; c += 1) {
      const swell = 0.5 + 0.5 * Math.sin((t * Math.PI * 2) / 4 + c * 0.9);
      sample +=
        Math.sin(2 * Math.PI * chord[c] * t) * 0.1 * (0.45 + 0.55 * swell) +
        Math.sin(2 * Math.PI * chord[c] * 2 * t) * 0.025 * swell;
    }
    const kick =
      Math.sin(2 * Math.PI * (55 + 40 * Math.exp(-beat * 18)) * t) *
      Math.exp(-beat * 9) *
      0.32;
    const tick = Math.sin(2 * Math.PI * 880 * t) * Math.exp(-beat * 60) * 0.03;
    const fade = envelope(t % duration, duration, 0.05, 0.35);
    out[i] = (sample + kick + tick) * fade * 0.72;
  }
  return out;
}

function paperHorizon() {
  const duration = 10;
  const n = SAMPLE_RATE * duration;
  const out = new Float32Array(n);
  const notes = [196, 246.94, 293.66, 392, 440, 293.66, 329.63, 246.94];
  const step = duration / notes.length;
  for (let i = 0; i < n; i += 1) {
    const t = i / SAMPLE_RATE;
    const index = Math.floor(t / step) % notes.length;
    const local = t - Math.floor(t / step) * step;
    const freq = notes[index];
    const pluck =
      Math.sin(2 * Math.PI * freq * t) * 0.26 +
      Math.sin(2 * Math.PI * freq * 2 * t) * 0.08 +
      Math.sin(2 * Math.PI * freq * 3 * t) * 0.03;
    const env = Math.exp(-local * 2.2) * envelope(local, step, 0.01, 0.08);
    const pad =
      Math.sin(2 * Math.PI * 98 * t) * 0.09 +
      Math.sin(2 * Math.PI * 146.83 * t) * 0.07 +
      Math.sin(2 * Math.PI * 196 * t) * 0.04;
    const shimmer =
      Math.sin(2 * Math.PI * 587.33 * t) *
      0.018 *
      (0.5 + 0.5 * Math.sin(t * Math.PI));
    const fade = envelope(t % duration, duration, 0.4, 0.6);
    out[i] = (pluck * env + pad + shimmer) * fade * 0.8;
  }
  return out;
}

mkdirSync(outDir, { recursive: true });
writeWav(join(outDir, "ember-pulse.wav"), emberPulse());
writeWav(join(outDir, "paper-horizon.wav"), paperHorizon());
console.log("generated bundled audio samples in apps/desktop/resources/music");
