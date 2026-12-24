//! Framekit tts-host sidecar.
//!
//! Line-delimited JSON-RPC 2.0 on stdin/stdout (stdout reserved for protocol frames). Loads the
//! installed Kokoro-82M q8 ONNX model through kokoro-js fully offline, chunks scripts under the
//! model context limit, synthesizes sequentially and writes canonical 24 kHz mono PCM16 WAVs.

import { createHash } from "node:crypto";
import {
  existsSync,
  mkdirSync,
  readFileSync,
  renameSync,
  rmSync,
} from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

import {
  BRIDGE_PROTOCOL_VERSION,
  decodeLine,
  ErrorCode,
  encodeLine,
  type RpcMessage,
} from "./ipc.ts";
import {
  describeVoice,
  findVoice,
  KOKORO_DEFAULT_VOICE,
  KOKORO_MODEL_DIR,
  KOKORO_SAMPLE_RATE,
  KOKORO_SPEED_DEFAULT,
  KOKORO_SPEED_MAX,
  KOKORO_SPEED_MIN,
  KOKORO_VOICES_DIR,
  loadCatalogFromResources,
  resolveVoice,
  type VoiceCatalog,
  type VoiceInfo,
  validIdsHint,
} from "./tts/catalog.ts";
import { chunkScript, validateScript } from "./tts/chunks.ts";
import { type KokoroEngine, RealKokoroEngine } from "./tts/kokoro.ts";
import {
  float32ToWav,
  joinWithPause,
  parseWavInfo,
  WAV_BITS,
  WAV_CHANNELS,
  wavExistsWithLayout,
  writeFileAtomic,
} from "./tts/wav.ts";

const runtimeRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const CHUNK_PAUSE_SECONDS = 0.18;
const MODEL_FILES = [
  "config.json",
  "tokenizer.json",
  "tokenizer_config.json",
  "onnx/model_quantized.onnx",
];

export class TtsHostError extends Error {
  code: number;
  data?: unknown;
  constructor(code: number, message: string, data?: unknown) {
    super(message);
    this.code = code;
    this.data = data;
  }
}

export function encodeError(id: number, error: unknown): RpcMessage {
  if (error instanceof TtsHostError) {
    return {
      jsonrpc: "2.0",
      id,
      error: { code: error.code, message: error.message, data: error.data },
    };
  }
  return {
    jsonrpc: "2.0",
    id,
    error: {
      code: ErrorCode.InternalError,
      message: error instanceof Error ? error.message : String(error),
    },
  };
}

function parseParams(params: unknown): Record<string, unknown> {
  if (params === undefined || params === null) return {};
  if (typeof params !== "object" || Array.isArray(params)) {
    throw new TtsHostError(ErrorCode.InvalidParams, "params must be an object");
  }
  return params as Record<string, unknown>;
}

function requireString(params: Record<string, unknown>, key: string): string {
  const value = params[key];
  if (typeof value !== "string" || value.length === 0) {
    throw new TtsHostError(
      ErrorCode.InvalidParams,
      `missing string param: ${key}`,
    );
  }
  return value;
}

function optionalString(
  params: Record<string, unknown>,
  key: string,
): string | undefined {
  const value = params[key];
  return typeof value === "string" && value.length > 0 ? value : undefined;
}

function optionalNumber(
  params: Record<string, unknown>,
  key: string,
): number | undefined {
  const value = params[key];
  return typeof value === "number" && Number.isFinite(value)
    ? value
    : undefined;
}

function validateSpeed(value: number | undefined): number {
  const speed = value ?? KOKORO_SPEED_DEFAULT;
  if (
    !Number.isFinite(speed) ||
    speed < KOKORO_SPEED_MIN ||
    speed > KOKORO_SPEED_MAX
  ) {
    throw new TtsHostError(
      ErrorCode.InvalidParams,
      `speed must be between ${KOKORO_SPEED_MIN} and ${KOKORO_SPEED_MAX} (got ${String(value)})`,
    );
  }
  return speed;
}

function speedLabel(speed: number): string {
  return speed.toFixed(2);
}

export interface TtsHostConfig {
  dataDir?: string;
  dir?: string;
  modelDir?: string;
  voicesDir?: string;
  cacheDir?: string;
  expectedFiles?: string[];
  catalog?: VoiceCatalog;
  defaultVoice?: string;
  dtype?: string;
}

export interface TtsHostOptions {
  /** Test seam: inject a fake engine instead of loading the real ONNX model. */
  engineFactory?: (config: {
    modelDir: string;
    voicesDir: string;
    dtype: string;
  }) => KokoroEngine;
}

interface ActiveJob {
  jobId: string;
  cancelled: boolean;
}

interface ProgressEvent {
  jobId: string;
  phase: string;
  chunk?: number;
  chunkTotal?: number;
  pct?: number;
}

export class TtsHost {
  private config: TtsHostConfig = {};
  private catalog: VoiceCatalog | null = null;
  private engine: KokoroEngine | null = null;
  private modelLoaded = false;
  private loadError: string | null = null;
  private active: ActiveJob | null = null;
  private previewMeta = new Map<string, unknown>();
  private send: (message: RpcMessage) => void;
  private engineFactory?: TtsHostOptions["engineFactory"];

  constructor(
    send: (message: RpcMessage) => void,
    options: TtsHostOptions = {},
  ) {
    this.send = send;
    this.engineFactory = options.engineFactory;
  }

  private emitProgress(event: ProgressEvent): void {
    this.send({ jsonrpc: "2.0", method: "tts.progress", params: event });
  }

  private setConfig(params: Record<string, unknown>): TtsHostConfig {
    const catalogRaw = params.catalog;
    let catalog: VoiceCatalog | null = null;
    if (
      catalogRaw &&
      typeof catalogRaw === "object" &&
      !Array.isArray(catalogRaw)
    ) {
      const candidate = catalogRaw as Partial<VoiceCatalog>;
      if (Array.isArray(candidate.voices) && candidate.voices.length > 0) {
        catalog = {
          schemaVersion: candidate.schemaVersion ?? 1,
          engine: candidate.engine ?? "Kokoro-82M q8 (ONNX, CPU)",
          model: candidate.model ?? "",
          revision: candidate.revision ?? "",
          dtype: candidate.dtype ?? "q8",
          license: candidate.license ?? "Apache-2.0",
          source: candidate.source ?? "",
          defaultVoice: candidate.defaultVoice ?? KOKORO_DEFAULT_VOICE,
          sampleRate: candidate.sampleRate ?? KOKORO_SAMPLE_RATE,
          voices: candidate.voices as VoiceInfo[],
        };
      }
    }
    if (!catalog) {
      const catalogPath = optionalString(params, "catalogPath");
      if (catalogPath) {
        try {
          const parsed = JSON.parse(
            readFileSync(catalogPath, "utf8"),
          ) as VoiceCatalog;
          if (Array.isArray(parsed.voices) && parsed.voices.length > 0) {
            catalog = parsed;
          }
        } catch {
          catalog = null;
        }
      }
    }
    if (!catalog) {
      catalog = loadCatalogFromResources(
        join(runtimeRoot, "..", "apps", "desktop", "resources"),
      );
    }
    const expectedFiles = Array.isArray(params.expectedFiles)
      ? params.expectedFiles.filter(
          (value): value is string => typeof value === "string",
        )
      : undefined;
    this.config = {
      dataDir: optionalString(params, "dataDir"),
      dir: optionalString(params, "dir"),
      modelDir: optionalString(params, "modelDir"),
      voicesDir: optionalString(params, "voicesDir"),
      cacheDir: optionalString(params, "cacheDir"),
      expectedFiles,
      dtype: optionalString(params, "dtype") ?? "q8",
      defaultVoice: optionalString(params, "defaultVoice"),
      catalog: catalog ?? undefined,
    };
    this.catalog = catalog;
    // A config change resets the loaded engine so the next request reloads from the new paths.
    this.engine = null;
    this.modelLoaded = false;
    this.loadError = null;
    return this.config;
  }

  private catalogOrThrow(): VoiceCatalog {
    if (!this.catalog || this.catalog.voices.length === 0) {
      throw new TtsHostError(
        ErrorCode.InternalError,
        "voice catalog is not configured",
      );
    }
    return this.catalog;
  }

  private modelDir(): string | null {
    if (this.config.modelDir) return this.config.modelDir;
    if (this.config.dir) return join(this.config.dir, KOKORO_MODEL_DIR);
    return null;
  }

  private voicesDir(): string | null {
    if (this.config.voicesDir) return this.config.voicesDir;
    if (this.config.dir) return join(this.config.dir, KOKORO_VOICES_DIR);
    return null;
  }

  private cacheDir(): string {
    return (
      this.config.cacheDir ??
      join(this.config.dataDir ?? runtimeRoot, "runtime", "tts-cache")
    );
  }

  private installedVoices(): VoiceInfo[] {
    const catalog = this.catalog;
    const voicesDir = this.voicesDir();
    if (!catalog || !voicesDir) return [];
    return catalog.voices.filter((voice) =>
      existsSync(join(voicesDir, `${voice.id}.bin`)),
    );
  }

  private readiness(): { installed: boolean; reason?: string } {
    if (!this.config.dir && !this.config.modelDir && !this.config.voicesDir) {
      return { installed: false, reason: "Kokoro component is not configured" };
    }
    const missing: string[] = [];
    const modelDir = this.modelDir();
    if (!modelDir) {
      missing.push("models/kokoro");
    } else {
      for (const file of MODEL_FILES) {
        if (!existsSync(join(modelDir, file))) {
          missing.push(`${KOKORO_MODEL_DIR}/${file}`);
        }
      }
    }
    const catalog = this.catalog;
    const voicesDir = this.voicesDir();
    if (!voicesDir) {
      missing.push(KOKORO_VOICES_DIR);
    } else if (catalog) {
      for (const voice of catalog.voices) {
        if (!existsSync(join(voicesDir, `${voice.id}.bin`))) {
          missing.push(`${KOKORO_VOICES_DIR}/${voice.id}.bin`);
        }
      }
    }
    if (this.config.expectedFiles) {
      for (const relative of this.config.expectedFiles) {
        if (!existsSync(join(this.config.dir ?? "", relative))) {
          if (!missing.includes(relative)) missing.push(relative);
        }
      }
    }
    if (missing.length > 0) {
      return {
        installed: false,
        reason: `missing ${missing.length} file(s): ${missing.slice(0, 3).join(", ")}`,
      };
    }
    return { installed: true };
  }

  private ensureEngine(): KokoroEngine {
    const modelDir = this.modelDir();
    const voicesDir = this.voicesDir();
    if (!modelDir || !voicesDir) {
      throw new TtsHostError(
        ErrorCode.NotInstalled,
        "Kokoro TTS is not installed",
      );
    }
    const ready = this.readiness();
    if (!ready.installed) {
      throw new TtsHostError(
        ErrorCode.NotInstalled,
        `Kokoro TTS needs repair: ${ready.reason ?? "files missing"}`,
        { missing: true },
      );
    }
    if (!this.engine) {
      this.engine = this.engineFactory
        ? this.engineFactory({
            modelDir,
            voicesDir,
            dtype: this.config.dtype ?? "q8",
          })
        : new RealKokoroEngine({
            modelDir,
            voicesDir,
            dtype: this.config.dtype ?? "q8",
          });
    }
    return this.engine;
  }

  private validateVoice(requested: string | undefined): VoiceInfo {
    const catalog = this.catalogOrThrow();
    const trimmed = requested?.trim();
    const id =
      trimmed && trimmed.toLowerCase() !== "default"
        ? trimmed
        : resolveVoice(
            catalog,
            null,
            null,
            this.config.defaultVoice ?? catalog.defaultVoice,
          );
    const voice = findVoice(catalog, id);
    if (!voice) {
      throw new TtsHostError(
        ErrorCode.InvalidParams,
        `unknown voice '${id}'. ${validIdsHint(catalog)}`,
        { validVoices: catalog.voices.map((item) => item.id) },
      );
    }
    const voicesDir = this.voicesDir();
    if (voicesDir && !existsSync(join(voicesDir, `${voice.id}.bin`))) {
      throw new TtsHostError(
        ErrorCode.NotInstalled,
        `voice file for ${voice.id} is missing — repair Kokoro in Voices`,
      );
    }
    return voice;
  }

  private async loadEngine(jobId: string): Promise<KokoroEngine> {
    const engine = this.ensureEngine();
    if (this.modelLoaded) return engine;
    this.emitProgress({
      jobId,
      phase: "loading",
      chunk: 0,
      chunkTotal: 1,
      pct: 2,
    });
    try {
      await engine.load();
      this.modelLoaded = true;
      this.loadError = null;
    } catch (error) {
      this.loadError = error instanceof Error ? error.message : String(error);
      throw new TtsHostError(
        ErrorCode.NotInstalled,
        `Kokoro model failed to load: ${this.loadError}`,
      );
    }
    return engine;
  }

  private async synthesizeToBuffer(
    job: ActiveJob,
    text: string,
    voice: VoiceInfo,
    speed: number,
  ): Promise<{
    wav: Buffer;
    chunks: number;
    samples: number;
    durationSeconds: number;
  }> {
    const chunks = chunkScript(text);
    if (chunks.length === 0) {
      throw new TtsHostError(ErrorCode.InvalidParams, "script is empty");
    }
    const engine = await this.loadEngine(job.jobId);
    const total = chunks.length;
    const buffers: Float32Array[] = [];
    for (let index = 0; index < total; index += 1) {
      if (job.cancelled) {
        throw new TtsHostError(ErrorCode.Cancelled, "cancelled");
      }
      this.emitProgress({
        jobId: job.jobId,
        phase: "synthesizing",
        chunk: index + 1,
        chunkTotal: total,
        pct: 5 + (index / total) * 88,
      });
      let samples: Float32Array;
      try {
        samples = await engine.synthesize(chunks[index], {
          voice: voice.id,
          speed,
        });
      } catch (error) {
        if (job.cancelled) {
          throw new TtsHostError(ErrorCode.Cancelled, "cancelled");
        }
        const message = error instanceof Error ? error.message : String(error);
        if (message.includes("not found") || message.includes("ENOENT")) {
          throw new TtsHostError(
            ErrorCode.NotInstalled,
            `Kokoro could not read the voice/model files: ${message}`,
          );
        }
        throw new TtsHostError(
          ErrorCode.InternalError,
          `synthesis failed: ${message}`,
        );
      }
      if (job.cancelled) {
        throw new TtsHostError(ErrorCode.Cancelled, "cancelled");
      }
      buffers.push(samples);
      this.emitProgress({
        jobId: job.jobId,
        phase: "synthesizing",
        chunk: index + 1,
        chunkTotal: total,
        pct: 5 + ((index + 1) / total) * 88,
      });
    }
    this.emitProgress({
      jobId: job.jobId,
      phase: "writing",
      chunk: total,
      chunkTotal: total,
      pct: 96,
    });
    const joined = joinWithPause(buffers, CHUNK_PAUSE_SECONDS);
    if (joined.length === 0) {
      throw new TtsHostError(
        ErrorCode.InternalError,
        "synthesis produced no audio",
      );
    }
    const wav = float32ToWav(joined);
    const samples = joined.length;
    return {
      wav,
      chunks: total,
      samples,
      durationSeconds: samples / KOKORO_SAMPLE_RATE,
    };
  }

  private async runJob<T>(
    jobId: string,
    action: (job: ActiveJob) => Promise<T>,
  ): Promise<T> {
    if (this.active) {
      throw new TtsHostError(
        ErrorCode.InvalidRequest,
        "a synthesis job is already running in this tts-host",
      );
    }
    const job: ActiveJob = { jobId, cancelled: false };
    this.active = job;
    try {
      return await action(job);
    } finally {
      if (this.active === job) this.active = null;
    }
  }

  async handle(method: string, rawParams: unknown): Promise<unknown> {
    const params = parseParams(rawParams);
    switch (method) {
      case "initialize": {
        const config = this.setConfig(params);
        const ready = this.readiness();
        return {
          protocolVersion: BRIDGE_PROTOCOL_VERSION,
          runtimeName: "@framekit/runtime",
          ttsHostVersion: "0.1.0",
          installed: ready.installed,
          reason: ready.reason ?? null,
          voicesCount: this.catalog?.voices.length ?? 0,
          engine: this.catalog?.engine ?? null,
          modelDir:
            config.modelDir ??
            (config.dir ? join(config.dir, KOKORO_MODEL_DIR) : null),
          voicesDir:
            config.voicesDir ??
            (config.dir ? join(config.dir, KOKORO_VOICES_DIR) : null),
        };
      }
      case "tts.status": {
        const ready = this.readiness();
        const available = this.installedVoices().map((voice) => voice.id);
        return {
          installed: ready.installed,
          reason: ready.reason ?? null,
          modelLoaded: this.modelLoaded,
          loadError: this.loadError,
          engine: this.catalog?.engine ?? null,
          dir: this.config.dir ?? null,
          modelDir: this.modelDir(),
          voicesDir: this.voicesDir(),
          voicesCount: available.length,
          catalogCount: this.catalog?.voices.length ?? 0,
          availableVoices: available,
          defaultVoice: resolveVoice(
            this.catalogOrThrow(),
            null,
            null,
            this.config.defaultVoice ?? this.catalog?.defaultVoice,
          ),
          sampleRate: KOKORO_SAMPLE_RATE,
        };
      }
      case "tts.voices": {
        const catalog = this.catalogOrThrow();
        const available = new Set(
          this.installedVoices().map((voice) => voice.id),
        );
        const ready = this.readiness();
        const appDefault = this.config.defaultVoice ?? catalog.defaultVoice;
        return {
          installed: ready.installed,
          reason: ready.reason ?? null,
          defaultVoice: resolveVoice(catalog, null, null, appDefault),
          sampleRate: catalog.sampleRate,
          engine: catalog.engine,
          voices: catalog.voices.map((voice) => ({
            ...voice,
            installed: available.has(voice.id),
            description: describeVoice(voice),
            isDefault:
              voice.id === resolveVoice(catalog, null, null, appDefault),
          })),
        };
      }
      case "tts.synthesize": {
        const text = validateScript(params.text);
        const speed = validateSpeed(optionalNumber(params, "speed"));
        const voice = this.validateVoice(optionalString(params, "voice"));
        const outputPath = requireString(params, "outputPath");
        const jobId =
          optionalString(params, "jobId") ??
          `tts-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;
        const started = Date.now();
        return this.runJob(jobId, async (job) => {
          const result = await this.synthesizeToBuffer(job, text, voice, speed);
          const tempPath = `${outputPath}.part-${jobId}`;
          try {
            mkdirSync(dirname(outputPath), { recursive: true });
            writeFileAtomic(tempPath, result.wav);
            rmSync(outputPath, { force: true });
            renameSync(tempPath, outputPath);
          } catch (error) {
            rmSync(tempPath, { force: true });
            throw new TtsHostError(
              ErrorCode.InternalError,
              `could not write ${outputPath}: ${error instanceof Error ? error.message : String(error)}`,
            );
          }
          const info = parseWavInfo(readFileSync(outputPath));
          this.emitProgress({
            jobId,
            phase: "writing",
            chunk: result.chunks,
            chunkTotal: result.chunks,
            pct: 100,
          });
          return {
            jobId,
            path: outputPath,
            voice: voice.id,
            voiceName: voice.name,
            speed,
            sampleRate: info.sampleRate,
            channels: info.channels,
            bitsPerSample: info.bitsPerSample,
            durationSeconds: result.durationSeconds,
            samples: result.samples,
            bytes: info.bytes,
            chunks: result.chunks,
            chars: text.length,
            elapsedMs: Date.now() - started,
          };
        });
      }
      case "tts.preview": {
        const speed = validateSpeed(optionalNumber(params, "speed"));
        const voice = this.validateVoice(optionalString(params, "voice"));
        const jobId = `preview-${voice.id}-${Date.now()}`;
        const cachePath = join(
          this.cacheDir(),
          "previews",
          `v1-${voice.id}-${speedLabel(speed)}.wav`,
        );
        const cached = wavExistsWithLayout(cachePath);
        if (
          cached &&
          cached.sampleRate === KOKORO_SAMPLE_RATE &&
          cached.channels === 1 &&
          cached.durationSeconds > 0.05
        ) {
          const meta = {
            path: cachePath,
            voice: voice.id,
            voiceName: voice.name,
            speed,
            sampleRate: cached.sampleRate,
            channels: cached.channels,
            bitsPerSample: cached.bitsPerSample,
            durationSeconds: cached.durationSeconds,
            bytes: cached.bytes,
            cached: true,
          };
          this.previewMeta.set(`${voice.id}:${speedLabel(speed)}`, meta);
          return meta;
        }
        const started = Date.now();
        return this.runJob(jobId, async (job) => {
          const result = await this.synthesizeToBuffer(
            job,
            voice.sampleText,
            voice,
            speed,
          );
          writeFileAtomic(cachePath, result.wav);
          const meta = {
            path: cachePath,
            voice: voice.id,
            voiceName: voice.name,
            speed,
            sampleRate: KOKORO_SAMPLE_RATE,
            channels: WAV_CHANNELS,
            bitsPerSample: WAV_BITS,
            durationSeconds: result.durationSeconds,
            bytes: result.wav.length,
            cached: false,
            elapsedMs: Date.now() - started,
          };
          this.previewMeta.set(`${voice.id}:${speedLabel(speed)}`, meta);
          return meta;
        });
      }
      case "tts.cancel": {
        const jobId = optionalString(params, "jobId");
        if (!this.active || (jobId && this.active.jobId !== jobId)) {
          return { cancelled: false };
        }
        this.active.cancelled = true;
        return { cancelled: true, jobId: this.active.jobId };
      }
      case "shutdown":
        return { ok: true };
      default:
        throw new TtsHostError(
          ErrorCode.MethodNotFound,
          `unknown method: ${method}`,
        );
    }
  }

  /** Deterministic cache path for a preview (also used by tests). */
  previewCachePath(voice: string, speed = KOKORO_SPEED_DEFAULT): string {
    return join(
      this.cacheDir(),
      "previews",
      `v1-${voice}-${speedLabel(speed)}.wav`,
    );
  }
}

function sha256Text(text: string): string {
  return createHash("sha256").update(text).digest("hex");
}

// Keep a tiny helper exported for tests that want deterministic file naming without a crypto import.
export function previewKey(voice: string, speed: number): string {
  return sha256Text(`${voice}:${speedLabel(speed)}`).slice(0, 12);
}

export function startTtsHost(): void {
  const host = new TtsHost((message) => {
    process.stdout.write(encodeLine(message));
  });
  let buffer = "";
  process.stdin.setEncoding("utf8");
  process.stdin.on("data", (chunk: string) => {
    buffer += chunk;
    let newline = buffer.indexOf("\n");
    while (newline >= 0) {
      const line = buffer.slice(0, newline).replace(/\r$/, "");
      buffer = buffer.slice(newline + 1);
      newline = buffer.indexOf("\n");
      if (!line.trim()) continue;
      void handleLine(host, line);
    }
  });
  process.stdin.on("end", () => process.exit(0));
}

async function handleLine(host: TtsHost, line: string): Promise<void> {
  let parsed: RpcMessage;
  try {
    parsed = decodeLine(line);
  } catch (error) {
    process.stdout.write(
      encodeLine(
        encodeError(0, new TtsHostError(ErrorCode.ParseError, String(error))),
      ),
    );
    return;
  }
  if (!("id" in parsed) || !("method" in parsed)) {
    process.stdout.write(
      encodeLine(
        encodeError(
          0,
          new TtsHostError(ErrorCode.InvalidRequest, "expected request"),
        ),
      ),
    );
    return;
  }
  const id = parsed.id;
  try {
    const result = await host.handle(parsed.method, parsed.params);
    process.stdout.write(encodeLine({ jsonrpc: "2.0", id, result }));
  } catch (error) {
    process.stdout.write(encodeLine(encodeError(id, error)));
  }
}

const invokedDirectly =
  process.argv[1] !== undefined &&
  import.meta.url === pathToFileURL(resolve(process.argv[1])).href;
if (invokedDirectly) {
  startTtsHost();
}
