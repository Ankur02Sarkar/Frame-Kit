// Long-lived ACP sessions: prompt streaming, normalized events, permissions, cancel/restart,
// crash handling, transcripts and project session metadata.

import {
  appendFileSync,
  existsSync,
  mkdirSync,
  readFileSync,
  renameSync,
  writeFileSync,
} from "node:fs";
import { dirname, join } from "node:path";
import type { ClientContext } from "@agentclientprotocol/sdk";
import * as acp from "@agentclientprotocol/sdk";

import {
  AcpConnection,
  AgentProcessError,
  APP_NAME,
  APP_VERSION,
  AuthRequiredError,
  withTimeout,
} from "./acp.ts";
import {
  buildPromptBlocks,
  type PromptBlock,
  type PromptCapabilities,
} from "./attachments.ts";
import { normalizeCatalogResponse, normalizeConfigOptions } from "./catalog.ts";
import {
  type ContextSnapshot,
  contextChangeLines,
  parseAgentContext,
  wrapContextNote,
} from "./context.ts";
import { guidanceFingerprint, loadGuidance, wrapGuidance } from "./guidance.ts";
import type { SpawnPlan } from "./harness.ts";
import { redactUnknown } from "./redact.ts";
import type {
  AttachmentRequest,
  ConfigOption,
  HarnessId,
  NormalizedEvent,
  PermissionRequestDto,
} from "./types.ts";

export interface SessionHooks {
  emit(sessionId: string, event: NormalizedEvent): void;
}

interface PendingPermission {
  permissionId: string;
  sessionId: string;
  optionIds: Set<string>;
  resolve: (response: acp.RequestPermissionResponse) => void;
  dto: PermissionRequestDto;
}

export class SessionError extends Error {
  code: string;
  constructor(code: string, message: string) {
    super(message);
    this.name = "SessionError";
    this.code = code;
  }
}

function safeSessionFilename(sessionId: string): string {
  const cleaned = sessionId.replace(/[^A-Za-z0-9_.-]/g, "_");
  return cleaned.length > 0 ? cleaned : "session";
}

function sessionsDir(projectDir: string): string {
  return join(projectDir, ".framekit", "sessions");
}

function transcriptPath(projectDir: string, sessionId: string): string {
  return join(
    sessionsDir(projectDir),
    `${safeSessionFilename(sessionId)}.jsonl`,
  );
}

function metaPath(projectDir: string): string {
  return join(projectDir, ".framekit", "agent.json");
}

export interface AgentMeta {
  schemaVersion: number;
  harness: HarnessId;
  model: string | null;
  sessionId: string;
  updatedAt: string;
  guidanceSent?: boolean;
  guidanceFingerprint?: string | null;
  contextFingerprint?: string | null;
  contextSnapshot?: ContextSnapshot | null;
}

export function readAgentMeta(projectDir: string): AgentMeta | null {
  const path = metaPath(projectDir);
  if (!existsSync(path)) return null;
  try {
    const parsed = JSON.parse(readFileSync(path, "utf8")) as Partial<AgentMeta>;
    if (
      typeof parsed.sessionId !== "string" ||
      typeof parsed.harness !== "string"
    ) {
      return null;
    }
    return {
      schemaVersion: 1,
      harness: parsed.harness as HarnessId,
      model: typeof parsed.model === "string" ? parsed.model : null,
      sessionId: parsed.sessionId,
      updatedAt: typeof parsed.updatedAt === "string" ? parsed.updatedAt : "",
      guidanceSent: parsed.guidanceSent === true,
      guidanceFingerprint:
        typeof parsed.guidanceFingerprint === "string"
          ? parsed.guidanceFingerprint
          : null,
      contextFingerprint:
        typeof parsed.contextFingerprint === "string"
          ? parsed.contextFingerprint
          : null,
      contextSnapshot:
        parsed.contextSnapshot && typeof parsed.contextSnapshot === "object"
          ? (parsed.contextSnapshot as ContextSnapshot)
          : null,
    };
  } catch {
    return null;
  }
}

function writeAgentMeta(projectDir: string, meta: AgentMeta): void {
  const path = metaPath(projectDir);
  mkdirSync(dirname(path), { recursive: true });
  const temp = `${path}.tmp-${process.pid}`;
  writeFileSync(temp, JSON.stringify(meta, null, 2));
  renameSync(temp, path);
}

export interface RestoreResult {
  exists: boolean;
  harness: HarnessId | null;
  model: string | null;
  sessionId: string | null;
  updatedAt: string | null;
  events: NormalizedEvent[];
}

function readTranscript(
  projectDir: string,
  sessionId: string,
): NormalizedEvent[] {
  const path = transcriptPath(projectDir, sessionId);
  if (!existsSync(path)) return [];
  const events: NormalizedEvent[] = [];
  for (const line of readFileSync(path, "utf8").split("\n")) {
    const trimmed = line.trim();
    if (!trimmed) continue;
    try {
      const parsed = JSON.parse(trimmed) as unknown;
      if (parsed && typeof parsed === "object" && !Array.isArray(parsed)) {
        events.push(parsed as NormalizedEvent);
      }
    } catch {
      // Ignore a corrupt tail line rather than losing the transcript.
    }
  }
  return events;
}

export interface OpenParams {
  harness: HarnessId;
  cwd: string;
  plan: SpawnPlan;
  configOptions?: Record<string, string | boolean>;
  resumeSessionId?: string | null;
  timeoutMs?: number;
}

export interface OpenResult {
  sessionId: string;
  harness: HarnessId;
  model: string | null;
  configOptions: ConfigOption[];
  capabilities: PromptCapabilities;
  resumed: boolean;
  displayCommand: string;
  systemPromptMode: "native" | "first_message";
}

export class AgentSession {
  readonly sessionId: string;
  readonly harness: HarnessId;
  readonly projectDir: string;
  readonly conn: AcpConnection;
  readonly displayCommand: string;
  configOptions: ConfigOption[];
  promptCapabilities: PromptCapabilities;
  guidanceSent = false;
  guidanceFingerprint: string | null = null;
  contextFingerprint: string | null = null;
  contextSnapshot: ContextSnapshot | null = null;
  contextResend = false;
  systemPromptNative = false;
  running = false;
  cancelled = false;
  closed = false;
  crashed = false;
  promptActive = false;
  private hooks: SessionHooks;
  private manager: SessionManager;
  private currentModel: string | null = null;
  private systemGuidance: string;

  constructor(args: {
    sessionId: string;
    harness: HarnessId;
    projectDir: string;
    conn: AcpConnection;
    configOptions: ConfigOption[];
    capabilities: PromptCapabilities;
    hooks: SessionHooks;
    manager: SessionManager;
    model: string | null;
    displayCommand: string;
    systemGuidance: string;
    systemPromptNative: boolean;
    guidanceSent: boolean;
    guidanceFingerprint: string | null;
    contextFingerprint: string | null;
    contextSnapshot: ContextSnapshot | null;
  }) {
    this.sessionId = args.sessionId;
    this.harness = args.harness;
    this.projectDir = args.projectDir;
    this.conn = args.conn;
    this.configOptions = args.configOptions;
    this.promptCapabilities = args.capabilities;
    this.hooks = args.hooks;
    this.manager = args.manager;
    this.currentModel = args.model;
    this.displayCommand = args.displayCommand;
    this.systemGuidance = args.systemGuidance;
    this.systemPromptNative = args.systemPromptNative;
    this.guidanceSent = args.guidanceSent;
    this.guidanceFingerprint = args.guidanceFingerprint;
    this.contextFingerprint = args.contextFingerprint;
    this.contextSnapshot = args.contextSnapshot;
  }

  private append(record: NormalizedEvent): void {
    try {
      const path = transcriptPath(this.projectDir, this.sessionId);
      mkdirSync(dirname(path), { recursive: true });
      appendFileSync(path, `${JSON.stringify(record)}\n`);
    } catch {
      // Transcript persistence is best-effort and must not break streaming.
    }
  }

  private emit(record: NormalizedEvent): void {
    this.append(record);
    this.hooks.emit(this.sessionId, record);
  }

  persistMeta(): void {
    writeAgentMeta(this.projectDir, {
      schemaVersion: 1,
      harness: this.harness,
      model: this.currentModel,
      sessionId: this.sessionId,
      updatedAt: new Date().toISOString(),
      guidanceSent: this.guidanceSent,
      guidanceFingerprint: this.guidanceFingerprint,
      contextFingerprint: this.contextFingerprint,
      contextSnapshot: this.contextSnapshot,
    });
  }

  handleUpdate(raw: unknown): void {
    const event = this.normalizeUpdate(raw);
    if (!event) return;
    if (event.type === "config_options") {
      const rawOptions = (raw as Record<string, unknown>).configOptions;
      this.configOptions = normalizeConfigOptions(rawOptions);
      this.currentModel = modelFromOptions(this.configOptions);
      this.persistMeta();
      this.emit({ type: "config_options", configOptions: this.configOptions });
      return;
    }
    this.emit(event);
  }

  private normalizeUpdate(raw: unknown): NormalizedEvent | null {
    if (!raw || typeof raw !== "object") return null;
    const update = raw as Record<string, unknown>;
    const kind =
      typeof update.sessionUpdate === "string" ? update.sessionUpdate : "";
    switch (kind) {
      case "agent_message_chunk":
      case "agent_thought_chunk": {
        const text = contentText(update.content);
        if (!text) return null;
        return {
          type:
            kind === "agent_message_chunk" ? "message_chunk" : "thought_chunk",
          role: "assistant",
          text,
          messageId:
            typeof update.messageId === "string" ? update.messageId : null,
        };
      }
      case "user_message_chunk":
        return null;
      case "tool_call": {
        return {
          type: "tool_call",
          toolCallId: String(update.toolCallId ?? ""),
          title: typeof update.title === "string" ? update.title : "Tool call",
          kind: typeof update.kind === "string" ? update.kind : null,
          status: typeof update.status === "string" ? update.status : "pending",
          rawInput: update.rawInput ?? null,
          content: update.content ?? null,
        };
      }
      case "tool_call_update": {
        const event: NormalizedEvent = {
          type: "tool_call_update",
          toolCallId: String(update.toolCallId ?? ""),
        };
        for (const key of [
          "title",
          "kind",
          "status",
          "rawInput",
          "rawOutput",
          "content",
        ]) {
          if (update[key] !== undefined) event[key] = update[key];
        }
        return event;
      }
      case "plan": {
        const entries = Array.isArray(update.entries)
          ? update.entries.map((entry) => {
              const record =
                entry && typeof entry === "object"
                  ? (entry as Record<string, unknown>)
                  : {};
              return {
                content:
                  typeof record.content === "string" ? record.content : "",
                priority:
                  typeof record.priority === "string"
                    ? record.priority
                    : "medium",
                status:
                  typeof record.status === "string" ? record.status : "pending",
              };
            })
          : [];
        return { type: "plan", entries };
      }
      case "config_option_update":
        return { type: "config_options", configOptions: [] };
      case "current_mode_update":
        return {
          type: "mode_update",
          currentModeId:
            typeof update.currentModeId === "string"
              ? update.currentModeId
              : null,
        };
      case "usage_update":
        return {
          type: "usage",
          used: typeof update.used === "number" ? update.used : 0,
          size: typeof update.size === "number" ? update.size : 0,
        };
      case "session_info_update":
        return {
          type: "session_info",
          title: typeof update.title === "string" ? update.title : null,
          updatedAt:
            typeof update.updatedAt === "string" ? update.updatedAt : null,
        };
      case "compaction_update": {
        const status =
          typeof update.status === "string" ? update.status : "unknown";
        const summary =
          typeof update.summary === "string"
            ? update.summary
            : typeof update.content === "string"
              ? update.content
              : null;
        if (status === "completed") this.contextResend = true;
        return {
          type: "compaction_update",
          compactionId:
            typeof update.compactionId === "string"
              ? update.compactionId
              : null,
          status,
          summary,
        };
      }
      case "compaction_summary_chunk":
        return null;
      case "notice": {
        const message =
          typeof update.message === "string"
            ? update.message
            : typeof update.text === "string"
              ? update.text
              : typeof update.kind === "string"
                ? update.kind
                : "Agent notice";
        return {
          type: "notice",
          level: typeof update.level === "string" ? update.level : "info",
          text: message,
        };
      }
      default:
        return {
          type: "notice",
          level: "info",
          text: `Unhandled agent update: ${kind || "unknown"}`,
          rawKind: kind,
        };
    }
  }

  async setConfigOption(
    configId: string,
    value: string | boolean,
    persist = true,
  ): Promise<ConfigOption[]> {
    const response = await withTimeout(
      this.conn.context.request(acp.methods.agent.session.setConfigOption, {
        sessionId: this.sessionId,
        configId,
        value,
      }),
      15_000,
      "session/set_config_option",
    );
    this.configOptions = normalizeCatalogResponse(response);
    this.currentModel = modelFromOptions(this.configOptions);
    if (persist) this.persistMeta();
    this.hooks.emit(this.sessionId, {
      type: "config_options",
      configOptions: this.configOptions,
    });
    return this.configOptions;
  }

  async setModel(model: string): Promise<ConfigOption[]> {
    const modelOption =
      this.configOptions.find((option) => option.category === "model") ??
      this.configOptions.find((option) => option.id === "model");
    const configId = modelOption?.id ?? "model";
    const response = await withTimeout(
      this.conn.context.request(acp.methods.agent.session.setConfigOption, {
        sessionId: this.sessionId,
        configId,
        value: model,
      }),
      15_000,
      "session/set_config_option",
    );
    const options = normalizeCatalogResponse(response);
    this.configOptions = options;
    this.currentModel = modelFromOptions(options);
    this.persistMeta();
    this.hooks.emit(this.sessionId, {
      type: "config_options",
      configOptions: options,
    });
    return options;
  }

  async prompt(
    text: string,
    attachments: AttachmentRequest[],
    guidance: string,
    contextRaw?: unknown,
  ): Promise<{ stopReason: string }> {
    if (this.closed)
      throw new SessionError("session_closed", "Session is closed");
    if (this.crashed)
      throw new SessionError("process_exited", "Agent process exited");
    if (this.running)
      throw new SessionError("session_busy", "A turn is already running");
    const trimmed = text.trim();
    if (!trimmed && attachments.length === 0) {
      throw new SessionError(
        "empty_prompt",
        "Write a message or attach a reference first",
      );
    }
    const blocks: PromptBlock[] = [];
    const currentGuidanceFingerprint = guidanceFingerprint(guidance);
    if (
      !this.systemPromptNative &&
      (!this.guidanceSent ||
        this.guidanceFingerprint !== currentGuidanceFingerprint)
    ) {
      blocks.push({ type: "text", text: wrapGuidance(guidance) });
      this.guidanceSent = true;
      this.guidanceFingerprint = currentGuidanceFingerprint;
      this.persistMeta();
    }
    const context = parseAgentContext(contextRaw);
    if (context) {
      const firstContext = this.contextFingerprint === null;
      if (firstContext || this.contextResend) {
        blocks.push({ type: "text", text: context.block });
        this.contextFingerprint = context.fingerprint;
        this.contextSnapshot = context.snapshot;
        this.contextResend = false;
        this.persistMeta();
      } else if (this.contextFingerprint !== context.fingerprint) {
        const lines = this.contextSnapshot
          ? contextChangeLines(this.contextSnapshot, context.snapshot)
          : [];
        if (lines.length > 0) {
          blocks.push({ type: "text", text: wrapContextNote(lines) });
        }
        this.contextFingerprint = context.fingerprint;
        this.contextSnapshot = context.snapshot;
        this.persistMeta();
      }
    }
    if (trimmed) blocks.push({ type: "text", text: trimmed });
    const built = buildPromptBlocks(
      "",
      attachments,
      this.projectDir,
      this.promptCapabilities,
    );
    blocks.push(...built.blocks);
    const userRecord: NormalizedEvent = {
      type: "user_prompt",
      text: trimmed,
      attachments: built.transcriptAttachments,
      at: new Date().toISOString(),
    };
    this.running = true;
    this.cancelled = false;
    this.promptActive = true;
    this.emit(userRecord);
    try {
      const response = await this.conn.context.request(
        acp.methods.agent.session.prompt,
        {
          sessionId: this.sessionId,
          prompt: blocks as unknown as acp.ContentBlock[],
        },
      );
      const stopReason =
        typeof response.stopReason === "string"
          ? response.stopReason
          : "end_turn";
      this.running = false;
      this.promptActive = false;
      this.emit({ type: "turn_complete", stopReason });
      return { stopReason };
    } catch (error) {
      if (!this.cancelled && !this.crashed && !this.closed) {
        // A dead child rejects the pending prompt before the process 'exit'
        // handler runs; give it a moment so the crash is reported as
        // `process_exited` with the redacted stderr tail instead of prompt_failed.
        const exited = await this.conn.waitForExit(50);
        if (exited || this.crashed) {
          return { stopReason: "error" };
        }
      }
      const wasCrashed = this.crashed || this.closed;
      this.running = false;
      this.promptActive = false;
      if (wasCrashed) {
        return { stopReason: "error" };
      }
      const message = error instanceof Error ? error.message : String(error);
      if (this.cancelled) {
        this.emit({ type: "turn_complete", stopReason: "cancelled" });
        return { stopReason: "cancelled" };
      }
      this.emit({
        type: "session_error",
        code: "prompt_failed",
        message,
        stderrTail: "",
      });
      this.emit({ type: "turn_complete", stopReason: "error" });
      throw new SessionError("prompt_failed", message);
    }
  }

  async cancel(): Promise<void> {
    if (this.closed) return;
    this.cancelled = true;
    this.manager.cancelPermissionsFor(this.sessionId);
    try {
      if (this.running) {
        await this.conn.context.notify(acp.methods.agent.session.cancel, {
          sessionId: this.sessionId,
        });
      }
    } catch {
      // Connection may have died; the exit handler will finish the turn.
    }
  }

  handleExit(
    code: number | null,
    signal: NodeJS.Signals | null,
    stderrTail: string,
  ): void {
    if (this.closed || this.crashed) return;
    this.crashed = true;
    const wasRunning = this.running;
    this.running = false;
    this.promptActive = false;
    this.manager.cancelPermissionsFor(this.sessionId);
    this.manager.cleanupSession(this.sessionId);
    const message = `Agent process exited unexpectedly (${signal ?? `code ${code ?? "unknown"}`})`;
    this.emit({
      type: "session_error",
      code: "process_exited",
      message,
      stderrTail,
    });
    if (wasRunning) {
      this.emit({ type: "turn_complete", stopReason: "error" });
    }
  }

  recordPermissionRequested(dto: PermissionRequestDto): void {
    this.emit({
      type: "permission_request",
      permissionId: dto.permissionId,
      toolCall: dto.toolCall,
      options: dto.options,
    });
  }

  recordPermissionResolved(
    permissionId: string,
    optionId: string | null,
  ): void {
    this.emit({
      type: "permission_resolved",
      permissionId,
      optionId,
      outcome: optionId === null ? "cancelled" : "selected",
    });
  }

  async close(): Promise<void> {
    if (this.closed) return;
    this.closed = true;
    this.manager.cancelPermissionsFor(this.sessionId);
    await this.conn.close();
  }
}

function contentText(content: unknown): string {
  if (!content || typeof content !== "object") return "";
  const block = content as Record<string, unknown>;
  if (block.type === "text" && typeof block.text === "string")
    return block.text;
  if (block.type === "image") return "[image]";
  if (block.type === "audio") return "[audio]";
  if (block.type === "resource_link") {
    const name = typeof block.name === "string" ? block.name : "file";
    return `[file: ${name}]`;
  }
  return "";
}

function modelFromOptions(options: ConfigOption[]): string | null {
  const model =
    options.find((option) => option.category === "model") ??
    options.find((option) => option.id === "model");
  if (model?.type !== "select") return null;
  return typeof model.currentValue === "string" ? model.currentValue : null;
}

export class SessionManager {
  private sessions = new Map<string, AgentSession>();
  private pendingPermissions = new Map<string, PendingPermission>();
  private nextPermission = 1;
  private hooks: SessionHooks;
  private guidanceText: string;
  private cleanups = new Map<string, () => void>();

  constructor(hooks: SessionHooks, guidancePath?: string) {
    this.hooks = hooks;
    this.guidanceText = loadGuidance(guidancePath);
  }

  setGuidancePath(path?: string): void {
    this.guidanceText = loadGuidance(path);
  }

  registerCleanup(sessionId: string, cleanup: () => void): void {
    this.cleanups.set(sessionId, cleanup);
  }

  cleanupSession(sessionId: string): void {
    const cleanup = this.cleanups.get(sessionId);
    if (cleanup) {
      this.cleanups.delete(sessionId);
      try {
        cleanup();
      } catch {
        // best effort
      }
    }
  }

  session(sessionId: string): AgentSession | undefined {
    return this.sessions.get(sessionId);
  }

  activeSessionIds(): string[] {
    return [...this.sessions.keys()];
  }

  private createPermissionRequest(
    holder: { session?: AgentSession },
    params: acp.RequestPermissionRequest,
  ): Promise<acp.RequestPermissionResponse> {
    const session = holder.session;
    if (!session || session.closed) {
      return Promise.resolve({ outcome: { outcome: "cancelled" } });
    }
    const permissionId = `perm-${this.nextPermission++}`;
    const options = (params.options ?? []).map((option) => ({
      optionId: option.optionId,
      name: option.name,
      kind: option.kind,
    }));
    const toolCall = params.toolCall ?? ({} as acp.ToolCallUpdate);
    const dto: PermissionRequestDto = {
      permissionId,
      sessionId: session.sessionId,
      toolCall: {
        toolCallId: String(toolCall.toolCallId ?? ""),
        title:
          typeof toolCall.title === "string" ? toolCall.title : "Tool call",
        kind: typeof toolCall.kind === "string" ? toolCall.kind : null,
        status: typeof toolCall.status === "string" ? toolCall.status : null,
        rawInput: redactUnknown(toolCall.rawInput ?? null),
      },
      options,
    };
    return new Promise<acp.RequestPermissionResponse>((resolvePromise) => {
      this.pendingPermissions.set(permissionId, {
        permissionId,
        sessionId: session.sessionId,
        optionIds: new Set(options.map((option) => option.optionId)),
        resolve: resolvePromise,
        dto,
      });
      session.recordPermissionRequested(dto);
    });
  }

  respondPermission(
    permissionId: string,
    optionId: string | null,
  ): { responded: boolean; outcome: string } {
    const pending = this.pendingPermissions.get(permissionId);
    if (!pending) {
      throw new SessionError(
        "unknown_permission",
        `Unknown permission request: ${permissionId}`,
      );
    }
    if (optionId !== null && !pending.optionIds.has(optionId)) {
      throw new SessionError(
        "invalid_option",
        `Option ${optionId} was not offered for ${permissionId}`,
      );
    }
    this.pendingPermissions.delete(permissionId);
    const session = this.sessions.get(pending.sessionId);
    session?.recordPermissionResolved(permissionId, optionId);
    if (optionId === null) {
      pending.resolve({ outcome: { outcome: "cancelled" } });
      return { responded: true, outcome: "cancelled" };
    }
    pending.resolve({ outcome: { outcome: "selected", optionId } });
    return { responded: true, outcome: "selected" };
  }

  cancelPermissionsFor(sessionId: string): void {
    for (const [id, pending] of [...this.pendingPermissions.entries()]) {
      if (pending.sessionId !== sessionId) continue;
      this.pendingPermissions.delete(id);
      pending.resolve({ outcome: { outcome: "cancelled" } });
      const session = this.sessions.get(sessionId);
      session?.recordPermissionResolved(id, null);
    }
  }

  async open(params: OpenParams): Promise<OpenResult> {
    const cwd = params.cwd;
    const holder: { session?: AgentSession } = {};
    const conn = await AcpConnection.open(params.plan, {
      cwd,
      timeoutMs: params.timeoutMs ?? 15_000,
      onNotification: (update) => {
        holder.session?.handleUpdate(update);
      },
      onPermissionRequest: (request) =>
        this.createPermissionRequest(holder, request),
      onExit: (code, signal, stderrTail) => {
        holder.session?.handleExit(code, signal, stderrTail);
      },
    });
    let session: AgentSession | null = null;
    try {
      const ctx: ClientContext = conn.context;
      const init = await withTimeout(
        ctx.request(acp.methods.agent.initialize, {
          protocolVersion: acp.PROTOCOL_VERSION,
          clientCapabilities: {
            session: { configOptions: { boolean: {} }, compaction: {} },
          },
          clientInfo: { name: APP_NAME, version: APP_VERSION },
        }),
        15_000,
        "ACP initialize",
      );
      const capabilities = (init.agentCapabilities ?? {}) as unknown as Record<
        string,
        unknown
      >;
      const authCapabilities = (capabilities.auth ?? {}) as Record<
        string,
        unknown
      >;
      if (authCapabilities.status) {
        try {
          const status = await withTimeout(
            ctx.request(acp.methods.agent.auth.status, {}),
            10_000,
            "auth/status",
          );
          if (status.state === "unauthenticated") {
            throw new AuthRequiredError(
              "This harness is signed out. Sign in from Agents, then try again.",
            );
          }
        } catch (error) {
          if (error instanceof AuthRequiredError) throw error;
          // Missing/unsupported auth status is fine; session/new is the final arbiter.
        }
      }
      const sessionCapabilities = (capabilities.sessionCapabilities ??
        {}) as Record<string, unknown>;
      const supportsLoad = capabilities.loadSession === true;
      const systemPromptSupported =
        sessionCapabilities.systemPrompt !== undefined &&
        sessionCapabilities.systemPrompt !== null;
      const guidanceDeliveredNatively =
        systemPromptSupported && this.guidanceText.trim().length > 0;
      const currentGuidanceFingerprint = guidanceFingerprint(this.guidanceText);
      const systemPromptRequest = guidanceDeliveredNatively
        ? {
            systemPrompt: {
              mode: "append",
              content: [{ type: "text", text: this.guidanceText }],
            },
          }
        : {};
      const promptCapabilitiesRaw = (capabilities.promptCapabilities ??
        {}) as Record<string, unknown>;
      const promptCapabilities: PromptCapabilities = {
        image: promptCapabilitiesRaw.image === true,
        audio: promptCapabilitiesRaw.audio === true,
        embeddedContext: promptCapabilitiesRaw.embeddedContext === true,
      };

      let resumed = false;
      let sessionId: string | null = null;
      let rawResponse: unknown = null;
      if (params.resumeSessionId) {
        if (supportsLoad) {
          try {
            rawResponse = await withTimeout(
              ctx.request(acp.methods.agent.session.load, {
                sessionId: params.resumeSessionId,
                cwd,
                mcpServers: [],
                ...systemPromptRequest,
              }),
              20_000,
              "session/load",
            );
            sessionId = params.resumeSessionId;
            resumed = true;
          } catch (error) {
            const message =
              error instanceof Error ? error.message : String(error);
            if (/auth/i.test(message)) throw new AuthRequiredError(message);
            // Fall through to a fresh session when the agent cannot load it.
          }
        }
      }
      if (!sessionId) {
        if (sessionCapabilities.options) {
          // options only previews config; a real session still needs session/new.
        }
        try {
          rawResponse = await withTimeout(
            ctx.request(acp.methods.agent.session.new, {
              cwd,
              mcpServers: [],
              ...systemPromptRequest,
            }),
            20_000,
            "session/new",
          );
        } catch (error) {
          const message =
            error instanceof Error ? error.message : String(error);
          if (/auth|login|sign in|credential/i.test(message)) {
            throw new AuthRequiredError(message);
          }
          throw new AgentProcessError(
            "session_open_failed",
            message,
            conn.stderr,
          );
        }
        const record = rawResponse as Record<string, unknown>;
        sessionId =
          typeof record.sessionId === "string" ? record.sessionId : null;
        if (!sessionId) {
          throw new AgentProcessError(
            "session_open_failed",
            "Agent returned no sessionId",
          );
        }
      }
      const configOptions = normalizeCatalogResponse(rawResponse);
      const model = modelFromOptions(configOptions);
      const previousMeta = readAgentMeta(cwd);
      const matchingMeta =
        resumed && previousMeta && previousMeta.sessionId === sessionId
          ? previousMeta
          : null;
      session = new AgentSession({
        sessionId,
        harness: params.harness,
        projectDir: cwd,
        conn,
        configOptions,
        capabilities: promptCapabilities,
        hooks: this.hooks,
        manager: this,
        model,
        displayCommand: params.plan.displayCommand,
        systemGuidance: this.guidanceText,
        systemPromptNative: systemPromptSupported,
        guidanceSent: guidanceDeliveredNatively
          ? true
          : (matchingMeta?.guidanceSent ?? false),
        guidanceFingerprint: guidanceDeliveredNatively
          ? currentGuidanceFingerprint
          : (matchingMeta?.guidanceFingerprint ?? null),
        contextFingerprint: matchingMeta?.contextFingerprint ?? null,
        contextSnapshot: matchingMeta?.contextSnapshot ?? null,
      });
      holder.session = session;
      this.sessions.set(sessionId, session);
      session.persistMeta();

      if (params.configOptions) {
        for (const [configId, value] of Object.entries(params.configOptions)) {
          const option = session.configOptions.find(
            (entry) => entry.id === configId,
          );
          if (option && option.currentValue === value) continue;
          try {
            await session.setConfigOption(configId, value, false);
          } catch (error) {
            throw new SessionError(
              "config_option_rejected",
              `${configId}: ${error instanceof Error ? error.message : String(error)}`,
            );
          }
        }
        session.persistMeta();
      }
      const opened = session;
      return {
        sessionId: opened.sessionId,
        harness: opened.harness,
        model: modelFromOptions(opened.configOptions),
        configOptions: opened.configOptions,
        capabilities: promptCapabilities,
        resumed,
        displayCommand: opened.displayCommand,
        systemPromptMode: systemPromptSupported ? "native" : "first_message",
      };
    } catch (error) {
      if (session) {
        this.sessions.delete(session.sessionId);
      }
      await conn.close();
      if (error instanceof AuthRequiredError) throw error;
      if (error instanceof SessionError) throw error;
      if (error instanceof AgentProcessError) throw error;
      throw new AgentProcessError(
        "session_open_failed",
        error instanceof Error ? error.message : String(error),
        "",
      );
    }
  }

  async setModel(sessionId: string, model: string): Promise<ConfigOption[]> {
    const session = this.requireSession(sessionId);
    return session.setModel(model);
  }

  async setConfigOption(
    sessionId: string,
    configId: string,
    value: string | boolean,
  ): Promise<ConfigOption[]> {
    const session = this.requireSession(sessionId);
    return session.setConfigOption(configId, value);
  }

  async prompt(
    sessionId: string,
    text: string,
    attachments: AttachmentRequest[],
    context?: unknown,
  ): Promise<{ stopReason: string }> {
    const session = this.requireSession(sessionId);
    return session.prompt(text, attachments, this.guidanceText, context);
  }

  async cancel(sessionId: string): Promise<void> {
    const session = this.requireSession(sessionId);
    await session.cancel();
  }

  async closeSession(sessionId: string): Promise<void> {
    const session = this.sessions.get(sessionId);
    if (!session) return;
    this.sessions.delete(sessionId);
    await session.close();
    this.cleanupSession(sessionId);
  }

  async closeAll(): Promise<void> {
    for (const sessionId of [...this.sessions.keys()]) {
      await this.closeSession(sessionId);
    }
    for (const sessionId of [...this.cleanups.keys()]) {
      this.cleanupSession(sessionId);
    }
  }

  restore(projectDir: string): RestoreResult {
    const meta = readAgentMeta(projectDir);
    if (!meta) {
      return {
        exists: false,
        harness: null,
        model: null,
        sessionId: null,
        updatedAt: null,
        events: [],
      };
    }
    return {
      exists: true,
      harness: meta.harness,
      model: meta.model,
      sessionId: meta.sessionId,
      updatedAt: meta.updatedAt,
      events: readTranscript(projectDir, meta.sessionId),
    };
  }

  async dispose(): Promise<void> {
    for (const session of [...this.sessions.values()]) {
      await session.close().catch(() => {});
    }
    this.sessions.clear();
    for (const pending of this.pendingPermissions.values()) {
      pending.resolve({ outcome: { outcome: "cancelled" } });
    }
    this.pendingPermissions.clear();
    for (const sessionId of [...this.cleanups.keys()]) {
      this.cleanupSession(sessionId);
    }
  }

  private requireSession(sessionId: string): AgentSession {
    const session = this.sessions.get(sessionId);
    if (!session)
      throw new SessionError(
        "unknown_session",
        `Unknown session: ${sessionId}`,
      );
    return session;
  }
}
