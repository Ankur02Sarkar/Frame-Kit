// Framekit agent-host sidecar.
// Speaks line-delimited JSON-RPC 2.0 on stdin/stdout and owns harness detection, auth,
// model catalog cache, ACP sessions, permissions, transcripts and guidance.

import { existsSync, mkdirSync, statSync } from "node:fs";
import { isAbsolute, join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

import {
  AgentProcessError,
  AuthRequiredError,
  logoutHarness,
  type ProbeResult,
  probeHarness,
} from "./agent/acp.ts";
import { CatalogCache, summarizeCatalog } from "./agent/catalog.ts";
import { detectHarness } from "./agent/detect.ts";
import {
  buildSpawnPlan,
  compareVersions,
  HARNESS_IDS,
  HARNESSES,
  type HarnessDefinition,
  parseVersion,
  type SpawnPlan,
  signInPlan,
} from "./agent/harness.ts";
import { redactText } from "./agent/redact.ts";
import {
  type OpenResult,
  type RestoreResult,
  SessionError,
  SessionManager,
} from "./agent/session.ts";
import {
  cleanupLauncher,
  launchInTerminal,
  type TerminalLaunchResult,
} from "./agent/terminal.ts";
import type {
  AttachmentRequest,
  HarnessCard,
  HarnessId,
  HarnessState,
} from "./agent/types.ts";
import {
  cleanupSessionShims,
  createSessionShims,
  ensureProjectHyperframesShim,
  sessionEnv,
} from "./cli/shims.ts";
import {
  BRIDGE_PROTOCOL_VERSION,
  decodeLine,
  ErrorCode,
  encodeLine,
  type RpcMessage,
} from "./ipc.ts";

export class AgentHostError extends Error {
  code: number;
  data?: unknown;
  constructor(code: number, message: string, data?: unknown) {
    super(message);
    this.code = code;
    this.data = data;
  }
}

export function encodeAgentError(id: number, error: unknown): RpcMessage {
  if (error instanceof AgentHostError) {
    return {
      jsonrpc: "2.0",
      id,
      error: { code: error.code, message: error.message, data: error.data },
    };
  }
  if (error instanceof SessionError) {
    const code =
      error.code === "empty_prompt" || error.code === "unknown_session"
        ? ErrorCode.InvalidParams
        : ErrorCode.AgentSessionFailed;
    return {
      jsonrpc: "2.0",
      id,
      error: { code, message: error.message, data: { code: error.code } },
    };
  }
  return {
    jsonrpc: "2.0",
    id,
    error: {
      code: ErrorCode.InternalError,
      message: error instanceof Error ? error.message : String(error),
    },
  };
}

function paramsObject(params: unknown): Record<string, unknown> {
  if (params === undefined || params === null) return {};
  if (typeof params !== "object" || Array.isArray(params)) {
    throw new AgentHostError(
      ErrorCode.InvalidParams,
      "params must be an object",
    );
  }
  return params as Record<string, unknown>;
}

function requireString(params: Record<string, unknown>, key: string): string {
  const value = params[key];
  if (typeof value !== "string" || value.length === 0) {
    throw new AgentHostError(
      ErrorCode.InvalidParams,
      `missing string param: ${key}`,
    );
  }
  return value;
}

function optionalString(
  params: Record<string, unknown>,
  key: string,
): string | undefined {
  const value = params[key];
  return typeof value === "string" && value.length > 0 ? value : undefined;
}

function requireHarness(params: Record<string, unknown>): HarnessId {
  const raw = requireString(params, "harness");
  if (!(HARNESS_IDS as string[]).includes(raw)) {
    throw new AgentHostError(
      ErrorCode.InvalidParams,
      `unknown harness: ${raw}`,
    );
  }
  return raw as HarnessId;
}

function parseOverrides(
  raw: unknown,
): Partial<Record<HarnessId, string | null>> | null {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return null;
  const out: Partial<Record<HarnessId, string | null>> = {};
  for (const id of HARNESS_IDS) {
    const value = (raw as Record<string, unknown>)[id];
    if (typeof value === "string" || value === null) out[id] = value;
  }
  return out;
}

function validateProjectCwd(cwdRaw: string): string {
  const cwd = isAbsolute(cwdRaw) ? resolve(cwdRaw) : resolve(cwdRaw);
  if (!existsSync(cwd) || !statSync(cwd).isDirectory()) {
    throw new AgentHostError(
      ErrorCode.InvalidProject,
      `Project folder does not exist: ${cwd}`,
    );
  }
  if (!existsSync(join(cwd, ".framekit", "project.json"))) {
    throw new AgentHostError(
      ErrorCode.InvalidProject,
      `Not a Framekit project folder: ${cwd}`,
    );
  }
  return cwd;
}

interface SignInState {
  harness: HarnessId;
  startedAt: number;
  scriptPath: string;
  timer: NodeJS.Timeout | null;
  cancelled: boolean;
  displayCommand: string;
  polling: boolean;
}

interface HostConfig {
  dataDir: string;
  guidancePath?: string;
  resourcesDir?: string;
  adapterEntries?: Partial<Record<HarnessId, string>>;
  terminalOpener?: string;
  signInPollMs?: number;
  signInTimeoutMs?: number;
  searchDirs?: string[];
}

export class AgentHost {
  private config: HostConfig | null = null;
  private cache: CatalogCache | null = null;
  private sessions: SessionManager | null = null;
  private overrides: Partial<Record<HarnessId, string | null>> = {};
  private signIn: Partial<Record<HarnessId, SignInState>> = {};
  private harnessErrors = new Map<HarnessId, string>();

  private send: (message: RpcMessage) => void;

  constructor(send: (message: RpcMessage) => void) {
    this.send = send;
  }

  private notify(method: string, params: unknown): void {
    this.send({ jsonrpc: "2.0", method, params });
  }

  private requireConfig(): HostConfig & {
    cache: CatalogCache;
    sessions: SessionManager;
  } {
    if (!this.config || !this.cache || !this.sessions) {
      throw new AgentHostError(
        ErrorCode.InvalidRequest,
        "agent-host is not initialized; call initialize first",
      );
    }
    return { ...this.config, cache: this.cache, sessions: this.sessions };
  }

  private get probeCwd(): string {
    return this.config?.dataDir ?? process.cwd();
  }

  private adapterEntries(): Partial<Record<HarnessId, string>> | undefined {
    return this.config?.adapterEntries;
  }

  private async refreshHarness(
    def: HarnessDefinition,
    detectedPath: string,
    detectedVersion: string,
    searched: string[],
    fromOverride: boolean,
    force: boolean,
  ): Promise<void> {
    const { cache } = this.requireConfig();
    await cache.runSerialized(def.id, async () => {
      if (force) cache.clearError(def.id);
      try {
        const probe: ProbeResult = await probeHarness(
          def,
          {
            harness: def.id,
            path: detectedPath,
            version: detectedVersion,
            searchedPaths: searched,
            fromOverride,
          },
          this.probeCwd,
          this.adapterEntries(),
        );
        if (probe.auth.state === "signed_out") {
          cache.recordSignedOut(def.id, probe.auth.accountLabels);
          if (probe.auth.error)
            this.harnessErrors.set(def.id, redactText(probe.auth.error));
          else this.harnessErrors.delete(def.id);
          return;
        }
        cache.recordSuccess(
          def.id,
          "ready",
          probe.auth.accountLabels,
          probe.configOptions,
          probe.agentName,
          probe.auth.supportsLogout,
        );
        this.harnessErrors.delete(def.id);
      } catch (error) {
        if (error instanceof AuthRequiredError) {
          cache.recordSignedOut(def.id, []);
          this.harnessErrors.set(def.id, redactText(error.message));
          return;
        }
        const message = redactText(
          error instanceof Error ? error.message : String(error),
        );
        cache.recordFailure(def.id, message);
        this.harnessErrors.set(def.id, message);
      }
    });
  }

  private baseCard(
    def: HarnessDefinition,
    searchedPaths: string[],
  ): HarnessCard {
    return {
      id: def.id,
      name: def.name,
      description: def.description,
      state: "missing",
      installed: false,
      path: null,
      version: null,
      minimumVersion: def.minimumVersion,
      testedVersion: def.testedVersion,
      installCommand: def.installCommand,
      updateCommand: def.updateCommand,
      signInCommand: def.signInCommand,
      docsUrl: def.docsUrl,
      canSignIn: false,
      canLocate: true,
      canLogout: false,
      statusMessage: "Not installed",
      authState: null,
      accountLabels: [],
      modelCount: 0,
      currentModel: null,
      catalogUpdatedAt: null,
      catalogRevision: 0,
      catalogError: null,
      nextRetryAt: null,
      searchedPaths,
      diagnostics: [],
      lastError: null,
      signInActive: false,
    };
  }

  private async buildCard(def: HarnessDefinition): Promise<HarnessCard> {
    const { cache } = this.requireConfig();
    const outcome = detectHarness(def, this.overrides, this.config?.searchDirs);
    const card = this.baseCard(def, outcome.searchedPaths);
    card.diagnostics = [
      `searched ${outcome.searchedPaths.length} locations`,
      ...outcome.searchedPaths.map((path) => `  ${path}`),
    ];
    if (outcome.detected) {
      card.installed = true;
      card.path = outcome.detected.path;
      card.version = outcome.detected.version;
      card.diagnostics.push(
        `version: ${outcome.detected.path} ${def.versionArgs.join(" ")} -> ${outcome.detected.version}`,
      );
      if (outcome.detected.fromOverride)
        card.diagnostics.push("using manual locate override");
    }
    if (outcome.error) {
      card.state = "error";
      card.lastError = outcome.error;
      card.statusMessage = outcome.error;
      card.diagnostics.push(`error: ${outcome.error}`);
      return card;
    }
    if (!outcome.detected) {
      card.state = "missing";
      card.statusMessage = "Not installed";
      card.lastError = null;
      return card;
    }
    const actual = parseVersion(outcome.detected.version);
    const minimum = parseVersion(def.minimumVersion);
    if (!actual || !minimum || compareVersions(actual, minimum) < 0) {
      card.state = "outdated";
      card.statusMessage = `Update to ${def.minimumVersion}+ (found ${outcome.detected.version})`;
      card.lastError = `Version ${outcome.detected.version} is older than tested ${def.minimumVersion}`;
      card.canSignIn = false;
      return card;
    }

    const activeSignIn = this.signIn[def.id];
    if (activeSignIn) {
      card.state = "signed_out";
      card.signInActive = true;
      card.authState = "signed_out";
      card.statusMessage = "Waiting for sign-in in Terminal…";
      card.diagnostics.push(`sign-in running: ${activeSignIn.displayCommand}`);
      return card;
    }

    let entry = cache.entry(def.id);
    const canSkipProbe =
      entry && (cache.isFresh(def.id) || cache.backoffActive(def.id));
    if (!canSkipProbe) {
      await this.refreshHarness(
        def,
        outcome.detected.path,
        outcome.detected.version,
        outcome.searchedPaths,
        outcome.detected.fromOverride,
        false,
      );
      entry = cache.entry(def.id);
    }

    if (!entry) {
      card.state = "error";
      card.statusMessage = "Could not probe this harness";
      return card;
    }
    card.authState = entry.authState;
    card.accountLabels = entry.accountLabels;
    const summary = summarizeCatalog(entry.configOptions);
    card.modelCount = summary.modelCount;
    card.currentModel = summary.currentModel;
    card.catalogUpdatedAt = entry.updatedAt
      ? new Date(entry.updatedAt).toISOString()
      : null;
    card.catalogRevision = entry.revision;
    card.catalogError = entry.error;
    card.nextRetryAt = entry.nextAttemptAt
      ? new Date(entry.nextAttemptAt).toISOString()
      : null;
    card.canLogout =
      Boolean(entry.supportsLogout) && entry.authState === "ready";

    let state: HarnessState;
    if (entry.error) {
      state = "error";
      card.lastError = entry.error;
      card.statusMessage = entry.error;
      card.diagnostics.push(`catalog error: ${entry.error}`);
      if (card.nextRetryAt)
        card.diagnostics.push(`next retry: ${card.nextRetryAt}`);
    } else if (entry.authState === "signed_out") {
      state = "signed_out";
      card.lastError = this.harnessErrors.get(def.id) ?? null;
      card.statusMessage =
        def.terminalSignIn && def.signInCommand
          ? `Sign in with ${def.signInCommand}`
          : `Sign in with the ${def.name} app or run ${def.signInCommand ?? "login"}`;
      card.canSignIn = def.terminalSignIn && Boolean(def.signInCommand);
    } else if (entry.authState === "ready") {
      state = "ready";
      card.lastError = null;
      card.statusMessage = `Connected${summary.modelCount > 0 ? ` · ${summary.modelCount} models` : ""}`;
    } else {
      state = "error";
      card.statusMessage = "Status unknown";
    }
    card.state = state;
    return card;
  }

  private async emitCard(harness: HarnessId): Promise<HarnessCard> {
    const card = await this.buildCard(HARNESSES[harness]);
    this.notify("harness.updated", { card });
    return card;
  }

  private async scanCards(): Promise<HarnessCard[]> {
    return Promise.all(HARNESS_IDS.map((id) => this.buildCard(HARNESSES[id])));
  }

  private async pollSignIn(state: SignInState): Promise<void> {
    if (state.cancelled || this.signIn[state.harness] !== state) return;
    if (state.polling) return;
    state.polling = true;
    const { cache } = this.requireConfig();
    const timeoutMs = this.config?.signInTimeoutMs ?? 15 * 60 * 1000;
    try {
      if (Date.now() - state.startedAt > timeoutMs) {
        this.stopSignIn(
          state,
          "Sign-in timed out. Open Terminal and try again.",
        );
        return;
      }
      const def = HARNESSES[state.harness];
      const outcome = detectHarness(
        def,
        this.overrides,
        this.config?.searchDirs,
      );
      if (!outcome.detected) {
        this.stopSignIn(
          state,
          outcome.error ?? "Harness disappeared while signing in.",
        );
        return;
      }
      const probe = await probeHarness(
        def,
        outcome.detected,
        this.probeCwd,
        this.adapterEntries(),
      );
      if (state.cancelled || this.signIn[state.harness] !== state) return;
      if (probe.auth.state === "ready") {
        cache.recordSuccess(
          state.harness,
          "ready",
          probe.auth.accountLabels,
          probe.configOptions,
          probe.agentName,
          probe.auth.supportsLogout,
        );
        this.harnessErrors.delete(state.harness);
        this.clearSignIn(state);
        cleanupLauncher(state.scriptPath);
        await this.emitCard(state.harness);
      } else if (probe.auth.error) {
        this.harnessErrors.set(state.harness, redactText(probe.auth.error));
      }
    } catch (error) {
      this.harnessErrors.set(
        state.harness,
        redactText(error instanceof Error ? error.message : String(error)),
      );
    } finally {
      state.polling = false;
    }
  }

  private clearSignIn(state: SignInState): void {
    state.cancelled = true;
    if (state.timer) clearInterval(state.timer);
    state.timer = null;
    if (this.signIn[state.harness] === state) delete this.signIn[state.harness];
  }

  private stopSignIn(state: SignInState, message: string): void {
    this.clearSignIn(state);
    cleanupLauncher(state.scriptPath);
    this.harnessErrors.set(state.harness, message);
    void this.emitCard(state.harness);
  }

  private signInRequest(
    def: HarnessDefinition,
    detectedPath: string,
    probe: ProbeResult,
  ): {
    argv: string[];
    env: Record<string, string>;
    mode: "terminal" | "adapter-terminal-auth" | "guidance";
    displayCommand: string;
  } {
    const terminalMethod = probe.auth.authMethods.find(
      (method) => method.type === "terminal",
    );
    if (terminalMethod) {
      const spawnPlan = buildSpawnPlan(
        def,
        detectedPath,
        this.adapterEntries(),
      );
      const argv = [
        spawnPlan.command,
        ...spawnPlan.args,
        ...terminalMethod.args,
      ];
      const env = { ...spawnPlan.env, ...terminalMethod.env };
      return {
        argv,
        env,
        mode: "adapter-terminal-auth",
        displayCommand: argv.join(" "),
      };
    }
    if (!def.terminalSignIn || !def.signInCommand) {
      const fallback = signInPlan(def);
      return {
        argv: fallback.argv,
        env: fallback.env,
        mode: "guidance",
        displayCommand: fallback.displayCommand,
      };
    }
    const base = signInPlan(def);
    const argv = [...base.argv];
    if (argv[0] === def.executable) argv[0] = detectedPath;
    return {
      argv,
      env: base.env,
      mode: "terminal",
      displayCommand: argv.join(" "),
    };
  }

  async handle(method: string, rawParams: unknown): Promise<unknown> {
    const params = paramsObject(rawParams);
    switch (method) {
      case "initialize": {
        const dataDirRaw = requireString(params, "dataDir");
        const dataDir = resolve(dataDirRaw);
        mkdirSync(dataDir, { recursive: true });
        const overrides = parseOverrides(params.harnessOverrides);
        if (overrides) this.overrides = { ...overrides };
        const adapterEntriesRaw =
          params.adapterEntries && typeof params.adapterEntries === "object"
            ? (params.adapterEntries as Partial<Record<HarnessId, string>>)
            : undefined;
        this.config = {
          dataDir,
          guidancePath: optionalString(params, "guidancePath"),
          resourcesDir: optionalString(params, "resourcesDir"),
          adapterEntries: adapterEntriesRaw,
          terminalOpener: optionalString(params, "terminalOpener"),
          signInPollMs:
            typeof params.signInPollMs === "number" && params.signInPollMs > 0
              ? params.signInPollMs
              : undefined,
          signInTimeoutMs:
            typeof params.signInTimeoutMs === "number" &&
            params.signInTimeoutMs > 0
              ? params.signInTimeoutMs
              : undefined,
          searchDirs: Array.isArray(params.searchDirs)
            ? params.searchDirs.filter(
                (entry): entry is string =>
                  typeof entry === "string" && entry.length > 0,
              )
            : undefined,
        };
        if (!this.config.resourcesDir && this.config.guidancePath) {
          this.config.resourcesDir = resolve(
            this.config.guidancePath,
            "..",
            "..",
          );
        }
        cleanupSessionShims(dataDir);
        this.cache = new CatalogCache(join(dataDir, "agent-catalogs.json"));
        this.sessions = new SessionManager(
          {
            emit: (sessionId, event) => {
              this.notify("session.event", { sessionId, event });
            },
          },
          this.config.guidancePath,
        );
        return {
          protocolVersion: BRIDGE_PROTOCOL_VERSION,
          runtimeName: "@framekit/runtime",
          agentHostVersion: "0.1.0",
          harnessIds: HARNESS_IDS,
          guidanceLoaded: Boolean(this.config.guidancePath),
        };
      }
      case "harness.set_overrides": {
        const overrides = parseOverrides(params.overrides ?? params);
        if (overrides) this.overrides = { ...overrides };
        return { overrides: this.overrides };
      }
      case "harness.scan": {
        const overrides = parseOverrides(params.overrides);
        if (overrides) this.overrides = { ...overrides };
        const harnesses = await this.scanCards();
        return { harnesses, scannedAt: new Date().toISOString() };
      }
      case "harness.locate": {
        const harness = requireHarness(params);
        const def = HARNESSES[harness];
        const pathRaw = params.path;
        if (pathRaw === null || pathRaw === undefined || pathRaw === "") {
          this.overrides[harness] = null;
          this.harnessErrors.delete(harness);
          const card = await this.emitCard(harness);
          return { ok: true, harness, path: null, card };
        }
        if (typeof pathRaw !== "string") {
          throw new AgentHostError(
            ErrorCode.InvalidParams,
            "path must be a string or null",
          );
        }
        const outcome = detectHarness(
          def,
          { [harness]: pathRaw },
          this.config?.searchDirs,
        );
        if (!outcome.detected) {
          throw new AgentHostError(
            ErrorCode.InvalidParams,
            outcome.error ?? `Not a valid ${def.name} executable: ${pathRaw}`,
            { searchedPaths: outcome.searchedPaths },
          );
        }
        this.overrides[harness] = outcome.detected.path;
        this.harnessErrors.delete(harness);
        const card = await this.emitCard(harness);
        return {
          ok: true,
          harness,
          path: outcome.detected.path,
          version: outcome.detected.version,
          card,
        };
      }
      case "harness.sign_in": {
        const harness = requireHarness(params);
        const def = HARNESSES[harness];
        if (this.signIn[harness]) {
          throw new AgentHostError(
            ErrorCode.AgentRejected,
            "Sign-in is already waiting for this harness.",
          );
        }
        const outcome = detectHarness(
          def,
          this.overrides,
          this.config?.searchDirs,
        );
        if (!outcome.detected) {
          throw new AgentHostError(
            ErrorCode.AgentRejected,
            outcome.error ?? `${def.name} is not installed.`,
          );
        }
        const actual = parseVersion(outcome.detected.version);
        const minimum = parseVersion(def.minimumVersion);
        if (!actual || !minimum || compareVersions(actual, minimum) < 0) {
          throw new AgentHostError(
            ErrorCode.AgentRejected,
            `${def.name} ${outcome.detected.version} is older than ${def.minimumVersion}. Update it before signing in.`,
          );
        }
        let probe: ProbeResult;
        try {
          probe = await probeHarness(
            def,
            outcome.detected,
            this.probeCwd,
            this.adapterEntries(),
          );
        } catch (error) {
          throw new AgentHostError(
            ErrorCode.AgentSpawnFailed,
            error instanceof Error ? error.message : String(error),
          );
        }
        const request = this.signInRequest(def, outcome.detected.path, probe);
        if (request.mode === "guidance") {
          return {
            started: false,
            harness,
            mode: "guidance",
            argv: request.argv,
            displayCommand: request.displayCommand,
            message: `Sign in with the ${def.name} app or run: ${request.displayCommand}`,
          };
        }
        const config = this.requireConfig();
        const launch: TerminalLaunchResult = launchInTerminal(
          { argv: request.argv, env: request.env },
          {
            tmpDir: join(config.dataDir, "runtime", "signin"),
            opener: config.terminalOpener,
            harnessId: harness,
          },
        );
        if (!launch.launched) {
          throw new AgentHostError(
            ErrorCode.AgentSpawnFailed,
            launch.error ?? "Could not open Terminal for sign-in",
            { scriptPath: launch.scriptPath },
          );
        }
        this.harnessErrors.delete(harness);
        const state: SignInState = {
          harness,
          startedAt: Date.now(),
          scriptPath: launch.scriptPath,
          timer: null,
          cancelled: false,
          displayCommand: request.displayCommand,
          polling: false,
        };
        this.signIn[harness] = state;
        const pollMs = config.signInPollMs ?? 2000;
        state.timer = setInterval(() => {
          void this.pollSignIn(state);
        }, pollMs);
        state.timer.unref?.();
        await this.emitCard(harness);
        return {
          started: true,
          harness,
          mode: request.mode,
          argv: request.argv,
          displayCommand: request.displayCommand,
          scriptPath: launch.scriptPath,
        };
      }
      case "harness.cancel_sign_in": {
        const harness = requireHarness(params);
        const state = this.signIn[harness];
        if (state) {
          this.stopSignIn(state, "Sign-in cancelled.");
        }
        return {
          cancelled: Boolean(state),
          card: await this.buildCard(HARNESSES[harness]),
        };
      }
      case "harness.logout": {
        const harness = requireHarness(params);
        const def = HARNESSES[harness];
        const outcome = detectHarness(
          def,
          this.overrides,
          this.config?.searchDirs,
        );
        if (!outcome.detected) {
          throw new AgentHostError(
            ErrorCode.AgentRejected,
            `${def.name} is not installed.`,
          );
        }
        const { cache } = this.requireConfig();
        const entry = cache.entry(harness);
        if (!entry?.supportsLogout) {
          throw new AgentHostError(
            ErrorCode.AgentRejected,
            `${def.name} does not support signing out through ACP. Use the harness's own CLI.`,
          );
        }
        try {
          await logoutHarness(
            def,
            outcome.detected,
            this.probeCwd,
            this.adapterEntries(),
          );
        } catch (error) {
          throw new AgentHostError(
            ErrorCode.AgentSessionFailed,
            error instanceof Error ? error.message : String(error),
          );
        }
        cache.recordSignedOut(harness, []);
        this.harnessErrors.delete(harness);
        const card = await this.emitCard(harness);
        return { ok: true, card };
      }
      case "models.list":
      case "models.refresh": {
        const harness = requireHarness(params);
        const force = method === "models.refresh" || params.force === true;
        const def = HARNESSES[harness];
        const outcome = detectHarness(
          def,
          this.overrides,
          this.config?.searchDirs,
        );
        if (!outcome.detected) {
          throw new AgentHostError(
            ErrorCode.AgentRejected,
            outcome.error ?? `${def.name} is not installed.`,
          );
        }
        const actual = parseVersion(outcome.detected.version);
        const minimum = parseVersion(def.minimumVersion);
        if (!actual || !minimum || compareVersions(actual, minimum) < 0) {
          throw new AgentHostError(
            ErrorCode.AgentRejected,
            `${def.name} ${outcome.detected.version} is older than ${def.minimumVersion}. Update it first.`,
          );
        }
        const { cache } = this.requireConfig();
        const entry = cache.entry(harness);
        const fresh = cache.isFresh(harness);
        if (!force && fresh && entry) {
          if (entry.authState === "signed_out") {
            throw new AgentHostError(
              ErrorCode.AgentAuthRequired,
              `Sign in with ${def.name} first.`,
              { harness, signInCommand: def.signInCommand },
            );
          }
          return cache.toCatalog(harness, true);
        }
        if (!force && cache.backoffActive(harness)) {
          return cache.toCatalog(harness, true);
        }
        await this.refreshHarness(
          def,
          outcome.detected.path,
          outcome.detected.version,
          outcome.searchedPaths,
          outcome.detected.fromOverride,
          force,
        );
        const updated = cache.entry(harness);
        if (updated?.authState === "signed_out") {
          throw new AgentHostError(
            ErrorCode.AgentAuthRequired,
            `Sign in with ${def.name} first.`,
            { harness, signInCommand: def.signInCommand },
          );
        }
        return cache.toCatalog(harness, false);
      }
      case "session.open": {
        const harness = requireHarness(params);
        const cwd = validateProjectCwd(requireString(params, "cwd"));
        const def = HARNESSES[harness];
        const outcome = detectHarness(
          def,
          this.overrides,
          this.config?.searchDirs,
        );
        if (!outcome.detected) {
          throw new AgentHostError(
            ErrorCode.AgentRejected,
            outcome.error ?? `${def.name} is not installed.`,
          );
        }
        const actual = parseVersion(outcome.detected.version);
        const minimum = parseVersion(def.minimumVersion);
        if (!actual || !minimum || compareVersions(actual, minimum) < 0) {
          throw new AgentHostError(
            ErrorCode.AgentRejected,
            `${def.name} ${outcome.detected.version} is older than ${def.minimumVersion}. Update it first.`,
          );
        }
        let plan: SpawnPlan;
        try {
          plan = buildSpawnPlan(
            def,
            outcome.detected.path,
            this.adapterEntries(),
          );
        } catch (error) {
          throw new AgentHostError(
            ErrorCode.AgentSpawnFailed,
            error instanceof Error ? error.message : String(error),
          );
        }
        const desired = params.configOptions;
        const configOptions: Record<string, string | boolean> = {};
        if (desired && typeof desired === "object" && !Array.isArray(desired)) {
          for (const [key, value] of Object.entries(
            desired as Record<string, unknown>,
          )) {
            if (typeof value === "string" || typeof value === "boolean") {
              configOptions[key] = value;
            }
          }
        }
        const { sessions, cache, dataDir, resourcesDir } = this.requireConfig();
        ensureProjectHyperframesShim(cwd);
        const shims = createSessionShims(dataDir);
        plan = {
          ...plan,
          env: {
            ...plan.env,
            ...sessionEnv({
              dataDir,
              resourcesDir,
              projectDir: cwd,
              binDir: shims.binDir,
            }),
          },
        };
        try {
          const result: OpenResult = await sessions.open({
            harness,
            cwd,
            plan,
            configOptions,
            resumeSessionId: optionalString(params, "resumeSessionId") ?? null,
          });
          sessions.registerCleanup(result.sessionId, shims.cleanup);
          this.harnessErrors.delete(harness);
          return result;
        } catch (error) {
          shims.cleanup();
          if (error instanceof AuthRequiredError) {
            const entry = cache.entry(harness);
            if (entry?.authState !== "signed_out") {
              cache.recordSignedOut(harness, entry?.accountLabels ?? []);
            }
            this.harnessErrors.set(harness, redactText(error.message));
            await this.emitCard(harness);
            throw new AgentHostError(
              ErrorCode.AgentAuthRequired,
              error.message,
              {
                harness,
                signInCommand: def.signInCommand,
              },
            );
          }
          if (error instanceof AgentProcessError) {
            throw new AgentHostError(
              error.code === "spawn_failed"
                ? ErrorCode.AgentSpawnFailed
                : ErrorCode.AgentSessionFailed,
              error.message,
              { code: error.code, stderrTail: error.stderrTail },
            );
          }
          if (error instanceof SessionError) {
            throw new AgentHostError(
              error.code === "config_option_rejected"
                ? ErrorCode.AgentRejected
                : ErrorCode.AgentSessionFailed,
              error.message,
              { code: error.code },
            );
          }
          throw new AgentHostError(
            ErrorCode.AgentSessionFailed,
            error instanceof Error ? error.message : String(error),
          );
        }
      }
      case "session.set_model": {
        const { sessions } = this.requireConfig();
        const sessionId = requireString(params, "sessionId");
        const model = requireString(params, "model");
        try {
          const configOptions = await sessions.setModel(sessionId, model);
          return { sessionId, model, configOptions };
        } catch (error) {
          throw new AgentHostError(
            ErrorCode.AgentRejected,
            error instanceof Error ? error.message : String(error),
            { sessionId },
          );
        }
      }
      case "session.set_config_option": {
        const { sessions } = this.requireConfig();
        const sessionId = requireString(params, "sessionId");
        const configId = requireString(params, "configId");
        const value = params.value;
        if (typeof value !== "string" && typeof value !== "boolean") {
          throw new AgentHostError(
            ErrorCode.InvalidParams,
            "config option value must be a string or boolean",
          );
        }
        try {
          const configOptions = await sessions.setConfigOption(
            sessionId,
            configId,
            value,
          );
          return { sessionId, configOptions };
        } catch (error) {
          throw new AgentHostError(
            ErrorCode.AgentRejected,
            error instanceof Error ? error.message : String(error),
            { configId },
          );
        }
      }
      case "session.prompt": {
        const { sessions } = this.requireConfig();
        const sessionId = requireString(params, "sessionId");
        const text = typeof params.text === "string" ? params.text : "";
        const rawAttachments = Array.isArray(params.attachments)
          ? params.attachments
          : [];
        if (rawAttachments.length > 10) {
          throw new AgentHostError(
            ErrorCode.InvalidParams,
            "At most 10 attachments are allowed per prompt",
          );
        }
        const attachments: AttachmentRequest[] = [];
        for (const raw of rawAttachments) {
          if (!raw || typeof raw !== "object") continue;
          const record = raw as Record<string, unknown>;
          const kind = record.kind;
          if (kind !== "image" && kind !== "file" && kind !== "url") continue;
          attachments.push({
            kind,
            path: typeof record.path === "string" ? record.path : undefined,
            url: typeof record.url === "string" ? record.url : undefined,
            name: typeof record.name === "string" ? record.name : undefined,
            mimeType:
              typeof record.mimeType === "string" ? record.mimeType : undefined,
          });
        }
        try {
          const result = await sessions.prompt(
            sessionId,
            text,
            attachments,
            params.context,
          );
          return result;
        } catch (error) {
          if (error instanceof SessionError) throw error;
          if (error instanceof AgentProcessError) {
            throw new AgentHostError(
              ErrorCode.AgentSessionFailed,
              error.message,
              {
                code: error.code,
                stderrTail: error.stderrTail,
              },
            );
          }
          throw new AgentHostError(
            ErrorCode.AgentSessionFailed,
            error instanceof Error ? error.message : String(error),
          );
        }
      }
      case "session.cancel": {
        const { sessions } = this.requireConfig();
        await sessions.cancel(requireString(params, "sessionId"));
        return { ok: true };
      }
      case "session.close": {
        const { sessions } = this.requireConfig();
        await sessions.closeSession(requireString(params, "sessionId"));
        return { ok: true };
      }
      case "session.restore": {
        const cwdRaw = requireString(params, "projectDir");
        const cwd = resolve(cwdRaw);
        if (!existsSync(cwd) || !statSync(cwd).isDirectory()) {
          throw new AgentHostError(
            ErrorCode.InvalidProject,
            `Project folder missing: ${cwd}`,
          );
        }
        const { sessions } = this.requireConfig();
        const restored: RestoreResult = sessions.restore(cwd);
        return restored;
      }
      case "permission.respond": {
        const { sessions } = this.requireConfig();
        const permissionId = requireString(params, "permissionId");
        const cancel = params.cancel === true;
        const optionId =
          cancel || typeof params.optionId !== "string"
            ? null
            : params.optionId;
        try {
          return sessions.respondPermission(permissionId, optionId);
        } catch (error) {
          if (error instanceof SessionError) {
            throw new AgentHostError(ErrorCode.InvalidParams, error.message, {
              code: error.code,
            });
          }
          throw error;
        }
      }
      case "diagnostics": {
        const { dataDir } = this.requireConfig();
        const cards = await this.scanCards();
        return {
          dataDir,
          harnesses: cards.map((card) => ({
            id: card.id,
            state: card.state,
            installed: card.installed,
            path: card.path,
            version: card.version,
            lastError: card.lastError,
            catalogError: card.catalogError,
            searchedPaths: card.searchedPaths,
          })),
          activeSessions: this.sessions?.activeSessionIds() ?? [],
          signInActive: Object.keys(this.signIn),
        };
      }
      case "shutdown": {
        await this.dispose();
        return { ok: true };
      }
      default:
        throw new AgentHostError(
          ErrorCode.MethodNotFound,
          `unknown method: ${method}`,
        );
    }
  }

  async dispose(): Promise<void> {
    for (const state of Object.values(this.signIn)) {
      if (state) {
        this.clearSignIn(state);
        cleanupLauncher(state.scriptPath);
      }
    }
    this.signIn = {};
    if (this.sessions) {
      await this.sessions.dispose();
    }
  }
}

export function startAgentHost(): void {
  const host = new AgentHost((message) => {
    process.stdout.write(encodeLine(message));
  });
  let buffer = "";
  process.stdin.setEncoding("utf8");
  process.stdin.on("data", (chunk: string) => {
    buffer += chunk;
    let newline = buffer.indexOf("\n");
    while (newline >= 0) {
      const line = buffer.slice(0, newline).replace(/\r$/, "");
      buffer = buffer.slice(newline + 1);
      newline = buffer.indexOf("\n");
      if (!line.trim()) continue;
      void handleLine(host, line);
    }
  });
  process.stdin.on("end", () => {
    void host.dispose().finally(() => process.exit(0));
  });
}

async function handleLine(host: AgentHost, line: string): Promise<void> {
  let parsed: RpcMessage;
  try {
    parsed = decodeLine(line);
  } catch (error) {
    process.stdout.write(
      encodeLine(
        encodeAgentError(
          0,
          new AgentHostError(ErrorCode.ParseError, String(error)),
        ),
      ),
    );
    return;
  }
  if (!("id" in parsed) || !("method" in parsed)) {
    process.stdout.write(
      encodeLine(
        encodeAgentError(
          0,
          new AgentHostError(ErrorCode.InvalidRequest, "expected request"),
        ),
      ),
    );
    return;
  }
  const id = parsed.id;
  try {
    const result = await host.handle(parsed.method, parsed.params);
    process.stdout.write(encodeLine({ jsonrpc: "2.0", id, result }));
  } catch (error) {
    process.stdout.write(encodeLine(encodeAgentError(id, error)));
  }
}

const invokedDirectly =
  process.argv[1] !== undefined &&
  import.meta.url === pathToFileURL(resolve(process.argv[1])).href;
if (invokedDirectly) {
  startAgentHost();
}
