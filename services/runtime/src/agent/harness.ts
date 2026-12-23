// Data-driven harness registry: launch commands, bundled adapter entries, version gates,
// install/update/sign-in guidance. Add future harnesses here (ACP registry can feed this later).

import { existsSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import type { HarnessId } from "./types.ts";

const runtimeRoot = resolve(dirname(fileURLToPath(import.meta.url)), "../..");

export interface HarnessDefinition {
  id: HarnessId;
  name: string;
  description: string;
  /** User-installed executable name (searched on PATH and common install folders). */
  executable: string;
  versionArgs: string[];
  minimumVersion: string;
  testedVersion: string;
  installCommand: string;
  updateCommand: string;
  signInCommand: string | null;
  /** Native ACP launch uses the detected executable + these args. */
  nativeArgs?: string[];
  /** Adapter launch runs `node <adapterEntry>` and injects an env var with the harness path. */
  adapterPackage?: string;
  adapterEnvVar?: string;
  /** When true Framekit opens Terminal with the sign-in command; false shows guidance only. */
  terminalSignIn: boolean;
  docsUrl: string;
}

export const HARNESSES: Record<HarnessId, HarnessDefinition> = {
  opencode: {
    id: "opencode",
    name: "OpenCode",
    description:
      "Native ACP harness. Uses the OpenCode account already signed in on this device.",
    executable: "opencode",
    versionArgs: ["--version"],
    minimumVersion: "2.6.7",
    testedVersion: "2.6.7",
    installCommand: "curl -fsSL https://opencode.ai/install | bash",
    updateCommand: "opencode upgrade",
    signInCommand: "opencode auth login",
    nativeArgs: ["acp"],
    terminalSignIn: true,
    docsUrl: "https://opencode.ai/docs/acp/",
  },
  claude: {
    id: "claude",
    name: "Claude Code",
    description: "Claude Code through the bundled official ACP adapter.",
    executable: "claude",
    versionArgs: ["--version"],
    minimumVersion: "2.1.308",
    testedVersion: "2.1.308",
    installCommand: "npm install -g @anthropic-ai/claude-code",
    updateCommand: "claude update",
    signInCommand: "claude auth login",
    adapterPackage: "@agentclientprotocol/claude-agent-acp",
    adapterEnvVar: "CLAUDE_CODE_EXECUTABLE",
    terminalSignIn: true,
    docsUrl: "https://docs.anthropic.com/en/docs/claude-code",
  },
  antigravity: {
    id: "antigravity",
    name: "Google Antigravity",
    description: "Native ACP CLI from the installed Antigravity toolchain.",
    executable: "agy",
    versionArgs: ["--version"],
    minimumVersion: "1.5.1",
    testedVersion: "1.5.1",
    installCommand: "See the Antigravity CLI documentation",
    updateCommand: "Update Antigravity CLI to 1.5.1 or newer",
    signInCommand: "agy acp --login",
    nativeArgs: ["acp"],
    terminalSignIn: true,
    docsUrl: "https://antigravity.google/docs",
  },
  codex: {
    id: "codex",
    name: "Codex",
    description:
      "Codex through the bundled official ACP adapter. Sign in from the Codex app or CLI.",
    executable: "codex",
    versionArgs: ["--version"],
    minimumVersion: "0.132.0",
    testedVersion: "0.132.0",
    installCommand: "npm install -g @openai/codex",
    updateCommand: "npm install -g @openai/codex@latest",
    signInCommand: "codex login",
    adapterPackage: "@agentclientprotocol/codex-acp",
    adapterEnvVar: "CODEX_PATH",
    terminalSignIn: false,
    docsUrl: "https://developers.openai.com/codex/cli/",
  },
};

export const HARNESS_IDS: HarnessId[] = [
  "opencode",
  "claude",
  "antigravity",
  "codex",
];

export function isHarnessId(value: string): value is HarnessId {
  return (HARNESS_IDS as string[]).includes(value);
}

export interface ParsedVersion {
  major: number;
  minor: number;
  patch: number;
  raw: string;
}

/** Parses the first semver-looking token in version output (`v2.6.7`, `2.0.32 (Claude Code)`). */
export function parseVersion(output: string): ParsedVersion | null {
  const match = output.match(/(?:^|[^\w.])v?(\d+)\.(\d+)\.(\d+)/);
  if (!match) return null;
  return {
    major: Number(match[1]),
    minor: Number(match[2]),
    patch: Number(match[3]),
    raw: `${match[1]}.${match[2]}.${match[3]}`,
  };
}

export function compareVersions(
  left: ParsedVersion,
  right: ParsedVersion,
): number {
  if (left.major !== right.major) return left.major - right.major;
  if (left.minor !== right.minor) return left.minor - right.minor;
  return left.patch - right.patch;
}

export function versionAtLeast(output: string, minimum: string): boolean {
  const actual = parseVersion(output);
  const required = parseVersion(minimum);
  if (!actual || !required) return false;
  return compareVersions(actual, required) >= 0;
}

export function adapterEntryPath(def: HarnessDefinition): string | null {
  if (!def.adapterPackage) return null;
  const candidates = [
    join(runtimeRoot, "node_modules", def.adapterPackage, "dist", "index.js"),
    join(runtimeRoot, "node_modules", def.adapterPackage, "dist", "index.mjs"),
  ];
  for (const candidate of candidates) {
    if (existsSync(candidate)) return candidate;
  }
  return candidates[0];
}

export interface SpawnPlan {
  command: string;
  args: string[];
  env: Record<string, string>;
  displayCommand: string;
  mode: "native" | "adapter";
}

export function buildSpawnPlan(
  def: HarnessDefinition,
  detectedPath: string,
  adapterEntries?: Partial<Record<HarnessId, string>>,
): SpawnPlan {
  if (def.adapterPackage) {
    const adapterPath = adapterEntries?.[def.id] ?? adapterEntryPath(def);
    if (!adapterPath) {
      throw new Error(`adapter entry missing for ${def.id}`);
    }
    const env: Record<string, string> = {};
    if (def.adapterEnvVar) env[def.adapterEnvVar] = detectedPath;
    return {
      command: process.execPath,
      args: [adapterPath],
      env,
      displayCommand: `${def.adapterEnvVar ?? "HARNESS"}=${detectedPath} node ${adapterPath}`,
      mode: "adapter",
    };
  }
  const args = def.nativeArgs ?? ["acp"];
  return {
    command: detectedPath,
    args,
    env: {},
    displayCommand: [detectedPath, ...args].join(" "),
    mode: "native",
  };
}

export function signInPlan(def: HarnessDefinition): {
  argv: string[];
  env: Record<string, string>;
  displayCommand: string;
  runInTerminal: boolean;
} {
  const argv = (def.signInCommand ?? "").split(/\s+/).filter(Boolean);
  return {
    argv,
    env: {},
    displayCommand: def.signInCommand ?? "",
    runInTerminal: def.terminalSignIn,
  };
}

export function harnessRuntimeRoot(): string {
  return runtimeRoot;
}
