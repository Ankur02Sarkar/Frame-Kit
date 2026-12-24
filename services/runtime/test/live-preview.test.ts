// Phase 8b live preview engine + media-host live.open/seek/close tests.
// Chrome-dependent cases skip when the managed headless shell is not available.

import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import {
  accessSync,
  existsSync,
  constants as fsConstants,
  mkdtempSync,
  readdirSync,
  rmSync,
  statSync,
} from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

import { LivePreviewError, LivePreviewSession } from "../src/live/preview.ts";

const runtimeRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const repoRoot = resolve(runtimeRoot, "../..");
const hostEntry = join(runtimeRoot, "src", "media-host.ts");
const runtimeScript = join(
  runtimeRoot,
  "node_modules/hyperframes/dist/hyperframe.runtime.iife.js",
);
const renderFixture = join(repoRoot, "test-fixtures/projects/render");
const tracksFixture = join(repoRoot, "test-fixtures/projects/tracks");

function executable(path: string): boolean {
  try {
    accessSync(path, fsConstants.X_OK);
    return statSync(path).isFile();
  } catch {
    return false;
  }
}

function findChrome(): string | null {
  const explicit =
    process.env.FRAMEKIT_CHROME_PATH ?? process.env.HYPERFRAMES_BROWSER_PATH;
  if (explicit && executable(explicit)) return explicit;
  const candidates: string[] = [];
  const walk = (dir: string, depth = 0) => {
    if (depth > 7 || !existsSync(dir)) return;
    let entries: string[] = [];
    try {
      entries = readdirSync(dir);
    } catch {
      return;
    }
    for (const entry of entries) {
      const path = join(dir, entry);
      if (entry === "chrome-headless-shell" && executable(path)) {
        candidates.push(path);
        return;
      }
    }
    for (const entry of entries) {
      const path = join(dir, entry);
      try {
        if (statSync(path).isDirectory()) walk(path, depth + 1);
      } catch {
        // ignore
      }
    }
  };
  walk(join(homedir(), ".cache", "hyperframes", "chrome"));
  if (process.env.FRAMEKIT_HOME) {
    walk(join(process.env.FRAMEKIT_HOME, "runtime", "components"));
  }
  return candidates[0] ?? null;
}

const chrome = findChrome();

test("live preview rejects a missing Chrome or invalid project with typed errors", async () => {
  const missing = new LivePreviewSession({
    chromePath: "/nonexistent/chrome-headless-shell",
    projectDir: renderFixture,
    width: 640,
    height: 360,
    frameDir: join(tmpdir(), `fk-live-missing-${Date.now()}`),
    runtimeScript,
  });
  await assert.rejects(
    () => missing.open(),
    (error: unknown) =>
      error instanceof LivePreviewError && error.code === "component_missing",
  );
  const invalid = new LivePreviewSession({
    chromePath: chrome ?? "/nonexistent/chrome-headless-shell",
    projectDir: join(tmpdir(), "framekit-not-a-project"),
    width: 640,
    height: 360,
    frameDir: join(tmpdir(), `fk-live-invalid-${Date.now()}`),
    runtimeScript,
  });
  await assert.rejects(
    () => invalid.open(),
    (error: unknown) =>
      error instanceof LivePreviewError && error.code === "invalid_project",
  );
});

test("live preview opens the render fixture, seeks distinct frames and cleans up", {
  skip: chrome === null ? "Chrome headless shell not available" : false,
}, async () => {
  const frameDir = join(tmpdir(), `fk-live-render-${Date.now()}`);
  const session = new LivePreviewSession({
    chromePath: chrome as string,
    projectDir: renderFixture,
    width: 640,
    height: 360,
    compositionWidth: 640,
    compositionHeight: 360,
    duration: 2,
    frameDir,
    runtimeScript,
  });
  try {
    const info = await session.open();
    assert.equal(info.playerMode, "runtime");
    assert.equal(info.runtimeInjected, true);
    assert.deepEqual(info.timelineKeys, ["render-fixture"]);
    assert.equal(info.width, 640);
    assert.equal(info.height, 360);
    const first = await session.seek(0);
    assert.equal(first.presentedTime, 0);
    assert.ok(existsSync(first.framePath));
    assert.ok(first.bytes > 500);
    const firstBytes = statSync(first.framePath).size;
    const later = await session.seek(0.6);
    assert.equal(later.presentedTime, 0.6);
    assert.ok(
      later.bytes > firstBytes,
      "animated frame should contain more detail",
    );
    assert.ok(later.captureMs < 500, `capture took ${later.captureMs}ms`);
    assert.ok(session.chromePid !== undefined);
  } finally {
    await session.close();
  }
  assert.equal(existsSync(frameDir), false);
});

test("live preview injects the HyperFrames runtime for nested compositions", {
  skip: chrome === null ? "Chrome headless shell not available" : false,
}, async () => {
  const frameDir = join(tmpdir(), `fk-live-tracks-${Date.now()}`);
  const session = new LivePreviewSession({
    chromePath: chrome as string,
    projectDir: tracksFixture,
    width: 960,
    height: 540,
    compositionWidth: 1920,
    compositionHeight: 1080,
    duration: 4,
    frameDir,
    runtimeScript,
  });
  try {
    const info = await session.open();
    assert.equal(info.playerMode, "runtime");
    assert.ok(info.subcompositions >= 1);
    assert.equal(info.width, 960);
    assert.equal(info.height, 540);
    const frame = await session.seek(0.5);
    assert.equal(frame.presentedTime, 0.5);
    assert.ok(frame.bytes > 1000);
  } finally {
    await session.close();
  }
});

interface Pending {
  resolve: (value: unknown) => void;
  reject: (error: Error & { code?: number }) => void;
}

class HostClient {
  child = spawn(process.execPath, [hostEntry], {
    cwd: runtimeRoot,
    stdio: ["pipe", "pipe", "pipe"],
  });
  private nextId = 1;
  private pending = new Map<number, Pending>();
  private buffer = "";
  stderr = "";

  constructor() {
    this.child.stdout.setEncoding("utf8");
    this.child.stdout.on("data", (chunk: string) => {
      this.buffer += chunk;
      let newline = this.buffer.indexOf("\n");
      while (newline >= 0) {
        const line = this.buffer.slice(0, newline);
        this.buffer = this.buffer.slice(newline + 1);
        newline = this.buffer.indexOf("\n");
        if (!line.trim()) continue;
        const message = JSON.parse(line) as {
          id?: number;
          result?: unknown;
          error?: { code: number; message: string };
        };
        if (typeof message.id !== "number") continue;
        const pending = this.pending.get(message.id);
        if (!pending) continue;
        this.pending.delete(message.id);
        if (message.error) {
          const error = new Error(message.error.message) as Error & {
            code?: number;
          };
          error.code = message.error.code;
          pending.reject(error);
        } else {
          pending.resolve(message.result);
        }
      }
    });
    this.child.stderr.setEncoding("utf8");
    this.child.stderr.on("data", (chunk: string) => {
      this.stderr += chunk;
    });
  }

  send(method: string, params: Record<string, unknown>): Promise<unknown> {
    const id = this.nextId++;
    return new Promise((resolvePromise, reject) => {
      this.pending.set(id, { resolve: resolvePromise, reject });
      this.child.stdin.write(
        `${JSON.stringify({ jsonrpc: "2.0", id, method, params })}\n`,
      );
    });
  }

  async close(): Promise<void> {
    this.child.stdin.end();
    await new Promise<void>((resolvePromise) => {
      if (this.child.exitCode !== null) {
        resolvePromise();
        return;
      }
      const timer = setTimeout(() => {
        this.child.kill("SIGKILL");
      }, 3000);
      this.child.once("exit", () => {
        clearTimeout(timer);
        resolvePromise();
      });
    });
  }
}

test("media-host live.open/live.seek/live.close streams frames over JSON-RPC", {
  skip: chrome === null ? "Chrome headless shell not available" : false,
}, async () => {
  const temp = mkdtempSync(join(tmpdir(), "fk-live-host-"));
  const host = new HostClient();
  try {
    await host.send("initialize", {
      components: { chromePath: chrome },
      cacheDir: join(temp, "cache"),
      extractCacheDir: join(temp, "extract"),
      liveDir: join(temp, "live"),
    });
    const opened = (await host.send("live.open", {
      projectDir: renderFixture,
      width: 640,
      height: 360,
      compositionWidth: 640,
      compositionHeight: 360,
      fps: 30,
      duration: 2,
    })) as Record<string, unknown>;
    assert.equal(opened.ok, true);
    assert.equal(opened.playerMode, "runtime");
    assert.deepEqual(opened.timelineKeys, ["render-fixture"]);
    assert.equal(typeof opened.sessionId, "string");
    const frame = (await host.send("live.seek", { time: 0.5 })) as Record<
      string,
      unknown
    >;
    assert.equal(frame.ok, true);
    assert.equal(frame.time, 0.5);
    assert.equal(frame.width, 640);
    assert.equal(typeof frame.framePath, "string");
    assert.ok(existsSync(String(frame.framePath)));
    assert.ok(Number(frame.bytes) > 500);
    assert.equal(typeof frame.captureMs, "number");
    const closed = (await host.send("live.close", {})) as Record<
      string,
      unknown
    >;
    assert.equal(closed.ok, true);
    await assert.rejects(
      () => host.send("live.seek", { time: 0.2 }),
      (error: Error & { code?: number }) =>
        error.code === -32600 && /not open/i.test(error.message),
    );
    await assert.rejects(
      () =>
        host.send("live.open", {
          projectDir: join(temp, "missing"),
          width: 640,
          height: 360,
        }),
      (error: Error & { code?: number }) => error.code === -32021,
    );
  } finally {
    await host.close();
    try {
      rmSync(temp, { recursive: true, force: true, maxRetries: 3 });
    } catch {
      // ignore cleanup race
    }
  }
});
