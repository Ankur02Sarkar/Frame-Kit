// `framekit tts` — local Kokoro synthesis for agents. Synthesizes only; agents insert the
// resulting WAV as a root-level HyperFrames <audio class="clip"> following the core skill.

import { spawn } from "node:child_process";
import {
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  statSync,
} from "node:fs";
import { basename, dirname, join, relative, resolve, sep } from "node:path";
import { createInterface } from "node:readline";
import { resolveKokoroComponent } from "../media/hyperframes.ts";
import {
  KOKORO_DEFAULT_VOICE,
  KOKORO_SAMPLE_RATE,
  KOKORO_SPEED_DEFAULT,
  KOKORO_SPEED_MAX,
  KOKORO_SPEED_MIN,
  loadCatalogFromResources,
  resolveVoice,
  type VoiceCatalog,
  type VoiceInfo,
  validIdsHint,
} from "../tts/catalog.ts";
import { validateScript } from "../tts/chunks.ts";
import { CliError, missingComponent, rejected } from "./errors.ts";
import {
  cliRuntimeRoot,
  findProjectDir,
  readProjectMeta,
  resolveAppResources,
  resolveDataDir,
} from "./paths.ts";

export interface TtsParsedArgs {
  positional: string[];
  json: boolean;
  project: string | null;
  flags: Map<string, string | true>;
}

interface SettingsFile {
  defaultVoice?: unknown;
  ttsSpeed?: unknown;
}

interface ProjectFile {
  defaultVoice?: unknown;
  slug?: unknown;
}

function readJson<T>(path: string): T | null {
  try {
    return JSON.parse(readFileSync(path, "utf8")) as T;
  } catch {
    return null;
  }
}

function readSettings(dataDir: string): SettingsFile {
  return readJson<SettingsFile>(join(dataDir, "settings.json")) ?? {};
}

function ttsHostEntry(): string {
  const configured = process.env.FRAMEKIT_TTS_HOST_ENTRY?.trim();
  if (configured) return configured;
  return join(cliRuntimeRoot(), "src", "tts-host.ts");
}

interface HostResponse {
  jsonrpc: "2.0";
  id?: number;
  method?: string;
  params?: Record<string, unknown>;
  result?: Record<string, unknown>;
  error?: { code: number; message: string; data?: unknown };
}

class TtsHostClient {
  private child: ReturnType<typeof spawn>;
  private nextId = 1;
  private pending = new Map<
    number,
    {
      resolve: (value: Record<string, unknown>) => void;
      reject: (error: Error) => void;
    }
  >();
  private progress: (params: Record<string, unknown>) => void;
  private stderr = "";
  private exited = false;

  constructor(progress: (params: Record<string, unknown>) => void) {
    this.progress = progress;
    this.child = spawn(process.execPath, [ttsHostEntry()], {
      cwd: cliRuntimeRoot(),
      env: process.env,
      stdio: ["pipe", "pipe", "pipe"],
      windowsHide: true,
    });
    const stdout = this.child.stdout;
    if (!stdout) {
      throw new Error("tts-host stdout is unavailable");
    }
    const reader = createInterface({ input: stdout });
    reader.on("line", (line) => {
      if (!line.trim()) return;
      let message: HostResponse;
      try {
        message = JSON.parse(line) as HostResponse;
      } catch {
        return;
      }
      if (message.method === "tts.progress" && message.params) {
        this.progress(message.params);
        return;
      }
      if (typeof message.id === "number") {
        const entry = this.pending.get(message.id);
        if (!entry) return;
        this.pending.delete(message.id);
        if (message.error) {
          const error = new Error(message.error.message) as Error & {
            code?: number;
          };
          error.code = message.error.code;
          entry.reject(error);
        } else {
          entry.resolve(message.result ?? {});
        }
      }
    });
    this.child.stderr?.setEncoding("utf8");
    this.child.stderr?.on("data", (chunk: string) => {
      this.stderr = `${this.stderr}${chunk}`.slice(-8000);
    });
    this.child.on("exit", (code, signal) => {
      this.exited = true;
      const error = new Error(
        `tts-host exited (${signal ?? code ?? "?"})${this.stderr ? `: ${this.stderr.trim().slice(-400)}` : ""}`,
      ) as Error & { code?: number };
      for (const entry of this.pending.values()) entry.reject(error);
      this.pending.clear();
    });
  }

  request(
    method: string,
    params: Record<string, unknown>,
    timeoutMs = 15 * 60_000,
  ): Promise<Record<string, unknown>> {
    if (this.exited) {
      return Promise.reject(new Error("tts-host is not running"));
    }
    const id = this.nextId;
    this.nextId += 1;
    return new Promise((resolvePromise, rejectPromise) => {
      const timer = setTimeout(() => {
        this.pending.delete(id);
        rejectPromise(new Error(`tts-host request ${method} timed out`));
      }, timeoutMs);
      this.pending.set(id, {
        resolve: (value) => {
          clearTimeout(timer);
          resolvePromise(value);
        },
        reject: (error) => {
          clearTimeout(timer);
          rejectPromise(error);
        },
      });
      this.child.stdin?.write(
        `${JSON.stringify({ jsonrpc: "2.0", id, method, params })}\n`,
      );
    });
  }

  notify(method: string, params: Record<string, unknown>): void {
    if (this.exited) return;
    this.child.stdin?.write(
      `${JSON.stringify({ jsonrpc: "2.0", method, params })}\n`,
    );
  }

  async close(): Promise<void> {
    try {
      await this.request("shutdown", {}, 2000);
    } catch {
      // ignore
    }
    this.child.stdin?.end();
    this.child.kill();
  }
}

function timestampUtc(): string {
  const now = new Date();
  const pad = (value: number) => String(value).padStart(2, "0");
  return `${now.getUTCFullYear()}${pad(now.getUTCMonth() + 1)}${pad(now.getUTCDate())}_${pad(now.getUTCHours())}${pad(now.getUTCMinutes())}${pad(now.getUTCSeconds())}`;
}

function slugFromText(text: string): string {
  const words = text
    .split(/[^A-Za-z0-9]+/)
    .filter(Boolean)
    .slice(0, 4)
    .map((word) => word.toLowerCase());
  let slug = "";
  for (const word of words) {
    slug += slug ? `-${word}` : word;
    if (slug.length >= 24) break;
  }
  slug = slug.slice(0, 24).replace(/^-+|-+$/g, "");
  return slug || "voiceover";
}

function uniqueVoiceOutput(projectDir: string, text: string): string {
  const slug = slugFromText(text);
  const base = `${slug}-${timestampUtc()}`;
  let candidate = join(projectDir, "assets", "voice", `${base}.wav`);
  let suffix = 1;
  while (existsSync(candidate)) {
    candidate = join(projectDir, "assets", "voice", `${base}_${suffix}.wav`);
    suffix += 1;
  }
  return candidate;
}

function toPosix(path: string): string {
  return path.split(sep).join("/");
}

function relPosix(from: string, to: string): string {
  return toPosix(relative(from, to));
}

function runCliTtsError(error: unknown): never {
  const code = (error as { code?: number } | null)?.code;
  const message = error instanceof Error ? error.message : String(error);
  if (code === -32011) {
    throw missingComponent(
      message,
      "Open Framekit → Voices and install Kokoro local TTS.",
    );
  }
  if (code === -32012) {
    throw new CliError("cancelled", "TTS synthesis was cancelled", 1);
  }
  if (code === -32602) {
    throw rejected(message);
  }
  if (code === -32601) {
    throw new CliError("tts_failed", message, 1);
  }
  throw new CliError("tts_failed", message, 1);
}

export async function commandTts(parsed: TtsParsedArgs): Promise<number> {
  const dataDir = resolveDataDir();
  const resources = resolveAppResources();
  const catalog = loadCatalogFromResources(resources);
  if (!catalog) {
    throw missingComponent(
      `Kokoro voice catalog is missing in ${resources}`,
      "Reinstall Framekit's runtime resources.",
    );
  }
  const settings = readSettings(dataDir);
  const projectDir = parsed.project
    ? (findProjectDir(resolve(parsed.project)) ??
      (existsSync(join(resolve(parsed.project), ".framekit", "project.json"))
        ? resolve(parsed.project)
        : null))
    : findProjectDir(process.cwd());
  const projectMeta = projectDir ? readProjectMeta(projectDir) : null;
  const projectFile = projectDir
    ? readJson<ProjectFile>(join(projectDir, ".framekit", "project.json"))
    : null;
  void projectMeta;
  const appDefault =
    typeof settings.defaultVoice === "string" &&
    catalog.voices.some((voice) => voice.id === settings.defaultVoice)
      ? settings.defaultVoice
      : KOKORO_DEFAULT_VOICE;
  const projectDefault =
    typeof projectFile?.defaultVoice === "string"
      ? projectFile.defaultVoice
      : undefined;
  const component = resolveKokoroComponent(dataDir);
  const installed = Boolean(component?.present);
  const defaultVoice = resolveVoice(catalog, null, projectDefault, appDefault);

  if (parsed.flags.has("list-voices")) {
    const payload = {
      ok: true,
      installed,
      defaultVoice,
      engine: catalog.engine,
      sampleRate: catalog.sampleRate,
      voices: catalog.voices.map((voice) => ({
        ...voice,
        installed: installed
          ? Boolean(component?.files.includes(voice.file))
          : false,
        isDefault: voice.id === defaultVoice,
      })),
    };
    if (parsed.json) {
      process.stdout.write(`${JSON.stringify(payload, null, 2)}\n`);
    } else {
      process.stdout.write(
        `Kokoro voices (#${catalog.voices.length}) · ${installed ? "installed" : "not installed"} · default ${defaultVoice}\n`,
      );
      for (const voice of payload.voices) {
        process.stdout.write(
          `  ${voice.id} — ${voice.name}, ${voice.languageLabel}, ${voice.gender} (grade ${voice.overallGrade})${voice.isDefault ? " · default" : ""}${voice.recommended ? " · recommended" : ""}\n`,
        );
      }
    }
    return 0;
  }

  // Validate text/speed/voice before spawning the host so validation errors are cheap.
  const textFile = parsed.flags.get("text-file");
  let text: string;
  if (typeof textFile === "string") {
    try {
      text = readFileSync(resolve(textFile), "utf8");
    } catch (error) {
      throw rejected(
        `could not read --text-file ${textFile}: ${error instanceof Error ? error.message : String(error)}`,
      );
    }
  } else {
    text = parsed.positional.join(" ");
  }
  try {
    text = validateScript(text);
  } catch (error) {
    throw rejected(error instanceof Error ? error.message : String(error));
  }

  const speedRaw = parsed.flags.get("speed");
  const speed =
    typeof speedRaw === "string"
      ? Number(speedRaw)
      : typeof settings.ttsSpeed === "number" &&
          Number.isFinite(settings.ttsSpeed)
        ? settings.ttsSpeed
        : KOKORO_SPEED_DEFAULT;
  if (
    !Number.isFinite(speed) ||
    speed < KOKORO_SPEED_MIN ||
    speed > KOKORO_SPEED_MAX
  ) {
    throw rejected(
      `--speed must be between ${KOKORO_SPEED_MIN} and ${KOKORO_SPEED_MAX} (got "${String(speedRaw ?? speed)}")`,
    );
  }
  const voiceFlag = parsed.flags.get("voice");
  const requestedVoice =
    typeof voiceFlag === "string" ? voiceFlag.trim() : "default";
  if (
    requestedVoice &&
    requestedVoice.toLowerCase() !== "default" &&
    !catalog.voices.some((voice) => voice.id === requestedVoice)
  ) {
    throw rejected(
      `unknown voice '${requestedVoice}'. ${validIdsHint(catalog)}`,
    );
  }
  const voice = resolveVoice(
    catalog,
    requestedVoice,
    projectDefault,
    appDefault,
  );

  if (!component?.present) {
    const detail = component?.missing.length
      ? `missing: ${component.missing.slice(0, 3).join(", ")}`
      : "not installed";
    throw missingComponent(
      `Kokoro local TTS is not ready (${detail})`,
      "Open Framekit → Voices and install Kokoro local TTS, then retry.",
    );
  }

  const outputFlag = parsed.flags.get("output");
  const outputPath =
    typeof outputFlag === "string"
      ? resolve(outputFlag)
      : projectDir
        ? uniqueVoiceOutput(projectDir, text)
        : null;
  if (!outputPath) {
    throw rejected(
      "framekit tts needs --output <file.wav> when run outside a project",
      "Run from a Framekit project folder, pass --project <dir>, or pass --output assets/voice/name.wav.",
    );
  }
  mkdirSync(dirname(outputPath), { recursive: true });

  const progress = (params: Record<string, unknown>) => {
    const phase = String(params.phase ?? "");
    const chunk = Number(params.chunk ?? 0);
    const total = Number(params.chunkTotal ?? 0);
    const pct = Number(params.pct ?? 0);
    const label =
      phase === "loading"
        ? "Loading Kokoro model…"
        : phase === "writing"
          ? "Writing WAV…"
          : `Synthesizing chunk ${chunk}/${total}`;
    process.stderr.write(`framekit tts: ${label} (${Math.round(pct)}%)\n`);
  };
  const client = new TtsHostClient(progress);
  let interrupted = false;
  const onSigint = () => {
    interrupted = true;
    client.notify("tts.cancel", {});
  };
  process.once("SIGINT", onSigint);
  try {
    await client.request("initialize", {
      dataDir,
      dir: component.dir,
      expectedFiles: component.files,
      catalog,
      defaultVoice,
      cacheDir: join(dataDir, "runtime", "tts-cache"),
    });
    const result = await client.request("tts.synthesize", {
      text,
      voice,
      speed,
      outputPath,
    });
    const durationSeconds =
      typeof result.durationSeconds === "number" ? result.durationSeconds : 0;
    const bytes = typeof result.bytes === "number" ? result.bytes : 0;

    // Sibling metadata when the output lives in the project's assets/voice folder.
    let metadataPath: string | null = null;
    const metadataFlag = parsed.flags.get("metadata");
    let metadataTarget: string | null =
      typeof metadataFlag === "string" ? resolve(metadataFlag) : null;
    let projectRelative: string | null = null;
    if (projectDir) {
      const rel = relPosix(projectDir, outputPath);
      if (rel.startsWith("assets/voice/") && rel.endsWith(".wav")) {
        projectRelative = rel;
        metadataTarget =
          metadataTarget ??
          join(
            projectDir,
            "assets",
            "voice",
            `${basename(outputPath, ".wav")}.json`,
          );
      }
    }
    if (metadataTarget) {
      const stem = basename(outputPath, ".wav");
      const record = {
        schemaVersion: 1,
        id: stem,
        clipId: null,
        file: projectRelative ?? outputPath,
        text,
        voice,
        speed,
        durationSeconds,
        startSeconds: 0,
        sampleRate: KOKORO_SAMPLE_RATE,
        channels: 1,
        bitsPerSample: 16,
        bytes,
        createdAt: new Date().toISOString(),
        source: "framekit tts",
      };
      mkdirSync(dirname(metadataTarget), { recursive: true });
      const { writeFileSync } = await import("node:fs");
      writeFileSync(metadataTarget, `${JSON.stringify(record, null, 2)}\n`);
      metadataPath = metadataTarget;
    }

    const payload = {
      ok: true,
      path: outputPath,
      voice,
      voiceName:
        typeof result.voiceName === "string" ? result.voiceName : undefined,
      speed,
      sampleRate: KOKORO_SAMPLE_RATE,
      channels: 1,
      bitsPerSample: 16,
      durationSeconds,
      samples: typeof result.samples === "number" ? result.samples : undefined,
      bytes,
      chunks: typeof result.chunks === "number" ? result.chunks : undefined,
      chars: text.length,
      elapsedMs:
        typeof result.elapsedMs === "number" ? result.elapsedMs : undefined,
      voiceover: false,
      metadataPath,
      projectDir,
    };
    if (parsed.json) {
      process.stdout.write(`${JSON.stringify(payload, null, 2)}\n`);
    } else {
      process.stdout.write(
        `Wrote ${outputPath} (${voice} · ${durationSeconds.toFixed(2)} s · ${KOKORO_SAMPLE_RATE} Hz mono PCM16 · ${bytes} bytes)\n`,
      );
      if (metadataPath) process.stdout.write(`Metadata: ${metadataPath}\n`);
      if (projectDir) {
        process.stdout.write(
          'Insert it as a root-level <audio class="clip"> element (see framekit/core) or in Framekit\'s workspace voiceover dialog.\n',
        );
      }
    }
    return interrupted ? 1 : 0;
  } catch (error) {
    runCliTtsError(error);
  } finally {
    process.removeListener("SIGINT", onSigint);
    await client.close();
  }
  return 0;
}

/** Used by tests to list voice ids from the bundled catalog. */
export function catalogVoiceIds(catalog: VoiceCatalog): string[] {
  return catalog.voices.map((voice: VoiceInfo) => voice.id);
}

/** Lists directories with WAV files (helper for tests verifying outputs). */
export function wavFilesIn(dir: string): string[] {
  if (!existsSync(dir)) return [];
  return readdirSync(dir)
    .filter((name) => name.endsWith(".wav"))
    .filter((name) => {
      try {
        return statSync(join(dir, name)).size > 44;
      } catch {
        return false;
      }
    })
    .sort();
}
