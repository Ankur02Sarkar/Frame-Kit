#!/usr/bin/env node
// Minimal fake tts-host for CLI tests: speaks the same JSON-RPC surface without loading ONNX.

import { mkdirSync, writeFileSync } from "node:fs";
import { dirname } from "node:path";

let buffer = "";
let voice = "af_heart";
let speed = 1;
let chunks = 1;

function encodeWav(samples, sampleRate = 24000) {
  const dataBytes = samples * 2;
  const header = Buffer.alloc(44);
  header.write("RIFF", 0, "ascii");
  header.writeUInt32LE(36 + dataBytes, 4);
  header.write("WAVE", 8, "ascii");
  header.write("fmt ", 12, "ascii");
  header.writeUInt32LE(16, 16);
  header.writeUInt16LE(1, 20);
  header.writeUInt16LE(1, 22);
  header.writeUInt32LE(sampleRate, 24);
  header.writeUInt32LE(sampleRate * 2, 28);
  header.writeUInt16LE(2, 32);
  header.writeUInt16LE(16, 34);
  header.write("data", 36, "ascii");
  header.writeUInt32LE(dataBytes, 40);
  const body = Buffer.alloc(dataBytes);
  for (let i = 0; i < samples; i += 1) {
    body.writeInt16LE(Math.round(Math.sin(i / 8) * 4000), i * 2);
  }
  return Buffer.concat([header, body]);
}

function send(message) {
  process.stdout.write(`${JSON.stringify(message)}\n`);
}

function handleRequest(message) {
  const { id, method, params = {} } = message;
  if (method === "initialize") {
    send({
      jsonrpc: "2.0",
      id,
      result: {
        protocolVersion: 1,
        installed: true,
        voicesCount: 28,
        engine: "Kokoro-82M q8 (ONNX, CPU)",
      },
    });
    return;
  }
  if (method === "shutdown") {
    send({ jsonrpc: "2.0", id, result: { ok: true } });
    setTimeout(() => process.exit(0), 10);
    return;
  }
  if (method === "tts.cancel") {
    send({ jsonrpc: "2.0", id, result: { cancelled: false } });
    return;
  }
  if (method === "tts.status") {
    send({
      jsonrpc: "2.0",
      id,
      result: {
        installed: true,
        voicesCount: 28,
        defaultVoice: "af_heart",
        modelLoaded: false,
      },
    });
    return;
  }
  if (method === "tts.voices") {
    send({
      jsonrpc: "2.0",
      id,
      result: { installed: true, voices: [], defaultVoice: "af_heart" },
    });
    return;
  }
  if (method === "tts.synthesize") {
    if (typeof params.text !== "string" || !params.text.trim()) {
      send({
        jsonrpc: "2.0",
        id,
        error: {
          code: -32602,
          message: "script is empty — enter the words to speak",
        },
      });
      return;
    }
    if (params.voice) voice = String(params.voice);
    if (typeof params.speed === "number") speed = params.speed;
    chunks = Math.max(1, Math.ceil(params.text.trim().length / 600));
    const sampleCount = Math.round((params.text.trim().length * 600) / speed);
    const outputPath = String(params.outputPath ?? "");
    const tempPath = `${outputPath}.part-${id}`;
    if (process.env.FAKE_TTS_CANCEL === "1") {
      send({
        jsonrpc: "2.0",
        method: "tts.progress",
        params: {
          jobId: "fake",
          phase: "synthesizing",
          chunk: 1,
          chunkTotal: chunks,
          pct: 50,
        },
      });
      send({
        jsonrpc: "2.0",
        id,
        error: { code: -32012, message: "cancelled" },
      });
      return;
    }
    mkdirSync(dirname(outputPath), { recursive: true });
    writeFileSync(outputPath, encodeWav(sampleCount));
    try {
      writeFileSync(
        `${outputPath}.log`,
        JSON.stringify({ voice, speed, chunks }),
      );
    } catch {
      // ignore
    }
    send({
      jsonrpc: "2.0",
      method: "tts.progress",
      params: {
        jobId: "fake",
        phase: "synthesizing",
        chunk: 1,
        chunkTotal: chunks,
        pct: 10,
      },
    });
    send({
      jsonrpc: "2.0",
      id,
      result: {
        jobId: "fake",
        path: outputPath,
        voice,
        voiceName: voice === "af_heart" ? "Heart" : voice,
        speed,
        sampleRate: 24000,
        channels: 1,
        bitsPerSample: 16,
        durationSeconds: sampleCount / 24000,
        samples: sampleCount,
        bytes: 44 + sampleCount * 2,
        chunks,
        chars: params.text.trim().length,
        elapsedMs: 12,
      },
    });
    void tempPath;
    return;
  }
  send({
    jsonrpc: "2.0",
    id,
    error: { code: -32601, message: `unknown method: ${method}` },
  });
}

process.stdin.setEncoding("utf8");
process.stdin.on("data", (chunk) => {
  buffer += chunk;
  let newline = buffer.indexOf("\n");
  while (newline >= 0) {
    const line = buffer.slice(0, newline).trim();
    buffer = buffer.slice(newline + 1);
    newline = buffer.indexOf("\n");
    if (!line) continue;
    try {
      const message = JSON.parse(line);
      if (message.method) handleRequest(message);
    } catch {
      // ignore malformed lines
    }
  }
});
process.stdin.on("end", () => process.exit(0));
