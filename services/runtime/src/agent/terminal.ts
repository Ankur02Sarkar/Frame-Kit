// Opens the harness's own sign-in command in the system Terminal. Framekit never sees or
// stores credentials: it writes a small user-only launcher script (argv array, no shell
// interpolation of untrusted input) and asks the platform terminal to run it.

import { spawnSync } from "node:child_process";
import { chmodSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";

import type { HarnessId } from "./types.ts";

function shQuote(value: string): string {
  return `'${value.replace(/'/g, `'\\''`)}'`;
}

export interface TerminalLaunchPlan {
  argv: string[];
  env: Record<string, string>;
}

export interface TerminalLaunchResult {
  launched: boolean;
  scriptPath: string;
  displayCommand: string;
  error: string | null;
}

export interface TerminalLaunchOptions {
  tmpDir: string;
  /** Test hook: executable called as `<opener> <scriptPath>` instead of the OS terminal. */
  opener?: string;
  platform?: NodeJS.Platform;
  harnessId?: HarnessId;
}

export function launcherScript(plan: TerminalLaunchPlan): string {
  const lines = [
    "#!/bin/sh",
    "# Framekit harness sign-in: runs the harness's own login command.",
    "set -e",
  ];
  for (const [key, value] of Object.entries(plan.env)) {
    if (!/^[A-Za-z_][A-Za-z0-9_]*$/.test(key)) continue;
    lines.push(`export ${key}=${shQuote(value)}`);
  }
  if (plan.argv.length === 0) {
    lines.push("exit 1");
  } else {
    lines.push(`exec ${plan.argv.map(shQuote).join(" ")}`);
  }
  return `${lines.join("\n")}\n`;
}

export function launchInTerminal(
  plan: TerminalLaunchPlan,
  options: TerminalLaunchOptions,
): TerminalLaunchResult {
  const platform = options.platform ?? process.platform;
  const displayCommand = plan.argv.join(" ");
  if (plan.argv.length === 0) {
    return {
      launched: false,
      scriptPath: "",
      displayCommand,
      error: "No sign-in command is defined for this harness.",
    };
  }
  mkdirSync(options.tmpDir, { recursive: true, mode: 0o700 });
  const suffix = `${options.harnessId ?? "harness"}-${Date.now()}`;
  const scriptPath = join(
    options.tmpDir,
    platform === "win32"
      ? `framekit-signin-${suffix}.cmd`
      : `framekit-signin-${suffix}.command`,
  );
  try {
    if (platform === "win32") {
      const lines = ["@echo off"];
      for (const [key, value] of Object.entries(plan.env)) {
        if (/^[A-Za-z_][A-Za-z0-9_]*$/.test(key)) {
          lines.push(`set "${key}=${value.replace(/"/g, '""')}"`);
        }
      }
      lines.push(
        plan.argv
          .map((part) =>
            /\s/.test(part) ? `"${part.replace(/"/g, '""')}"` : part,
          )
          .join(" "),
      );
      writeFileSync(scriptPath, `${lines.join("\r\n")}\r\n`);
    } else {
      writeFileSync(scriptPath, launcherScript(plan), { mode: 0o700 });
      chmodSync(scriptPath, 0o700);
    }
  } catch (error) {
    return {
      launched: false,
      scriptPath,
      displayCommand,
      error: `Could not write sign-in launcher: ${error instanceof Error ? error.message : String(error)}`,
    };
  }

  let command: string;
  let args: string[];
  if (options.opener) {
    command = options.opener;
    args = [scriptPath];
  } else if (platform === "darwin") {
    command = "/usr/bin/open";
    args = ["-a", "Terminal", scriptPath];
  } else if (platform === "win32") {
    command = process.env.ComSpec ?? "cmd.exe";
    args = ["/d", "/s", "/c", `start "" "${scriptPath}"`];
  } else {
    command = process.env.TERMINAL ?? "x-terminal-emulator";
    args = ["-e", scriptPath];
  }
  const result = spawnSync(command, args, {
    encoding: "utf8",
    timeout: 5000,
    windowsHide: true,
    stdio: "ignore",
  });
  if (result.error || (result.status !== 0 && result.status !== null)) {
    return {
      launched: false,
      scriptPath,
      displayCommand,
      error: `Could not open Terminal: ${
        result.error?.message ?? `opener exited ${result.status}`
      }`,
    };
  }
  return { launched: true, scriptPath, displayCommand, error: null };
}

export function cleanupLauncher(scriptPath: string | undefined): void {
  if (!scriptPath) return;
  try {
    rmSync(scriptPath, { force: true });
  } catch {
    // Best effort cleanup.
  }
}
