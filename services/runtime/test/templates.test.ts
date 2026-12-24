// Bundled template validation: offline HyperFrames lint, preview/cover artifacts and optional
// real snapshot + draft render smoke (skipped when no headless Chrome/FFmpeg is available).

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import {
  cpSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const runtimeRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const repoRoot = resolve(runtimeRoot, "../..");
const cli = join(runtimeRoot, "bin", "framekit.mjs");
const resources = join(repoRoot, "apps/desktop/resources");
const templatesRoot = join(resources, "templates");
const hyperframesCli = join(
  runtimeRoot,
  "node_modules/hyperframes/bin/hyperframes.mjs",
);

const TEMPLATES = [
  {
    id: "launch-promo",
    duration: 20,
    coverTime: 6.4,
    aspect: "16:9",
  },
  { id: "social-reel", duration: 14, coverTime: 1.8, aspect: "9:16" },
  { id: "kinetic-title", duration: 7, coverTime: 2.6, aspect: "1:1" },
  { id: "list-explainer", duration: 30, coverTime: 6.8, aspect: "16:9" },
];

function tempDir(label: string): string {
  return mkdtempSync(join(tmpdir(), `framekit-templates-${label}-`));
}

function runCli(home: string, args: string[]) {
  return spawnSync(process.execPath, [cli, ...args], {
    cwd: repoRoot,
    encoding: "utf8",
    env: {
      ...process.env,
      FRAMEKIT_HOME: home,
      FRAMEKIT_APP_RESOURCES: resources,
    },
  });
}

function runCliBinary(home: string, args: string[]) {
  return spawnSync(process.execPath, [cli, ...args], {
    cwd: repoRoot,
    encoding: "utf8",
    env: {
      ...process.env,
      FRAMEKIT_HOME: home,
      FRAMEKIT_APP_RESOURCES: resources,
    },
  });
}

function toolPath(name: string): string | null {
  const result = spawnSync("which", [name], { encoding: "utf8" });
  if (result.status !== 0) return null;
  const path = result.stdout.trim();
  return path && existsSync(path) ? path : null;
}

function findHeadless(): string | null {
  const candidates = [
    join(
      process.env.HOME ?? "",
      ".cache/hyperframes/chrome/chrome-headless-shell/mac-158.0.8127.107/chrome-headless-shell-mac-x64",
    ),
    join(
      process.env.HOME ?? "",
      ".cache/hyperframes/chrome/chrome-headless-shell/mac-158.0.8127.107/chrome-headless-shell-mac-arm64",
    ),
  ];
  for (const candidate of candidates) {
    const binary = join(candidate, "chrome-headless-shell");
    if (existsSync(binary)) return binary;
  }
  return null;
}

function pngSize(path: string): { width: number; height: number } {
  const bytes = readFileSync(path);
  assert.equal(bytes.subarray(1, 4).toString("ascii"), "PNG");
  return { width: bytes.readUInt32BE(16), height: bytes.readUInt32BE(20) };
}

test("framekit template info reads the project template record", () => {
  const work = tempDir("cli");
  try {
    const project = join(work, "project");
    mkdirSync(join(project, ".framekit"), { recursive: true });
    writeFileSync(
      join(project, ".framekit", "project.json"),
      JSON.stringify({
        id: "p1",
        name: "My Reel",
        slug: "my-reel",
        aspect: "9:16",
        fps: 30,
        duration: 14,
      }),
    );
    writeFileSync(
      join(project, ".framekit", "template.json"),
      JSON.stringify({
        schemaVersion: 1,
        templateId: "social-reel",
        templateName: "Social Reel",
        templateVersion: "1.0.0",
        prompt: "Customize me",
        appliedAt: "2026-01-01T00:00:00Z",
        variables: [
          { id: "hook", label: "Hook", kind: "text", value: "STOP" },
          {
            id: "brand_color",
            label: "Brand color",
            kind: "color",
            value: "#F2633A",
          },
        ],
      }),
    );
    const result = runCliBinary(work, [
      "template",
      "info",
      "--json",
      "--project",
      project,
    ]);
    assert.equal(result.status, 0, result.stderr);
    const parsed = JSON.parse(result.stdout) as {
      templateId: string;
      templateName: string;
      templateVersion: string;
      variables: Array<{ id: string; value: string }>;
    };
    assert.equal(parsed.templateId, "social-reel");
    assert.equal(parsed.templateName, "Social Reel");
    assert.equal(parsed.variables[0].id, "hook");
    assert.equal(parsed.variables[1].value, "#F2633A");

    const human = runCliBinary(work, [
      "template",
      "info",
      "--project",
      project,
    ]);
    assert.equal(human.status, 0, human.stderr);
    assert.match(human.stdout, /Social Reel \(social-reel v1\.0\.0\)/);

    // A blank project has no template record → validation error exit 1.
    const plain = join(work, "plain");
    mkdirSync(join(plain, ".framekit"), { recursive: true });
    writeFileSync(
      join(plain, ".framekit", "project.json"),
      JSON.stringify({
        id: "p2",
        name: "Plain",
        slug: "plain",
        aspect: "16:9",
        fps: 30,
        duration: 10,
      }),
    );
    const missing = runCliBinary(work, [
      "template",
      "info",
      "--json",
      "--project",
      plain,
    ]);
    assert.equal(missing.status, 1);
    const error = JSON.parse(missing.stdout) as {
      ok: boolean;
      error: { code: string };
    };
    assert.equal(error.ok, false);
    assert.equal(error.error.code, "validation_error");
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
});

test("all bundled templates lint clean offline", () => {
  const home = tempDir("lint");
  try {
    for (const template of TEMPLATES) {
      const dir = join(templatesRoot, template.id);
      assert.ok(existsSync(join(dir, "template.json")));
      const result = runCli(home, ["hf", "lint", dir, "--json"]);
      assert.equal(result.status, 0, `${template.id}: ${result.stderr}`);
      const parsed = JSON.parse(result.stdout) as {
        ok: boolean;
        errorCount: number;
        warningCount: number;
        findings: Array<{ code: string; message: string }>;
      };
      assert.equal(parsed.ok, true, template.id);
      assert.equal(
        parsed.errorCount,
        0,
        `${template.id}: ${JSON.stringify(parsed.findings)}`,
      );
      assert.equal(
        parsed.warningCount,
        0,
        `${template.id}: ${JSON.stringify(parsed.findings)}`,
      );
    }
  } finally {
    rmSync(home, { recursive: true, force: true });
  }
});

test("bundled template previews and covers are real media", () => {
  const ffprobe = toolPath("ffprobe");
  for (const template of TEMPLATES) {
    const dir = join(templatesRoot, template.id);
    const cover = join(dir, "cover.png");
    const preview = join(dir, "preview.mp4");
    assert.ok(existsSync(cover), `${template.id} cover missing`);
    assert.ok(existsSync(preview), `${template.id} preview missing`);
    const size = pngSize(cover);
    const [expectedWidth, expectedHeight] = template.aspect
      .split(":")
      .map(Number);
    if (expectedWidth >= expectedHeight) {
      assert.equal(size.width, 640);
    } else {
      assert.equal(size.height, 640);
    }
    if (!ffprobe) {
      console.log("skipping preview probe: ffprobe not found");
      continue;
    }
    const probe = spawnSync(
      ffprobe,
      [
        "-v",
        "error",
        "-show_entries",
        "format=duration:stream=codec_type,codec_name",
        "-of",
        "json",
        preview,
      ],
      { encoding: "utf8" },
    );
    assert.equal(probe.status, 0, `${template.id}: ${probe.stderr}`);
    const info = JSON.parse(probe.stdout) as {
      format: { duration: string };
      streams: Array<{ codec_type: string; codec_name: string }>;
    };
    const duration = Number(info.format.duration);
    assert.ok(
      Math.abs(duration - template.duration) < 0.6,
      `${template.id} preview duration ${duration}`,
    );
    assert.equal(
      info.streams.length,
      1,
      `${template.id} preview is muted video only`,
    );
    assert.equal(info.streams[0].codec_type, "video");
    assert.equal(info.streams[0].codec_name, "h264");
  }
});

test("bundled templates snapshot and one draft render with real Chrome", () => {
  const chrome = findHeadless();
  const ffmpeg = toolPath("ffmpeg");
  const ffprobe = toolPath("ffprobe");
  if (!chrome || !ffmpeg || !ffprobe) {
    console.log(
      "skipping template render smoke: headless Chrome/FFmpeg not found",
    );
    return;
  }
  const work = tempDir("render");
  const env = {
    ...process.env,
    HYPERFRAMES_BROWSER_PATH: chrome,
    HYPERFRAMES_FFMPEG_PATH: ffmpeg,
    HYPERFRAMES_FFPROBE_PATH: ffprobe,
    HYPERFRAMES_NO_UPDATE_CHECK: "1",
    HYPERFRAMES_NO_TELEMETRY: "1",
    HYPERFRAMES_NO_AUTO_INSTALL: "1",
    HYPERFRAMES_NO_PREVIEW_DISCOVERY: "1",
    HYPERFRAMES_SKIP_SKILLS: "1",
    HYPERFRAMES_CACHE_DIR: join(work, "hf-cache"),
    HYPERFRAMES_EXTRACT_CACHE_DIR: join(work, "frames-cache"),
  };
  try {
    for (const template of TEMPLATES) {
      const copy = join(work, template.id);
      cpSync(join(templatesRoot, template.id), copy, { recursive: true });
      const result = spawnSync(
        process.execPath,
        [
          hyperframesCli,
          "snapshot",
          copy,
          "--at",
          String(template.coverTime),
          "--no-end",
          "--json",
          "--no-browser-gpu",
        ],
        { encoding: "utf8", env, timeout: 180_000 },
      );
      assert.equal(result.status, 0, `${template.id}: ${result.stderr}`);
      const parsed = JSON.parse(result.stdout) as {
        ok: boolean;
        frames: Array<{ path: string }>;
      };
      assert.equal(parsed.ok, true, template.id);
      assert.equal(parsed.frames.length, 1);
      const size = pngSize(parsed.frames[0].path);
      assert.ok(size.width >= 1000 && size.height >= 1000, template.id);
    }
    const kinetic = join(work, "kinetic-render");
    cpSync(join(templatesRoot, "kinetic-title"), kinetic, {
      recursive: true,
    });
    const output = join(work, "kinetic.mp4");
    const render = spawnSync(
      process.execPath,
      [
        hyperframesCli,
        "render",
        kinetic,
        "--fps",
        "15",
        "--quality",
        "draft",
        "--workers",
        "1",
        "--no-wait",
        "--quiet",
        "--no-browser-gpu",
        "--output",
        output,
      ],
      { encoding: "utf8", env, timeout: 300_000 },
    );
    assert.equal(render.status, 0, render.stderr);
    const probe = spawnSync(
      ffprobe,
      [
        "-v",
        "error",
        "-show_entries",
        "format=duration",
        "-of",
        "default=nw=1:nk=1",
        output,
      ],
      { encoding: "utf8" },
    );
    assert.equal(probe.status, 0, probe.stderr);
    assert.ok(Math.abs(Number(probe.stdout.trim()) - 7) < 0.4);
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
});
