// Read-only CLI view of the Framekit skills catalogue. Mirrors crates/framekit-core/src/skills.rs
// (layers, state file, dependency ordering, disabled skills hidden).

import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";

import { disabledSkill, notFound } from "./errors.ts";
import { resolveAppResources, resolveDataDir } from "./paths.ts";

export type SkillLayer = "bundled" | "user" | "project";

export interface SkillEntry {
  uid: string;
  owner: string;
  name: string;
  title: string;
  description: string;
  version: string | null;
  source: string;
  license: string | null;
  requires: string[];
  tags: string[];
  priority: number;
  tools: string[];
  locked: boolean;
  enabled: boolean;
  layer: SkillLayer;
  folder: string;
  files: number;
}

interface SkillMeta {
  id?: string;
  version?: string;
  title?: string;
  description?: string;
  source?: string;
  license?: string;
  requires?: string[];
  tags?: string[];
  priority?: number;
  defaultEnabled?: boolean;
  locked?: boolean;
  tools?: string[];
}

interface SkillsState {
  schemaVersion?: number;
  disabled?: string[];
}

const MAX_DEPTH = 4;

function frontMatter(text: string): { name: string; description: string } {
  const lines = text.split("\n");
  if (lines[0]?.trim() !== "---") return { name: "", description: "" };
  const fields = new Map<string, string>();
  let index = 1;
  for (; index < lines.length; index += 1) {
    const line = lines[index];
    if (line.trim() === "---") break;
    const trimmed = line.trim();
    if (!trimmed || trimmed.startsWith("#")) continue;
    const colon = line.indexOf(":");
    if (colon <= 0) continue;
    const key = line.slice(0, colon).trim();
    const value = line.slice(colon + 1).trim();
    if (value.startsWith(">") || value.startsWith("|")) {
      const parts: string[] = [];
      let cursor = index + 1;
      for (; cursor < lines.length; cursor += 1) {
        const next = lines[cursor];
        if (!next.trim()) {
          parts.push("");
          continue;
        }
        if (!/^\s/.test(next)) break;
        parts.push(next.trim());
      }
      index = cursor - 1;
      fields.set(
        key,
        value.startsWith("|") ? parts.join("\n") : parts.join(" "),
      );
      continue;
    }
    let unquoted = value;
    if (
      unquoted.length >= 2 &&
      unquoted.startsWith('"') &&
      unquoted.endsWith('"')
    ) {
      try {
        unquoted = JSON.parse(unquoted) as string;
      } catch {
        unquoted = unquoted.slice(1, -1);
      }
    } else if (
      unquoted.length >= 2 &&
      unquoted.startsWith("'") &&
      unquoted.endsWith("'")
    ) {
      unquoted = unquoted.slice(1, -1).replaceAll("''", "'");
    }
    fields.set(key, unquoted);
  }
  return {
    name: fields.get("name") ?? "",
    description: fields.get("description") ?? "",
  };
}

function walkFiles(root: string): string[] {
  const out: string[] = [];
  const stack = [root];
  while (stack.length > 0) {
    const dir = stack.pop();
    if (!dir) continue;
    let entries: string[] = [];
    try {
      entries = readdirSync(dir);
    } catch {
      continue;
    }
    for (const entry of entries) {
      if (entry === ".git" || entry === "__pycache__") continue;
      const full = join(dir, entry);
      let info: ReturnType<typeof statSync>;
      try {
        info = statSync(full);
      } catch {
        continue;
      }
      if (info.isDirectory()) stack.push(full);
      else if (info.isFile()) out.push(full);
    }
  }
  return out.sort();
}

function discoverSkillDirs(root: string, depth: number, out: string[]): void {
  if (depth > MAX_DEPTH || !existsSync(root)) return;
  if (existsSync(join(root, "SKILL.md"))) {
    out.push(root);
    return;
  }
  let entries: string[] = [];
  try {
    entries = readdirSync(root).sort();
  } catch {
    return;
  }
  for (const entry of entries) {
    if (entry.startsWith(".") || entry === "node_modules") continue;
    const full = join(root, entry);
    try {
      if (statSync(full).isDirectory()) discoverSkillDirs(full, depth + 1, out);
    } catch {
      // ignore unreadable entries
    }
  }
}

function readState(dataDir: string): SkillsState {
  const path = join(dataDir, "skills-state.json");
  if (!existsSync(path)) return {};
  try {
    return JSON.parse(readFileSync(path, "utf8")) as SkillsState;
  } catch {
    return {};
  }
}

function loadLayer(
  root: string,
  layer: SkillLayer,
  disabled: Set<string>,
  entries: SkillEntry[],
): void {
  const dirs: string[] = [];
  discoverSkillDirs(root, 0, dirs);
  for (const dir of dirs) {
    const skillPath = join(dir, "SKILL.md");
    const text = readFileSync(skillPath, "utf8");
    const front = frontMatter(text);
    if (!front.name || !front.description) continue;
    let meta: SkillMeta = {};
    const metaPath = join(dir, "framekit.json");
    if (existsSync(metaPath)) {
      try {
        meta = JSON.parse(readFileSync(metaPath, "utf8")) as SkillMeta;
      } catch {
        continue;
      }
    }
    const id =
      typeof meta.id === "string" && meta.id ? meta.id : `local/${front.name}`;
    if (!/^[a-z0-9-]+\/[a-z0-9-]+$/.test(id)) continue;
    if (layer !== "bundled" && id.startsWith("framekit/")) continue;
    if (entries.some((entry) => entry.uid === id)) continue;
    const locked = layer === "bundled" && meta.locked === true;
    const defaultEnabled = meta.defaultEnabled !== false || locked;
    const enabled = locked ? true : defaultEnabled && !disabled.has(id);
    entries.push({
      uid: id,
      owner: id.split("/")[0] ?? "",
      name: front.name,
      title: meta.title?.trim() || front.name,
      description: meta.description?.trim() || front.description,
      version: typeof meta.version === "string" ? meta.version : null,
      source: typeof meta.source === "string" ? meta.source : layer,
      license: typeof meta.license === "string" ? meta.license : null,
      requires: Array.isArray(meta.requires) ? meta.requires : [],
      tags: Array.isArray(meta.tags) ? meta.tags : [],
      priority: typeof meta.priority === "number" ? meta.priority : 100,
      tools: Array.isArray(meta.tools) ? meta.tools : [],
      locked,
      enabled,
      layer,
      folder: dir,
      files: walkFiles(dir).length,
    });
  }
}

function activeOrder(entries: SkillEntry[]): string[] {
  const byUid = new Map(entries.map((entry) => [entry.uid, entry]));
  const ordered: string[] = [];
  const visiting = new Set<string>();
  const visited = new Set<string>();
  const visit = (uid: string): boolean => {
    if (visited.has(uid)) return true;
    if (visiting.has(uid)) return false;
    const entry = byUid.get(uid);
    if (!entry?.enabled) return false;
    visiting.add(uid);
    for (const requirement of entry.requires) {
      const dep = byUid.get(requirement);
      if (!dep?.enabled || !visit(requirement)) {
        visiting.delete(uid);
        return false;
      }
    }
    visiting.delete(uid);
    visited.add(uid);
    ordered.push(uid);
    return true;
  };
  const enabled = entries
    .filter((entry) => entry.enabled)
    .sort((a, b) => a.priority - b.priority || a.uid.localeCompare(b.uid));
  for (const entry of enabled) visit(entry.uid);
  return ordered;
}

export function loadCatalogue(
  projectDir: string | null,
  env: NodeJS.ProcessEnv = process.env,
): { entries: SkillEntry[]; active: string[] } {
  const dataDir = resolveDataDir(env);
  const resources = resolveAppResources(env);
  const state = readState(dataDir);
  const disabled = new Set(
    Array.isArray(state.disabled)
      ? state.disabled.filter((uid) => typeof uid === "string")
      : [],
  );
  const entries: SkillEntry[] = [];
  loadLayer(join(resources, "skills"), "bundled", disabled, entries);
  loadLayer(join(dataDir, "skills"), "user", disabled, entries);
  if (projectDir)
    loadLayer(join(projectDir, "skills"), "project", disabled, entries);
  entries.sort((a, b) => a.uid.localeCompare(b.uid));
  const active = activeOrder(entries);
  return { entries, active };
}

export function activeSkills(
  projectDir: string | null,
  env: NodeJS.ProcessEnv = process.env,
): SkillEntry[] {
  const catalogue = loadCatalogue(projectDir, env);
  const byUid = new Map(catalogue.entries.map((entry) => [entry.uid, entry]));
  return catalogue.active
    .map((uid) => byUid.get(uid))
    .filter((entry): entry is SkillEntry => Boolean(entry));
}

export function resolveSkill(
  reference: string,
  projectDir: string | null,
  env: NodeJS.ProcessEnv = process.env,
): SkillEntry {
  const catalogue = loadCatalogue(projectDir, env);
  const byUid = new Map(catalogue.entries.map((entry) => [entry.uid, entry]));
  let entry = byUid.get(reference);
  if (!entry) {
    const matches = catalogue.entries.filter(
      (candidate) =>
        candidate.name === reference || candidate.uid.endsWith(`/${reference}`),
    );
    if (matches.length > 1) {
      throw new Error(
        `ambiguous skill name ${reference}; use one of: ${matches.map((match) => match.uid).join(", ")}`,
      );
    }
    entry = matches[0];
  }
  if (!entry) {
    throw notFound(`skill not found: ${reference}`);
  }
  if (!entry.enabled) {
    throw disabledSkill(`skill is disabled: ${entry.uid}`);
  }
  if (!catalogue.active.includes(entry.uid)) {
    throw disabledSkill(
      `skill ${entry.uid} is not active because a required skill is disabled or missing`,
    );
  }
  return entry;
}

export function readSkillBody(folder: string): string {
  return readFileSync(join(folder, "SKILL.md"), "utf8");
}

export function skillFiles(folder: string): string[] {
  return walkFiles(folder).map((file) =>
    file
      .slice(folder.length + 1)
      .split("\\")
      .join("/"),
  );
}
