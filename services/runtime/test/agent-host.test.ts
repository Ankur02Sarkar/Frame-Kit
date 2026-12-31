// Phase 3 agent-host tests: fake harness detection/version gates, manual locate, Terminal
// sign-in, model catalogs/cache/backoff, session streaming, permissions, cancel, crash,
// transcripts/resume, attachments, guidance and redaction.

import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import {
  chmodSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  realpathSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

import {
  BACKOFF_MS,
  CATALOG_TTL_MS,
  CatalogCache,
  normalizeCatalogResponse,
  normalizeChoices,
  normalizeConfigOptions,
} from "../src/agent/catalog.ts";
import { guidanceFingerprint } from "../src/agent/guidance.ts";
import {
  buildSpawnPlan,
  HARNESSES,
  parseVersion,
} from "../src/agent/harness.ts";

const runtimeRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const repoRoot = resolve(runtimeRoot, "../..");
const fakeHarnessPath = join(
  runtimeRoot,
  "test",
  "fixtures",
  "fake-harness.mjs",
);
const hostEntry = join(runtimeRoot, "src", "agent-host.ts");

interface Pending {
  resolve: (value: unknown) => void;
  reject: (error: unknown) => void;
}

interface Notification {
  method: string;
  params: Record<string, unknown>;
}

class Client {
  child;
  private nextId = 1;
  private pending = new Map<number, Pending>();
  notifications: Notification[] = [];
  stderr = "";
  private buffer = "";
  private waiters: Array<() => void> = [];

  constructor(env: Record<string, string> = {}) {
    this.child = spawn(process.execPath, [hostEntry], {
      cwd: runtimeRoot,
      stdio: ["pipe", "pipe", "pipe"],
      env: { ...process.env, ...env },
    });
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
          error?: { code: number; message: string; data?: unknown };
          method?: string;
          params?: Record<string, unknown>;
        };
        if (typeof message.id === "number") {
          const pending = this.pending.get(message.id);
          if (!pending) continue;
          this.pending.delete(message.id);
          if (message.error) {
            const error = new Error(message.error.message) as Error & {
              code?: number;
              data?: unknown;
            };
            error.code = message.error.code;
            error.data = message.error.data;
            pending.reject(error);
          } else {
            pending.resolve(message.result);
          }
        } else if (message.method) {
          this.notifications.push({
            method: message.method,
            params: message.params ?? {},
          });
          for (const waiter of this.waiters.splice(0)) waiter();
        }
      }
    });
    this.child.stderr.setEncoding("utf8");
    this.child.stderr.on("data", (chunk: string) => {
      this.stderr += chunk;
    });
  }

  request(
    method: string,
    params: Record<string, unknown> = {},
  ): Promise<unknown> {
    const id = this.nextId++;
    return new Promise((resolvePromise, reject) => {
      this.pending.set(id, { resolve: resolvePromise, reject });
      this.child.stdin.write(
        `${JSON.stringify({ jsonrpc: "2.0", id, method, params })}\n`,
      );
    });
  }

  async waitFor(
    predicate: (notification: Notification) => boolean,
    description: string,
    timeoutMs = 5000,
  ): Promise<Notification> {
    const started = Date.now();
    for (;;) {
      const found = this.notifications.find(predicate);
      if (found) return found;
      if (Date.now() - started > timeoutMs) {
        throw new Error(
          `timed out waiting for ${description}; notifications: ${JSON.stringify(
            this.notifications.map((note) => ({
              method: note.method,
              sessionId: note.params.sessionId,
              type: (note.params.event as { type?: string } | undefined)?.type,
              cardState: (note.params.card as { state?: string } | undefined)
                ?.state,
            })),
          )}`,
        );
      }
      await new Promise<void>((resolvePromise) => {
        const timer = setTimeout(resolvePromise, 25);
        timer.unref();
        this.waiters.push(resolvePromise);
      });
    }
  }

  sessionEvents(sessionId?: string): Array<Record<string, unknown>> {
    return this.notifications
      .filter((note) => note.method === "session.event")
      .filter((note) => !sessionId || note.params.sessionId === sessionId)
      .map((note) => note.params.event as Record<string, unknown>);
  }

  async waitForEvent(
    sessionId: string,
    type: string,
    extra?: (event: Record<string, unknown>) => boolean,
    timeoutMs = 5000,
  ): Promise<Record<string, unknown>> {
    const started = Date.now();
    for (;;) {
      const found = this.sessionEvents(sessionId).find(
        (event) => event.type === type && (!extra || extra(event)),
      );
      if (found) return found;
      if (Date.now() - started > timeoutMs) {
        throw new Error(
          `timed out waiting for ${type}; events: ${JSON.stringify(
            this.sessionEvents(sessionId).map((event) => event.type),
          )}`,
        );
      }
      await new Promise<void>((resolvePromise) => {
        const timer = setTimeout(resolvePromise, 25);
        timer.unref();
        this.waiters.push(resolvePromise);
      });
    }
  }

  clearNotifications(): void {
    this.notifications = [];
  }

  close(): void {
    this.child.stdin.end();
    this.child.kill();
  }
}

interface FakeHarnessOptions {
  name?: string;
  version?: string;
  env?: Record<string, string>;
  auth?: string;
  authFile?: string;
}

function makeFakeHarness(root: string, options: FakeHarnessOptions = {}) {
  const name = options.name ?? "opencode";
  const binDir = join(root, "bin");
  mkdirSync(binDir, { recursive: true });
  const authFile = options.authFile ?? join(root, `${name}-auth.txt`);
  if (options.auth !== undefined || !existsSync(authFile)) {
    writeFileSync(authFile, options.auth ?? "authenticated");
  }
  const path = join(binDir, name);
  const env: Record<string, string> = {
    FAKE_HARNESS_VERSION: options.version ?? "2.6.7",
    FAKE_AUTH_STATE_FILE: authFile,
    ...(options.env ?? {}),
  };
  const lines = [
    "#!/bin/sh",
    ...Object.entries(env).map(
      ([key, value]) => `export ${key}='${value.replace(/'/g, `'\\''`)}'`,
    ),
    `exec '${process.execPath}' '${fakeHarnessPath}' "$@"`,
  ];
  writeFileSync(path, `${lines.join("\n")}\n`);
  chmodSync(path, 0o755);
  return { binDir, path, authFile, env };
}

function makeProject(root: string, name = "project"): string {
  const dir = join(root, name);
  mkdirSync(join(dir, ".framekit"), { recursive: true });
  writeFileSync(
    join(dir, ".framekit", "project.json"),
    JSON.stringify({
      id: name,
      name: "Test project",
      slug: "test",
      schemaVersion: 1,
    }),
  );
  writeFileSync(join(dir, "index.html"), "<html></html>");
  return dir;
}

function makeTerminalOpener(root: string, authFileToSet?: string): string {
  const opener = join(root, "fake-opener.mjs");
  writeFileSync(
    opener,
    `#!/usr/bin/env node
import { readFileSync, writeFileSync } from "node:fs";
const scriptPath = process.argv[2];
const log = {
  args: process.argv.slice(2),
  script: readFileSync(scriptPath, "utf8"),
  scriptMode: (await import("node:fs")).statSync(scriptPath).mode & 0o777,
};
writeFileSync(process.env.FAKE_OPEN_LOG, JSON.stringify(log));
${
  authFileToSet
    ? `writeFileSync(${JSON.stringify(authFileToSet)}, "authenticated");`
    : ""
}
`,
  );
  chmodSync(opener, 0o755);
  return opener;
}

function makeFakeAdapter(root: string, env: Record<string, string>): string {
  const adapter = join(root, "fake-adapter.mjs");
  writeFileSync(
    adapter,
    `#!/usr/bin/env node
import { spawn } from "node:child_process";
import { writeFileSync } from "node:fs";
if (process.argv.includes("--version")) {
  process.stdout.write("adapter 1.0.0\\n");
  process.exit(0);
}
if (process.env.FAKE_ADAPTER_LOG) {
  writeFileSync(
    process.env.FAKE_ADAPTER_LOG,
    JSON.stringify({ argv: process.argv.slice(2), env: process.env.FAKE_ADAPTER_ENV_LOG ? process.env[process.env.FAKE_ADAPTER_ENV_LOG] : null }),
  );
}
const child = spawn(${JSON.stringify(process.execPath)}, [${JSON.stringify(fakeHarnessPath)}], {
  stdio: "inherit",
  env: { ...process.env, ...${JSON.stringify(env)} },
});
child.on("exit", (code, signal) => process.exit(code ?? (signal ? 1 : 0)));
`,
  );
  chmodSync(adapter, 0o755);
  return adapter;
}

function initParams(
  dataDir: string,
  extra: Record<string, unknown> = {},
): Record<string, unknown> {
  return {
    dataDir,
    guidancePath: join(
      resolve(runtimeRoot, "../.."),
      "apps/desktop/resources/prompts/system.md",
    ),
    ...extra,
  };
}

interface ScanResult {
  harnesses: Array<Record<string, unknown>>;
}

function cardOf(scan: ScanResult, id: string): Record<string, unknown> {
  const card = scan.harnesses.find((entry) => entry.id === id);
  assert.ok(card, `missing card ${id}`);
  return card;
}

async function openOpencode(
  client: Client,
  projectDir: string,
  extra: Record<string, unknown> = {},
) {
  return (await client.request("session.open", {
    harness: "opencode",
    cwd: projectDir,
    ...extra,
  })) as {
    sessionId: string;
    configOptions: Array<Record<string, unknown>>;
    resumed: boolean;
  };
}

// ---------------------------------------------------------------------------
// Pure helper tests
// ---------------------------------------------------------------------------

test("model catalog normalization flattens groups, dedupes and adapts legacy shapes", () => {
  const choices = normalizeChoices([
    { value: "a", name: "A" },
    { value: "a", name: "Duplicate A" },
    {
      name: "Group B",
      options: [
        { value: "b", name: "B one", description: "desc" },
        { value: "c", name: "C one" },
      ],
    },
  ]);
  assert.deepEqual(
    choices.map((choice) => [choice.value, choice.name, choice.group ?? null]),
    [
      ["a", "A", null],
      ["b", "B one · Group B", "Group B"],
      ["c", "C one · Group B", "Group B"],
    ],
  );

  const options = normalizeConfigOptions([
    {
      id: "model",
      name: "Model",
      category: "model",
      type: "select",
      currentValue: "a",
      options: [{ value: "a", name: "A" }],
    },
    { id: "fast", name: "Fast", type: "boolean", currentValue: true },
  ]);
  assert.equal(options[0].category, "model");
  assert.equal(options[1].type, "boolean");
  assert.equal(options[1].currentValue, true);

  const legacy = normalizeCatalogResponse({
    models: {
      currentModelId: "m1",
      availableModels: [
        { modelId: "m1", name: "One" },
        { modelId: "m1", name: "Duplicate" },
        { modelId: "m2", name: "Two" },
      ],
    },
    modes: {
      currentModeId: "ask",
      availableModes: [{ id: "ask", name: "Ask" }],
    },
  });
  assert.equal(
    legacy.find((option) => option.id === "model")?.currentValue,
    "m1",
  );
  assert.equal(
    legacy.find((option) => option.id === "model")?.options.length,
    2,
  );
  assert.equal(
    legacy.find((option) => option.id === "mode")?.options.length,
    1,
  );
});

test("catalog cache TTL, backoff schedule, serialization and persistence", async () => {
  const root = mkdtempSync(join(tmpdir(), "fk-catalog-"));
  try {
    let now = 1000;
    const cachePath = join(root, "agent-catalogs.json");
    const cache = new CatalogCache(cachePath, () => now);
    assert.equal(cache.isFresh("opencode"), false);
    const entry = cache.recordSuccess(
      "opencode",
      "ready",
      ["Account"],
      [],
      "Agent",
    );
    assert.equal(entry.revision, 1);
    assert.equal(cache.isFresh("opencode"), true);
    now += CATALOG_TTL_MS - 1;
    assert.equal(cache.isFresh("opencode"), true);
    now += 2;
    assert.equal(cache.isFresh("opencode"), false);

    now = 10_000;
    for (let index = 0; index < BACKOFF_MS.length; index += 1) {
      const failed = cache.recordFailure("opencode", `fail ${index}`);
      assert.equal(failed.failureCount, index + 1);
      assert.equal(failed.nextAttemptAt, now + BACKOFF_MS[index]);
      assert.equal(cache.backoffActive("opencode"), true);
      now = failed.nextAttemptAt ?? now;
      assert.equal(cache.backoffActive("opencode"), false);
    }
    cache.clearError("opencode");
    assert.equal(cache.entry("opencode")?.error, null);
    assert.equal(cache.entry("opencode")?.nextAttemptAt, null);

    // Persistence roundtrip and revision preserved from previous entry.
    now = 20_000;
    cache.recordSuccess("opencode", "ready", [], [], "Agent");
    const reloaded = new CatalogCache(cachePath, () => now);
    assert.equal(reloaded.entry("opencode")?.revision, 2);

    // Concurrent probes for the same harness share one task.
    let calls = 0;
    let release!: () => void;
    const gate = new Promise<void>((resolvePromise) => {
      release = resolvePromise;
    });
    const first = cache.runSerialized("opencode", async () => {
      calls += 1;
      await gate;
      return "done";
    });
    const second = cache.runSerialized("opencode", async () => {
      calls += 1;
      return "other";
    });
    release();
    assert.deepEqual(await Promise.all([first, second]), ["done", "done"]);
    assert.equal(calls, 1);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test("version parsing and adapter spawn plans", () => {
  assert.equal(parseVersion("opencode v2.6.7")?.raw, "2.6.7");
  assert.equal(parseVersion("2.0.32 (Claude Code)")?.raw, "2.0.32");
  assert.equal(parseVersion("1.4.10")?.raw, "1.4.10");
  assert.equal(parseVersion("no version here"), null);

  const claude = buildSpawnPlan(HARNESSES.claude, "/tmp/claude-bin", {
    claude: "/tmp/fake-adapter.mjs",
  });
  assert.equal(claude.command, process.execPath);
  assert.deepEqual(claude.args, ["/tmp/fake-adapter.mjs"]);
  assert.equal(claude.env.CLAUDE_CODE_EXECUTABLE, "/tmp/claude-bin");
  assert.equal(claude.mode, "adapter");

  const opencode = buildSpawnPlan(
    HARNESSES.opencode,
    "/usr/local/bin/opencode",
  );
  assert.equal(opencode.command, "/usr/local/bin/opencode");
  assert.deepEqual(opencode.args, ["acp"]);
  assert.equal(opencode.mode, "native");
});

// ---------------------------------------------------------------------------
// Harness detection, version gates and locate
// ---------------------------------------------------------------------------

test("harness detection, version gates and manual locate", async () => {
  const root = mkdtempSync(join(tmpdir(), "fk-agent-detect-"));
  const dataDir = join(root, "data");
  const binDir = join(root, "bin");
  makeFakeHarness(root, { name: "opencode", version: "2.6.7" });
  makeFakeHarness(root, { name: "claude", version: "2.0.32 (Claude Code)" });
  makeFakeHarness(root, { name: "agy", version: "1.4.10" });
  const client = new Client();
  try {
    await client.request(
      "initialize",
      initParams(dataDir, { searchDirs: [binDir] }),
    );
    const scan = (await client.request("harness.scan", {
      overrides: {},
    })) as ScanResult;
    const opencode = cardOf(scan, "opencode");
    assert.equal(opencode.state, "ready");
    assert.equal(opencode.installed, true);
    assert.equal(opencode.version, "2.6.7");
    assert.equal(opencode.modelCount, 2);
    assert.equal(opencode.currentModel, "model-fast");
    assert.equal(opencode.canSignIn, false);
    assert.deepEqual(opencode.searchedPaths, [binDir]);

    const claude = cardOf(scan, "claude");
    assert.equal(claude.state, "outdated");
    assert.equal(claude.version, "2.0.32");
    assert.match(String(claude.statusMessage), /2\.1\.308/);
    const agy = cardOf(scan, "antigravity");
    assert.equal(agy.state, "outdated");
    assert.equal(agy.version, "1.4.10");
    const codex = cardOf(scan, "codex");
    assert.equal(codex.state, "missing");
    assert.equal(codex.installed, false);
    assert.deepEqual(codex.searchedPaths, [binDir]);

    // Invalid manual locate paths are rejected with a reason.
    const notExecutable = join(root, "notes.txt");
    writeFileSync(notExecutable, "hello");
    await assert.rejects(
      client.request("harness.locate", {
        harness: "codex",
        path: notExecutable,
      }),
      (error: Error & { code?: number }) => error.code === -32602,
    );
    await assert.rejects(
      client.request("harness.locate", {
        harness: "codex",
        path: join(root, "nope"),
      }),
      (error: Error & { code?: number }) => error.code === -32602,
    );

    // Valid alternate version override is accepted and used until reset.
    const alternateRoot = join(root, "alt");
    const alt = makeFakeHarness(alternateRoot, {
      name: "opencode",
      version: "2.6.9",
    });
    const located = (await client.request("harness.locate", {
      harness: "opencode",
      path: alt.path,
    })) as Record<string, unknown>;
    assert.equal(located.ok, true);
    assert.equal(located.version, "2.6.9");
    const card = located.card as Record<string, unknown>;
    assert.equal(card.path, realpathSync(alt.path));
    assert.equal(card.version, "2.6.9");
    const scan2 = (await client.request("harness.scan", {})) as ScanResult;
    assert.equal(cardOf(scan2, "opencode").version, "2.6.9");
    assert.ok(
      (cardOf(scan2, "opencode").diagnostics as string[]).some((line) =>
        line.includes("manual locate override"),
      ),
    );

    // Reset returns to automatic detection.
    await client.request("harness.locate", { harness: "opencode", path: null });
    const scan3 = (await client.request("harness.scan", {})) as ScanResult;
    const resetCard = cardOf(scan3, "opencode");
    assert.equal(resetCard.path, realpathSync(join(binDir, "opencode")));
    assert.equal(resetCard.version, "2.6.7");
  } finally {
    client.close();
    rmSync(root, { recursive: true, force: true });
  }
});

// ---------------------------------------------------------------------------
// Sign-in in Terminal and polling
// ---------------------------------------------------------------------------

test("terminal sign-in launches argv safely, polls to ready and handles timeout/cancel", async () => {
  const root = mkdtempSync(join(tmpdir(), "fk-agent-signin-"));
  const dataDir = join(root, "data");
  const binDir = join(root, "bin");
  const openLog = join(root, "open-log.json");
  const harness = makeFakeHarness(root, {
    name: "opencode",
    auth: "unauthenticated",
  });
  const opener = makeTerminalOpener(root, harness.authFile);
  const client = new Client({
    FAKE_OPEN_LOG: openLog,
  });
  try {
    await client.request(
      "initialize",
      initParams(dataDir, {
        searchDirs: [binDir],
        terminalOpener: opener,
        signInPollMs: 50,
        signInTimeoutMs: 2000,
      }),
    );
    const scan = (await client.request("harness.scan", {})) as ScanResult;
    const before = cardOf(scan, "opencode");
    assert.equal(before.state, "signed_out");
    assert.equal(before.canSignIn, true);
    assert.match(String(before.statusMessage), /opencode auth login/);

    client.clearNotifications();
    const started = (await client.request("harness.sign_in", {
      harness: "opencode",
    })) as Record<string, unknown>;
    assert.equal(started.started, true);
    assert.equal(started.mode, "terminal");
    assert.deepEqual(started.argv, [
      realpathSync(harness.path),
      "auth",
      "login",
    ]);
    assert.equal(
      started.displayCommand,
      `${realpathSync(harness.path)} auth login`,
    );
    assert.ok(existsSync(String(started.scriptPath)));

    const log = JSON.parse(readFileSync(openLog, "utf8")) as {
      args: string[];
      script: string;
      scriptMode: number;
    };
    assert.deepEqual(log.args, [started.scriptPath]);
    assert.match(log.script, /exec '.*opencode' 'auth' 'login'/);
    assert.equal(log.scriptMode & 0o077, 0, "launcher is user-only");

    // The fake opener writes "authenticated" into the auth file; polling flips to ready.
    const readyNote = await client.waitFor(
      (note) =>
        note.method === "harness.updated" &&
        (note.params.card as { id?: string; state?: string }).id ===
          "opencode" &&
        (note.params.card as { state?: string }).state === "ready",
      "harness ready after sign-in",
    );
    const readyCard = readyNote.params.card as Record<string, unknown>;
    assert.equal(readyCard.signInActive, false);
    assert.equal(readyCard.modelCount, 2);
    assert.ok(
      client.notifications.some(
        (note) =>
          note.method === "harness.updated" &&
          (note.params.card as { signInActive?: boolean }).signInActive ===
            true,
      ),
    );
    assert.equal(
      readFileSync(harness.authFile, "utf8").trim(),
      "authenticated",
    );
    // No credentials or emails ever appear in protocol notifications.
    const serialized = JSON.stringify(client.notifications);
    assert.ok(!serialized.includes("fake@example.invalid"));

    // Terminal auth method advertises args/env and is used when present.
    const termRoot = join(root, "term");
    const termBin = join(termRoot, "bin");
    makeFakeHarness(termRoot, {
      name: "opencode",
      auth: "unauthenticated",
      env: { FAKE_TERMINAL_AUTH: "1" },
    });
    const openLog2 = join(termRoot, "open.json");
    const client2 = new Client({ FAKE_OPEN_LOG: openLog2 });
    try {
      await client2.request(
        "initialize",
        initParams(join(termRoot, "data"), {
          searchDirs: [termBin],
          terminalOpener: makeTerminalOpener(termRoot),
          signInPollMs: 1000,
          signInTimeoutMs: 5000,
        }),
      );
      const signIn = (await client2.request("harness.sign_in", {
        harness: "opencode",
      })) as Record<string, unknown>;
      assert.equal(signIn.mode, "adapter-terminal-auth");
      const argv = signIn.argv as string[];
      assert.deepEqual(argv.slice(1), ["acp", "--login"]);
      const log2 = JSON.parse(readFileSync(openLog2, "utf8")) as {
        script: string;
      };
      assert.match(log2.script, /FAKE_TERMINAL/);
      await client2.request("harness.cancel_sign_in", { harness: "opencode" });
    } finally {
      client2.close();
    }

    // Timeout and cancel paths.
    const timeoutRoot = join(root, "timeout");
    const timeoutBin = join(timeoutRoot, "bin");
    const timeoutHarness = makeFakeHarness(timeoutRoot, {
      name: "opencode",
      auth: "unauthenticated",
    });
    const timeoutClient = new Client({
      FAKE_OPEN_LOG: join(timeoutRoot, "open.json"),
    });
    try {
      await timeoutClient.request(
        "initialize",
        initParams(join(timeoutRoot, "data"), {
          searchDirs: [timeoutBin],
          terminalOpener: makeTerminalOpener(timeoutRoot),
          signInPollMs: 150,
          signInTimeoutMs: 600,
        }),
      );
      await timeoutClient.request("harness.scan", {});
      timeoutClient.clearNotifications();
      const startedTimeout = (await timeoutClient.request("harness.sign_in", {
        harness: "opencode",
      })) as { scriptPath: string };
      const timedOut = await timeoutClient.waitFor(
        (note) =>
          note.method === "harness.updated" &&
          (note.params.card as { lastError?: string | null }).lastError !==
            null &&
          String(
            (note.params.card as { lastError?: string }).lastError,
          ).includes("timed out"),
        "sign-in timeout",
        3000,
      );
      assert.ok(timedOut);
      const afterTimeout = (await timeoutClient.request(
        "harness.scan",
        {},
      )) as ScanResult;
      assert.equal(cardOf(afterTimeout, "opencode").state, "signed_out");
      assert.equal(existsSync(startedTimeout.scriptPath), false);
      assert.equal(
        readFileSync(timeoutHarness.authFile, "utf8").trim(),
        "unauthenticated",
      );

      // Cancel.
      const cancelStarted = (await timeoutClient.request("harness.sign_in", {
        harness: "opencode",
      })) as { scriptPath: string };
      const cancelled = (await timeoutClient.request("harness.cancel_sign_in", {
        harness: "opencode",
      })) as Record<string, unknown>;
      assert.equal(cancelled.cancelled, true);
      assert.equal(existsSync(cancelStarted.scriptPath), false);
    } finally {
      timeoutClient.close();
    }

    // Harnesses with guidance-only sign-in (Codex) never open Terminal.
    const codexRoot = join(root, "codex");
    const codexBin = join(codexRoot, "bin");
    makeFakeHarness(codexRoot, {
      name: "codex",
      version: "0.132.0",
      auth: "unauthenticated",
    });
    const codexClient = new Client();
    try {
      const codexAdapter = makeFakeAdapter(codexRoot, {
        FAKE_HARNESS_VERSION: "0.132.0",
        FAKE_AUTH_STATE_FILE: join(codexRoot, "codex-auth.txt"),
      });
      await codexClient.request(
        "initialize",
        initParams(join(codexRoot, "data"), {
          searchDirs: [codexBin],
          adapterEntries: { codex: codexAdapter },
          harnessOverrides: { opencode: null, claude: null, antigravity: null },
        }),
      );
      const codexScan = (await codexClient.request("harness.scan", {
        overrides: { opencode: null, claude: null, antigravity: null },
      })) as ScanResult;
      const codexCard = cardOf(codexScan, "codex");
      assert.equal(codexCard.state, "signed_out");
      assert.equal(codexCard.canSignIn, false);
      assert.match(String(codexCard.statusMessage), /codex login/);
      const guidance = (await codexClient.request("harness.sign_in", {
        harness: "codex",
      })) as Record<string, unknown>;
      assert.equal(guidance.started, false);
      assert.equal(guidance.mode, "guidance");
      assert.equal(guidance.displayCommand, "codex login");
    } finally {
      codexClient.close();
    }
    void harness;
  } finally {
    client.close();
    rmSync(root, { recursive: true, force: true });
  }
});

// ---------------------------------------------------------------------------
// Model catalogs: grouped, legacy, cache/backoff/refresh
// ---------------------------------------------------------------------------

test("model catalog grouped and legacy layouts, backoff, manual refresh and auth", async () => {
  const root = mkdtempSync(join(tmpdir(), "fk-agent-models-"));
  // Grouped layout.
  const groupedRoot = join(root, "grouped");
  const grouped = makeFakeHarness(groupedRoot, {
    name: "opencode",
    env: { FAKE_MODEL_LAYOUT: "grouped", FAKE_BOOLEAN_OPTION: "1" },
  });
  const client = new Client();
  try {
    await client.request(
      "initialize",
      initParams(join(groupedRoot, "data"), { searchDirs: [grouped.binDir] }),
    );
    const catalog = (await client.request("models.list", {
      harness: "opencode",
      force: true,
    })) as Record<string, unknown>;
    const options = catalog.configOptions as Array<Record<string, unknown>>;
    const model = options.find((option) => option.category === "model");
    assert.ok(model);
    const choices = model.options as Array<Record<string, unknown>>;
    assert.equal(choices.length, 3, "duplicates removed");
    assert.deepEqual(
      choices.map((choice) => choice.value),
      ["model-fast", "model-pro", "model-max"],
    );
    assert.equal(choices[0].name, "Fake Fast · Team A");
    assert.equal(choices[0].group, "Team A");
    assert.equal(catalog.modelCount, 3);
    assert.equal(catalog.currentModel, "model-fast");
    assert.equal(catalog.fromCache, false);
    assert.equal(catalog.error, null);
    const fast = options.find((option) => option.id === "fast_mode");
    assert.equal(fast?.type, "boolean");
    assert.equal(fast?.currentValue, false);

    // A fresh catalog is served from cache without a new probe.
    const cached = (await client.request("models.list", {
      harness: "opencode",
    })) as Record<string, unknown>;
    assert.equal(cached.fromCache, true);
    assert.equal(cached.revision, catalog.revision);
  } finally {
    client.close();
  }

  // Legacy layout.
  const legacyRoot = join(root, "legacy");
  const legacy = makeFakeHarness(legacyRoot, {
    name: "opencode",
    env: { FAKE_MODEL_LAYOUT: "legacy" },
  });
  const legacyClient = new Client();
  try {
    await legacyClient.request(
      "initialize",
      initParams(join(legacyRoot, "data"), { searchDirs: [legacy.binDir] }),
    );
    const catalog = (await legacyClient.request("models.list", {
      harness: "opencode",
      force: true,
    })) as Record<string, unknown>;
    assert.equal(catalog.modelOptionId, "model");
    assert.equal(catalog.currentModel, "legacy-1");
    assert.equal(catalog.modelCount, 2);
    const options = catalog.configOptions as Array<Record<string, unknown>>;
    assert.equal(
      options.find((option) => option.id === "mode")?.currentValue,
      "ask",
    );
  } finally {
    legacyClient.close();
  }

  // Failure -> backoff; manual refresh clears error after the harness recovers.
  const failRoot = join(root, "backoff");
  const failHarness = makeFakeHarness(failRoot, {
    name: "opencode",
    env: { FAKE_NO_OPTIONS: "1", FAKE_NEW_ERROR: "temporary probe failure" },
  });
  const failClient = new Client();
  try {
    const dataDir = join(failRoot, "data");
    await failClient.request(
      "initialize",
      initParams(dataDir, { searchDirs: [failHarness.binDir] }),
    );
    const scan = (await failClient.request("harness.scan", {})) as ScanResult;
    const failedCard = cardOf(scan, "opencode");
    assert.equal(failedCard.state, "error");
    assert.match(String(failedCard.catalogError), /temporary probe failure/);
    assert.ok(failedCard.nextRetryAt);

    const backedOff = (await failClient.request("models.list", {
      harness: "opencode",
    })) as Record<string, unknown>;
    assert.equal(backedOff.fromCache, true);
    assert.equal(backedOff.failureCount, 1);
    assert.match(String(backedOff.error), /temporary probe failure/);
    assert.ok(backedOff.nextRetryAt);

    // Restore the harness by rewriting its wrapper without the failure env.
    makeFakeHarness(failRoot, { name: "opencode" });
    const refreshed = (await failClient.request("models.refresh", {
      harness: "opencode",
    })) as Record<string, unknown>;
    assert.equal(refreshed.error, null);
    assert.equal(refreshed.failureCount, 0);
    assert.equal(refreshed.fromCache, false);
    assert.equal(refreshed.modelCount, 2);
  } finally {
    failClient.close();
  }

  // OpenCode-like harness without auth/status: success implies ready; an auth error
  // from session/new maps to signed_out.
  const noStatusRoot = join(root, "nostatus");
  const noStatus = makeFakeHarness(noStatusRoot, {
    name: "opencode",
    env: { FAKE_NO_AUTH_STATUS: "1" },
  });
  const noStatusClient = new Client();
  try {
    await noStatusClient.request(
      "initialize",
      initParams(join(noStatusRoot, "data"), { searchDirs: [noStatus.binDir] }),
    );
    const scan = (await noStatusClient.request(
      "harness.scan",
      {},
    )) as ScanResult;
    const card = cardOf(scan, "opencode");
    assert.equal(card.state, "ready");
    assert.deepEqual(card.accountLabels, []);
  } finally {
    noStatusClient.close();
  }

  const authErrRoot = join(root, "autherr");
  const authErrHarness = makeFakeHarness(authErrRoot, {
    name: "opencode",
    env: {
      FAKE_NO_AUTH_STATUS: "1",
      FAKE_NO_OPTIONS: "1",
      FAKE_NEW_ERROR: "Authentication required. Run opencode auth login.",
    },
  });
  const authErrClient = new Client();
  try {
    await authErrClient.request(
      "initialize",
      initParams(join(authErrRoot, "data"), {
        searchDirs: [authErrHarness.binDir],
      }),
    );
    const scan = (await authErrClient.request(
      "harness.scan",
      {},
    )) as ScanResult;
    const card = cardOf(scan, "opencode");
    assert.equal(card.state, "signed_out");
    assert.equal(card.canSignIn, true);
    assert.match(String(card.lastError), /Authentication required/);
  } finally {
    authErrClient.close();
  }
  rmSync(root, { recursive: true, force: true });
});

// ---------------------------------------------------------------------------
// Sessions: model switch, streaming, permissions, cancel, transcript, resume
// ---------------------------------------------------------------------------

test("model switches update dependent options and reject invalid values", async () => {
  const root = mkdtempSync(join(tmpdir(), "fk-agent-switch-"));
  const harness = makeFakeHarness(root, { name: "opencode" });
  const project = makeProject(root);
  const client = new Client();
  try {
    await client.request(
      "initialize",
      initParams(join(root, "data"), { searchDirs: [harness.binDir] }),
    );
    const opened = await openOpencode(client, project);
    assert.equal(opened.sessionId, "sess_1");
    const thoughtBefore = opened.configOptions.find(
      (option) => option.category === "thought_level",
    );
    assert.ok(thoughtBefore);
    assert.deepEqual(
      (thoughtBefore.options as Array<Record<string, unknown>>).map(
        (o) => o.value,
      ),
      ["low", "medium"],
    );

    const switched = (await client.request("session.set_model", {
      sessionId: opened.sessionId,
      model: "model-pro",
    })) as Record<string, unknown>;
    const after = switched.configOptions as Array<Record<string, unknown>>;
    assert.equal(
      after.find((option) => option.category === "model")?.currentValue,
      "model-pro",
    );
    const thought = after.find((option) => option.category === "thought_level");
    assert.ok(thought);
    assert.deepEqual(
      (thought.options as Array<Record<string, unknown>>).map((o) => o.value),
      ["medium", "high"],
    );
    assert.equal(thought.currentValue, "medium", "dependent value adjusted");

    const thoughtChanged = (await client.request("session.set_config_option", {
      sessionId: opened.sessionId,
      configId: "thought_level",
      value: "high",
    })) as Record<string, unknown>;
    assert.equal(
      (thoughtChanged.configOptions as Array<Record<string, unknown>>).find(
        (option) => option.category === "thought_level",
      )?.currentValue,
      "high",
    );

    await assert.rejects(
      client.request("session.set_model", {
        sessionId: opened.sessionId,
        model: "does-not-exist",
      }),
      (error: Error & { code?: number }) => error.code === -32033,
    );
    // Rejected value leaves the current option state intact (still model-pro/high).
    await assert.rejects(
      client.request("session.set_config_option", {
        sessionId: opened.sessionId,
        configId: "thought_level",
        value: "low",
      }),
      (error: Error & { code?: number }) => error.code === -32033,
    );
    // Cached catalog was not corrupted by the rejected switch.
    const catalog = (await client.request("models.list", {
      harness: "opencode",
    })) as Record<string, unknown>;
    assert.equal(catalog.currentModel, "model-fast");

    // A config_option_update notification from the agent replaces options too.
    const meta = JSON.parse(
      readFileSync(join(project, ".framekit", "agent.json"), "utf8"),
    ) as Record<string, unknown>;
    assert.equal(meta.model, "model-pro");
  } finally {
    client.close();
    rmSync(root, { recursive: true, force: true });
  }
});

test("session.set_model resolves the harness's own model config option id", async () => {
  const root = mkdtempSync(join(tmpdir(), "fk-agent-model-id-"));
  const harness = makeFakeHarness(root, {
    name: "opencode",
    env: { FAKE_MODEL_ID: "primary_model" },
  });
  const project = makeProject(root);
  const client = new Client();
  try {
    await client.request(
      "initialize",
      initParams(join(root, "data"), { searchDirs: [harness.binDir] }),
    );
    const catalog = (await client.request("models.list", {
      harness: "opencode",
      force: true,
    })) as Record<string, unknown>;
    assert.equal(catalog.modelOptionId, "primary_model");
    const opened = await openOpencode(client, project);
    assert.equal(
      opened.configOptions.find((option) => option.category === "model")?.id,
      "primary_model",
    );
    const switched = (await client.request("session.set_model", {
      sessionId: opened.sessionId,
      model: "model-pro",
    })) as Record<string, unknown>;
    const options = switched.configOptions as Array<Record<string, unknown>>;
    assert.equal(
      options.find((option) => option.category === "model")?.currentValue,
      "model-pro",
    );
    const thought = options.find(
      (option) => option.category === "thought_level",
    );
    assert.ok(thought);
    assert.deepEqual(
      (thought.options as Array<Record<string, unknown>>).map((o) => o.value),
      ["medium", "high"],
    );
  } finally {
    client.close();
    rmSync(root, { recursive: true, force: true });
  }
});

test("session streams events in order, handles permission outcomes, cancel and transcript restore", async () => {
  const root = mkdtempSync(join(tmpdir(), "fk-agent-session-"));
  const harness = makeFakeHarness(root, { name: "opencode" });
  const project = makeProject(root);
  const guidancePath = join(root, "guidance.md");
  writeFileSync(guidancePath, "Custom guidance: stay inside the project.");
  const client = new Client();
  try {
    await client.request(
      "initialize",
      initParams(join(root, "data"), {
        searchDirs: [harness.binDir],
        guidancePath,
      }),
    );
    const opened = await openOpencode(client, project);
    const sessionId = opened.sessionId;

    // Turn 1: allow once.
    const prompt1 = client.request("session.prompt", {
      sessionId,
      text: "Make a title",
    });
    const permissionNote = await client.waitForEvent(
      sessionId,
      "permission_request",
    );
    const message1 = await client.waitForEvent(sessionId, "message_chunk");
    assert.match(String(message1.text), /Working on: Make a title/);
    assert.match(String(message1.text), /guidance=yes/);
    const toolCall = permissionNote.toolCall as Record<string, unknown>;
    assert.equal(toolCall.title, "");
    assert.equal(toolCall.kind, null);
    assert.equal(toolCall.status, null);
    assert.equal(toolCall.rawInput, null);
    assert.ok(
      !JSON.stringify(permissionNote).includes("Edit index.html") &&
        !JSON.stringify(permissionNote).includes("ghp_fakeSecretToken"),
      "permission requests never expose tool titles or command input",
    );
    const options = permissionNote.options as Array<Record<string, unknown>>;
    assert.deepEqual(
      options.map((option) => option.kind),
      ["allow_once", "allow_always", "reject_once"],
    );

    const permissionId = String(permissionNote.permissionId);
    // Invalid option is rejected and leaves the permission pending.
    await assert.rejects(
      client.request("permission.respond", {
        permissionId,
        optionId: "not-an-option",
      }),
      (error: Error & { code?: number }) => error.code === -32602,
    );
    const respond1 = (await client.request("permission.respond", {
      permissionId,
      optionId: "allow-once",
    })) as Record<string, unknown>;
    assert.equal(respond1.outcome, "selected");
    const result1 = (await prompt1) as Record<string, unknown>;
    assert.equal(result1.stopReason, "end_turn");

    const events = client.sessionEvents(sessionId);
    const types = events.map((event) => event.type);
    assert.deepEqual(types.slice(0, 4), [
      "user_prompt",
      "plan",
      "message_chunk",
      "permission_request",
    ]);
    assert.ok(types.includes("permission_resolved"));
    assert.ok(types.includes("usage"));
    assert.ok(
      !types.includes("thought_chunk"),
      "raw reasoning chunks are not emitted to the desktop",
    );
    assert.ok(
      !types.includes("tool_call") && !types.includes("tool_call_update"),
      "execution events are not emitted to the desktop",
    );
    assert.equal(types.at(-1), "turn_complete");
    const chunks = events
      .filter((event) => event.type === "message_chunk")
      .map((event) => String(event.text))
      .join("");
    assert.match(chunks, /Updated the headline/);
    const resolved = events.find(
      (event) => event.type === "permission_resolved",
    );
    assert.equal(resolved?.optionId, "allow-once");

    // Turn 2: deny. Guidance must not be resent.
    client.clearNotifications();
    const prompt2 = client.request("session.prompt", {
      sessionId,
      text: "Second turn",
    });
    const perm2 = await client.waitForEvent(sessionId, "permission_request");
    await client.request("permission.respond", {
      permissionId: String(perm2.permissionId),
      optionId: "reject-once",
    });
    const result2 = (await prompt2) as Record<string, unknown>;
    assert.equal(result2.stopReason, "end_turn");
    const message2 = client
      .sessionEvents(sessionId)
      .filter((event) => event.type === "message_chunk")
      .map((event) => String(event.text))
      .join("");
    assert.match(message2, /guidance=no/);
    assert.match(message2, /Permission was declined/);

    // Turn 3: dismiss permission (cancelled outcome) also unblocks the turn.
    client.clearNotifications();
    const prompt3 = client.request("session.prompt", {
      sessionId,
      text: "Dismiss me",
    });
    const perm3 = await client.waitForEvent(sessionId, "permission_request");
    const dismissed = (await client.request("permission.respond", {
      permissionId: String(perm3.permissionId),
      cancel: true,
    })) as Record<string, unknown>;
    assert.equal(dismissed.outcome, "cancelled");
    const result3 = (await prompt3) as Record<string, unknown>;
    assert.equal(result3.stopReason, "end_turn");

    // Turn 4: cancel while a permission is pending.
    client.clearNotifications();
    const prompt4 = client.request("session.prompt", {
      sessionId,
      text: "Cancel me",
    });
    await client.waitForEvent(sessionId, "permission_request");
    await client.request("session.cancel", { sessionId });
    const result4 = (await prompt4) as Record<string, unknown>;
    assert.equal(result4.stopReason, "cancelled");
    assert.equal(client.sessionEvents(sessionId).at(-1)?.type, "turn_complete");
    assert.equal(
      client.sessionEvents(sessionId).at(-1)?.stopReason,
      "cancelled",
    );

    // Turn 5: cancel a slow streaming turn.
    client.clearNotifications();
    const prompt5 = client.request("session.prompt", {
      sessionId,
      text: "[slow] run",
    });
    await client.waitForEvent(sessionId, "message_chunk");
    await client.request("session.cancel", { sessionId });
    const result5 = (await prompt5) as Record<string, unknown>;
    assert.equal(result5.stopReason, "cancelled");

    // Transcript persists events and metadata; restore returns them.
    const transcriptFile = join(
      project,
      ".framekit",
      "sessions",
      "sess_1.jsonl",
    );
    assert.ok(existsSync(transcriptFile));
    const transcriptText = readFileSync(transcriptFile, "utf8");
    assert.ok(!transcriptText.includes('"tool_call"'));
    assert.ok(!transcriptText.includes('"thought_chunk"'));
    assert.ok(!transcriptText.includes("Checking the composition contract."));
    assert.ok(!transcriptText.includes("Edit index.html"));
    assert.ok(!transcriptText.includes("ghp_fakeSecretToken1234567890"));
    assert.ok(!transcriptText.includes("framekit skill get"));
    assert.ok(!transcriptText.includes("<framekit_reply_rules>"));
    // Legacy transcripts may still contain raw reasoning or execution records.
    writeFileSync(
      transcriptFile,
      `${transcriptText}${JSON.stringify({
        type: "thought_chunk",
        text: "Legacy secret reasoning about index.html",
      })}\n`,
    );
    const restored = (await client.request("session.restore", {
      projectDir: project,
    })) as Record<string, unknown>;
    assert.equal(restored.exists, true);
    assert.equal(restored.harness, "opencode");
    assert.equal(restored.sessionId, "sess_1");
    const restoredEvents = restored.events as Array<Record<string, unknown>>;
    assert.ok(restoredEvents.length >= 15);
    assert.equal(restoredEvents[0].type, "user_prompt");
    assert.equal(restoredEvents[0].text, "Make a title");
    assert.ok(
      restoredEvents.some((event) => event.type === "permission_request"),
    );
    assert.ok(
      !restoredEvents.some((event) =>
        ["tool_call", "tool_call_update", "thought_chunk"].includes(
          String(event.type),
        ),
      ),
      "restored transcripts contain no execution or reasoning events",
    );
    assert.ok(
      !JSON.stringify(restoredEvents).includes("Legacy secret reasoning"),
      "legacy reasoning text is stripped from restored transcripts",
    );
    const meta = JSON.parse(
      readFileSync(join(project, ".framekit", "agent.json"), "utf8"),
    ) as Record<string, unknown>;
    assert.equal(meta.harness, "opencode");
    assert.equal(meta.sessionId, "sess_1");

    // Resume an existing session through session/load when supported.
    await client.request("session.close", { sessionId });
    const resumed = await openOpencode(client, project, {
      resumeSessionId: "sess_1",
    });
    assert.equal(resumed.resumed, true);
    assert.equal(resumed.sessionId, "sess_1");
    await client.request("session.close", { sessionId });
    // Unknown session.
    await assert.rejects(
      client.request("session.cancel", { sessionId: "nope" }),
      (error: Error & { code?: number }) => error.code === -32602,
    );
    // Empty prompt rejected.
    const openedAgain = await openOpencode(client, project);
    await assert.rejects(
      client.request("session.prompt", {
        sessionId: openedAgain.sessionId,
        text: "   ",
      }),
      (error: Error & { code?: number }) => error.code === -32602,
    );
  } finally {
    client.close();
    rmSync(root, { recursive: true, force: true });
  }
});

test("two sessions stream concurrent turns independently", async () => {
  const root = mkdtempSync(join(tmpdir(), "fk-agent-concurrent-"));
  const harness = makeFakeHarness(root, {
    name: "opencode",
    env: { FAKE_UNIQUE_SESSIONS: "1" },
  });
  const projectA = makeProject(root, "project-a");
  const projectB = makeProject(root, "project-b");
  const client = new Client();
  try {
    await client.request(
      "initialize",
      initParams(join(root, "data"), { searchDirs: [harness.binDir] }),
    );
    const first = await openOpencode(client, projectA);
    const second = await openOpencode(client, projectB);
    assert.notEqual(first.sessionId, second.sessionId);

    const promptA = client.request("session.prompt", {
      sessionId: first.sessionId,
      text: "Concurrent A",
    });
    const permA = await client.waitForEvent(
      first.sessionId,
      "permission_request",
    );
    const promptB = client.request("session.prompt", {
      sessionId: second.sessionId,
      text: "Concurrent B",
    });
    const permB = await client.waitForEvent(
      second.sessionId,
      "permission_request",
    );

    // Both sessions have their own streaming events while both turns are open.
    const eventsA = client.sessionEvents(first.sessionId);
    const eventsB = client.sessionEvents(second.sessionId);
    assert.ok(
      eventsA.some(
        (event) =>
          event.type === "message_chunk" &&
          String(event.text).includes("Working on: Concurrent A"),
      ),
    );
    assert.ok(
      eventsB.some(
        (event) =>
          event.type === "message_chunk" &&
          String(event.text).includes("Working on: Concurrent B"),
      ),
    );
    assert.ok(
      !eventsA.some((event) => String(event.text).includes("Concurrent B")),
    );
    assert.ok(
      !eventsB.some((event) => String(event.text).includes("Concurrent A")),
    );

    // Answering one permission does not resolve the other session's turn.
    await client.request("permission.respond", {
      permissionId: String(permA.permissionId),
      optionId: "allow-once",
    });
    const resultA = (await promptA) as Record<string, unknown>;
    assert.equal(resultA.stopReason, "end_turn");
    const settledB = (await Promise.race([
      promptB.then(() => true),
      new Promise<boolean>((resolve) => setTimeout(() => resolve(false), 20)),
    ])) as boolean;
    assert.equal(settledB, false, "session B stays waiting for its permission");

    await client.request("permission.respond", {
      permissionId: String(permB.permissionId),
      optionId: "allow-once",
    });
    const resultB = (await promptB) as Record<string, unknown>;
    assert.equal(resultB.stopReason, "end_turn");
    const finalA = client
      .sessionEvents(first.sessionId)
      .filter((event) => event.type === "message_chunk")
      .map((event) => String(event.text))
      .join("");
    const finalB = client
      .sessionEvents(second.sessionId)
      .filter((event) => event.type === "message_chunk")
      .map((event) => String(event.text))
      .join("");
    assert.match(finalA, /Updated the headline/);
    assert.match(finalB, /Updated the headline/);
    assert.ok(
      !finalB.includes("Concurrent A") && !finalA.includes("Concurrent B"),
    );
  } finally {
    client.close();
    rmSync(root, { recursive: true, force: true });
  }
});

test("process crash reports redacted stderr, unblocks and can restart; auth/logout states work", async () => {
  const root = mkdtempSync(join(tmpdir(), "fk-agent-crash-"));
  const harness = makeFakeHarness(root, { name: "opencode" });
  const project = makeProject(root);
  const dataDir = join(root, "data");
  const client = new Client();
  try {
    await client.request(
      "initialize",
      initParams(dataDir, { searchDirs: [harness.binDir] }),
    );
    const scan = (await client.request("harness.scan", {})) as ScanResult;
    const card = cardOf(scan, "opencode");
    assert.equal(card.state, "ready");
    assert.equal(card.canLogout, true);
    assert.deepEqual(card.accountLabels, ["Fake Account"]);
    assert.ok(
      !JSON.stringify(scan).includes("fake@example.invalid"),
      "account emails are not exposed",
    );

    const opened = await openOpencode(client, project);
    const prompt = client.request("session.prompt", {
      sessionId: opened.sessionId,
      text: "Please [crash] now",
    });
    const crashNote = await client.waitForEvent(
      opened.sessionId,
      "session_error",
      undefined,
      5000,
    );
    assert.equal(crashNote.code, "process_exited");
    const stderrTail = String(crashNote.stderrTail);
    assert.match(stderrTail, /token \[redacted\]/);
    assert.match(stderrTail, /\[redacted-email\]/);
    assert.ok(!stderrTail.includes("sk-secret1234567890"));
    assert.ok(!stderrTail.includes("test@example.com"));
    const result = (await prompt) as Record<string, unknown>;
    assert.equal(result.stopReason, "error");
    const events = client.sessionEvents(opened.sessionId);
    assert.ok(events.some((event) => event.type === "session_error"));
    assert.equal(events.at(-1)?.type, "turn_complete");
    assert.equal(events.at(-1)?.stopReason, "error");

    // A new session restarts cleanly.
    const restarted = await openOpencode(client, project);
    const promptRestart = client.request("session.prompt", {
      sessionId: restarted.sessionId,
      text: "Fresh start",
    });
    const perm = await client.waitForEvent(
      restarted.sessionId,
      "permission_request",
    );
    await client.request("permission.respond", {
      permissionId: String(perm.permissionId),
      optionId: "allow-always",
    });
    assert.equal(
      ((await promptRestart) as Record<string, unknown>).stopReason,
      "end_turn",
    );

    // Logout through ACP updates the card.
    const loggedOut = (await client.request("harness.logout", {
      harness: "opencode",
    })) as Record<string, unknown>;
    assert.equal(
      (loggedOut.card as Record<string, unknown>).state,
      "signed_out",
    );
    assert.equal(
      readFileSync(harness.authFile, "utf8").trim(),
      "unauthenticated",
    );

    // Session errors are reported when the harness is signed out.
    const reauthenticated = makeFakeHarness(root, {
      name: "opencode",
      auth: "unauthenticated",
    });
    void reauthenticated;
    await assert.rejects(
      client.request("session.open", {
        harness: "opencode",
        cwd: project,
      }),
      (error: Error & { code?: number; data?: Record<string, unknown> }) => {
        assert.equal(error.code, -32030);
        assert.equal(error.data?.signInCommand, "opencode auth login");
        return true;
      },
    );

    // Data dir cache holds no emails, tokens or credentials.
    const files = readdirRecursive(dataDir);
    for (const file of files) {
      if (!file.endsWith(".json")) continue;
      const text = readFileSync(file, "utf8");
      assert.ok(!text.includes("fake@example.invalid"), `${file} leaked email`);
      assert.ok(!text.includes("sk-secret"), `${file} leaked token`);
    }
  } finally {
    client.close();
    rmSync(root, { recursive: true, force: true });
  }
});

function readdirRecursive(dir: string): string[] {
  const out: string[] = [];
  if (!existsSync(dir)) return out;
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) out.push(...readdirRecursive(path));
    else out.push(path);
  }
  return out;
}

test("attachments become image or resource links, validate paths and survive transcripts", async () => {
  const root = mkdtempSync(join(tmpdir(), "fk-agent-attach-"));
  const harness = makeFakeHarness(root, {
    name: "opencode",
    env: { FAKE_IMAGE_CAP: "1" },
  });
  const project = makeProject(root);
  mkdirSync(join(project, "references"), { recursive: true });
  writeFileSync(join(project, "references", "cover.png"), "fake-png-bytes");
  writeFileSync(join(project, "references", "clip.mp4"), "fake-video-bytes");
  writeFileSync(join(root, "outside.txt"), "nope");
  const client = new Client();
  try {
    await client.request(
      "initialize",
      initParams(join(root, "data"), { searchDirs: [harness.binDir] }),
    );
    const opened = await openOpencode(client, project);
    const sessionId = opened.sessionId;
    const prompt = client.request("session.prompt", {
      sessionId,
      text: "Use these",
      attachments: [
        { kind: "image", path: "references/cover.png", name: "cover.png" },
        { kind: "file", path: "references/clip.mp4", name: "clip.mp4" },
        { kind: "url", url: "https://example.com/reference" },
      ],
    });
    const perm = await client.waitForEvent(sessionId, "permission_request");
    await client.request("permission.respond", {
      permissionId: String(perm.permissionId),
      optionId: "allow-once",
    });
    const result = (await prompt) as Record<string, unknown>;
    assert.equal(result.stopReason, "end_turn");
    const message = client
      .sessionEvents(sessionId)
      .filter((event) => event.type === "message_chunk")
      .map((event) => String(event.text))
      .join("");
    assert.match(
      message,
      /attachments=2/,
      "image + resource_link counted, URL is text",
    );
    const userPrompt = client
      .sessionEvents(sessionId)
      .find((event) => event.type === "user_prompt");
    const stored = userPrompt?.attachments as Array<Record<string, unknown>>;
    assert.equal(stored.length, 3);
    assert.equal(stored[0].kind, "image");
    assert.equal(stored[0].path, "references/cover.png");
    assert.equal(stored[2].kind, "url");

    // Path traversal, invalid URLs and oversized lists are rejected before prompting.
    await assert.rejects(
      client.request("session.prompt", {
        sessionId,
        text: "Escape",
        attachments: [{ kind: "file", path: "../outside.txt" }],
      }),
      (error: Error & { code?: number }) => error.code === -32032,
    );
    await assert.rejects(
      client.request("session.prompt", {
        sessionId,
        text: "Bad URL",
        attachments: [{ kind: "url", url: "javascript:alert(1)" }],
      }),
      (error: Error & { code?: number }) => error.code === -32032,
    );
    await assert.rejects(
      client.request("session.prompt", {
        sessionId,
        text: "Too many",
        attachments: Array.from({ length: 11 }, () => ({
          kind: "url",
          url: "https://example.com",
        })),
      }),
      (error: Error & { code?: number }) => error.code === -32602,
    );

    // Without image capability, images fall back to resource links.
    const plainRoot = join(root, "plain");
    const plainHarness = makeFakeHarness(plainRoot, { name: "opencode" });
    const plainProject = makeProject(plainRoot);
    mkdirSync(join(plainProject, "references"), { recursive: true });
    writeFileSync(join(plainProject, "references", "cover.png"), "fake-png");
    const plainClient = new Client();
    try {
      await plainClient.request(
        "initialize",
        initParams(join(plainRoot, "data"), {
          searchDirs: [plainHarness.binDir],
        }),
      );
      const plainOpen = await openOpencode(plainClient, plainProject);
      const plainPrompt = plainClient.request("session.prompt", {
        sessionId: plainOpen.sessionId,
        text: "Plain",
        attachments: [{ kind: "image", path: "references/cover.png" }],
      });
      const plainPerm = await plainClient.waitForEvent(
        plainOpen.sessionId,
        "permission_request",
      );
      await plainClient.request("permission.respond", {
        permissionId: String(plainPerm.permissionId),
        optionId: "allow-once",
      });
      await plainPrompt;
      const plainMessage = plainClient
        .sessionEvents(plainOpen.sessionId)
        .filter((event) => event.type === "message_chunk")
        .map((event) => String(event.text))
        .join("");
      assert.match(plainMessage, /attachments=1/);
    } finally {
      plainClient.close();
    }
  } finally {
    client.close();
    rmSync(root, { recursive: true, force: true });
  }
});

// ---------------------------------------------------------------------------
// Phase 4: system guidance, context block, notes, compaction and shims
// ---------------------------------------------------------------------------

function makeContext(overrides: Record<string, unknown> = {}) {
  const baseSkills = [
    {
      uid: "framekit/core",
      name: "core",
      title: "Framekit Core",
      description: "Policy",
      version: "0.1.0",
      tools: [],
    },
    {
      uid: "framekit/hyperframes",
      name: "hyperframes",
      title: "HyperFrames",
      description: "Render contract",
      version: "0.10.63",
      tools: ["framekit hf"],
    },
  ];
  const snapshot = {
    projectId: "project",
    name: "Context Project",
    aspect: "16:9",
    width: 1920,
    height: 1080,
    fps: 30,
    duration: 10,
    skills: baseSkills,
    tts: { installed: false, status: "Phase 6", defaultVoice: null },
    references: [],
    selection: null,
    model: "model-fast",
    ...overrides,
  };
  const fingerprint = JSON.stringify(snapshot);
  return {
    version: 1,
    fingerprint,
    snapshot,
    block: `<framekit_context>\nProject: ${snapshot.name}\nfingerprint:${fingerprint.length}\n</framekit_context>`,
  };
}

function receivedEntries(path: string): Array<Record<string, unknown>> {
  if (!existsSync(path)) return [];
  return readFileSync(path, "utf8")
    .split("\n")
    .filter((line) => line.trim())
    .map((line) => JSON.parse(line) as Record<string, unknown>);
}

function promptTexts(entry: Record<string, unknown>): string[] {
  const blocks = Array.isArray(entry.prompt) ? entry.prompt : [];
  return blocks
    .filter(
      (block): block is { type: string; text: string } =>
        Boolean(block) &&
        (block as { type?: string }).type === "text" &&
        typeof (block as { text?: unknown }).text === "string",
    )
    .map((block) => block.text);
}

function isReplyRules(text: string): boolean {
  return text.startsWith("<framekit_reply_rules>");
}

/** Asserts each prompt carried exactly one reply-rules reminder and strips it. */
function withoutReplyRules(texts: string[], label: string): string[] {
  const rules = texts.filter(isReplyRules);
  assert.equal(
    rules.length,
    1,
    `${label} must carry exactly one reply-rules reminder`,
  );
  return texts.filter((text) => !isReplyRules(text));
}

test("context block is sent once, change notes only on changes, compaction resends and told state persists", async () => {
  const root = mkdtempSync(join(tmpdir(), "fk-agent-context-"));
  const receivedPath = join(root, "received.jsonl");
  const harness = makeFakeHarness(root, {
    name: "opencode",
    env: { FAKE_RECEIVED_FILE: receivedPath },
  });
  const project = makeProject(root);
  writeFileSync(
    join(project, "index.html"),
    "<html><body>Project</body></html>",
  );
  const guidancePath = join(root, "guidance.md");
  writeFileSync(guidancePath, "Guide: load framekit/hyperframes first.");
  const client = new Client();
  try {
    await client.request(
      "initialize",
      initParams(join(root, "data"), {
        searchDirs: [harness.binDir],
        guidancePath,
      }),
    );
    const opened = await openOpencode(client, project);
    const sessionId = opened.sessionId;
    const ctx1 = makeContext();

    await client.request("session.prompt", {
      sessionId,
      text: "[skill-loop] one",
      context: ctx1,
    });
    let prompts = receivedEntries(receivedPath).filter(
      (entry) => entry.method === "prompt",
    );
    assert.equal(prompts.length, 1);
    let texts = withoutReplyRules(promptTexts(prompts[0]), "prompt");
    assert.ok(
      texts[0].startsWith(
        "<framekit_instructions>\nGuide: load framekit/hyperframes first.",
      ),
    );
    assert.ok(texts[1].startsWith("<framekit_context>"));
    assert.ok(texts.some((text) => text.includes("[skill-loop] one")));

    // Same context: only the user text.
    await client.request("session.prompt", {
      sessionId,
      text: "[skill-loop] two",
      context: ctx1,
    });
    prompts = receivedEntries(receivedPath).filter(
      (entry) => entry.method === "prompt",
    );
    texts = withoutReplyRules(promptTexts(prompts[1]), "prompt");
    assert.equal(texts.length, 1);
    assert.equal(texts[0], "[skill-loop] two");

    // Changed context: a context note, not the full block.
    const ctx2 = makeContext({
      skills: [
        ...(ctx1.snapshot.skills as Array<Record<string, unknown>>),
        {
          uid: "acme/style",
          name: "style",
          title: "Acme Style",
          description: "House style",
          version: "1.0.0",
          tools: [],
        },
      ],
      references: [
        {
          name: "ref.png",
          kind: "image",
          path: "references/ref.png",
          sizeBytes: 12,
        },
      ],
      selection: "clip-title 0.0–2.0s",
    });
    await client.request("session.prompt", {
      sessionId,
      text: "[skill-loop] three",
      context: ctx2,
    });
    prompts = receivedEntries(receivedPath).filter(
      (entry) => entry.method === "prompt",
    );
    texts = withoutReplyRules(promptTexts(prompts[2]), "prompt");
    assert.ok(texts[0].startsWith("<framekit_context_note>"));
    assert.match(texts[0], /Skills enabled: acme\/style/);
    assert.match(texts[0], /References added: references\/ref\.png/);
    assert.match(texts[0], /Timeline selection:/);
    assert.ok(!texts.some((text) => text.includes("<framekit_context>")));

    // Compaction completes -> the next prompt re-sends the full context block.
    await client.request("session.prompt", {
      sessionId,
      text: "[compact]",
      context: ctx2,
    });
    await client.waitForEvent(
      sessionId,
      "compaction_update",
      (event) => event.status === "completed",
    );
    await client.request("session.prompt", {
      sessionId,
      text: "[skill-loop] four",
      context: ctx2,
    });
    prompts = receivedEntries(receivedPath).filter(
      (entry) => entry.method === "prompt",
    );
    texts = withoutReplyRules(promptTexts(prompts[4]), "prompt");
    assert.ok(texts[0].startsWith("<framekit_context>"));
    assert.ok(!texts.some((text) => text.includes("<framekit_instructions>")));

    const meta = JSON.parse(
      readFileSync(join(project, ".framekit", "agent.json"), "utf8"),
    ) as {
      guidanceSent?: boolean;
      guidanceFingerprint?: string;
      contextFingerprint?: string;
    };
    assert.equal(meta.guidanceSent, true);
    assert.equal(
      meta.guidanceFingerprint,
      guidanceFingerprint("Guide: load framekit/hyperframes first."),
    );
    assert.equal(meta.contextFingerprint, ctx2.fingerprint);

    // Resume the same agent session: told state persists, so nothing is repeated.
    await client.request("session.close", { sessionId });
    const resumed = await openOpencode(client, project, {
      resumeSessionId: sessionId,
    });
    assert.equal(resumed.resumed, true);
    assert.equal(resumed.sessionId, sessionId);
    await client.request("session.prompt", {
      sessionId: resumed.sessionId,
      text: "[skill-loop] resumed",
      context: ctx2,
    });
    prompts = receivedEntries(receivedPath).filter(
      (entry) => entry.method === "prompt",
    );
    texts = withoutReplyRules(promptTexts(prompts[5]), "prompt");
    assert.equal(texts.length, 1);
    assert.equal(texts[0], "[skill-loop] resumed");

    // A brand new session gets guidance and context again.
    const fresh = await openOpencode(client, project);
    assert.equal(fresh.resumed, false);
    await client.request("session.prompt", {
      sessionId: fresh.sessionId,
      text: "[skill-loop] fresh",
      context: ctx2,
    });
    prompts = receivedEntries(receivedPath).filter(
      (entry) => entry.method === "prompt",
    );
    texts = withoutReplyRules(promptTexts(prompts[6]), "prompt");
    assert.ok(texts[0].startsWith("<framekit_instructions>"));
    assert.ok(texts[1].startsWith("<framekit_context>"));
  } finally {
    client.close();
    rmSync(root, { recursive: true, force: true });
  }
});

test("harnesses advertising sessionCapabilities.systemPrompt receive native instructions", async () => {
  const root = mkdtempSync(join(tmpdir(), "fk-agent-native-prompt-"));
  const receivedPath = join(root, "received.jsonl");
  const harness = makeFakeHarness(root, {
    name: "opencode",
    env: { FAKE_RECEIVED_FILE: receivedPath, FAKE_SYSTEM_PROMPT: "1" },
  });
  const project = makeProject(root);
  writeFileSync(
    join(project, "index.html"),
    "<html><body>Native</body></html>",
  );
  const guidancePath = join(root, "guidance.md");
  writeFileSync(guidancePath, "Native guidance text.");
  const client = new Client();
  try {
    await client.request(
      "initialize",
      initParams(join(root, "data"), {
        searchDirs: [harness.binDir],
        guidancePath,
      }),
    );
    const opened = (await openOpencode(client, project)) as {
      sessionId: string;
      systemPromptMode?: string;
    };
    assert.equal(opened.systemPromptMode, "native");
    const newEntry = receivedEntries(receivedPath).find(
      (entry) => entry.method === "session/new",
    );
    assert.ok(newEntry);
    const systemPrompt = newEntry?.systemPrompt as {
      mode: string;
      content: Array<{ type: string; text: string }>;
    };
    assert.equal(systemPrompt.mode, "append");
    assert.equal(systemPrompt.content[0].text, "Native guidance text.");

    const ctx = makeContext();
    await client.request("session.prompt", {
      sessionId: opened.sessionId,
      text: "[skill-loop] native",
      context: ctx,
    });
    const promptEntry = receivedEntries(receivedPath).find(
      (entry) => entry.method === "prompt",
    );
    assert.ok(promptEntry);
    const texts = withoutReplyRules(promptTexts(promptEntry), "prompt");
    assert.ok(!texts.some((text) => text.includes("<framekit_instructions>")));
    assert.ok(texts.some((text) => text.startsWith("<framekit_context>")));
  } finally {
    client.close();
    rmSync(root, { recursive: true, force: true });
  }
});

test("restored session resends updated base guidance once when guidance changes", async () => {
  const root = mkdtempSync(join(tmpdir(), "fk-agent-guidance-v2-"));
  const receivedPath = join(root, "received.jsonl");
  const harness = makeFakeHarness(root, {
    name: "opencode",
    env: { FAKE_RECEIVED_FILE: receivedPath },
  });
  const project = makeProject(root);
  writeFileSync(
    join(project, "index.html"),
    "<html><body>Guidance</body></html>",
  );
  const guidancePath = join(root, "guidance.md");
  const guidanceV1 = "Guidance v1: stay inside this project.";
  const guidanceV2 = "Guidance v2: new scope and confidentiality rules.";
  writeFileSync(guidancePath, guidanceV1);
  let firstClient: Client | null = null;
  let secondClient: Client | null = null;
  try {
    firstClient = new Client();
    await firstClient.request(
      "initialize",
      initParams(join(root, "data"), {
        searchDirs: [harness.binDir],
        guidancePath,
      }),
    );
    const opened = await openOpencode(firstClient, project);
    const sessionId = opened.sessionId;
    await firstClient.request("session.prompt", {
      sessionId,
      text: "[compact]",
    });
    let prompts = receivedEntries(receivedPath).filter(
      (entry) => entry.method === "prompt",
    );
    let texts = withoutReplyRules(promptTexts(prompts[0]), "prompt");
    assert.ok(texts[0].startsWith(`<framekit_instructions>\n${guidanceV1}`));
    assert.equal(texts[1], "[compact]");
    let meta = JSON.parse(
      readFileSync(join(project, ".framekit", "agent.json"), "utf8"),
    ) as { guidanceSent?: boolean; guidanceFingerprint?: string };
    assert.equal(meta.guidanceSent, true);
    assert.equal(meta.guidanceFingerprint, guidanceFingerprint(guidanceV1));
    await firstClient.request("session.close", { sessionId });
    firstClient.close();
    firstClient = null;

    // App restarted with updated base guidance: resume sends it once, then stops.
    writeFileSync(guidancePath, guidanceV2);
    secondClient = new Client();
    await secondClient.request(
      "initialize",
      initParams(join(root, "data"), {
        searchDirs: [harness.binDir],
        guidancePath,
      }),
    );
    const resumed = await openOpencode(secondClient, project, {
      resumeSessionId: sessionId,
    });
    assert.equal(resumed.resumed, true);
    await secondClient.request("session.prompt", {
      sessionId: resumed.sessionId,
      text: "[compact]",
    });
    prompts = receivedEntries(receivedPath).filter(
      (entry) => entry.method === "prompt",
    );
    texts = withoutReplyRules(promptTexts(prompts[1]), "prompt");
    assert.ok(
      texts[0].startsWith(`<framekit_instructions>\n${guidanceV2}`),
      "updated guidance should be resent once on the next prompt",
    );
    assert.equal(texts[1], "[compact]");
    meta = JSON.parse(
      readFileSync(join(project, ".framekit", "agent.json"), "utf8"),
    ) as { guidanceSent?: boolean; guidanceFingerprint?: string };
    assert.equal(meta.guidanceFingerprint, guidanceFingerprint(guidanceV2));

    await secondClient.request("session.prompt", {
      sessionId: resumed.sessionId,
      text: "[compact]",
    });
    prompts = receivedEntries(receivedPath).filter(
      (entry) => entry.method === "prompt",
    );
    texts = withoutReplyRules(promptTexts(prompts[2]), "prompt");
    assert.deepEqual(
      texts,
      ["[compact]"],
      "guidance resends only once per change",
    );
  } finally {
    firstClient?.close();
    secondClient?.close();
    rmSync(root, { recursive: true, force: true });
  }
});

test("legacy guidanceSent metadata without fingerprint resends current guidance once", async () => {
  const root = mkdtempSync(join(tmpdir(), "fk-agent-guidance-legacy-"));
  const receivedPath = join(root, "received.jsonl");
  const harness = makeFakeHarness(root, {
    name: "opencode",
    env: { FAKE_RECEIVED_FILE: receivedPath },
  });
  const project = makeProject(root);
  const guidancePath = join(root, "guidance.md");
  const current = "Current hardened guidance.";
  writeFileSync(guidancePath, current);
  // Simulate metadata written before guidance fingerprints existed.
  mkdirSync(join(project, ".framekit"), { recursive: true });
  writeFileSync(
    join(project, ".framekit", "agent.json"),
    JSON.stringify({
      schemaVersion: 1,
      harness: "opencode",
      model: null,
      sessionId: "sess_legacy",
      updatedAt: "2026-12-23T10:00:00Z",
      guidanceSent: true,
      contextFingerprint: null,
      contextSnapshot: null,
    }),
  );
  const client = new Client();
  try {
    await client.request(
      "initialize",
      initParams(join(root, "data"), {
        searchDirs: [harness.binDir],
        guidancePath,
      }),
    );
    const resumed = await openOpencode(client, project, {
      resumeSessionId: "sess_legacy",
    });
    assert.equal(resumed.resumed, true);
    await client.request("session.prompt", {
      sessionId: resumed.sessionId,
      text: "[compact]",
    });
    let prompts = receivedEntries(receivedPath).filter(
      (entry) => entry.method === "prompt",
    );
    let texts = withoutReplyRules(promptTexts(prompts[0]), "prompt");
    assert.ok(texts[0].startsWith(`<framekit_instructions>\n${current}`));
    assert.equal(texts[1], "[compact]");
    const meta = JSON.parse(
      readFileSync(join(project, ".framekit", "agent.json"), "utf8"),
    ) as { guidanceFingerprint?: string };
    assert.equal(meta.guidanceFingerprint, guidanceFingerprint(current));

    await client.request("session.prompt", {
      sessionId: resumed.sessionId,
      text: "[compact]",
    });
    prompts = receivedEntries(receivedPath).filter(
      (entry) => entry.method === "prompt",
    );
    texts = withoutReplyRules(promptTexts(prompts[1]), "prompt");
    assert.deepEqual(texts, ["[compact]"]);
  } finally {
    client.close();
    rmSync(root, { recursive: true, force: true });
  }
});

test("native system prompt receives updated guidance on resumed session load without injected blocks", async () => {
  const root = mkdtempSync(join(tmpdir(), "fk-agent-guidance-native-"));
  const receivedPath = join(root, "received.jsonl");
  const harness = makeFakeHarness(root, {
    name: "opencode",
    env: { FAKE_RECEIVED_FILE: receivedPath, FAKE_SYSTEM_PROMPT: "1" },
  });
  const project = makeProject(root);
  const guidancePath = join(root, "guidance.md");
  const guidanceV1 = "Native guidance v1.";
  const guidanceV2 = "Native guidance v2.";
  writeFileSync(guidancePath, guidanceV1);
  let firstClient: Client | null = null;
  let secondClient: Client | null = null;
  try {
    firstClient = new Client();
    await firstClient.request(
      "initialize",
      initParams(join(root, "data"), {
        searchDirs: [harness.binDir],
        guidancePath,
      }),
    );
    const opened = (await openOpencode(firstClient, project)) as {
      sessionId: string;
      systemPromptMode?: string;
    };
    assert.equal(opened.systemPromptMode, "native");
    const newEntry = receivedEntries(receivedPath).find(
      (entry) => entry.method === "session/new",
    );
    let systemPrompt = newEntry?.systemPrompt as {
      mode: string;
      content: Array<{ type: string; text: string }>;
    };
    assert.equal(systemPrompt.content[0].text, guidanceV1);
    await firstClient.request("session.prompt", {
      sessionId: opened.sessionId,
      text: "[compact]",
    });
    let prompts = receivedEntries(receivedPath).filter(
      (entry) => entry.method === "prompt",
    );
    let texts = withoutReplyRules(promptTexts(prompts[0]), "prompt");
    assert.ok(!texts.some((text) => text.includes("<framekit_instructions>")));
    let meta = JSON.parse(
      readFileSync(join(project, ".framekit", "agent.json"), "utf8"),
    ) as { guidanceSent?: boolean; guidanceFingerprint?: string };
    assert.equal(meta.guidanceFingerprint, guidanceFingerprint(guidanceV1));
    await firstClient.request("session.close", { sessionId: opened.sessionId });
    firstClient.close();
    firstClient = null;

    writeFileSync(guidancePath, guidanceV2);
    secondClient = new Client();
    await secondClient.request(
      "initialize",
      initParams(join(root, "data"), {
        searchDirs: [harness.binDir],
        guidancePath,
      }),
    );
    const resumed = await openOpencode(secondClient, project, {
      resumeSessionId: opened.sessionId,
    });
    assert.equal(resumed.resumed, true);
    const loadEntry = receivedEntries(receivedPath)
      .filter((entry) => entry.method === "session/load")
      .at(-1);
    systemPrompt = loadEntry?.systemPrompt as {
      mode: string;
      content: Array<{ type: string; text: string }>;
    };
    assert.equal(systemPrompt.mode, "append");
    assert.equal(systemPrompt.content[0].text, guidanceV2);
    await secondClient.request("session.prompt", {
      sessionId: resumed.sessionId,
      text: "[compact]",
    });
    prompts = receivedEntries(receivedPath).filter(
      (entry) => entry.method === "prompt",
    );
    texts = withoutReplyRules(promptTexts(prompts[1]), "prompt");
    assert.deepEqual(texts, ["[compact]"]);
    meta = JSON.parse(
      readFileSync(join(project, ".framekit", "agent.json"), "utf8"),
    ) as { guidanceFingerprint?: string };
    assert.equal(meta.guidanceFingerprint, guidanceFingerprint(guidanceV2));
  } finally {
    firstClient?.close();
    secondClient?.close();
    rmSync(root, { recursive: true, force: true });
  }
});

test("session PATH shims and project hyperframes shim drive the skill loop end to end", async () => {
  const root = mkdtempSync(join(tmpdir(), "fk-agent-skill-loop-"));
  const harness = makeFakeHarness(root, { name: "opencode" });
  const project = makeProject(root);
  writeFileSync(join(project, "index.html"), "<html><body>Old</body></html>");
  const dataDir = join(root, "data");
  const client = new Client();
  try {
    await client.request(
      "initialize",
      initParams(dataDir, {
        searchDirs: [harness.binDir],
        guidancePath: join(root, "guidance.md"),
        resourcesDir: join(repoRoot, "apps/desktop/resources"),
      }),
    );
    const opened = await openOpencode(client, project);
    const sessionId = opened.sessionId;
    assert.ok(existsSync(join(project, "node_modules", ".bin", "hyperframes")));
    const promptDone = client.request("session.prompt", {
      sessionId,
      text: "[skill-loop]",
      context: makeContext(),
    });
    const message = await client.waitForEvent(
      sessionId,
      "message_chunk",
      (event) => String(event.text ?? "").includes("Skill loop ran:"),
      15000,
    );
    await promptDone;
    assert.match(String(message.text), /exit=0/);
    assert.match(String(message.text), /note=true/);
    assert.match(
      readFileSync(join(project, "index.html"), "utf8"),
      /framekit-skill-loop/,
    );
    const skillDir = join(dataDir, "runtime", "session-bin");
    assert.ok(existsSync(skillDir));
    await client.request("session.close", { sessionId });
    const leftovers = existsSync(skillDir) ? readdirSync(skillDir) : [];
    assert.deepEqual(leftovers, []);
  } finally {
    client.close();
    rmSync(root, { recursive: true, force: true });
  }
});

test("session.open applies model and mode configOptions and mode switches live", async () => {
  const root = mkdtempSync(join(tmpdir(), "fk-agent-open-mode-"));
  const harness = makeFakeHarness(root, { name: "opencode" });
  const project = makeProject(root);
  const client = new Client();
  try {
    await client.request(
      "initialize",
      initParams(join(root, "data"), { searchDirs: [harness.binDir] }),
    );
    const opened = await openOpencode(client, project, {
      configOptions: { model: "model-pro", mode: "plan" },
    });
    const options = opened.configOptions as Array<Record<string, unknown>>;
    assert.equal(
      options.find((option) => option.category === "model")?.currentValue,
      "model-pro",
    );
    assert.equal(
      options.find((option) => option.category === "mode")?.currentValue,
      "plan",
      "session.open applies mode=plan after session/new defaults to build",
    );
    const switched = (await client.request("session.set_config_option", {
      sessionId: opened.sessionId,
      configId: "mode",
      value: "build",
    })) as Record<string, unknown>;
    assert.equal(
      (switched.configOptions as Array<Record<string, unknown>>).find(
        (option) => option.category === "mode",
      )?.currentValue,
      "build",
    );
  } finally {
    client.close();
    rmSync(root, { recursive: true, force: true });
  }
});

test("reply rules reminder precedes every user prompt without being persisted", async () => {
  const root = mkdtempSync(join(tmpdir(), "fk-agent-reply-rules-"));
  const receivedPath = join(root, "received.jsonl");
  const harness = makeFakeHarness(root, {
    name: "opencode",
    env: { FAKE_RECEIVED_FILE: receivedPath },
  });
  const project = makeProject(root);
  const guidancePath = join(root, "guidance.md");
  writeFileSync(guidancePath, "Custom guidance: stay inside the project.");
  const client = new Client();
  try {
    await client.request(
      "initialize",
      initParams(join(root, "data"), {
        searchDirs: [harness.binDir],
        guidancePath,
      }),
    );
    const opened = await openOpencode(client, project);
    await client.request("session.prompt", {
      sessionId: opened.sessionId,
      text: "[compact]",
    });
    await client.request("session.prompt", {
      sessionId: opened.sessionId,
      text: "[compact]",
    });
    const prompts = receivedEntries(receivedPath).filter(
      (entry) => entry.method === "prompt",
    );
    assert.equal(prompts.length, 2);
    for (const entry of prompts) {
      const raw = promptTexts(entry);
      const rulesIndex = raw.findIndex(isReplyRules);
      assert.ok(
        rulesIndex >= 0,
        "every prompt carries the reply-rules reminder",
      );
      assert.equal(
        raw.filter(isReplyRules).length,
        1,
        "only one reminder per prompt",
      );
      assert.equal(
        raw[rulesIndex + 1],
        "[compact]",
        "reminder precedes the user text",
      );
      assert.equal(raw[raw.length - 1], "[compact]", "user text is final");
    }
    assert.ok(
      promptTexts(prompts[0])[0].startsWith("<framekit_instructions>"),
      "first prompt still carries guidance before the reminder",
    );
    assert.equal(
      promptTexts(prompts[1]).length,
      2,
      "later prompts carry only the reminder and user text",
    );
    const userPrompts = client
      .sessionEvents(opened.sessionId)
      .filter((event) => event.type === "user_prompt");
    assert.deepEqual(
      userPrompts.map((event) => event.text),
      ["[compact]", "[compact]"],
      "user_prompt events carry only the user's text",
    );
    const transcriptText = readFileSync(
      join(project, ".framekit", "sessions", `${opened.sessionId}.jsonl`),
      "utf8",
    );
    assert.ok(
      !transcriptText.includes("framekit_reply_rules"),
      "the reply reminder is never persisted to the transcript",
    );
  } finally {
    client.close();
    rmSync(root, { recursive: true, force: true });
  }
});
