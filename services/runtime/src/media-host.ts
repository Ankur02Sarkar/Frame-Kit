//! Framekit media-host sidecar.
//!
//! Speaks line-delimited JSON-RPC 2.0 on stdin/stdout (stdout is reserved for protocol frames).
//! Wraps the pinned HyperFrames CLI for linting, draft previews, exports and still "look" frames,
//! and uses the managed FFmpeg/FFprobe binaries for probing and waveform extraction.

import { type ChildProcess, spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  existsSync,
  mkdirSync,
  readFileSync,
  renameSync,
  rmSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { dirname, isAbsolute, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import {
  BRIDGE_PROTOCOL_VERSION,
  decodeLine,
  ErrorCode,
  encodeLine,
  type RpcMessage,
} from "./ipc.ts";
import {
  type LiveFrameInfo,
  type LiveOpenInfo,
  LivePreviewEngine,
  LivePreviewError,
} from "./live/preview.ts";
import { ensureIsolatedHyperframesConfig } from "./media/hyperframes.ts";

const runtimeRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");

export interface MediaHostConfig {
  chromePath?: string;
  ffmpegPath?: string;
  ffprobePath?: string;
  cacheDir?: string;
  extractCacheDir?: string;
  liveDir?: string;
  runtimeScript?: string;
  hyperframesCli?: string;
}

export interface RenderProgressEvent {
  jobId: string;
  phase: string;
  code: string;
  done?: number;
  total?: number;
  pct?: number;
}

interface ActiveJob {
  jobId: string;
  child: ChildProcess;
  cancelled: boolean;
  tempFiles: string[];
}

export class MediaHostError extends Error {
  code: number;
  data?: unknown;
  constructor(code: number, message: string, data?: unknown) {
    super(message);
    this.code = code;
    this.data = data;
  }
}

export function encodeError(id: number, error: unknown): RpcMessage {
  if (error instanceof MediaHostError) {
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

const LOG_LIMIT = 24_000;

function tail(text: string, max = LOG_LIMIT): string {
  return text.length <= max ? text : text.slice(text.length - max);
}

function parseRpcParams(params: unknown): Record<string, unknown> {
  if (params === undefined || params === null) return {};
  if (typeof params !== "object" || Array.isArray(params)) {
    throw new MediaHostError(
      ErrorCode.InvalidParams,
      "params must be an object",
    );
  }
  return params as Record<string, unknown>;
}

function requireString(params: Record<string, unknown>, key: string): string {
  const value = params[key];
  if (typeof value !== "string" || value.length === 0) {
    throw new MediaHostError(
      ErrorCode.InvalidParams,
      `missing string param: ${key}`,
    );
  }
  return value;
}

function requireNumber(params: Record<string, unknown>, key: string): number {
  const value = params[key];
  if (typeof value !== "number" || !Number.isFinite(value)) {
    throw new MediaHostError(
      ErrorCode.InvalidParams,
      `missing number param: ${key}`,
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

export class MediaHost {
  private config: MediaHostConfig = {};
  private active = new Map<string, ActiveJob>();
  private send: (message: RpcMessage) => void;
  private live = new LivePreviewEngine();
  private liveQueue: Promise<unknown> = Promise.resolve();

  constructor(send: (message: RpcMessage) => void) {
    this.send = send;
  }

  private setConfig(params: Record<string, unknown>): MediaHostConfig {
    const nested =
      typeof params.components === "object" && params.components !== null
        ? (params.components as Record<string, unknown>)
        : {};
    const pick = (key: string): string | undefined => {
      const value = nested[key];
      return typeof value === "string" && value.length > 0 ? value : undefined;
    };
    this.config = {
      chromePath: optionalString(params, "chromePath") ?? pick("chromePath"),
      ffmpegPath: optionalString(params, "ffmpegPath") ?? pick("ffmpegPath"),
      ffprobePath: optionalString(params, "ffprobePath") ?? pick("ffprobePath"),
      cacheDir: optionalString(params, "cacheDir"),
      extractCacheDir: optionalString(params, "extractCacheDir"),
      liveDir: optionalString(params, "liveDir"),
      runtimeScript: optionalString(params, "runtimeScript"),
      hyperframesCli:
        optionalString(params, "hyperframesCli") ?? pick("hyperframesCli"),
    };
    if (this.config.cacheDir) {
      try {
        mkdirSync(this.config.cacheDir, { recursive: true, mode: 0o700 });
      } catch {
        // HyperFrames will report a clearer error later if the directory is unusable.
      }
    }
    if (this.config.extractCacheDir) {
      try {
        mkdirSync(this.config.extractCacheDir, { recursive: true });
      } catch {
        // Non-fatal; HyperFrames falls back to its own extract cache.
      }
    }
    return this.config;
  }

  private emitNotification(method: string, params: unknown): void {
    this.send({ jsonrpc: "2.0", method, params });
  }

  private hyperframesCli(): string {
    const configured =
      this.config.hyperframesCli ?? process.env.FRAMEKIT_HYPERFRAMES_CLI;
    if (configured) return configured;
    return join(
      runtimeRoot,
      "node_modules",
      "hyperframes",
      "bin",
      "hyperframes.mjs",
    );
  }

  private runtimeScriptPath(): string | undefined {
    const candidates = [
      this.config.runtimeScript,
      process.env.FRAMEKIT_LIVE_RUNTIME_SCRIPT,
      join(
        dirname(this.hyperframesCli()),
        "..",
        "dist",
        "hyperframe.runtime.iife.js",
      ),
      join(
        runtimeRoot,
        "node_modules",
        "hyperframes",
        "dist",
        "hyperframe.runtime.iife.js",
      ),
    ];
    return candidates.find(
      (candidate): candidate is string =>
        typeof candidate === "string" && existsSync(candidate),
    );
  }

  private liveFrameDir(sessionId: string): string {
    const base = this.config.liveDir
      ? this.config.liveDir
      : this.config.cacheDir
        ? resolve(this.config.cacheDir, "..", "live-preview")
        : join(runtimeRoot, ".cache", "live-preview");
    return join(base, sessionId);
  }

  private enqueueLive<T>(task: () => Promise<T>): Promise<T> {
    const next = this.liveQueue.then(task, task);
    this.liveQueue = next.catch(() => undefined);
    return next;
  }

  private closeLive(): Promise<void> {
    return this.enqueueLive(async () => {
      await this.live.close();
    });
  }

  private ffmpeg(): string {
    return (
      this.config.ffmpegPath ??
      process.env.FRAMEKIT_FFMPEG_PATH ??
      process.env.HYPERFRAMES_FFMPEG_PATH ??
      "ffmpeg"
    );
  }

  private ffprobe(): string {
    return (
      this.config.ffprobePath ??
      process.env.FRAMEKIT_FFPROBE_PATH ??
      process.env.HYPERFRAMES_FFPROBE_PATH ??
      "ffprobe"
    );
  }

  private childEnv(): NodeJS.ProcessEnv {
    const env: NodeJS.ProcessEnv = { ...process.env };
    if (this.config.chromePath)
      env.HYPERFRAMES_BROWSER_PATH = this.config.chromePath;
    if (this.config.ffmpegPath)
      env.HYPERFRAMES_FFMPEG_PATH = this.config.ffmpegPath;
    if (this.config.ffprobePath)
      env.HYPERFRAMES_FFPROBE_PATH = this.config.ffprobePath;
    if (this.config.cacheDir) env.HYPERFRAMES_CACHE_DIR = this.config.cacheDir;
    if (this.config.extractCacheDir)
      env.HYPERFRAMES_EXTRACT_CACHE_DIR = this.config.extractCacheDir;
    const configDir = this.config.cacheDir
      ? resolve(this.config.cacheDir, "..", "hyperframes-config")
      : undefined;
    if (configDir) {
      env.HYPERFRAMES_CONFIG_DIR = ensureIsolatedHyperframesConfig(configDir);
    }
    env.HYPERFRAMES_NO_UPDATE_CHECK = "1";
    env.HYPERFRAMES_NO_TELEMETRY = "1";
    env.HYPERFRAMES_NO_AUTO_INSTALL = "1";
    env.HYPERFRAMES_NO_PREVIEW_DISCOVERY = "1";
    env.HYPERFRAMES_SKIP_SKILLS = "1";
    if (this.config.ffmpegPath) {
      const bin = dirname(this.config.ffmpegPath);
      env.PATH = `${bin}${process.platform === "win32" ? ";" : ":"}${env.PATH ?? ""}`;
    }
    return env;
  }

  private runCommand(
    command: string,
    args: string[],
    options: { env?: NodeJS.ProcessEnv; cwd?: string; maxBuffer?: number } = {},
  ): Promise<{ code: number | null; stdout: string; stderr: string }> {
    return new Promise((resolvePromise, reject) => {
      const child = spawn(command, args, {
        env: options.env ?? process.env,
        cwd: options.cwd,
        stdio: ["ignore", "pipe", "pipe"],
        windowsHide: true,
      });
      const stdoutChunks: Buffer[] = [];
      const stderrChunks: Buffer[] = [];
      let stdoutBytes = 0;
      const maxBytes = options.maxBuffer ?? 16 * 1024 * 1024;
      child.stdout.on("data", (chunk: Buffer) => {
        stdoutBytes += chunk.length;
        if (stdoutBytes <= maxBytes) stdoutChunks.push(chunk);
      });
      child.stderr.on("data", (chunk: Buffer) => {
        stderrChunks.push(chunk);
      });
      child.on("error", reject);
      child.on("close", (code) => {
        resolvePromise({
          code,
          stdout: Buffer.concat(stdoutChunks).toString("utf8"),
          stderr: Buffer.concat(stderrChunks).toString("utf8"),
        });
      });
    });
  }

  private runBuffer(
    command: string,
    args: string[],
    options: { env?: NodeJS.ProcessEnv; maxBuffer?: number } = {},
  ): Promise<{ code: number | null; stdout: Buffer; stderr: string }> {
    return new Promise((resolvePromise, reject) => {
      const child = spawn(command, args, {
        env: options.env ?? process.env,
        stdio: ["ignore", "pipe", "pipe"],
        windowsHide: true,
      });
      const stdoutChunks: Buffer[] = [];
      const stderrChunks: Buffer[] = [];
      let stdoutBytes = 0;
      const maxBytes = options.maxBuffer ?? 64 * 1024 * 1024;
      child.stdout.on("data", (chunk: Buffer) => {
        stdoutBytes += chunk.length;
        if (stdoutBytes <= maxBytes) stdoutChunks.push(chunk);
      });
      child.stderr.on("data", (chunk: Buffer) => stderrChunks.push(chunk));
      child.on("error", reject);
      child.on("close", (code) => {
        resolvePromise({
          code,
          stdout: Buffer.concat(stdoutChunks),
          stderr: Buffer.concat(stderrChunks).toString("utf8"),
        });
      });
    });
  }

  private runHyperframes(
    args: string[],
    options: {
      jobId?: string;
      onProgress?: (event: RenderProgressEvent) => void;
      tempFiles?: string[];
      allowExit?: number[];
    } = {},
  ): Promise<{
    code: number | null;
    stdout: string;
    stderr: string;
    result: unknown;
  }> {
    return new Promise((resolvePromise, reject) => {
      const cli = this.hyperframesCli();
      if (!existsSync(cli)) {
        reject(
          new MediaHostError(
            ErrorCode.ComponentMissing,
            `HyperFrames CLI is missing at ${cli}`,
          ),
        );
        return;
      }
      const child = spawn(process.execPath, [cli, ...args], {
        cwd: runtimeRoot,
        env: this.childEnv(),
        stdio: ["ignore", "pipe", "pipe"],
        detached: process.platform !== "win32",
        windowsHide: true,
      });
      const job: ActiveJob | undefined =
        options.jobId !== undefined
          ? {
              jobId: options.jobId,
              child,
              cancelled: false,
              tempFiles: options.tempFiles ?? [],
            }
          : undefined;
      if (job) this.active.set(job.jobId, job);

      let stdoutBuffer = "";
      let stdoutAll = "";
      const stderrChunks: string[] = [];
      let stderrBytes = 0;
      let hfResult: unknown;

      child.stdout.setEncoding("utf8");
      child.stdout.on("data", (chunk: string) => {
        stdoutAll = tail(stdoutAll + chunk);
        stdoutBuffer += chunk;
        let newline = stdoutBuffer.indexOf("\n");
        while (newline >= 0) {
          const line = stdoutBuffer.slice(0, newline).replace(/\r$/, "");
          stdoutBuffer = stdoutBuffer.slice(newline + 1);
          if (line.startsWith("@hf-progress ")) {
            try {
              const parsed = JSON.parse(
                line.slice("@hf-progress ".length),
              ) as Record<string, unknown>;
              const event: RenderProgressEvent = {
                jobId: options.jobId ?? "",
                phase: typeof parsed.code === "string" ? parsed.code : "render",
                code: typeof parsed.code === "string" ? parsed.code : "render",
                pct: typeof parsed.pct === "number" ? parsed.pct : undefined,
                done: typeof parsed.done === "number" ? parsed.done : undefined,
                total:
                  typeof parsed.total === "number" ? parsed.total : undefined,
              };
              options.onProgress?.(event);
            } catch {
              // ignore malformed progress lines
            }
          } else if (line.startsWith("@hf-result ")) {
            try {
              hfResult = JSON.parse(line.slice("@hf-result ".length));
            } catch {
              // ignore malformed result line
            }
          }
          newline = stdoutBuffer.indexOf("\n");
        }
      });
      child.stderr.setEncoding("utf8");
      child.stderr.on("data", (chunk: string) => {
        stderrBytes += chunk.length;
        stderrChunks.push(chunk);
        while (stderrBytes > LOG_LIMIT * 2 && stderrChunks.length > 1) {
          stderrBytes -= stderrChunks[0].length;
          stderrChunks.shift();
        }
      });
      child.on("error", (error) => {
        if (job) this.active.delete(job.jobId);
        reject(
          new MediaHostError(
            ErrorCode.InternalError,
            `failed to start HyperFrames: ${error.message}`,
          ),
        );
      });
      child.on("close", (code) => {
        if (job) this.active.delete(job.jobId);
        const stderr = tail(stderrChunks.join(""));
        if (job?.cancelled) {
          reject(
            new MediaHostError(ErrorCode.Cancelled, "render cancelled", {
              jobId: job.jobId,
            }),
          );
          return;
        }
        const allowed = options.allowExit ?? [0];
        if (code === null || !allowed.includes(code)) {
          reject(
            new MediaHostError(
              ErrorCode.RenderFailed,
              `hyperframes ${args[0] ?? ""} failed (exit ${code ?? "signal"})`,
              { stderrTail: stderr, stdoutTail: tail(stdoutAll) },
            ),
          );
          return;
        }
        resolvePromise({ code, stdout: stdoutAll, stderr, result: hfResult });
      });
    });
  }

  private killJob(job: ActiveJob): void {
    job.cancelled = true;
    const child = job.child;
    const pid = child.pid;
    if (pid === undefined) return;
    try {
      if (process.platform !== "win32") {
        process.kill(-pid, "SIGTERM");
      } else {
        spawnSync("taskkill", ["/pid", String(pid), "/T", "/F"], {
          stdio: "ignore",
        });
      }
    } catch {
      // Process may already have exited.
    }
    setTimeout(() => {
      try {
        if (child.exitCode === null && child.signalCode === null) {
          if (process.platform !== "win32") process.kill(-pid, "SIGKILL");
          else child.kill("SIGKILL");
        }
      } catch {
        // ignore
      }
    }, 1500).unref();
    for (const temp of job.tempFiles) {
      try {
        rmSync(temp, { force: true });
      } catch {
        // ignore
      }
    }
  }

  private checkExecutable(path: string, label: string): void {
    if (isAbsolute(path) && !existsSync(path)) {
      throw new MediaHostError(
        ErrorCode.RenderFailed,
        `${label} is not installed (${path}). Install the video engine in Framekit → Settings → Components.`,
      );
    }
  }

  private async probeMedia(file: string): Promise<{
    duration: number;
    bytes: number;
    width: number;
    height: number;
    fps: number;
    codec: string;
    hasAudio: boolean;
    hasVideo: boolean;
    streams: unknown[];
    formatName: string;
    bitRate: number;
    audioSampleRate: number;
    audioChannels: number;
    audioCodec: string;
  }> {
    this.checkExecutable(this.ffprobe(), "FFprobe");
    const probe = await this.runCommand(this.ffprobe(), [
      "-v",
      "error",
      "-show_entries",
      "format=duration,size,format_name,bit_rate:stream=index,codec_type,codec_name,width,height,avg_frame_rate,sample_rate,channels,channel_layout,bit_rate",
      "-of",
      "json",
      file,
    ]);
    if (probe.code !== 0) {
      throw new MediaHostError(
        ErrorCode.RenderFailed,
        `ffprobe failed (${this.ffprobe()}): ${tail(probe.stderr, 2000)}. Install the video engine in Framekit → Settings → Components.`,
        { stderrTail: tail(probe.stderr) },
      );
    }
    let parsed: {
      format?: {
        duration?: string;
        size?: string;
        format_name?: string;
        bit_rate?: string;
      };
      streams?: Array<Record<string, unknown>>;
    };
    try {
      parsed = JSON.parse(probe.stdout) as typeof parsed;
    } catch (error) {
      throw new MediaHostError(
        ErrorCode.RenderFailed,
        `ffprobe returned invalid JSON: ${String(error)}`,
      );
    }
    const streams = parsed.streams ?? [];
    const video = streams.find((stream) => stream.codec_type === "video");
    const audio = streams.find((stream) => stream.codec_type === "audio");
    const sampleRate = Number(audio?.sample_rate ?? 0);
    const channels = Number(audio?.channels ?? 0);
    const audioBitRate = Number(audio?.bit_rate ?? 0);
    const formatBitRate = Number(parsed.format?.bit_rate ?? 0);
    let fps = 0;
    if (video && typeof video.avg_frame_rate === "string") {
      const [num, den] = video.avg_frame_rate.split("/").map(Number);
      if (Number.isFinite(num) && Number.isFinite(den) && den > 0)
        fps = num / den;
    }
    const bytesRaw = parsed.format?.size ?? statSync(file).size;
    const duration = Number(parsed.format?.duration ?? 0);
    return {
      duration: Number.isFinite(duration) ? duration : 0,
      bytes: Number(bytesRaw),
      width: typeof video?.width === "number" ? (video.width as number) : 0,
      height: typeof video?.height === "number" ? (video.height as number) : 0,
      fps: Math.round(fps * 1000) / 1000,
      codec:
        typeof video?.codec_name === "string"
          ? (video.codec_name as string)
          : "",
      hasAudio: Boolean(audio),
      hasVideo: Boolean(video),
      streams,
      formatName:
        typeof parsed.format?.format_name === "string"
          ? parsed.format.format_name
          : "",
      bitRate:
        Number.isFinite(audioBitRate) && audioBitRate > 0
          ? audioBitRate
          : Number.isFinite(formatBitRate) && formatBitRate > 0
            ? formatBitRate
            : 0,
      audioSampleRate: Number.isFinite(sampleRate) ? sampleRate : 0,
      audioChannels: Number.isFinite(channels) ? channels : 0,
      audioCodec: typeof audio?.codec_name === "string" ? audio.codec_name : "",
    };
  }

  async handle(method: string, rawParams: unknown): Promise<unknown> {
    const params = parseRpcParams(rawParams);
    switch (method) {
      case "initialize": {
        this.setConfig(params);
        return {
          protocolVersion: BRIDGE_PROTOCOL_VERSION,
          runtimeName: "@framekit/runtime",
          mediaHostVersion: "0.1.0",
          hyperframesVersion: "0.10.63",
          ffmpegPath: this.config.ffmpegPath ?? null,
          ffprobePath: this.config.ffprobePath ?? null,
          chromePath: this.config.chromePath ?? null,
        };
      }
      case "project.lint": {
        const projectDir = requireString(params, "projectDir");
        const lint = await this.runHyperframes(["lint", projectDir, "--json"], {
          allowExit: [0, 1],
        });
        try {
          const parsed = JSON.parse(lint.stdout.trim()) as Record<
            string,
            unknown
          >;
          return {
            ok: parsed.ok === true && Number(parsed.errorCount ?? 0) === 0,
            errorCount: parsed.errorCount ?? 0,
            warningCount: parsed.warningCount ?? 0,
            infoCount: parsed.infoCount ?? 0,
            findings: parsed.findings ?? [],
            filesScanned: parsed.filesScanned ?? 0,
            raw: parsed,
          };
        } catch (error) {
          throw new MediaHostError(
            ErrorCode.RenderFailed,
            `could not parse lint output: ${String(error)}`,
            { stdoutTail: tail(lint.stdout), stderrTail: tail(lint.stderr) },
          );
        }
      }
      case "project.check": {
        const projectDir = requireString(params, "projectDir");
        const check = await this.runHyperframes(
          ["check", projectDir, "--json"],
          { allowExit: [0, 1] },
        );
        try {
          const parsed = JSON.parse(check.stdout.trim()) as Record<
            string,
            unknown
          >;
          return {
            ok: parsed.ok === true && Number(parsed.errorCount ?? 0) === 0,
            errorCount: parsed.errorCount ?? 0,
            warningCount: parsed.warningCount ?? 0,
            infoCount: parsed.infoCount ?? 0,
            findings: parsed.findings ?? [],
            raw: parsed,
          };
        } catch (error) {
          throw new MediaHostError(
            ErrorCode.RenderFailed,
            `could not parse check output: ${String(error)}`,
            { stdoutTail: tail(check.stdout), stderrTail: tail(check.stderr) },
          );
        }
      }
      case "look": {
        const projectDir = requireString(params, "projectDir");
        const outDir = requireString(params, "outDir");
        const times = Array.isArray(params.times)
          ? params.times.filter(
              (value): value is number => typeof value === "number",
            )
          : [];
        if (times.length === 0) {
          throw new MediaHostError(
            ErrorCode.InvalidParams,
            "times must be a non-empty number array",
          );
        }
        mkdirSync(outDir, { recursive: true });
        const args = [
          "snapshot",
          projectDir,
          "--at",
          times.join(","),
          "--no-end",
          "--output",
          outDir,
          "--json",
          "--no-browser-gpu",
        ];
        const run = await this.runHyperframes(args);
        try {
          const parsed = JSON.parse(run.stdout.trim()) as Record<
            string,
            unknown
          >;
          return {
            ok: parsed.ok !== false,
            outputDir: parsed.outputDir ?? outDir,
            frames: parsed.frames ?? [],
            contactSheets: parsed.contactSheets ?? [],
            raw: parsed,
          };
        } catch (error) {
          throw new MediaHostError(
            ErrorCode.RenderFailed,
            `could not parse snapshot output: ${String(error)}`,
            { stdoutTail: tail(run.stdout), stderrTail: tail(run.stderr) },
          );
        }
      }
      case "live.open": {
        const projectDir = requireString(params, "projectDir");
        const width = Math.round(requireNumber(params, "width"));
        const height = Math.round(requireNumber(params, "height"));
        const compositionWidth =
          typeof params.compositionWidth === "number" &&
          Number.isFinite(params.compositionWidth)
            ? Math.round(params.compositionWidth)
            : undefined;
        const compositionHeight =
          typeof params.compositionHeight === "number" &&
          Number.isFinite(params.compositionHeight)
            ? Math.round(params.compositionHeight)
            : undefined;
        const chromePath =
          optionalString(params, "chromePath") ?? this.config.chromePath;
        if (!chromePath) {
          throw new MediaHostError(
            ErrorCode.ComponentMissing,
            "Chrome headless shell is not installed",
            {
              hint: "Install the video engine in Framekit → Settings → Components.",
            },
          );
        }
        const sessionId = `live-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`;
        const duration =
          typeof params.duration === "number" &&
          Number.isFinite(params.duration)
            ? params.duration
            : 0;
        const fps =
          typeof params.fps === "number" && Number.isFinite(params.fps)
            ? params.fps
            : 30;
        const quality =
          typeof params.quality === "number" && Number.isFinite(params.quality)
            ? Math.max(30, Math.min(95, Math.round(params.quality)))
            : undefined;
        const frameDir = this.liveFrameDir(sessionId);
        return this.enqueueLive(async () => {
          await this.live.close();
          try {
            const info: LiveOpenInfo = await this.live.open({
              chromePath,
              projectDir,
              width,
              height,
              compositionWidth,
              compositionHeight,
              fps,
              duration,
              frameDir,
              quality,
              runtimeScript: this.runtimeScriptPath(),
            });
            return { ok: true, ...info, sessionId };
          } catch (error) {
            if (error instanceof LivePreviewError) {
              const code =
                error.code === "component_missing"
                  ? ErrorCode.ComponentMissing
                  : error.code === "invalid_project"
                    ? ErrorCode.InvalidProject
                    : ErrorCode.RenderFailed;
              throw new MediaHostError(code, error.message, {
                liveCode: error.code,
              });
            }
            throw new MediaHostError(
              ErrorCode.RenderFailed,
              error instanceof Error ? error.message : String(error),
            );
          }
        });
      }
      case "live.seek": {
        const time = requireNumber(params, "time");
        try {
          const frame: LiveFrameInfo = await this.enqueueLive(() =>
            this.live.seek(time),
          );
          return { ok: true, ...frame };
        } catch (error) {
          if (error instanceof LivePreviewError) {
            throw new MediaHostError(
              error.code === "not_open"
                ? ErrorCode.InvalidRequest
                : ErrorCode.RenderFailed,
              error.message,
              { liveCode: error.code },
            );
          }
          throw new MediaHostError(
            ErrorCode.RenderFailed,
            error instanceof Error ? error.message : String(error),
          );
        }
      }
      case "live.close": {
        await this.closeLive();
        return { ok: true };
      }
      case "preview.render":
      case "export.render": {
        const isPreview = method === "preview.render";
        const projectDir = requireString(params, "projectDir");
        const fps = requireNumber(params, "fps");
        const quality = isPreview
          ? "draft"
          : (optionalString(params, "quality") ?? "looks");
        if (!["draft", "looks", "delivery"].includes(quality)) {
          throw new MediaHostError(
            ErrorCode.InvalidParams,
            `invalid quality: ${quality}`,
          );
        }
        const jobId =
          optionalString(params, "jobId") ??
          `job-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;
        const explicitOutput = optionalString(params, "outputPath");
        const outputPath =
          explicitOutput ??
          join(projectDir, ".framekit", "cache", `render-${jobId}.mp4`);
        mkdirSync(dirname(outputPath), { recursive: true });
        const tempOutput = isPreview
          ? outputPath
          : `${outputPath}.part-${jobId}.mp4`;
        const tempFiles = isPreview ? [tempOutput] : [tempOutput];
        if (!isPreview) rmSync(tempOutput, { force: true });
        const workers = isPreview ? 1 : 1;
        const args = [
          "render",
          projectDir,
          "--output",
          tempOutput,
          "--fps",
          String(Math.round(fps)),
          "--quality",
          quality,
          "--format",
          "mp4",
          "--workers",
          String(workers),
          "--no-wait",
        ];
        try {
          const run = await this.runHyperframes(args, {
            jobId,
            tempFiles,
            onProgress: (event) => {
              this.emitNotification("render.progress", event);
            },
          });
          if (!existsSync(tempOutput) || statSync(tempOutput).size === 0) {
            throw new MediaHostError(
              ErrorCode.RenderFailed,
              "HyperFrames finished without producing a video file",
              { stderrTail: tail(run.stderr), stdoutTail: tail(run.stdout) },
            );
          }
          if (!isPreview) {
            renameSync(tempOutput, outputPath);
          }
          const probe = await this.probeMedia(outputPath);
          this.emitNotification("render.progress", {
            jobId,
            phase: "complete",
            code: "complete",
            pct: 100,
          });
          return {
            jobId,
            kind: isPreview ? "preview" : "export",
            outputPath,
            bytes: statSync(outputPath).size,
            durationSeconds: probe.duration,
            width: probe.width,
            height: probe.height,
            fps: probe.fps > 0 ? probe.fps : Math.round(fps),
            codec: probe.codec,
            hasAudio: probe.hasAudio,
            elapsedMs: 0,
            quality,
          };
        } catch (error) {
          if (isPreview) {
            try {
              rmSync(tempOutput, { force: true });
            } catch {
              // ignore
            }
          } else {
            try {
              rmSync(tempOutput, { force: true });
              rmSync(outputPath, { force: true });
            } catch {
              // ignore
            }
          }
          throw error;
        }
      }
      case "render.cancel": {
        const jobId = requireString(params, "jobId");
        const job = this.active.get(jobId);
        if (!job) return { cancelled: false, jobId };
        this.killJob(job);
        return { cancelled: true, jobId };
      }
      case "audio.probe": {
        const file = requireString(params, "file");
        const probe = await this.probeMedia(file);
        return {
          duration: probe.duration,
          bytes: probe.bytes,
          hasAudio: probe.hasAudio,
          hasVideo: probe.hasVideo,
          streams: probe.streams,
          formatName: probe.formatName,
          codecName: probe.audioCodec || probe.codec,
          sampleRate: probe.audioSampleRate,
          channels: probe.audioChannels,
          bitRate: probe.bitRate,
        };
      }
      case "audio.waveform": {
        const file = requireString(params, "file");
        const binsCount = Math.max(
          16,
          Math.min(1024, Math.round(requireNumberOr(params, "bins", 256))),
        );
        const cacheDir = optionalString(params, "cacheDir");
        expectFile(file);
        const hash = sha256File(file);
        const cachePath = cacheDir
          ? join(cacheDir, "waveforms", `${hash}-${binsCount}.json`)
          : undefined;
        if (cachePath && existsSync(cachePath)) {
          try {
            const cached = JSON.parse(readFileSync(cachePath, "utf8")) as {
              duration?: number;
              bins?: number[];
              sampleRate?: number;
            };
            if (
              Array.isArray(cached.bins) &&
              cached.bins.length === binsCount
            ) {
              return {
                duration: cached.duration ?? 0,
                sampleRate: cached.sampleRate ?? 8000,
                bins: cached.bins,
                cachedPath: cachePath,
              };
            }
          } catch {
            // corrupt cache: recompute
          }
        }
        const sampleRate = 8000;
        this.checkExecutable(this.ffmpeg(), "FFmpeg");
        const decode = await this.runBuffer(
          this.ffmpeg(),
          [
            "-v",
            "error",
            "-i",
            file,
            "-f",
            "s16le",
            "-ac",
            "1",
            "-ar",
            String(sampleRate),
            "-",
          ],
          { maxBuffer: 64 * 1024 * 1024 },
        );
        if (decode.code !== 0) {
          throw new MediaHostError(
            ErrorCode.RenderFailed,
            `ffmpeg waveform decode failed: ${tail(decode.stderr, 1000)}`,
            { stderrTail: tail(decode.stderr) },
          );
        }
        const pcm = decode.stdout;
        const samples = Math.floor(pcm.length / 2);
        const bins = new Array<number>(binsCount).fill(0);
        if (samples > 0) {
          for (let i = 0; i < samples; i += 1) {
            const value = Math.abs(pcm.readInt16LE(i * 2)) / 32768;
            const bin = Math.min(
              binsCount - 1,
              Math.floor((i / samples) * binsCount),
            );
            if (value > bins[bin]) bins[bin] = value;
          }
        }
        const result = {
          duration: samples / sampleRate,
          sampleRate,
          bins,
          cachedPath: cachePath ?? null,
        };
        if (cachePath) {
          mkdirSync(dirname(cachePath), { recursive: true });
          const temp = `${cachePath}.tmp-${process.pid}`;
          writeFileSync(temp, JSON.stringify(result));
          renameSync(temp, cachePath);
        }
        return result;
      }
      default:
        throw new MediaHostError(
          ErrorCode.MethodNotFound,
          `unknown method: ${method}`,
        );
    }
  }

  async shutdown(): Promise<void> {
    await this.closeLive();
    for (const job of [...this.active.values()]) this.killJob(job);
  }
}

function requireNumberOr(
  params: Record<string, unknown>,
  key: string,
  fallback: number,
): number {
  const value = params[key];
  return typeof value === "number" && Number.isFinite(value) ? value : fallback;
}

function expectFile(file: string): void {
  if (!existsSync(file) || !statSync(file).isFile()) {
    throw new MediaHostError(
      ErrorCode.InvalidParams,
      `file not found: ${file}`,
    );
  }
}

function sha256File(file: string): string {
  const hash = createHash("sha256");
  hash.update(readFileSync(file));
  return hash.digest("hex");
}

export function startMediaHost(): void {
  const host = new MediaHost((message) => {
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
  process.stdin.on("end", () => {
    void host.shutdown().finally(() => process.exit(0));
  });
  process.on("exit", () => {
    // Last-resort cleanup for a live Chrome child on unexpected exit.
    void host.shutdown();
  });
}

async function handleLine(host: MediaHost, line: string): Promise<void> {
  let parsed: RpcMessage;
  try {
    parsed = decodeLine(line);
  } catch (error) {
    process.stdout.write(
      encodeLine(
        encodeError(0, new MediaHostError(ErrorCode.ParseError, String(error))),
      ),
    );
    return;
  }
  if (!("id" in parsed) || !("method" in parsed)) {
    process.stdout.write(
      encodeLine(
        encodeError(
          0,
          new MediaHostError(ErrorCode.InvalidRequest, "expected request"),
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
  startMediaHost();
}
