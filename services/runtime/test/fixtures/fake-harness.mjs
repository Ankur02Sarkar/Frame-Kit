#!/usr/bin/env node
// Configurable deterministic ACP harness used by agent-host tests.
// Version probing: `fake-harness --version` prints FAKE_HARNESS_VERSION.
// Modes are controlled through environment variables set by the test wrapper executable.

import { spawnSync } from "node:child_process";
import {
  appendFileSync,
  existsSync,
  readFileSync,
  writeFileSync,
} from "node:fs";
import { join } from "node:path";
import readline from "node:readline";

const argv = process.argv.slice(2);
if (argv.includes("--version") || argv.includes("-version")) {
  process.stdout.write(`${process.env.FAKE_HARNESS_VERSION ?? "2.6.7"}\n`);
  process.exit(0);
}

const version = process.env.FAKE_HARNESS_VERSION ?? "2.6.7";
const authFile = process.env.FAKE_AUTH_STATE_FILE ?? "";
const layout = process.env.FAKE_MODEL_LAYOUT ?? "flat";
const modelId = process.env.FAKE_MODEL_ID ?? "model";

function authState() {
  if (authFile && existsSync(authFile)) {
    const text = readFileSync(authFile, "utf8").trim();
    if (text) return text;
  }
  return process.env.FAKE_AUTH_STATE ?? "authenticated";
}

const MODELS = [
  { value: "model-fast", name: "Fake Fast", description: "Fast model" },
  { value: "model-pro", name: "Fake Pro", description: "Capable model" },
];

function thoughtOptions(model) {
  return model === "model-pro"
    ? [
        { value: "medium", name: "Medium" },
        { value: "high", name: "High" },
      ]
    : [
        { value: "low", name: "Low" },
        { value: "medium", name: "Medium" },
      ];
}

function configOptions(session) {
  const thoughts = thoughtOptions(session.model);
  if (!thoughts.some((option) => option.value === session.thought)) {
    session.thought = thoughts[0].value;
  }
  const modelOptions =
    layout === "grouped"
      ? [
          {
            group: "team-a",
            name: "Team A",
            options: [
              {
                value: "model-fast",
                name: "Fake Fast",
                description: "dup first",
              },
              { value: "model-pro", name: "Fake Pro" },
            ],
          },
          {
            group: "team-b",
            name: "Team B",
            options: [
              { value: "model-fast", name: "Duplicate Fast" },
              { value: "model-max", name: "Fake Max" },
            ],
          },
        ]
      : MODELS;
  return [
    {
      id: "mode",
      name: "Session Mode",
      category: "mode",
      type: "select",
      currentValue: session.mode,
      options:
        layout === "legacy"
          ? [
              { value: "ask", name: "Ask" },
              { value: "code", name: "Code" },
            ]
          : [
              { value: "plan", name: "Plan" },
              { value: "build", name: "Build" },
            ],
    },
    {
      id: modelId,
      name: "Model",
      category: "model",
      type: "select",
      currentValue: session.model,
      options: modelOptions,
    },
    {
      id: "thought_level",
      name: "Thinking",
      category: "thought_level",
      type: "select",
      currentValue: session.thought,
      options: thoughts,
    },
    ...(process.env.FAKE_BOOLEAN_OPTION === "1"
      ? [
          {
            id: "fast_mode",
            name: "Fast mode",
            category: "speed",
            type: "boolean",
            currentValue: false,
          },
        ]
      : []),
  ];
}

function defaultSession() {
  return {
    model: "model-fast",
    thought: "low",
    mode: layout === "legacy" ? "ask" : "build",
    systemPrompt: null,
    cwd: "",
  };
}

function recordReceived(entry) {
  const file = process.env.FAKE_RECEIVED_FILE;
  if (!file) return;
  try {
    appendFileSync(file, `${JSON.stringify(entry)}\n`);
  } catch {
    // recording is best-effort for tests
  }
}

function send(message) {
  process.stdout.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);
}
function respond(id, result) {
  send({ id, result });
}
function fail(id, code, message) {
  send({ id, error: { code, message } });
}
function sendUpdate(sessionId, update) {
  send({ method: "session/update", params: { sessionId, update } });
}

let nextPermissionId = 9000;
const pendingPermissions = new Map();
let activePrompt = null;
let nextSession = 1;

function nextSessionId() {
  if (process.env.FAKE_SESSION_ID) return process.env.FAKE_SESSION_ID;
  if (process.env.FAKE_UNIQUE_SESSIONS === "1") {
    return `sess_${process.pid}_${nextSession++}`;
  }
  return `sess_${nextSession++}`;
}

function requestPermission(sessionId, _session, signal) {
  const id = nextPermissionId++;
  const params = {
    sessionId,
    toolCall: {
      toolCallId: "call_1",
      title: "Edit index.html",
      kind: "edit",
      status: "pending",
      rawInput: {
        file: "index.html",
        change: "Set headline",
        secret: "ghp_fakeSecretToken1234567890",
      },
    },
    options: [
      { optionId: "allow-once", name: "Allow once", kind: "allow_once" },
      { optionId: "allow-always", name: "Always allow", kind: "allow_always" },
      { optionId: "reject-once", name: "Reject", kind: "reject_once" },
    ],
  };
  return new Promise((resolve) => {
    const timer = setTimeout(
      () => {
        pendingPermissions.delete(id);
        resolve({ outcome: { outcome: "cancelled" } });
      },
      60 * 60 * 1000,
    );
    timer.unref?.();
    pendingPermissions.set(id, (result) => {
      clearTimeout(timer);
      resolve(result);
    });
    signal.onCancel = () => {
      const resolvePending = pendingPermissions.get(id);
      if (resolvePending) {
        pendingPermissions.delete(id);
        resolvePending({ outcome: { outcome: "cancelled" } });
      }
    };
    send({ id, method: "session/request_permission", params });
  });
}

async function handlePrompt(id, params) {
  const sessionId = params.sessionId;
  const session = sessions.get(sessionId);
  if (!session) {
    fail(id, -32002, "Unknown session");
    return;
  }
  const blocks = Array.isArray(params.prompt) ? params.prompt : [];
  const textBlocks = blocks.filter((block) => block.type === "text");
  const guidance = textBlocks.some(
    (block) =>
      typeof block.text === "string" &&
      block.text.includes("<framekit_instructions>"),
  );
  const userText = textBlocks
    .filter(
      (block) =>
        !(
          typeof block.text === "string" &&
          (block.text.includes("<framekit_instructions>") ||
            block.text.includes("<framekit_reply_rules>"))
        ),
    )
    .map((block) => block.text)
    .join(" ");
  const attachmentCount = blocks.filter(
    (block) => block.type === "image" || block.type === "resource_link",
  ).length;
  const signal = { cancelled: false, onCancel: null };
  activePrompt = { id, sessionId, signal };
  const finish = (stopReason) => {
    if (activePrompt?.id === id) activePrompt = null;
    respond(id, { stopReason });
  };

  recordReceived({
    method: "prompt",
    sessionId,
    prompt: blocks,
    systemPrompt: session.systemPrompt,
    mode: session.mode,
  });

  if (userText.includes("[compact]")) {
    sendUpdate(sessionId, {
      sessionUpdate: "compaction_update",
      compactionId: "cmp-1",
      status: "completed",
      summary: "Earlier turns summarized",
    });
    sendUpdate(sessionId, {
      sessionUpdate: "agent_message_chunk",
      content: { type: "text", text: "Context compacted." },
    });
    finish("end_turn");
    return;
  }

  if (userText.includes("[crash]")) {
    sendUpdate(sessionId, {
      sessionUpdate: "agent_message_chunk",
      content: { type: "text", text: "About to crash" },
    });
    process.stderr.write(
      "fake harness crashed token=sk-secret1234567890 email test@example.com\n",
    );
    setTimeout(() => process.exit(7), 10);
    return;
  }

  if (userText.includes("[skill-loop]")) {
    const run = spawnSync(
      "framekit",
      ["skill", "get", "framekit/hyperframes"],
      {
        cwd: session.cwd,
        env: process.env,
        encoding: "utf8",
      },
    );
    const skillOutput = `${run.stdout ?? ""}\n${run.stderr ?? ""}`;
    sendUpdate(sessionId, {
      sessionUpdate: "tool_call",
      toolCallId: "call_skill",
      title: "Read HyperFrames skill",
      kind: "read",
      status: "completed",
      rawInput: { command: "framekit skill get framekit/hyperframes" },
      rawOutput: {
        exitCode: run.status,
        hasCliNote: skillOutput.includes("Framekit CLI (offline)"),
      },
    });
    try {
      const indexPath = join(session.cwd, "index.html");
      const html = readFileSync(indexPath, "utf8");
      writeFileSync(indexPath, `${html}\n<!-- framekit-skill-loop -->\n`);
    } catch {
      // fixture project may not have index.html in some tests
    }
    sendUpdate(sessionId, {
      sessionUpdate: "agent_message_chunk",
      content: {
        type: "text",
        text: `Skill loop ran: exit=${run.status} note=${skillOutput.includes("Framekit CLI (offline)")}`,
      },
    });
    finish("end_turn");
    return;
  }

  sendUpdate(sessionId, {
    sessionUpdate: "plan",
    entries: [
      { content: "Read project files", priority: "high", status: "completed" },
      { content: "Edit composition", priority: "high", status: "in_progress" },
    ],
  });

  if (userText.includes("[slow]")) {
    sendUpdate(sessionId, {
      sessionUpdate: "agent_message_chunk",
      content: { type: "text", text: "Working slowly" },
    });
    const timer = setInterval(() => {
      if (signal.cancelled) {
        clearInterval(timer);
        return;
      }
      sendUpdate(sessionId, {
        sessionUpdate: "agent_message_chunk",
        content: { type: "text", text: "." },
      });
    }, 80);
    timer.unref?.();
    signal.onCancel = () => {
      clearInterval(timer);
      finish("cancelled");
    };
    return;
  }

  sendUpdate(sessionId, {
    sessionUpdate: "agent_message_chunk",
    content: {
      type: "text",
      text: `Working on: ${userText}${guidance ? " guidance=yes" : " guidance=no"}${
        attachmentCount > 0 ? ` attachments=${attachmentCount}` : ""
      }`,
    },
  });
  sendUpdate(sessionId, {
    sessionUpdate: "agent_thought_chunk",
    content: { type: "text", text: "Checking the composition contract." },
  });
  sendUpdate(sessionId, {
    sessionUpdate: "tool_call",
    toolCallId: "call_1",
    title: "Edit index.html",
    kind: "edit",
    status: "pending",
    rawInput: { path: "index.html", change: "Set headline" },
  });

  const permission = await requestPermission(sessionId, session, signal);
  if (signal.cancelled) {
    finish("cancelled");
    return;
  }
  const outcome = permission.outcome;
  const allowed =
    outcome.outcome === "selected" &&
    (outcome.optionId === "allow-once" || outcome.optionId === "allow-always");
  if (!allowed) {
    sendUpdate(sessionId, {
      sessionUpdate: "tool_call_update",
      toolCallId: "call_1",
      status: "failed",
      rawOutput: { error: "Permission rejected by user" },
    });
    sendUpdate(sessionId, {
      sessionUpdate: "agent_message_chunk",
      content: {
        type: "text",
        text: "Permission was declined; no files changed.",
      },
    });
    finish("end_turn");
    return;
  }
  sendUpdate(sessionId, {
    sessionUpdate: "tool_call_update",
    toolCallId: "call_1",
    status: "completed",
    rawOutput: { ok: true },
  });
  sendUpdate(sessionId, {
    sessionUpdate: "agent_message_chunk",
    content: {
      type: "text",
      text: " Updated the headline and validated the composition.",
    },
  });
  sendUpdate(sessionId, {
    sessionUpdate: "usage_update",
    used: 120,
    size: 128000,
  });
  finish("end_turn");
}

function applyConfig(session, configId, value) {
  if (configId === modelId) {
    const modelValue = typeof value === "string" ? value : "";
    const valid =
      MODELS.some((option) => option.value === modelValue) ||
      (layout === "grouped" && modelValue === "model-max");
    if (!valid) return false;
    session.model = modelValue;
    const thoughts = thoughtOptions(
      modelValue === "model-max" ? "model-fast" : modelValue,
    );
    session.thought = thoughts[0].value;
    return true;
  }
  if (configId === "thought_level") {
    if (typeof value !== "string") return false;
    const options = thoughtOptions(session.model);
    if (!options.some((option) => option.value === value)) return false;
    session.thought = value;
    return true;
  }
  if (configId === "mode") {
    const allowed = layout === "legacy" ? ["ask", "code"] : ["plan", "build"];
    if (!allowed.includes(value)) return false;
    if (process.env.FAKE_REJECT_MODE === value) return false;
    session.mode = value;
    return true;
  }
  if (configId === "fast_mode") {
    return typeof value === "boolean";
  }
  return false;
}

const sessions = new Map();

const rl = readline.createInterface({
  input: process.stdin,
  crlfDelay: Infinity,
});
rl.on("line", (line) => {
  const trimmed = line.trim();
  if (!trimmed) return;
  let message;
  try {
    message = JSON.parse(trimmed);
  } catch {
    return;
  }
  if (message.method === undefined && message.id !== undefined) {
    const resolve = pendingPermissions.get(message.id);
    if (resolve) {
      pendingPermissions.delete(message.id);
      resolve(message.result ?? { outcome: { outcome: "cancelled" } });
    }
    return;
  }
  const { id, method, params = {} } = message;
  switch (method) {
    case "initialize": {
      const agentCapabilities = {
        loadSession: process.env.FAKE_NO_LOAD !== "1",
        sessionCapabilities: {
          ...(process.env.FAKE_NO_OPTIONS === "1" ? {} : { options: {} }),
          ...(process.env.FAKE_SYSTEM_PROMPT === "1"
            ? { systemPrompt: {} }
            : {}),
        },
        auth:
          process.env.FAKE_NO_AUTH_STATUS === "1"
            ? {}
            : { status: {}, logout: {} },
        promptCapabilities: {
          image: process.env.FAKE_IMAGE_CAP === "1",
          audio: false,
          embeddedContext: false,
        },
      };
      const authMethods =
        process.env.FAKE_TERMINAL_AUTH === "1"
          ? [
              {
                id: "fake-terminal",
                name: "Terminal sign in",
                description: "Signs in through the terminal",
                type: "terminal",
                args: ["--login"],
                env: { FAKE_TERMINAL: "1" },
              },
            ]
          : [];
      respond(id, {
        protocolVersion: 1,
        agentCapabilities,
        agentInfo: {
          name: process.env.FAKE_HARNESS_NAME ?? "fake-harness",
          version,
        },
        authMethods,
      });
      break;
    }
    case "auth/status": {
      if (process.env.FAKE_NO_AUTH_STATUS === "1") {
        fail(id, -32601, "Method not found");
        break;
      }
      const state = authState();
      respond(id, {
        state,
        accounts:
          state === "authenticated"
            ? [
                {
                  label: "Fake Account",
                  active: true,
                  email: "fake@example.invalid",
                },
              ]
            : [],
      });
      break;
    }
    case "logout": {
      if (authFile) writeFileSync(authFile, "unauthenticated");
      respond(id, {});
      break;
    }
    case "session/options": {
      if (process.env.FAKE_NO_OPTIONS === "1") {
        fail(id, -32601, "Method not found");
        break;
      }
      if (layout === "legacy") {
        respond(id, { configOptions: [] });
        break;
      }
      respond(id, { configOptions: configOptions(defaultSession()) });
      break;
    }
    case "session/new": {
      if (process.env.FAKE_NEW_ERROR) {
        fail(id, -32000, process.env.FAKE_NEW_ERROR);
        break;
      }
      const sessionId = nextSessionId();
      const session = defaultSession();
      session.systemPrompt = params.systemPrompt ?? null;
      session.cwd = typeof params.cwd === "string" ? params.cwd : "";
      sessions.set(sessionId, session);
      recordReceived({
        method: "session/new",
        sessionId,
        systemPrompt: params.systemPrompt ?? null,
      });
      if (layout === "legacy") {
        respond(id, {
          sessionId,
          models: {
            currentModelId: "legacy-1",
            availableModels: [
              {
                modelId: "legacy-1",
                name: "Legacy One",
                description: "Old shape",
              },
              { modelId: "legacy-2", name: "Legacy Two" },
            ],
          },
          modes: {
            currentModeId: "ask",
            availableModes: [
              { id: "ask", name: "Ask" },
              { id: "code", name: "Code" },
            ],
          },
        });
      } else {
        respond(id, { sessionId, configOptions: configOptions(session) });
      }
      break;
    }
    case "session/load":
    case "session/resume": {
      if (process.env.FAKE_LOAD_ERROR) {
        fail(id, -32000, process.env.FAKE_LOAD_ERROR);
        break;
      }
      if (process.env.FAKE_NO_LOAD === "1") {
        fail(id, -32601, "Loading sessions is not supported");
        break;
      }
      const sessionId = params.sessionId ?? nextSessionId();
      const session = defaultSession();
      session.systemPrompt = params.systemPrompt ?? null;
      session.cwd = typeof params.cwd === "string" ? params.cwd : "";
      sessions.set(sessionId, session);
      recordReceived({
        method,
        sessionId,
        systemPrompt: params.systemPrompt ?? null,
      });
      respond(id, { configOptions: configOptions(session) });
      break;
    }
    case "session/set_config_option": {
      const session = sessions.get(params.sessionId);
      if (!session) {
        fail(id, -32002, "Unknown session");
        break;
      }
      if (!applyConfig(session, params.configId, params.value)) {
        fail(id, -32602, `Unsupported config option value: ${params.configId}`);
        break;
      }
      respond(id, { configOptions: configOptions(session) });
      break;
    }
    case "session/prompt":
      handlePrompt(id, params).catch((error) =>
        fail(id, -32603, String(error)),
      );
      break;
    case "session/cancel": {
      if (activePrompt && activePrompt.sessionId === params.sessionId) {
        activePrompt.signal.cancelled = true;
        activePrompt.signal.onCancel?.();
      }
      break;
    }
    default:
      fail(id, -32601, `Method not found: ${method}`);
  }
});
rl.on("close", () => process.exit(0));
