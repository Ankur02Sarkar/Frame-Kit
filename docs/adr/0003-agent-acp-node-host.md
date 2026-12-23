# ADR 0003 — Coding agents connect through ACP in a Node `agent-host` sidecar

- **Status:** Accepted (Phase 0, 2026-12-23)

## Context

Framekit must connect the user's own coding-agent harness (OpenCode, Claude Code, Google Antigravity, Codex, later more), list the models available in that harness, let the user pick one, stream the agent's work into a native chat, and handle permission prompts — without ever storing or passing the user's credentials.

[OpenFilm](https://github.com/openfilm/openfilm) already proved the **Agent Client Protocol (ACP)** pattern: harnesses run as child processes speaking JSON-RPC over stdio; Cloudflare/OpenCode/Antigravity expose native ACP servers; Claude Code and Codex use official ACP adapters (`@agentclientprotocol/claude-agent-acp`, `@agentclientprotocol/codex-acp`); models are exposed via session `configOptions` (category `model`).

## Decision

1. Implement one **`agent-host` Node 24 TypeScript sidecar** using `@agentclientprotocol/sdk@2.16.0` (stable ACP v1). It owns harness detection, Terminal sign-in, auth status, model catalog probing, session lifecycle, streaming updates and permission bridging.
2. Start with four harness definitions: `opencode` (`opencode acp`), `claude` (Claude Code through the official `claude-agent-acp` adapter, `CLAUDE_CODE_EXECUTABLE`), `antigravity` (`agy acp`), `codex` (Codex through `codex-acp`, `CODEX_PATH`). Definitions are data-driven and version-gated so the ACP Registry can add more later.
3. Models come from live ACP `configOptions` (prefer `session/options` when advertised, else a short-lived quiet `session/new`), normalized (flat/grouped options flattened, duplicate values removed), cached with TTL/backoff. Changing a model calls `session/set_config_option` and replaces the full option list (dependent thought/mode/speed options).
4. Auth stays with the harness. Sign-in runs the harness's own command in the system Terminal (or ACP terminal auth method rules); Framekit stores only preferences. Never bundle harness binaries or read their credential stores.
5. Sidecars communicate with the Rune app over newline-delimited JSON-RPC 2.0 on stdio (`services/runtime/src/ipc.ts`); logs go to stderr/log files, never stdout protocol stream.
6. Start client capabilities minimal (no fs/terminal) so the agent uses its own tools with permissions surfaced as Allow once/Always/Deny cards. Persist normalized transcripts + ACP session ids per project.

## Evidence from Phase 0 spikes

- **Fake ACP agent** (`spikes/fixtures/fake-acp-agent.mjs`) + `spikes/acp-spike.mjs` (`@agentclientprotocol/sdk` `client({ name })`, `ndJsonStream`, `connectWith`) pass: initialize v1, capabilities, auth status, `session/options`, `session/new` configOptions, switch model `model-fast → model-pro` with dependent `thought_level` options, streaming message/thought/tool/plan/usage updates, permission request allow, cancel mid-permission (`stopReason: "cancelled"`). Stderr is clean after aligning fake update payloads with the v1 schema (`usage_update {used,size}`).
- **Real OpenCode probe** (`--real opencode`, no prompt): `opencode 2.6.7` responds to `opencode acp`; `agentInfo: { name: "OpenCode", version: "2.6.7" }`, `protocolVersion: 1`; `authStatus: null` (OpenCode did not advertise `auth/status`); `session/new` returned a `model` select option with **105 choices** (current `opencode-go/deepseek-v4.1-flash`, options across console-google/openai/opencode groups; grouped labels flattened in our normalization), plus `effort` and `mode` options. No stderr output.
- Local version observations: `claude 2.0.32` is below OpenFilm's tested `2.1.308`; `agy 1.4.10` is below tested `1.5.1` (ACP registry `1.6.2`, and local `agy --help` did not show `acp`); `codex` is not installed. These become `outdated`/`missing` UI states with official update guidance, not hard crashes.
- Adapter/packaging: official adapter npm packages or release binaries must be bundled in app resources; they are Apache-2.0. Harness binaries remain user installations (~200–330 MB each).

## Consequences

- First working harness on the dev machine is OpenCode 2.6.7; Claude/Antigravity require updating the user's CLIs before live smoke tests.
- Node 24 runtime + ACP adapters must ship with the app (ADR 0005); `agent-host` depends on Node, not Bun.
- Phase 3 adds the chat UI, permission cards, transcripts, full harness screen, Terminal launching and model cache UI on top of this sidecar.
