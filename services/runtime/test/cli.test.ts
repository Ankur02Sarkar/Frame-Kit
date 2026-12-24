// Agent-facing `framekit` CLI tests: skills list/get/path, offline hf wrapper, project shim,
// look/render missing-component errors and optional real look capture.

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import {
  chmodSync,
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

import { ensureProjectHyperframesShim } from "../src/cli/shims.ts";

const runtimeRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const repoRoot = resolve(runtimeRoot, "../..");
const cli = join(runtimeRoot, "bin", "framekit.mjs");
const resources = join(repoRoot, "apps/desktop/resources");

function tempDir(label: string): string {
  return mkdtempSync(join(tmpdir(), `framekit-cli-${label}-`));
}

function runCli(
  home: string,
  args: string[],
  options: { cwd?: string; env?: Record<string, string> } = {},
) {
  return spawnSync(process.execPath, [cli, ...args], {
    cwd: options.cwd ?? repoRoot,
    encoding: "utf8",
    env: {
      ...process.env,
      FRAMEKIT_HOME: home,
      FRAMEKIT_APP_RESOURCES: resources,
      ...(options.env ?? {}),
    },
  });
}

function makeProject(root: string): string {
  const dir = join(root, "proj");
  mkdirSync(join(dir, ".framekit"), { recursive: true });
  writeFileSync(
    join(dir, ".framekit", "project.json"),
    JSON.stringify({
      id: "proj-1",
      name: "CLI Project",
      slug: "cli-project",
      aspect: "16:9",
      fps: 30,
      duration: 2,
      schemaVersion: 1,
    }),
  );
  writeFileSync(
    join(dir, "index.html"),
    '<!doctype html><html><body><div id="root" data-composition-id="main" data-width="1920" data-height="1080" data-fps="30" data-duration="2"><div id="t" class="clip" data-start="0" data-duration="2" data-track-index="1">Hi</div></div></body></html>',
  );
  return dir;
}

function writeUserSkill(home: string, owner: string, name: string) {
  const dir = join(home, "skills", owner, name);
  mkdirSync(dir, { recursive: true });
  writeFileSync(
    join(dir, "SKILL.md"),
    `---\nname: ${name}\ndescription: User skill ${name}\n---\n\n# ${name}\n\nDo the thing.\n`,
  );
  writeFileSync(
    join(dir, "framekit.json"),
    JSON.stringify({
      id: `${owner}/${name}`,
      title: `User ${name}`,
      version: "1.0.0",
      priority: 60,
      requires: ["framekit/core"],
    }),
  );
  return dir;
}

function writeReceipt(
  home: string,
  id: string,
  version: string,
  executables: Record<string, string>,
) {
  const dir = join(home, "runtime", "components", id, version);
  mkdirSync(dir, { recursive: true });
  const entries = Object.entries(executables).map(([name]) => ({
    name,
    relPath: name,
  }));
  writeFileSync(
    join(dir, ".framekit-component.json"),
    JSON.stringify({
      schemaVersion: 1,
      component: id,
      version,
      installedAt: "2026-01-01T00:00:00Z",
      totalBytes: 1,
      artifacts: [],
      executables: entries,
    }),
  );
  for (const [name, target] of Object.entries(executables)) {
    const link = join(dir, name);
    const linkResult = spawnSync("ln", ["-sf", target, link]);
    if (linkResult.status !== 0) {
      writeFileSync(link, readFileSync(target));
      chmodSync(link, 0o755);
    }
  }
}

test("framekit skill list/get/path expose catalogue and hide disabled skills", () => {
  const home = tempDir("skills");
  try {
    writeUserSkill(home, "acme", "style");
    const list = runCli(home, ["skill", "list", "--json"]);
    assert.equal(list.status, 0, list.stderr);
    const parsed = JSON.parse(list.stdout) as {
      count: number;
      skills: Array<{ uid: string; locked: boolean }>;
    };
    const uids = parsed.skills.map((skill) => skill.uid);
    assert.deepEqual(uids.slice(0, 2), [
      "framekit/core",
      "framekit/hyperframes",
    ]);
    assert.ok(uids.includes("acme/style"));
    assert.ok(
      parsed.skills.find((skill) => skill.uid === "framekit/core")?.locked,
    );

    const human = runCli(home, ["skill", "list"]);
    assert.equal(human.status, 0);
    assert.match(human.stdout, /framekit\/core —/);

    const get = runCli(home, ["skill", "get", "hyperframes", "--json"]);
    assert.equal(get.status, 0, get.stderr);
    const parsedGet = JSON.parse(get.stdout) as {
      uid: string;
      body: string;
      files: string[];
    };
    assert.equal(parsedGet.uid, "framekit/hyperframes");
    assert.match(parsedGet.body, /Framekit CLI \(offline\)/);
    assert.ok(parsedGet.files.includes("SKILL.md"));

    const path = runCli(home, ["skill", "path", "acme/style"]);
    assert.equal(path.status, 0);
    assert.match(path.stdout.trim(), /skills\/acme\/style$/);

    writeFileSync(
      join(home, "skills-state.json"),
      JSON.stringify({ schemaVersion: 1, disabled: ["acme/style"] }),
    );
    const disabled = runCli(home, ["skill", "get", "acme/style", "--json"]);
    assert.equal(disabled.status, 3);
    const disabledJson = JSON.parse(disabled.stdout) as {
      ok: boolean;
      error: { code: string };
    };
    assert.equal(disabledJson.ok, false);
    assert.equal(disabledJson.error.code, "skill_disabled");
    const listAfter = JSON.parse(
      runCli(home, ["skill", "list", "--json"]).stdout,
    ) as {
      skills: Array<{ uid: string }>;
    };
    assert.ok(!listAfter.skills.some((skill) => skill.uid === "acme/style"));

    const missing = runCli(home, ["skill", "get", "nope/none", "--json"]);
    assert.equal(missing.status, 3);
    const ambiguous = runCli(home, ["skill", "get", "hyperframes", "--json"]);
    assert.equal(ambiguous.status, 0);

    const bad = runCli(home, ["skill", "bogus"]);
    assert.equal(bad.status, 1);
    assert.match(bad.stderr, /validation_error/);
  } finally {
    rmSync(home, { recursive: true, force: true });
  }
});

test("framekit hf runs bundled HyperFrames offline and blocks network commands", () => {
  const home = tempDir("hf");
  const project = makeProject(home);
  try {
    const version = runCli(home, ["hf", "--version"], { cwd: project });
    assert.equal(version.status, 0, version.stderr);
    assert.match(version.stdout, /0\.10\.63/);

    const lint = runCli(
      home,
      ["hf", "lint", join(repoRoot, "test-fixtures/projects/render"), "--json"],
      { cwd: project },
    );
    assert.equal(lint.status, 0, lint.stderr);
    const lintJson = JSON.parse(lint.stdout) as {
      ok: boolean;
      errorCount: number;
      _meta?: { updateAvailable?: boolean };
    };
    assert.equal(lintJson.ok, true);
    assert.equal(lintJson.errorCount, 0);
    assert.equal(lintJson._meta?.updateAvailable, false);

    for (const command of ["cloud", "share", "upgrade", "events", "skills"]) {
      const blocked = runCli(home, ["hf", command, "--json"], { cwd: project });
      assert.equal(blocked.status, 1, `${command} should be blocked`);
      assert.match(blocked.stdout + blocked.stderr, /offline_command/);
    }

    const missing = runCli(home, ["look", "--at", "0.5"], { cwd: project });
    assert.equal(missing.status, 2);
    assert.match(missing.stderr, /component_missing/);
    const render = runCli(home, ["render", "--json"], { cwd: project });
    assert.equal(render.status, 2);
    assert.equal(
      (JSON.parse(render.stdout) as { error: { code: string } }).error.code,
      "component_missing",
    );

    const info = runCli(home, ["project", "info", "--json"], { cwd: project });
    assert.equal(info.status, 0, info.stderr);
    const parsedInfo = JSON.parse(info.stdout) as {
      name: string;
      width: number;
      fps: number;
      skills: string[];
    };
    assert.equal(parsedInfo.name, "CLI Project");
    assert.equal(parsedInfo.width, 1920);
    assert.equal(parsedInfo.fps, 30);
    assert.ok(parsedInfo.skills.includes("framekit/hyperframes"));
  } finally {
    rmSync(home, { recursive: true, force: true });
  }
});

test("project hyperframes shim makes npx resolve the bundled CLI offline", () => {
  const home = tempDir("shim");
  const project = makeProject(home);
  try {
    const shim = ensureProjectHyperframesShim(project);
    assert.equal(shim.managed, true);
    assert.ok(existsSync(join(project, "node_modules", ".bin", "hyperframes")));
    const run = spawnSync(shim.path, ["--version"], {
      cwd: project,
      encoding: "utf8",
      env: {
        ...process.env,
        FRAMEKIT_HOME: home,
        FRAMEKIT_APP_RESOURCES: resources,
      },
    });
    assert.equal(run.status, 0, run.stderr);
    assert.match(run.stdout, /0\.10\.63/);
    // A second call is idempotent and keeps the managed marker.
    const again = ensureProjectHyperframesShim(project);
    assert.equal(again.created, false);
    assert.equal(again.managed, true);
  } finally {
    rmSync(home, { recursive: true, force: true });
  }
});

function findHeadlessDir(): string | null {
  const candidates = [
    join(
      process.env.HOME ?? "",
      ".cache/hyperframes/chrome/chrome-headless-shell/mac-158.0.8127.107/chrome-headless-shell-mac-x64",
    ),
  ];
  return (
    candidates.find((candidate) =>
      existsSync(join(candidate, "chrome-headless-shell")),
    ) ?? null
  );
}

function toolPath(name: string): string | null {
  const result = spawnSync("which", [name], { encoding: "utf8" });
  if (result.status !== 0) return null;
  const path = result.stdout.trim();
  return path && existsSync(path) ? path : null;
}

function pngSize(path: string): { width: number; height: number } {
  const bytes = readFileSync(path);
  assert.equal(bytes.subarray(1, 4).toString("ascii"), "PNG");
  return { width: bytes.readUInt32BE(16), height: bytes.readUInt32BE(20) };
}

test("framekit look captures real PNG frames when engine components exist", () => {
  const headless = findHeadlessDir();
  const ffmpeg = toolPath("ffmpeg");
  const ffprobe = toolPath("ffprobe");
  if (!headless || !ffmpeg || !ffprobe) {
    console.log("skipping real look test: headless Chrome/FFmpeg not found");
    return;
  }
  const home = tempDir("look");
  const project = makeProject(home);
  try {
    spawnSync("cp", [
      "-R",
      `${join(repoRoot, "test-fixtures/projects/render")}/.`,
      project,
    ]);
    const chromeDir = join(
      home,
      "runtime",
      "components",
      "chromium",
      "158.0.8127.107",
    );
    mkdirSync(chromeDir, { recursive: true });
    spawnSync("cp", ["-R", headless, join(chromeDir, "chrome-headless-shell")]);
    writeFileSync(
      join(chromeDir, ".framekit-component.json"),
      JSON.stringify({
        schemaVersion: 1,
        component: "chromium",
        version: "158.0.8127.107",
        installedAt: "2026-01-01T00:00:00Z",
        totalBytes: 1,
        artifacts: [],
        executables: [
          {
            name: "chrome-headless-shell",
            relPath: "chrome-headless-shell/chrome-headless-shell",
          },
        ],
      }),
    );
    writeReceipt(home, "ffmpeg", "6.1.1", { ffmpeg, ffprobe });
    const outDir = join(home, "looks");
    const look = runCli(
      home,
      ["look", "--at", "0,1", "--out", outDir, "--json"],
      { cwd: project },
    );
    assert.equal(look.status, 0, look.stderr || look.stdout);
    const parsed = JSON.parse(look.stdout) as {
      ok: boolean;
      frames: Array<{ path: string; time: number }>;
    };
    assert.equal(parsed.ok, true);
    assert.ok(parsed.frames.length >= 1);
    const first = parsed.frames[0];
    assert.ok(existsSync(first.path));
    const size = pngSize(first.path);
    assert.ok(size.width > 100 && size.height > 100);
  } finally {
    rmSync(home, { recursive: true, force: true });
  }
});
