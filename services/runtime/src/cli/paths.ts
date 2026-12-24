// Shared path resolution for the agent-facing `framekit` CLI (mirrors Rust paths.rs).

import { existsSync, readFileSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, isAbsolute, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const runtimeRoot = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
const repoRoot = resolve(runtimeRoot, "../..");

export function cliRuntimeRoot(): string {
  return runtimeRoot;
}

export function resolveDataDir(env: NodeJS.ProcessEnv = process.env): string {
  const home = env.FRAMEKIT_HOME?.trim();
  if (home) {
    let expanded = home;
    if (expanded === "~") expanded = homedir();
    else if (expanded.startsWith("~/") || expanded.startsWith("~\\")) {
      expanded = join(homedir(), expanded.slice(2));
    }
    return isAbsolute(expanded) ? expanded : resolve(process.cwd(), expanded);
  }
  if (process.platform === "darwin") {
    return join(homedir(), "Library", "Application Support", "Framekit");
  }
  if (process.platform === "win32") {
    const appdata = env.APPDATA?.trim();
    if (appdata) return join(appdata, "Framekit");
    return join(homedir(), "AppData", "Roaming", "Framekit");
  }
  const xdg = env.XDG_DATA_HOME?.trim();
  if (xdg) return join(xdg, "framekit");
  return join(homedir(), ".local", "share", "framekit");
}

export function resolveAppResources(
  env: NodeJS.ProcessEnv = process.env,
): string {
  const configured = env.FRAMEKIT_APP_RESOURCES?.trim();
  if (configured) return configured;
  const dev = join(repoRoot, "apps", "desktop", "resources");
  if (existsSync(dev)) return dev;
  return join(runtimeRoot, "resources");
}

export function findProjectDir(start: string): string | null {
  let dir = resolve(start);
  for (let depth = 0; depth < 32; depth += 1) {
    if (existsSync(join(dir, ".framekit", "project.json"))) return dir;
    const parent = dirname(dir);
    if (parent === dir) break;
    dir = parent;
  }
  return null;
}

export interface ProjectMeta {
  id: string;
  name: string;
  slug: string;
  aspect: string;
  fps: number;
  duration: number;
}

export function readProjectMeta(projectDir: string): ProjectMeta | null {
  try {
    const parsed = JSON.parse(
      readFileSync(join(projectDir, ".framekit", "project.json"), "utf8"),
    ) as Partial<ProjectMeta>;
    return {
      id: typeof parsed.id === "string" ? parsed.id : "",
      name: typeof parsed.name === "string" ? parsed.name : "",
      slug: typeof parsed.slug === "string" ? parsed.slug : "",
      aspect: typeof parsed.aspect === "string" ? parsed.aspect : "16:9",
      fps: typeof parsed.fps === "number" ? parsed.fps : 30,
      duration: typeof parsed.duration === "number" ? parsed.duration : 10,
    };
  } catch {
    return null;
  }
}

export function aspectResolution(aspect: string): [number, number] {
  switch (aspect) {
    case "9:16":
      return [1080, 1920];
    case "1:1":
      return [1080, 1080];
    case "4:5":
      return [1080, 1350];
    default:
      return [1920, 1080];
  }
}

export interface TemplateRecordVariable {
  id: string;
  label: string;
  kind: string;
  value: unknown;
}

export interface TemplateRecord {
  templateId: string;
  templateName: string;
  templateVersion: string;
  prompt: string;
  appliedAt: string;
  variables: TemplateRecordVariable[];
}

export function readTemplateRecord(projectDir: string): TemplateRecord | null {
  try {
    const path = join(projectDir, ".framekit", "template.json");
    if (!existsSync(path)) return null;
    const parsed = JSON.parse(readFileSync(path, "utf8")) as Record<
      string,
      unknown
    >;
    const variablesRaw = Array.isArray(parsed.variables)
      ? parsed.variables
      : [];
    const variables: TemplateRecordVariable[] = [];
    for (const item of variablesRaw) {
      if (!item || typeof item !== "object") continue;
      const record = item as Record<string, unknown>;
      if (typeof record.id !== "string") continue;
      variables.push({
        id: record.id,
        label: typeof record.label === "string" ? record.label : record.id,
        kind: typeof record.kind === "string" ? record.kind : "text",
        value: record.value ?? null,
      });
    }
    return {
      templateId:
        typeof parsed.templateId === "string" ? parsed.templateId : "",
      templateName:
        typeof parsed.templateName === "string" ? parsed.templateName : "",
      templateVersion:
        typeof parsed.templateVersion === "string"
          ? parsed.templateVersion
          : "",
      prompt: typeof parsed.prompt === "string" ? parsed.prompt : "",
      appliedAt: typeof parsed.appliedAt === "string" ? parsed.appliedAt : "",
      variables,
    };
  } catch {
    return null;
  }
}
