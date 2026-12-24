// Session PATH tarball and project-level node_modules/.bin/hyperframes shims so agents can run
// `framekit …` and `npx hyperframes …` fully offline.

import { randomUUID } from "node:crypto";
import {
  chmodSync,
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const runtimeRoot = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
const MARKER = "# framekit-managed-shim";

function shellQuote(value: string): string {
  return `'${value.replaceAll("'", "'\\''")}'`;
}

function cmdQuote(value: string): string {
  return `"${value.replaceAll('"', '""')}"`;
}

export function sessionBinRoot(dataDir: string): string {
  return join(dataDir, "runtime", "session-bin");
}

export interface SessionShims {
  binDir: string;
  cleanup: () => void;
}

/** Creates a per-session bin dir containing `framekit` and `hyperframes` wrappers. */
export function createSessionShims(dataDir: string): SessionShims {
  const binDir = join(sessionBinRoot(dataDir), randomUUID());
  mkdirSync(binDir, { recursive: true, mode: 0o700 });
  const cli = join(runtimeRoot, "bin", "framekit.mjs");
  const node = process.execPath;
  const posix = (args: string) =>
    `#!/bin/sh\n${MARKER}\nexec ${shellQuote(node)} ${shellQuote(cli)}${args ? ` ${args}` : ""} "$@"\n`;
  const write = (name: string, args: string) => {
    const path = join(binDir, name);
    writeFileSync(path, posix(args));
    try {
      chmodSync(path, 0o755);
    } catch {
      // best effort on platforms without chmod
    }
    writeFileSync(
      join(binDir, `${name}.cmd`),
      `@echo off\r\nrem ${MARKER}\r\n${cmdQuote(node)} ${cmdQuote(cli)}${args ? ` ${args}` : ""} %*\r\n`,
    );
  };
  write("framekit", "");
  write("hyperframes", "hf");
  return {
    binDir,
    cleanup: () => {
      try {
        rmSync(binDir, { recursive: true, force: true });
      } catch {
        // cleanup is best effort
      }
    },
  };
}

/** Removes stale session shim dirs at agent-host startup. */
export function cleanupSessionShims(dataDir: string): number {
  const root = sessionBinRoot(dataDir);
  if (!existsSync(root)) return 0;
  let removed = 0;
  for (const entry of readdirSync(root)) {
    try {
      rmSync(join(root, entry), { recursive: true, force: true });
      removed += 1;
    } catch {
      // ignore
    }
  }
  return removed;
}

/** Writes `<project>/node_modules/.bin/hyperframes` so `npx hyperframes` resolves locally. */
export function ensureProjectHyperframesShim(projectDir: string): {
  path: string;
  created: boolean;
  managed: boolean;
} {
  const binDir = join(projectDir, "node_modules", ".bin");
  mkdirSync(binDir, { recursive: true });
  const path = join(binDir, "hyperframes");
  const cli = join(runtimeRoot, "bin", "framekit.mjs");
  const node = process.execPath;
  const content = `#!/bin/sh\n${MARKER}\nexec ${shellQuote(node)} ${shellQuote(cli)} hf "$@"\n`;
  if (existsSync(path)) {
    const existing = readFileSync(path, "utf8");
    if (!existing.includes(MARKER)) {
      return { path, created: false, managed: false };
    }
    if (existing === content) {
      return { path, created: false, managed: true };
    }
  }
  writeFileSync(path, content);
  try {
    chmodSync(path, 0o755);
  } catch {
    // best effort
  }
  writeFileSync(
    join(binDir, "hyperframes.cmd"),
    `@echo off\r\nrem ${MARKER}\r\n${cmdQuote(node)} ${cmdQuote(cli)} hf %*\r\n`,
  );
  return { path, created: true, managed: true };
}

/** Environment additions for a harness session so its child tools find the bundled CLI. */
export function sessionEnv(options: {
  dataDir: string;
  resourcesDir?: string;
  projectDir: string;
  binDir: string;
}): Record<string, string> {
  const env: Record<string, string> = {
    FRAMEKIT_HOME: options.dataDir,
    FRAMEKIT_PROJECT_DIR: options.projectDir,
  };
  if (options.resourcesDir) {
    env.FRAMEKIT_APP_RESOURCES = options.resourcesDir;
  }
  const nodeDir = dirname(process.execPath);
  const delimiter = process.platform === "win32" ? ";" : ":";
  env.PATH = `${options.binDir}${delimiter}${nodeDir}${delimiter}${process.env.PATH ?? ""}`;
  return env;
}
