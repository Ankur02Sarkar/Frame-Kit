#!/usr/bin/env node
// Phase 0 ACP spike: drives a real ACP client from @agentclientprotocol/sdk against the
// deterministic fake agent fixture, plus an opt-in read-only probe of a local harness.
//
// Usage:
//   node spikes/acp-spike.mjs                 # fake agent end-to-end flow
//   node spikes/acp-spike.mjs --real opencode # also probe `opencode acp` (no prompt)

import { spawn } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { Readable, Writable } from "node:stream";
import { fileURLToPath } from "node:url";
import * as acp from "@agentclientprotocol/sdk";

const runtimeRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const fakeAgentPath = join(
  runtimeRoot,
  "spikes",
  "fixtures",
  "fake-acp-agent.mjs",
);
const realIndex = process.argv.indexOf("--real");
const realHarness = realIndex >= 0 ? process.argv[realIndex + 1] : null;

function flattenSelectOptions(options) {
  if (!Array.isArray(options)) return [];
  return options.flatMap((entry) => {
    if (
      entry &&
      typeof entry === "object" &&
      !("value" in entry) &&
      Array.isArray(entry.options)
    ) {
      return entry.options.map((option) => ({
        ...option,
        name: `${option.name} · ${entry.name}`,
      }));
    }
    return entry && typeof entry === "object" && "value" in entry
      ? [entry]
      : [];
  });
}

function summarizeConfigOptions(configOptions) {
  return (configOptions ?? []).map((option) => ({
    id: option.id,
    name: option.name,
    category: option.category ?? null,
    type: option.type,
    currentValue: option.currentValue,
    options:
      option.type === "select"
        ? flattenSelectOptions(option.options).map((choice) => ({
            value: choice.value,
            name: choice.name,
          }))
        : [],
  }));
}

function findModelOption(configOptions) {
  return (
    (configOptions ?? []).find((option) => option.category === "model") ??
    (configOptions ?? []).find((option) => option.id === "model")
  );
}

function spawnAgent(command, args) {
  const child = spawn(command, args, { stdio: ["pipe", "pipe", "pipe"] });
  let stderr = "";
  child.stderr.on("data", (chunk) => {
    stderr = `${stderr}${chunk}`.slice(-4000);
  });
  return { child, stderr: () => stderr };
}

async function runFlow({ command, args, cwd, runPrompt, real = false }) {
  const { child, stderr } = spawnAgent(command, args);
  const updates = [];
  const permissions = [];
  let permissionPolicy = "allow";
  let heldPermission;
  let permissionWaiters = [];
  const notifyPermission = () => {
    for (const resolve of permissionWaiters) resolve();
    permissionWaiters = [];
  };
  const waitForPermission = async (count) => {
    if (permissions.length >= count) return;
    await new Promise((resolve) => {
      permissionWaiters.push(resolve);
      setTimeout(resolve, 5000).unref();
    });
  };

  const app = acp
    .client({ name: "framekit-spike" })
    .onNotification(acp.methods.client.session.update, ({ params }) => {
      updates.push(params);
      if (params.update?.sessionUpdate === "config_option_update") {
        updates.lastConfigOptions = params.update.configOptions;
      }
    })
    .onRequest(acp.methods.client.session.requestPermission, ({ params }) => {
      permissions.push(params);
      notifyPermission();
      if (permissionPolicy === "allow") {
        return {
          outcome: {
            outcome: "selected",
            optionId:
              params.options.find((option) => option.kind === "allow_once")
                ?.optionId ?? params.options[0]?.optionId,
          },
        };
      }
      if (permissionPolicy === "deny") {
        return {
          outcome: {
            outcome: "selected",
            optionId:
              params.options.find((option) => option.kind === "reject_once")
                ?.optionId ?? params.options.at(-1)?.optionId,
          },
        };
      }
      return new Promise((resolve) => {
        heldPermission = resolve;
      });
    });

  try {
    const stream = acp.ndJsonStream(
      Writable.toWeb(child.stdin),
      Readable.toWeb(child.stdout),
    );
    const result = await app.connectWith(stream, async (ctx) => {
      const initialize = await ctx.request(acp.methods.agent.initialize, {
        protocolVersion: acp.PROTOCOL_VERSION,
        clientCapabilities: { session: { configOptions: { boolean: {} } } },
        clientInfo: { name: "framekit-spike", version: "0.0.1" },
      });

      let authStatus = null;
      if (initialize.agentCapabilities?.auth?.status) {
        try {
          authStatus = await ctx.request(acp.methods.agent.auth.status, {});
        } catch (error) {
          authStatus = {
            error: error instanceof Error ? error.message : String(error),
          };
        }
      }

      let preSessionOptions = null;
      if (initialize.agentCapabilities?.sessionCapabilities?.options) {
        try {
          preSessionOptions = await ctx.request(
            acp.methods.agent.session.options,
            { cwd },
          );
        } catch (error) {
          preSessionOptions = {
            error: error instanceof Error ? error.message : String(error),
          };
        }
      }

      const newSession = await ctx.request(acp.methods.agent.session.new, {
        cwd,
        mcpServers: [],
      });
      const sessionId = newSession.sessionId;
      const initialOptions = summarizeConfigOptions(
        newSession.configOptions ?? preSessionOptions?.configOptions,
      );
      const modelOption = findModelOption(newSession.configOptions);

      let afterModelSwitch = null;
      let switchedModel = null;
      if (modelOption && Array.isArray(modelOption.options) && !real) {
        const choices = flattenSelectOptions(modelOption.options);
        const target =
          choices.find((choice) => choice.value !== modelOption.currentValue) ??
          choices[0];
        if (target) {
          const switched = await ctx.request(
            acp.methods.agent.session.setConfigOption,
            {
              sessionId,
              configId: modelOption.id,
              value: target.value,
            },
          );
          switchedModel = target.value;
          afterModelSwitch = summarizeConfigOptions(switched.configOptions);
        }
      }

      let promptResult = null;
      let cancelResult = null;
      let greeting = "";
      if (runPrompt && !real) {
        permissionPolicy = "allow";
        const before = updates.length;
        const response = await ctx.request(acp.methods.agent.session.prompt, {
          sessionId,
          prompt: [{ type: "text", text: "Hi Framekit" }],
        });
        promptResult = response;
        greeting = updates
          .slice(before)
          .filter(
            (entry) => entry.update?.sessionUpdate === "agent_message_chunk",
          )
          .map((entry) => entry.update.content?.text ?? "")
          .join("");

        // Second turn: hold the permission request, cancel while it is pending.
        permissionPolicy = "hold";
        const permissionsBefore = permissions.length;
        const pending = ctx.request(acp.methods.agent.session.prompt, {
          sessionId,
          prompt: [{ type: "text", text: "Cancel me" }],
        });
        await waitForPermission(permissionsBefore + 1);
        await ctx.notify(acp.methods.agent.session.cancel, { sessionId });
        cancelResult = await pending;
        if (heldPermission) {
          heldPermission({ outcome: { outcome: "cancelled" } });
          heldPermission = undefined;
        }
      }

      return {
        protocolVersion: initialize.protocolVersion,
        agentInfo: initialize.agentInfo ?? null,
        authMethods: initialize.authMethods ?? [],
        agentCapabilities: initialize.agentCapabilities ?? null,
        authStatus,
        preSessionOptions: preSessionOptions
          ? summarizeConfigOptions(preSessionOptions.configOptions)
          : null,
        sessionId,
        initialOptions,
        switchedModel,
        afterModelSwitch,
        promptResult,
        cancelResult,
        greeting,
        updateKinds: [
          ...new Set(updates.map((entry) => entry.update?.sessionUpdate)),
        ],
        toolCalls: updates
          .filter(
            (entry) =>
              entry.update?.sessionUpdate === "tool_call" ||
              entry.update?.sessionUpdate === "tool_call_update",
          )
          .map((entry) => ({
            sessionUpdate: entry.update.sessionUpdate,
            toolCallId: entry.update.toolCallId,
            status: entry.update.status ?? null,
          })),
        permissionCount: permissions.length,
        permissionTitles: permissions.map(
          (params) => params.toolCall?.title ?? null,
        ),
        stderrTail: stderr().slice(-500),
      };
    });
    return result;
  } finally {
    try {
      child.stdin?.end();
    } catch {}
    try {
      child.kill("SIGTERM");
    } catch {}
    setTimeout(() => {
      try {
        child.kill("SIGKILL");
      } catch {}
    }, 500).unref();
  }
}

async function main() {
  const cwd = mkdtempSync(join(tmpdir(), "framekit-acp-spike-"));
  try {
    const fake = await runFlow({
      command: process.execPath,
      args: [fakeAgentPath],
      cwd,
      runPrompt: true,
    });
    const fakeChecks = {
      initialized: fake.protocolVersion === 1,
      optionsDiscovered: fake.initialOptions.some(
        (option) => option.category === "model" && option.options.length >= 2,
      ),
      modelSwitched:
        fake.switchedModel === "model-pro" &&
        fake.afterModelSwitch?.find(
          (option) => option.category === "thought_level",
        )?.options.length === 2,
      streamed:
        fake.updateKinds.includes("agent_message_chunk") &&
        fake.updateKinds.includes("agent_thought_chunk"),
      toolCalls:
        fake.updateKinds.includes("tool_call") &&
        fake.toolCalls.some((call) => call.status === "completed"),
      permissionHandled:
        fake.permissionCount >= 1 &&
        fake.greeting.includes("Updated the headline"),
      promptCompleted: fake.promptResult?.stopReason === "end_turn",
      cancelHandled: fake.cancelResult?.stopReason === "cancelled",
    };
    if (!Object.values(fakeChecks).every(Boolean)) {
      throw new Error(
        `fake ACP flow failed checks: ${JSON.stringify({ fakeChecks, fake }, null, 2)}`,
      );
    }

    let real = null;
    if (realHarness) {
      if (realHarness !== "opencode")
        throw new Error(`unsupported --real harness: ${realHarness}`);
      const probe = await runFlow({
        command: "opencode",
        args: ["acp"],
        cwd,
        runPrompt: false,
        real: true,
      });
      real = {
        harness: "opencode",
        protocolVersion: probe.protocolVersion,
        agentInfo: probe.agentInfo,
        authStatus: probe.authStatus,
        models:
          probe.initialOptions.find((option) => option.category === "model") ??
          null,
        otherOptions: probe.initialOptions
          .filter((option) => option.category !== "model")
          .map((option) => option.id),
        stderrTail: probe.stderrTail,
      };
    }

    console.log(
      JSON.stringify(
        {
          ok: true,
          fake: { checks: fakeChecks, ...fake },
          real,
        },
        null,
        2,
      ),
    );
  } finally {
    rmSync(cwd, { recursive: true, force: true });
  }
}

main().catch((error) => {
  console.error(
    `acp-spike: ${error instanceof Error ? (error.stack ?? error.message) : String(error)}`,
  );
  process.exit(1);
});
