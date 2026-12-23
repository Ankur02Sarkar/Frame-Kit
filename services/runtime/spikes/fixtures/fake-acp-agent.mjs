#!/usr/bin/env node
// Minimal deterministic ACP (Agent Client Protocol) agent used by Phase 0 spikes/tests.
// Speaks newline-delimited JSON-RPC 2.0 over stdin/stdout. No dependencies.

import readline from "node:readline";

const MODE_OPTION = {
  id: "mode",
  name: "Session Mode",
  description: "Controls how the agent requests permission",
  category: "mode",
  type: "select",
  currentValue: "ask",
  options: [
    { value: "ask", name: "Ask", description: "Request permission before changes" },
    { value: "code", name: "Code", description: "Write and modify files" },
  ],
};

const MODEL_OPTION = {
  id: "model",
  name: "Model",
  category: "model",
  type: "select",
  currentValue: "model-fast",
  options: [
    { value: "model-fast", name: "Fake Fast", description: "Fast model" },
    { value: "model-pro", name: "Fake Pro", description: "Capable model" },
  ],
};

const THOUGHT_OPTIONS = {
  "model-fast": [
    { value: "low", name: "Low" },
    { value: "medium", name: "Medium" },
  ],
  "model-pro": [
    { value: "medium", name: "Medium" },
    { value: "high", name: "High" },
  ],
};

const sessions = new Map();
let nextRequestId = 1000;
const pendingClientRequests = new Map();
let pendingPrompt = null;

function send(message) {
  process.stdout.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);
}

function respond(id, result) {
  send({ id, result });
}

function fail(id, code, message) {
  send({ id, error: { code, message } });
}

function configOptions(session) {
  const thoughtOptions = THOUGHT_OPTIONS[session.model] ?? THOUGHT_OPTIONS["model-fast"];
  const allowed = new Set(thoughtOptions.map((option) => option.value));
  const currentThought = allowed.has(session.thought) ? session.thought : thoughtOptions[0].value;
  session.thought = currentThought;
  return [
    MODE_OPTION,
    {
      ...MODEL_OPTION,
      currentValue: session.model,
      options: MODEL_OPTION.options,
    },
    {
      id: "thought_level",
      name: "Thinking",
      category: "thought_level",
      type: "select",
      currentValue: currentThought,
      options: thoughtOptions,
    },
  ];
}

function sessionOptions() {
  const session = { model: "model-fast", thought: "medium", mode: "ask" };
  return { configOptions: configOptions(session) };
}

function applyConfigOption(session, configId, value) {
  if (configId === "model") {
    if (!MODEL_OPTION.options.some((option) => option.value === value)) {
      return false;
    }
    session.model = value;
    session.thought = THOUGHT_OPTIONS[value][0].value;
    return true;
  }
  if (configId === "thought_level") {
    const allowed = THOUGHT_OPTIONS[session.model].some((option) => option.value === value);
    if (!allowed) return false;
    session.thought = value;
    return true;
  }
  if (configId === "mode") {
    if (!MODE_OPTION.options.some((option) => option.value === value)) return false;
    session.mode = value;
    return true;
  }
  return false;
}

function sendUpdate(sessionId, update) {
  send({ method: "session/update", params: { sessionId, update } });
}

function requestPermission(sessionId, toolCallId) {
  const id = nextRequestId++;
  const params = {
    sessionId,
    toolCall: {
      toolCallId,
      title: "Edit index.html",
      kind: "edit",
      status: "pending",
      rawInput: { file: "index.html" },
    },
    options: [
      { optionId: "allow-once", name: "Allow once", kind: "allow_once" },
      { optionId: "allow-always", name: "Always allow", kind: "allow_always" },
      { optionId: "reject-once", name: "Reject", kind: "reject_once" },
    ],
  };
  return new Promise((resolve) => {
    pendingClientRequests.set(id, resolve);
    send({ id, method: "session/request_permission", params });
  });
}

async function handlePrompt(id, params) {
  const session = sessions.get(params.sessionId);
  if (!session) return fail(id, -32002, "Unknown session");
  const text = (params.prompt ?? [])
    .filter((block) => block.type === "text")
    .map((block) => block.text)
    .join(" ");
  pendingPrompt = { id, sessionId: params.sessionId, cancelled: false };

  sendUpdate(params.sessionId, {
    sessionUpdate: "plan",
    entries: [
      { content: "Read project files", priority: "high", status: "completed" },
      { content: "Edit composition", priority: "high", status: "in_progress" },
    ],
  });
  sendUpdate(params.sessionId, {
    sessionUpdate: "agent_message_chunk",
    content: { type: "text", text: `Working on: ${text}` },
  });
  sendUpdate(params.sessionId, {
    sessionUpdate: "agent_thought_chunk",
    content: { type: "text", text: "Checking the composition contract." },
  });
  const toolCallId = "call_1";
  sendUpdate(params.sessionId, {
    sessionUpdate: "tool_call",
    toolCallId,
    title: "Edit index.html",
    kind: "edit",
    status: "pending",
    rawInput: { path: "index.html", change: "Set headline" },
  });

  const permission = await requestPermission(params.sessionId, toolCallId);
  if (pendingPrompt?.cancelled || pendingPrompt?.id !== id) {
    pendingPrompt = null;
    return;
  }
  const allowed = permission?.outcome?.outcome === "selected" && String(permission.outcome.optionId).startsWith("allow");
  if (!allowed) {
    sendUpdate(params.sessionId, {
      sessionUpdate: "tool_call_update",
      toolCallId,
      status: "failed",
      rawOutput: { error: "Permission rejected by user" },
    });
    sendUpdate(params.sessionId, {
      sessionUpdate: "agent_message_chunk",
      content: { type: "text", text: "Permission was declined; no files changed." },
    });
    pendingPrompt = null;
    respond(id, { stopReason: "end_turn" });
    return;
  }

  sendUpdate(params.sessionId, {
    sessionUpdate: "tool_call_update",
    toolCallId,
    status: "completed",
    rawOutput: { ok: true },
  });
  sendUpdate(params.sessionId, {
    sessionUpdate: "agent_message_chunk",
    content: { type: "text", text: " Updated the headline and validated the composition." },
  });
  sendUpdate(params.sessionId, {
    sessionUpdate: "usage_update",
    used: 120,
    size: 128000,
  });
  pendingPrompt = null;
  respond(id, { stopReason: "end_turn" });
}

const rl = readline.createInterface({ input: process.stdin, crlfDelay: Infinity });

rl.on("line", (line) => {
  if (!line.trim()) return;
  let message;
  try {
    message = JSON.parse(line);
  } catch {
    return;
  }

  // Response to an agent-originated request (session/request_permission).
  if (message.method === undefined && message.id !== undefined) {
    const resolve = pendingClientRequests.get(message.id);
    if (resolve) {
      pendingClientRequests.delete(message.id);
      resolve(message.result ?? { outcome: { outcome: "cancelled" } });
    }
    return;
  }

  const { id, method, params = {} } = message;
  switch (method) {
    case "initialize":
      respond(id, {
        protocolVersion: 1,
        agentCapabilities: {
          loadSession: true,
          sessionCapabilities: { options: {} },
          auth: { logout: {}, status: {} },
        },
        agentInfo: { name: "fake-acp-agent", title: "Fake ACP Agent", version: "0.1.0" },
        authMethods: [],
      });
      break;
    case "auth/status":
      respond(id, {
        state: "authenticated",
        accounts: [{ label: "Fake Account", active: true, email: "fake@example.invalid" }],
      });
      break;
    case "session/options":
      respond(id, sessionOptions());
      break;
    case "session/new": {
      const sessionId = `sess_${sessions.size + 1}`;
      const session = { model: "model-fast", thought: "medium", mode: "ask" };
      for (const entry of params.configOptions ?? []) {
        applyConfigOption(session, entry.configId, entry.value);
      }
      sessions.set(sessionId, session);
      respond(id, { sessionId, configOptions: configOptions(session) });
      break;
    }
    case "session/set_config_option": {
      const session = sessions.get(params.sessionId);
      if (!session) {
        fail(id, -32002, "Unknown session");
        break;
      }
      if (!applyConfigOption(session, params.configId, params.value)) {
        fail(id, -32602, `Unsupported config option value: ${params.configId}`);
        break;
      }
      respond(id, { configOptions: configOptions(session) });
      break;
    }
    case "session/prompt":
      handlePrompt(id, params).catch((error) => fail(id, -32603, String(error)));
      break;
    case "session/load":
    case "session/resume": {
      const session = { model: "model-fast", thought: "medium", mode: "ask" };
      sessions.set(params.sessionId ?? "sess_loaded", session);
      respond(id, { configOptions: configOptions(session) });
      break;
    }
    case "session/cancel": {
      if (pendingPrompt) {
        const cancelled = pendingPrompt;
        pendingPrompt = null;
        // Resolve any pending client request so the prompt can unwind.
        for (const [requestId, resolve] of pendingClientRequests) {
          pendingClientRequests.delete(requestId);
          resolve({ outcome: { outcome: "cancelled" } });
        }
        respond(cancelled.id, { stopReason: "cancelled" });
      }
      break;
    }
    case "logout":
      respond(id, {});
      break;
    default:
      if (id !== undefined) fail(id, -32601, `Method not found: ${method}`);
  }
});
