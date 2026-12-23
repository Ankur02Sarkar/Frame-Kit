// Harness discovery: GUI-safe PATH + common install folders, manual locate overrides and
// version probing with timeouts.

import { spawnSync } from "node:child_process";
import {
  accessSync,
  existsSync,
  constants as fsConstants,
  realpathSync,
  statSync,
} from "node:fs";
import { homedir } from "node:os";
import { delimiter, join, resolve } from "node:path";

import type { HarnessDefinition } from "./harness.ts";
import { type ParsedVersion, parseVersion } from "./harness.ts";
import type { DetectedHarness, HarnessId } from "./types.ts";

export interface VersionProbe {
  ok: boolean;
  output: string;
  version: ParsedVersion | null;
  error: string | null;
}

export function spawnSpec(
  command: string,
  args: string[],
): { command: string; args: string[]; shell: false } {
  if (process.platform === "win32" && /\.(cmd|bat)$/i.test(command)) {
    const comspec = process.env.ComSpec ?? "cmd.exe";
    const line = [command, ...args]
      .map((part) =>
        /\s/.test(part) ? `"${part.replace(/"/g, '\\"')}"` : part,
      )
      .join(" ");
    return { command: comspec, args: ["/d", "/s", "/c", line], shell: false };
  }
  return { command, args, shell: false };
}

export function runVersionCommand(
  command: string,
  args: string[],
  env?: Record<string, string>,
): {
  status: number | null;
  stdout: string;
  stderr: string;
  error: string | null;
} {
  const spec = spawnSpec(command, args);
  try {
    const result = spawnSync(spec.command, spec.args, {
      encoding: "utf8",
      timeout: 5000,
      windowsHide: true,
      env: { ...process.env, ...(env ?? {}) },
    });
    if (result.error) {
      return {
        status: result.status,
        stdout: result.stdout ?? "",
        stderr: result.stderr ?? "",
        error: result.error.message,
      };
    }
    return {
      status: result.status,
      stdout: result.stdout ?? "",
      stderr: result.stderr ?? "",
      error: null,
    };
  } catch (error) {
    return {
      status: null,
      stdout: "",
      stderr: "",
      error: error instanceof Error ? error.message : String(error),
    };
  }
}

export function probeVersion(
  path: string,
  args: string[],
  env?: Record<string, string>,
): VersionProbe {
  const run = runVersionCommand(path, args, env);
  const output = `${run.stdout}\n${run.stderr}`.trim();
  if (run.error || run.status !== 0) {
    return {
      ok: false,
      output,
      version: null,
      error:
        run.error ??
        `version command exited ${run.status ?? "without status"}${
          output ? `: ${output.slice(0, 200)}` : ""
        }`,
    };
  }
  const parsed = parseVersion(output);
  if (!parsed) {
    return {
      ok: false,
      output,
      version: null,
      error: `could not parse a version number from: ${output.slice(0, 200)}`,
    };
  }
  return { ok: true, output, version: parsed, error: null };
}

export function knownSearchDirs(
  platform: NodeJS.Platform = process.platform,
): string[] {
  const home = homedir();
  if (platform === "win32") {
    const appData = process.env.APPDATA ?? join(home, "AppData", "Roaming");
    const localAppData =
      process.env.LOCALAPPDATA ?? join(home, "AppData", "Local");
    return [
      join(home, ".opencode", "bin"),
      join(home, ".bun", "bin"),
      join(home, ".local", "bin"),
      join(appData, "npm"),
      join(localAppData, "Programs"),
      join(home, ".cargo", "bin"),
    ];
  }
  const dirs = [
    join(home, ".opencode", "bin"),
    join(home, ".local", "bin"),
    join(home, ".bun", "bin"),
    join(home, ".npm-global", "bin"),
    join(home, ".volta", "bin"),
    join(home, ".cargo", "bin"),
    "/opt/homebrew/bin",
    "/usr/local/bin",
    "/usr/bin",
  ];
  if (platform === "linux") {
    dirs.push(
      join(home, ".local", "share", "pnpm"),
      "/home/linuxbrew/.linuxbrew/bin",
    );
  }
  return dirs;
}

export function searchDirectories(): string[] {
  const seen = new Set<string>();
  const dirs: string[] = [];
  const add = (dir: string) => {
    const trimmed = dir.trim();
    if (!trimmed) return;
    const normalized = resolve(trimmed);
    if (seen.has(normalized)) return;
    seen.add(normalized);
    dirs.push(normalized);
  };
  for (const dir of (process.env.PATH ?? "").split(delimiter)) add(dir);
  for (const dir of knownSearchDirs()) add(dir);
  return dirs;
}

function candidateNames(executable: string): string[] {
  if (process.platform !== "win32") return [executable];
  return [
    `${executable}.exe`,
    `${executable}.cmd`,
    `${executable}.ps1`,
    executable,
  ];
}

function isExecutableFile(path: string): boolean {
  try {
    const stat = statSync(path);
    if (!stat.isFile()) return false;
    if (process.platform !== "win32") accessSync(path, fsConstants.X_OK);
    return true;
  } catch {
    return false;
  }
}

export function resolveExecutable(
  executable: string,
  searchedDirs: string[],
): string | null {
  for (const dir of searchedDirs) {
    for (const name of candidateNames(executable)) {
      const candidate = join(dir, name);
      if (isExecutableFile(candidate)) {
        try {
          return realpathSync(candidate);
        } catch {
          return candidate;
        }
      }
    }
  }
  return null;
}

export interface DetectOutcome {
  detected: DetectedHarness | null;
  searchedPaths: string[];
  error: string | null;
}

export function detectHarness(
  def: HarnessDefinition,
  overrides?: Partial<Record<HarnessId, string | null>>,
  dirs: string[] = searchDirectories(),
): DetectOutcome {
  const searchedPaths = [...dirs];
  const overrideRaw = overrides?.[def.id];
  if (overrideRaw?.trim()) {
    const overridePath = resolve(overrideRaw.trim());
    if (!isExecutableFile(overridePath)) {
      return {
        detected: null,
        searchedPaths: [...searchedPaths, overridePath],
        error: `Manual path is not an executable file: ${overridePath}`,
      };
    }
    const resolved = existsSync(overridePath)
      ? realpathSync(overridePath)
      : overridePath;
    const probe = probeVersion(resolved, def.versionArgs);
    if (!probe.ok || !probe.version) {
      return {
        detected: null,
        searchedPaths: [...searchedPaths, overridePath],
        error: probe.error ?? `Could not read version from ${resolved}`,
      };
    }
    return {
      detected: {
        harness: def.id,
        path: resolved,
        version: probe.version.raw,
        searchedPaths: [...searchedPaths, overridePath],
        fromOverride: true,
      },
      searchedPaths: [...searchedPaths, overridePath],
      error: null,
    };
  }

  const found = resolveExecutable(def.executable, dirs);
  if (!found) {
    return { detected: null, searchedPaths, error: null };
  }
  const probe = probeVersion(found, def.versionArgs);
  if (!probe.ok || !probe.version) {
    return {
      detected: null,
      searchedPaths,
      error: `Found ${found} but ${probe.error ?? "version check failed"}`,
    };
  }
  return {
    detected: {
      harness: def.id,
      path: found,
      version: probe.version.raw,
      searchedPaths,
      fromOverride: false,
    },
    searchedPaths,
    error: null,
  };
}
