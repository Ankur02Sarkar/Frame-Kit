// `framekit audio add` — import a local audio file into a project and add it at a timeline time.

import { existsSync } from "node:fs";
import { resolve } from "node:path";

import type { AddMusicResult, AudioProbe } from "../audio/audio.ts";
import {
  addMusicToProject,
  ProbeUnavailableError,
  probeAudio,
} from "../audio/audio.ts";
import { resolveManagedComponents } from "../media/hyperframes.ts";
import { missingComponent, rejected } from "./errors.ts";
import { findProjectDir, resolveDataDir } from "./paths.ts";

interface AudioParsedArgs {
  positional: string[];
  json: boolean;
  project: string | null;
  flags: Map<string, string | true>;
}

function parseNumberFlag(
  flags: Map<string, string | true>,
  name: string,
): number | undefined {
  const raw = flags.get(name);
  if (raw === undefined) return undefined;
  if (raw === true) throw rejected(`--${name} needs a value`);
  const value = Number(raw);
  if (!Number.isFinite(value)) {
    throw rejected(`--${name} must be a number (got ${raw})`);
  }
  return value;
}

export async function commandAudio(parsed: AudioParsedArgs): Promise<number> {
  const sub = parsed.positional[0];
  if (sub !== "add") {
    throw rejected(
      `unknown audio command: ${sub ?? ""}`,
      "Try `framekit audio add --file <path> [--start <s>] [--duration <s>] [--volume 0-1] [--name <label>] [--json] [--project <dir>]`.",
    );
  }
  const fileFlag = parsed.flags.get("file");
  if (typeof fileFlag !== "string" || !fileFlag.trim()) {
    throw rejected("framekit audio add needs --file <path>");
  }
  const source = resolve(dirnameOfCwd(), fileFlag);
  if (!existsSync(source)) {
    throw rejected(`audio file not found: ${source}`);
  }
  const projectStart = parsed.project ? resolve(parsed.project) : process.cwd();
  const projectDir = findProjectDir(projectStart);
  if (!projectDir) {
    throw rejected(
      "no Framekit project found — run inside a project or pass --project <dir>",
    );
  }
  const start = parseNumberFlag(parsed.flags, "start") ?? 0;
  if (start < 0) throw rejected("--start must be zero or greater");
  const duration = parseNumberFlag(parsed.flags, "duration");
  if (duration !== undefined && duration < 0.1)
    throw rejected("--duration must be at least 0.1 seconds");
  const volume = parseNumberFlag(parsed.flags, "volume") ?? 1;
  if (volume < 0 || volume > 1)
    throw rejected("--volume must be between 0 and 1");
  const nameFlag = parsed.flags.get("name");
  if (nameFlag === true) throw rejected("--name needs a label");
  const name = typeof nameFlag === "string" ? nameFlag : undefined;

  const dataDir = resolveDataDir();
  const components = resolveManagedComponents(dataDir);
  if (!components.ffprobePath) {
    throw missingComponent(
      "FFmpeg/FFprobe are not installed in Framekit's video engine",
      "Install the video engine in Framekit → Settings → Components, then retry.",
    );
  }
  let probe: AudioProbe;
  try {
    probe = probeAudio(components.ffprobePath, source);
  } catch (error) {
    if (error instanceof ProbeUnavailableError) {
      throw missingComponent(
        error.message,
        "Install the video engine in Framekit → Settings → Components.",
      );
    }
    throw rejected(error instanceof Error ? error.message : String(error));
  }
  if (!probe.hasAudio || !(probe.duration > 0)) {
    throw rejected("file has no readable audio stream");
  }
  let result: AddMusicResult;
  try {
    result = addMusicToProject(projectDir, source, probe, {
      name,
      start,
      duration,
      volume,
    });
  } catch (error) {
    throw rejected(error instanceof Error ? error.message : String(error));
  }
  const payload = {
    ok: true,
    ...result,
  };
  if (parsed.json) {
    process.stdout.write(`${JSON.stringify(payload, null, 2)}\n`);
  } else {
    process.stdout.write(
      `Added ${result.title} (${result.file}) at ${result.start.toFixed(2)} s · clip ${result.clipId} · lane ${result.trackIndex} · volume ${Math.round(result.volume * 100)}%\n`,
    );
    if (result.extendedDuration !== null)
      process.stdout.write(
        `Project duration extended to ${result.extendedDuration} s\n`,
      );
  }
  return 0;
}

function dirnameOfCwd(): string {
  return process.cwd();
}
