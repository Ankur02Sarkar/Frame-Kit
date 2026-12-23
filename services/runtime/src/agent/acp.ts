// Thin ACP client connection wrapper around @agentclientprotocol/sdk plus a short-lived
// harness probe used for auth status and model catalog discovery.

import { type ChildProcess, spawn, spawnSync } from "node:child_process";
import { Readable, Writable } from "node:stream";
import type { ClientContext } from "@agentclientprotocol/sdk";
import * as acp from "@agentclientprotocol/sdk";

import { normalizeCatalogResponse } from "./catalog.ts";
import type { HarnessDefinition, SpawnPlan } from "./harness.ts";
import { buildSpawnPlan } from "./harness.ts";
import { redactText, tailText } from "./redact.ts";
import type { ConfigOption, DetectedHarness } from "./types.ts";

export const APP_NAME = "framekit";
export const APP_VERSION = "0.1.0";
export const ACP_PROBE_TIMEOUT_MS = 15_000;

export class AuthRequiredError extends Error {
  constructor(message: string) {
    super(message);
    this.name = "AuthRequiredError";
  }
}

export class AgentProcessError extends Error {
  code: string;
  stderrTail: string;
  constructor(code: string, message: string, stderrTail = "") {
    super(message);
    this.name = "AgentProcessError";
    this.code = code;
    this.stderrTail = stderrTail;
  }
}

export function isAuthErrorMessage(message: string): boolean {
  return /auth|login|log in|sign in|sign-in|unauthori[sz]ed|credential|api key/i.test(
    message,
  );
}

export function withTimeout<T>(
  promise: Promise<T>,
  ms: number,
  label: string,
): Promise<T> {
  return new Promise<T>((resolvePromise, reject) => {
    const timer = setTimeout(() => {
      reject(new Error(`${label} timed out after ${Math.round(ms / 1000)}s`));
    }, ms);
    timer.unref();
    promise.then(
      (value) => {
        clearTimeout(timer);
        resolvePromise(value);
      },
      (error) => {
        clearTimeout(timer);
        reject(error);
      },
    );
  });
}

export interface AcpConnectionOptions {
  cwd: string;
  onNotification?: (update: unknown) => void;
  onPermissionRequest?: (
    params: acp.RequestPermissionRequest,
  ) => Promise<acp.RequestPermissionResponse>;
  onExit?: (
    code: number | null,
    signal: NodeJS.Signals | null,
    stderrTail: string,
  ) => void;
  timeoutMs?: number;
}

export class AcpConnection {
  child: ChildProcess;
  ctx: ClientContext | null = null;
  stderr = "";
  closed = false;
  private exitWaiters: Array<() => void> = [];
  private doneResolve!: () => void;
  private donePromise: Promise<void>;
  private exitHandled = false;

  plan: SpawnPlan;

  constructor(plan: SpawnPlan, cwd: string) {
    this.plan = plan;
    this.donePromise = new Promise((resolvePromise) => {
      this.doneResolve = resolvePromise;
    });
    const env: NodeJS.ProcessEnv = {
      ...process.env,
      ...plan.env,
    };
    this.child = spawn(plan.command, plan.args, {
      cwd,
      env,
      stdio: ["pipe", "pipe", "pipe"],
      detached: process.platform !== "win32",
      windowsHide: true,
    });
  }

  static async open(
    plan: SpawnPlan,
    options: AcpConnectionOptions,
  ): Promise<AcpConnection> {
    const conn = new AcpConnection(plan, options.cwd);
    await conn.start(options);
    return conn;
  }

  private async start(options: AcpConnectionOptions): Promise<void> {
    const child = this.child;
    child.stderr?.setEncoding("utf8");
    child.stderr?.on("data", (chunk: string) => {
      this.stderr = tailText(this.stderr + chunk, 16_000);
    });

    let resolveReady!: (ctx: ClientContext) => void;
    let rejectReady!: (error: Error) => void;
    const ready = new Promise<ClientContext>((resolvePromise, reject) => {
      resolveReady = resolvePromise;
      rejectReady = reject;
    });

    child.on("error", (error) => {
      const failure = new AgentProcessError(
        "spawn_failed",
        `Could not start agent: ${error.message}`,
        redactText(tailText(this.stderr)),
      );
      rejectReady(failure);
    });

    child.on("exit", (code, signal) => {
      if (this.exitHandled) return;
      this.exitHandled = true;
      this.doneResolve();
      const stderrTail = redactText(tailText(this.stderr));
      if (!this.closed && options.onExit) {
        options.onExit(code, signal, stderrTail);
      }
      const waiters = this.exitWaiters;
      this.exitWaiters = [];
      for (const resolveWaiter of waiters) resolveWaiter();
    });

    const app = acp
      .client({ name: APP_NAME })
      .onNotification(acp.methods.client.session.update, ({ params }) => {
        if (!this.closed) options.onNotification?.(params.update);
      })
      .onRequest(
        acp.methods.client.session.requestPermission,
        async ({ params }) => {
          if (!options.onPermissionRequest || this.closed) {
            return { outcome: { outcome: "cancelled" } };
          }
          return options.onPermissionRequest(params);
        },
      );

    const stdin = child.stdin;
    const stdout = child.stdout;
    if (!stdin || !stdout) {
      throw new AgentProcessError(
        "spawn_failed",
        "Agent process has no stdio pipes",
      );
    }
    const stream = acp.ndJsonStream(
      Writable.toWeb(stdin),
      Readable.toWeb(stdout) as unknown as ReadableStream<Uint8Array>,
    );
    void app
      .connectWith(stream, async (ctx) => {
        this.ctx = ctx;
        resolveReady(ctx);
        await this.donePromise;
      })
      .catch((error) => {
        rejectReady(error instanceof Error ? error : new Error(String(error)));
      });

    try {
      this.ctx = await withTimeout(
        ready,
        options.timeoutMs ?? ACP_PROBE_TIMEOUT_MS,
        "ACP initialize",
      );
    } catch (error) {
      this.closed = true;
      this.kill();
      throw error;
    }
  }

  /** Resolves true when the child exits within `ms`, false on timeout. */
  waitForExit(ms: number): Promise<boolean> {
    if (this.exitHandled) return Promise.resolve(true);
    return new Promise((resolveWait) => {
      let settled = false;
      const finish = (value: boolean) => {
        if (settled) return;
        settled = true;
        clearTimeout(timer);
        resolveWait(value);
      };
      const timer = setTimeout(() => finish(false), ms);
      timer.unref?.();
      this.exitWaiters.push(() => finish(true));
    });
  }

  get context(): ClientContext {
    if (!this.ctx)
      throw new AgentProcessError("not_connected", "ACP is not connected");
    return this.ctx;
  }

  resolveDone(): void {
    this.doneResolve();
  }

  kill(): void {
    const child = this.child;
    const pid = child.pid;
    if (pid === undefined) return;
    try {
      if (process.platform !== "win32") process.kill(-pid, "SIGTERM");
      else {
        spawnSync("taskkill", ["/pid", String(pid), "/T", "/F"], {
          stdio: "ignore",
          windowsHide: true,
        });
      }
    } catch {
      // already gone
    }
    const timer = setTimeout(() => {
      try {
        if (child.exitCode === null && child.signalCode === null) {
          if (process.platform !== "win32") process.kill(-pid, "SIGKILL");
          else child.kill("SIGKILL");
        }
      } catch {
        // already gone
      }
    }, 1200);
    timer.unref();
  }

  async close(): Promise<void> {
    if (this.closed) return;
    this.closed = true;
    this.doneResolve();
    this.kill();
    await new Promise<void>((resolvePromise) => {
      if (this.child.exitCode !== null || this.child.signalCode !== null) {
        resolvePromise();
        return;
      }
      const timer = setTimeout(resolvePromise, 1500);
      timer.unref();
      this.child.once("exit", () => {
        clearTimeout(timer);
        resolvePromise();
      });
    });
  }
}

export interface AuthMethodSummary {
  id: string;
  name: string;
  type: string;
  description: string | null;
  args: string[];
  env: Record<string, string>;
}

export interface AuthInfo {
  state: "ready" | "signed_out";
  rawState: string;
  accountLabels: string[];
  authMethods: AuthMethodSummary[];
  supportsLogout: boolean;
  error: string | null;
}

export interface ProbeResult {
  auth: AuthInfo;
  configOptions: ConfigOption[];
  capabilities: {
    image: boolean;
    audio: boolean;
    embeddedContext: boolean;
    loadSession: boolean;
    sessionOptions: boolean;
  };
  agentName: string | null;
  agentVersion: string | null;
}

function summarizeAuthMethods(raw: unknown): AuthMethodSummary[] {
  if (!Array.isArray(raw)) return [];
  const out: AuthMethodSummary[] = [];
  for (const entry of raw) {
    if (!entry || typeof entry !== "object") continue;
    const record = entry as Record<string, unknown>;
    if (typeof record.id !== "string") continue;
    const env: Record<string, string> = {};
    if (
      record.env &&
      typeof record.env === "object" &&
      !Array.isArray(record.env)
    ) {
      for (const [key, value] of Object.entries(
        record.env as Record<string, unknown>,
      )) {
        if (/^[A-Za-z_][A-Za-z0-9_]*$/.test(key) && typeof value === "string") {
          env[key] = value;
        }
      }
    }
    out.push({
      id: record.id,
      name: typeof record.name === "string" ? record.name : record.id,
      type: typeof record.type === "string" ? record.type : "agent",
      description:
        typeof record.description === "string" ? record.description : null,
      args: Array.isArray(record.args)
        ? record.args.filter((part): part is string => typeof part === "string")
        : [],
      env,
    });
  }
  return out;
}

function summarizeAccounts(raw: unknown): string[] {
  if (!Array.isArray(raw)) return [];
  const labels: string[] = [];
  for (const entry of raw) {
    if (!entry || typeof entry !== "object") continue;
    const record = entry as Record<string, unknown>;
    const label =
      typeof record.label === "string"
        ? record.label
        : typeof record.name === "string"
          ? record.name
          : typeof record.provider === "string"
            ? record.provider
            : null;
    if (label) labels.push(label);
  }
  return labels;
}

/** Short-lived ACP probe: initialize, auth status, and a quiet session/options or session/new. */
export async function probeHarness(
  def: HarnessDefinition,
  detected: DetectedHarness,
  cwd: string,
  adapterEntries?: Partial<Record<DetectedHarness["harness"], string>>,
): Promise<ProbeResult> {
  let plan: SpawnPlan;
  try {
    plan = buildSpawnPlan(def, detected.path, adapterEntries);
  } catch (error) {
    throw new AgentProcessError(
      "adapter_missing",
      error instanceof Error ? error.message : String(error),
    );
  }
  const conn = await AcpConnection.open(plan, {
    cwd,
    timeoutMs: ACP_PROBE_TIMEOUT_MS,
  });
  try {
    const ctx = conn.context;
    const init = await withTimeout(
      ctx.request(acp.methods.agent.initialize, {
        protocolVersion: acp.PROTOCOL_VERSION,
        clientCapabilities: { session: { configOptions: { boolean: {} } } },
        clientInfo: { name: APP_NAME, version: APP_VERSION },
      }),
      ACP_PROBE_TIMEOUT_MS,
      "ACP initialize",
    );
    const capabilities = (init.agentCapabilities ?? {}) as unknown as Record<
      string,
      unknown
    >;
    const promptCapabilities = (capabilities.promptCapabilities ??
      {}) as Record<string, unknown>;
    const authCapabilities = (capabilities.auth ?? {}) as Record<
      string,
      unknown
    >;
    const sessionCapabilities = (capabilities.sessionCapabilities ??
      {}) as Record<string, unknown>;
    const authMethods = summarizeAuthMethods(init.authMethods);
    const supportsLogout = Boolean(authCapabilities.logout);
    const agentInfo = (init.agentInfo ?? null) as {
      name?: string;
      version?: string;
    } | null;

    const auth: AuthInfo = {
      state: "signed_out",
      rawState: "unknown",
      accountLabels: [],
      authMethods,
      supportsLogout,
      error: null,
    };
    let needsSessionProbe = true;
    if (authCapabilities.status) {
      try {
        const status = await withTimeout(
          ctx.request(acp.methods.agent.auth.status, {}),
          ACP_PROBE_TIMEOUT_MS,
          "auth/status",
        );
        const rawState =
          typeof status.state === "string" ? status.state : "unknown";
        auth.rawState = rawState;
        auth.accountLabels = summarizeAccounts(status.accounts);
        if (rawState === "authenticated" || rawState === "not_required") {
          auth.state = "ready";
          needsSessionProbe = false;
        } else if (rawState === "unauthenticated") {
          auth.state = "signed_out";
          needsSessionProbe = false;
        }
      } catch (error) {
        auth.error = error instanceof Error ? error.message : String(error);
      }
    }

    let configOptions: ConfigOption[] = [];
    let probedSession = false;
    if (needsSessionProbe) {
      probedSession = true;
      try {
        if (sessionCapabilities.options) {
          const options = await withTimeout(
            ctx.request(acp.methods.agent.session.options, { cwd }),
            ACP_PROBE_TIMEOUT_MS,
            "session/options",
          );
          configOptions = normalizeCatalogResponse(options);
        }
        if (configOptions.length === 0) {
          const created = await withTimeout(
            ctx.request(acp.methods.agent.session.new, {
              cwd,
              mcpServers: [],
            }),
            ACP_PROBE_TIMEOUT_MS,
            "session/new",
          );
          configOptions = normalizeCatalogResponse(created);
        }
        auth.state = "ready";
      } catch (error) {
        const message = error instanceof Error ? error.message : String(error);
        if (isAuthErrorMessage(message)) {
          auth.state = "signed_out";
          auth.rawState = "unauthenticated";
          auth.error = message;
          configOptions = [];
        } else {
          throw new AgentProcessError(
            "probe_failed",
            message,
            redactText(tailText(conn.stderr)),
          );
        }
      }
    } else if (auth.state === "ready") {
      // Auth says ready: still read config options quietly (prefer session/options).
      try {
        if (sessionCapabilities.options) {
          const options = await withTimeout(
            ctx.request(acp.methods.agent.session.options, { cwd }),
            ACP_PROBE_TIMEOUT_MS,
            "session/options",
          );
          configOptions = normalizeCatalogResponse(options);
        }
        if (configOptions.length === 0) {
          const created = await withTimeout(
            ctx.request(acp.methods.agent.session.new, {
              cwd,
              mcpServers: [],
            }),
            ACP_PROBE_TIMEOUT_MS,
            "session/new",
          );
          configOptions = normalizeCatalogResponse(created);
        }
        probedSession = true;
      } catch (error) {
        const message = error instanceof Error ? error.message : String(error);
        if (isAuthErrorMessage(message)) {
          auth.state = "signed_out";
          auth.rawState = "unauthenticated";
          auth.error = message;
        } else {
          throw new AgentProcessError(
            "probe_failed",
            message,
            redactText(tailText(conn.stderr)),
          );
        }
      }
    }
    void probedSession;

    return {
      auth,
      configOptions,
      capabilities: {
        image: promptCapabilities.image === true,
        audio: promptCapabilities.audio === true,
        embeddedContext: promptCapabilities.embeddedContext === true,
        loadSession: capabilities.loadSession === true,
        sessionOptions: Boolean(sessionCapabilities.options),
      },
      agentName: agentInfo?.name ?? null,
      agentVersion: agentInfo?.version ?? null,
    };
  } finally {
    await conn.close();
  }
}

/** Lightweight auth-only probe used while polling after Terminal sign-in. */
export async function probeAuth(
  def: HarnessDefinition,
  detected: DetectedHarness,
  cwd: string,
  adapterEntries?: Partial<Record<DetectedHarness["harness"], string>>,
): Promise<AuthInfo> {
  const result = await probeHarness(def, detected, cwd, adapterEntries);
  return result.auth;
}

export async function logoutHarness(
  def: HarnessDefinition,
  detected: DetectedHarness,
  cwd: string,
  adapterEntries?: Partial<Record<DetectedHarness["harness"], string>>,
): Promise<void> {
  const plan = buildSpawnPlan(def, detected.path, adapterEntries);
  const conn = await AcpConnection.open(plan, {
    cwd,
    timeoutMs: ACP_PROBE_TIMEOUT_MS,
  });
  try {
    await conn.context.request(acp.methods.agent.initialize, {
      protocolVersion: acp.PROTOCOL_VERSION,
      clientCapabilities: { session: { configOptions: { boolean: {} } } },
      clientInfo: { name: APP_NAME, version: APP_VERSION },
    });
    await withTimeout(
      conn.context.request(acp.methods.agent.logout, {}),
      ACP_PROBE_TIMEOUT_MS,
      "logout",
    );
  } finally {
    await conn.close();
  }
}

export { acp };
