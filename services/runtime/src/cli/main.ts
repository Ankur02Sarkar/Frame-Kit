// Agent-facing `framekit` CLI: skill discovery, offline HyperFrames wrapper, look, render and
// project info. Speaks human text by default and structured JSON with --json.

import { spawn } from "node:child_process";
import { existsSync, mkdirSync, renameSync, rmSync, statSync } from "node:fs";
import { basename, dirname, join, resolve } from "node:path";

import {
  type HfPreflight,
  hyperframesCliPath,
  lookArgs,
  managedEnv,
  preflightHfArgs,
  renderArgs,
  resolveManagedComponents,
} from "../media/hyperframes.ts";
import { commandAudio } from "./audio.ts";
import { CliError, missingComponent, rejected } from "./errors.ts";
import {
  aspectResolution,
  findProjectDir,
  readProjectMeta,
  readTemplateRecord,
  resolveDataDir,
} from "./paths.ts";
import {
  activeSkills,
  readSkillBody,
  resolveSkill,
  skillFiles,
} from "./skills.ts";
import { commandTts } from "./tts.ts";

export const CLI_VERSION = "0.1.0";

interface ParsedArgs {
  positional: string[];
  json: boolean;
  project: string | null;
  flags: Map<string, string | true>;
}

function parseArgs(args: string[]): ParsedArgs {
  const positional: string[] = [];
  const flags = new Map<string, string | true>();
  let project: string | null = null;
  for (let index = 0; index < args.length; index += 1) {
    const arg = args[index];
    if (arg === "--json") {
      flags.set("json", true);
      continue;
    }
    if (arg === "--project" || arg === "-p") {
      const value = args[index + 1];
      if (!value || value.startsWith("--")) {
        throw rejected("--project needs a folder path");
      }
      project = value;
      index += 1;
      continue;
    }
    if (arg.startsWith("--project=")) {
      project = arg.slice("--project=".length);
      continue;
    }
    if (arg === "-o") {
      const value = args[index + 1];
      if (!value || value.startsWith("--")) {
        throw rejected("-o needs a file path");
      }
      flags.set("output", value);
      index += 1;
      continue;
    }
    if (
      arg === "--at" ||
      arg === "--out" ||
      arg === "--output" ||
      arg === "--quality" ||
      arg === "--fps" ||
      arg === "--voice" ||
      arg === "--speed" ||
      arg === "--text-file" ||
      arg === "--metadata" ||
      arg === "--file" ||
      arg === "--name" ||
      arg === "--start" ||
      arg === "--duration" ||
      arg === "--volume"
    ) {
      const value = args[index + 1];
      if (!value || (value.startsWith("--") && arg !== "--at")) {
        throw rejected(`${arg} needs a value`);
      }
      flags.set(arg.slice(2), value);
      index += 1;
      continue;
    }
    if (arg.startsWith("--")) {
      flags.set(arg.slice(2), true);
      continue;
    }
    positional.push(arg);
  }
  return {
    positional,
    json: flags.has("json"),
    project,
    flags,
  };
}

function resolveProject(parsed: ParsedArgs): string {
  const start = parsed.project ? resolve(parsed.project) : process.cwd();
  const found = findProjectDir(start);
  if (!found) {
    throw rejected(
      `not a Framekit project: ${start} (expected .framekit/project.json)`,
      "Run from the project folder or pass --project <folder>.",
    );
  }
  buildProjectMetaOrThrow(found);
  return found;
}

function optionalProject(parsed: ParsedArgs): string | null {
  const start = parsed.project ? resolve(parsed.project) : process.cwd();
  return findProjectDir(start);
}

function buildProjectMetaOrThrow(projectDir: string) {
  const meta = readProjectMeta(projectDir);
  if (!meta) {
    throw rejected(`invalid .framekit/project.json in ${projectDir}`);
  }
  return meta;
}

function printJson(value: unknown): void {
  process.stdout.write(`${JSON.stringify(value, null, 2)}\n`);
}

function runNode(
  entry: string,
  args: string[],
  options: {
    cwd: string;
    env: NodeJS.ProcessEnv;
    capture: boolean;
  },
): Promise<{ code: number | null; stdout: string; stderr: string }> {
  return new Promise((resolvePromise, rejectPromise) => {
    const child = spawn(process.execPath, [entry, ...args], {
      cwd: options.cwd,
      env: options.env,
      stdio: options.capture ? ["ignore", "pipe", "pipe"] : "inherit",
      windowsHide: true,
    });
    let stdout = "";
    let stderr = "";
    if (options.capture) {
      child.stdout?.setEncoding("utf8");
      child.stderr?.setEncoding("utf8");
      child.stdout?.on("data", (chunk: string) => {
        stdout += chunk;
      });
      child.stderr?.on("data", (chunk: string) => {
        stderr += chunk;
      });
    }
    child.on("error", rejectPromise);
    child.on("close", (code) => resolvePromise({ code, stdout, stderr }));
  });
}

function hfPreflightOrThrow(args: string[], dataDir: string): void {
  const components = resolveManagedComponents(dataDir);
  const preflight: HfPreflight = preflightHfArgs(args, components);
  if (!preflight.ok) {
    if (preflight.code === "component_missing") {
      throw missingComponent(
        preflight.message ?? "video engine component missing",
        preflight.hint,
      );
    }
    throw new CliError(
      preflight.code ?? "offline_command",
      preflight.message ?? "command unavailable offline",
      1,
      preflight.hint,
    );
  }
  if (!existsSync(hyperframesCliPath())) {
    throw missingComponent(
      `HyperFrames CLI is missing at ${hyperframesCliPath()}`,
      "Reinstall Framekit's runtime resources.",
    );
  }
}

async function commandHf(args: string[]): Promise<number> {
  const dataDir = resolveDataDir();
  hfPreflightOrThrow(args, dataDir);
  const components = resolveManagedComponents(dataDir);
  const env = managedEnv(dataDir, components);
  const result = await runNode(hyperframesCliPath(), args, {
    cwd: process.cwd(),
    env,
    capture: false,
  });
  if (result.code === null) {
    throw new CliError(
      "process_failed",
      "HyperFrames CLI terminated abnormally",
      1,
    );
  }
  return result.code;
}

function parseTimes(raw: string): number[] {
  const times = raw
    .split(",")
    .map((value) => value.trim())
    .filter(Boolean)
    .map(Number);
  if (
    times.length === 0 ||
    times.some((value) => !Number.isFinite(value) || value < 0)
  ) {
    throw rejected(
      `--at needs comma-separated non-negative seconds (got "${raw}")`,
    );
  }
  return times;
}

async function commandLook(parsed: ParsedArgs): Promise<number> {
  const projectDir = resolveProject(parsed);
  const meta = buildProjectMetaOrThrow(projectDir);
  const at = parsed.flags.get("at");
  if (typeof at !== "string") {
    throw rejected("framekit look needs --at <seconds[,seconds…]>");
  }
  const times = parseTimes(at);
  for (const time of times) {
    if (time > meta.duration + 0.001) {
      throw rejected(
        `--at ${time}s is outside the composition duration (${meta.duration}s)`,
      );
    }
  }
  const dataDir = resolveDataDir();
  hfPreflightOrThrow(["snapshot", projectDir, ...times.map(String)], dataDir);
  const components = resolveManagedComponents(dataDir);
  const outFlag = parsed.flags.get("out");
  const outDir =
    typeof outFlag === "string"
      ? resolve(outFlag)
      : join(projectDir, "preview", "looks");
  mkdirSync(outDir, { recursive: true });
  const result = await runNode(
    hyperframesCliPath(),
    lookArgs(projectDir, outDir, times),
    { cwd: projectDir, env: managedEnv(dataDir, components), capture: true },
  );
  if (result.code !== 0) {
    let detail = tail(result.stderr || result.stdout, 600);
    try {
      const failure = JSON.parse(result.stdout.trim()) as {
        error?: { message?: string };
      };
      if (failure.error?.message) {
        detail = `${failure.error.message}${detail ? ` · ${detail}` : ""}`;
      }
    } catch {
      // keep stderr/stdout tail
    }
    throw new CliError(
      "render_failed",
      `HyperFrames snapshot failed (exit ${result.code ?? "?"})`,
      1,
      detail || undefined,
    );
  }
  let parsedOutput: Record<string, unknown>;
  try {
    parsedOutput = JSON.parse(result.stdout.trim()) as Record<string, unknown>;
  } catch {
    throw new CliError(
      "render_failed",
      "Could not parse HyperFrames snapshot output",
      1,
      tail(result.stdout, 400),
    );
  }
  if (parsedOutput.ok === false) {
    throw new CliError(
      "render_failed",
      "HyperFrames snapshot reported failure",
      1,
      tail(result.stderr, 400),
    );
  }
  const summary = {
    ok: true,
    outputDir: parsedOutput.outputDir ?? outDir,
    frames: parsedOutput.frames ?? [],
    contactSheets: parsedOutput.contactSheets ?? [],
  };
  if (parsed.json) {
    printJson(summary);
  } else {
    const frames = Array.isArray(summary.frames) ? summary.frames : [];
    process.stdout.write(
      `Captured ${frames.length} frame(s) in ${summary.outputDir}\n`,
    );
    for (const frame of frames) {
      const record = frame as Record<string, unknown>;
      process.stdout.write(`  ${String(record.path ?? "")}\n`);
    }
  }
  return 0;
}

function timestampUtc(): string {
  const now = new Date();
  const pad = (value: number) => String(value).padStart(2, "0");
  return `${now.getUTCFullYear()}${pad(now.getUTCMonth() + 1)}${pad(now.getUTCDate())}_${pad(now.getUTCHours())}${pad(now.getUTCMinutes())}${pad(now.getUTCSeconds())}`;
}

function uniqueOutputPath(projectDir: string, slug: string): string {
  const base = `${slug || "video"}_${timestampUtc()}`;
  let candidate = join(projectDir, "renders", `${base}.mp4`);
  let suffix = 1;
  while (existsSync(candidate)) {
    candidate = join(projectDir, "renders", `${base}_${suffix}.mp4`);
    suffix += 1;
  }
  return candidate;
}

async function commandRender(parsed: ParsedArgs): Promise<number> {
  const projectDir = resolveProject(parsed);
  const meta = buildProjectMetaOrThrow(projectDir);
  const qualityRaw = parsed.flags.get("quality");
  const quality = qualityRaw === undefined ? "draft" : String(qualityRaw);
  if (quality !== "draft" && quality !== "looks" && quality !== "delivery") {
    throw rejected(
      `--quality must be draft, looks or delivery (got "${quality}")`,
    );
  }
  const fpsRaw = parsed.flags.get("fps");
  const fps = fpsRaw === undefined ? meta.fps : Number(fpsRaw);
  if (!Number.isFinite(fps) || fps < 1 || fps > 240) {
    throw rejected(`--fps must be between 1 and 240 (got "${String(fpsRaw)}")`);
  }
  const dataDir = resolveDataDir();
  hfPreflightOrThrow(["render", projectDir], dataDir);
  const components = resolveManagedComponents(dataDir);
  const outputFlag = parsed.flags.get("output");
  const outputPath =
    typeof outputFlag === "string"
      ? resolve(outputFlag)
      : uniqueOutputPath(projectDir, meta.slug || basename(projectDir));
  mkdirSync(dirname(outputPath), { recursive: true });
  const tempOutput = `${outputPath}.part-${process.pid}.mp4`;
  rmSync(tempOutput, { force: true });
  const result = await runNode(
    hyperframesCliPath(),
    renderArgs({ projectDir, outputPath: tempOutput, fps, quality }),
    { cwd: projectDir, env: managedEnv(dataDir, components), capture: true },
  );
  if (
    result.code !== 0 ||
    !existsSync(tempOutput) ||
    statSync(tempOutput).size === 0
  ) {
    rmSync(tempOutput, { force: true });
    throw new CliError(
      "render_failed",
      `HyperFrames render failed (exit ${result.code ?? "?"})`,
      1,
      tail(result.stderr || result.stdout, 600) || undefined,
    );
  }
  renameSync(tempOutput, outputPath);
  const bytes = statSync(outputPath).size;
  const summary = {
    ok: true,
    outputPath,
    bytes,
    quality,
    fps: Math.round(fps),
    projectDir,
  };
  if (parsed.json) {
    printJson(summary);
  } else {
    process.stdout.write(
      `Rendered ${outputPath} (${quality}, ${Math.round(fps)} fps, ${bytes} bytes)\n`,
    );
  }
  return 0;
}

function commandTemplateInfo(parsed: ParsedArgs): number {
  const sub = parsed.positional[0];
  if (sub !== "info") {
    throw rejected("usage: framekit template info [--json] [--project <dir>]");
  }
  const projectDir = resolveProject(parsed);
  const record = readTemplateRecord(projectDir);
  if (!record) {
    throw rejected(
      "this project was not created from a template",
      "Only projects created from a bundled template have .framekit/template.json.",
    );
  }
  const info = {
    templateId: record.templateId,
    templateName: record.templateName,
    templateVersion: record.templateVersion,
    prompt: record.prompt,
    appliedAt: record.appliedAt,
    projectDir,
    variables: record.variables,
  };
  if (parsed.json) {
    printJson(info);
  } else {
    process.stdout.write(
      `${info.templateName} (${info.templateId} v${info.templateVersion})\n`,
    );
    for (const variable of info.variables) {
      const value =
        typeof variable.value === "string"
          ? variable.value
          : JSON.stringify(variable.value);
      process.stdout.write(
        `  ${variable.label} (${variable.id}, ${variable.kind}): ${value}\n`,
      );
    }
  }
  return 0;
}

function commandProjectInfo(parsed: ParsedArgs): number {
  const projectDir = resolveProject(parsed);
  const meta = buildProjectMetaOrThrow(projectDir);
  const [width, height] = aspectResolution(meta.aspect);
  const dataDir = resolveDataDir();
  const components = resolveManagedComponents(dataDir);
  const skills = activeSkills(projectDir);
  const info = {
    id: meta.id,
    name: meta.name,
    projectDir,
    aspect: meta.aspect,
    width,
    height,
    fps: meta.fps,
    duration: meta.duration,
    engine: {
      chromium: components.chromePath
        ? {
            installed: true,
            version: components.chromiumVersion,
          }
        : { installed: false, version: null },
      ffmpeg:
        components.ffmpegPath && components.ffprobePath
          ? {
              installed: true,
              version: components.ffmpegVersion,
            }
          : { installed: false, version: null },
    },
    skills: skills.map((skill) => skill.uid),
  };
  if (parsed.json) {
    printJson(info);
  } else {
    process.stdout.write(`${info.name} (${info.id})\n`);
    process.stdout.write(`  folder: ${info.projectDir}\n`);
    process.stdout.write(
      `  canvas: ${width}x${height} · ${meta.aspect} · ${meta.fps} fps · ${meta.duration} s\n`,
    );
    process.stdout.write(
      `  engine: chromium ${components.chromePath ? components.chromiumVersion : "not installed"}, ffmpeg ${components.ffmpegPath ? components.ffmpegVersion : "not installed"}\n`,
    );
    process.stdout.write(`  skills: ${info.skills.join(", ") || "none"}\n`);
  }
  return 0;
}

function commandSkill(parsed: ParsedArgs): number {
  const sub = parsed.positional[0];
  const projectDir = optionalProject(parsed);
  if (sub === "list") {
    const env = process.env;
    const skills = activeSkills(projectDir, env);
    if (parsed.json) {
      printJson({
        ok: true,
        count: skills.length,
        skills: skills.map((skill) => ({
          uid: skill.uid,
          name: skill.name,
          title: skill.title,
          description: skill.description,
          version: skill.version,
          source: skill.source,
          requires: skill.requires,
          tools: skill.tools,
          locked: skill.locked,
          layer: skill.layer,
        })),
      });
    } else {
      for (const skill of skills) {
        process.stdout.write(`${skill.uid} — ${skill.description}\n`);
      }
    }
    return 0;
  }
  if (sub === "get" || sub === "path") {
    const reference = parsed.positional[1];
    if (!reference) {
      throw rejected(`framekit skill ${sub} needs a skill id or name`);
    }
    const skill = resolveSkill(reference, projectDir);
    if (sub === "path") {
      if (parsed.json)
        printJson({ ok: true, uid: skill.uid, folder: skill.folder });
      else process.stdout.write(`${skill.folder}\n`);
      return 0;
    }
    const body = readSkillBody(skill.folder);
    const files = skillFiles(skill.folder);
    if (parsed.json) {
      printJson({
        ok: true,
        uid: skill.uid,
        name: skill.name,
        title: skill.title,
        description: skill.description,
        version: skill.version,
        folder: skill.folder,
        body,
        files,
      });
    } else {
      process.stdout.write(body);
      if (!body.endsWith("\n")) process.stdout.write("\n");
      process.stdout.write(
        `\n---\nSkill: ${skill.uid} (${skill.name})\nFolder: ${skill.folder}\nFiles: ${files.join(", ")}\n`,
      );
    }
    return 0;
  }
  throw rejected(
    `unknown skill command: ${sub ?? ""}`,
    "Try `framekit skill list`, `skill get <uid|name>` or `skill path <uid|name>`.",
  );
}

function tail(text: string, max: number): string {
  const trimmed = text.trim();
  return trimmed.length <= max ? trimmed : trimmed.slice(trimmed.length - max);
}

function helpText(): string {
  return `framekit ${CLI_VERSION} — agent CLI for Framekit projects

Usage:
  framekit skill list [--json] [--project <dir>]
  framekit skill get <uid|name> [--json]
  framekit skill path <uid|name>
  framekit project info [--json] [--project <dir>]
  framekit template info [--json] [--project <dir>]
  framekit hf <hyperframes args…>
  framekit look --at <seconds[,seconds…]> [--out <dir>] [--json] [--project <dir>]
  framekit render [--quality draft|looks|delivery] [--fps N] [--output <file>] [--json] [--project <dir>]
  framekit tts <text | --text-file <file>> [--voice <id|default>] [--speed 0.5-2.0]
               [--output <file.wav>] [--metadata <file.json>] [--json] [--project <dir>]
  framekit tts --list-voices [--json]
  framekit audio add --file <path> [--name <label>] [--start <s>] [--duration <s>]
                     [--volume 0-1] [--json] [--project <dir>]

Exit codes: 0 ok · 1 validation/offline error · 2 missing component/engine · 3 skill not found/disabled
`;
}

export async function main(argv: string[]): Promise<number> {
  const raw = [...argv];
  const wantsJson = raw.includes("--json");
  try {
    if (
      raw.length === 0 ||
      raw[0] === "--help" ||
      raw[0] === "-h" ||
      raw[0] === "help"
    ) {
      process.stdout.write(helpText());
      return 0;
    }
    if (raw[0] === "--version" || raw[0] === "-v") {
      process.stdout.write(`framekit ${CLI_VERSION}\n`);
      return 0;
    }
    const command = raw[0];
    if (command === "hf") {
      return await commandHf(raw.slice(1));
    }
    const parsed = parseArgs(raw.slice(1));
    if (command === "skill") return commandSkill(parsed);
    if (command === "project" && parsed.positional[0] === "info") {
      return commandProjectInfo(parsed);
    }
    if (command === "template" && parsed.positional[0] === "info") {
      return commandTemplateInfo(parsed);
    }
    if (command === "project" && parsed.positional.length === 0) {
      throw rejected(
        "framekit project needs a subcommand (try `project info`)",
      );
    }
    if (command === "look") return await commandLook(parsed);
    if (command === "render") return await commandRender(parsed);
    if (command === "tts") return await commandTts(parsed);
    if (command === "audio") return await commandAudio(parsed);
    throw rejected(`unknown command: ${command}`, "Run `framekit --help`.");
  } catch (error) {
    if (error instanceof CliError) {
      if (wantsJson) {
        printJson({
          ok: false,
          error: {
            code: error.code,
            message: error.message,
            hint: error.hint ?? null,
          },
        });
      } else {
        process.stderr.write(`framekit: ${error.code}: ${error.message}\n`);
        if (error.hint) process.stderr.write(`hint: ${error.hint}\n`);
      }
      return error.exitCode;
    }
    const message = error instanceof Error ? error.message : String(error);
    const isNotFound =
      message.startsWith("skill not found") ||
      message.startsWith("ambiguous skill");
    const code = isNotFound ? "not_found" : "error";
    const exitCode =
      message.startsWith("skill not found") ||
      message.startsWith("ambiguous skill")
        ? 3
        : 1;
    if (wantsJson) {
      printJson({ ok: false, error: { code, message, hint: null } });
    } else {
      process.stderr.write(`framekit: ${code}: ${message}\n`);
    }
    return exitCode;
  }
}
