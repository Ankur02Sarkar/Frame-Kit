# ADR 0009 — Agent harnesses over ACP with a Node host and native dock

- Status: Accepted
- Date: 2026-12-23
- Phase: 3 (`phase-3-agent`)

## Context

Phase 3 connects the user's own coding-agent harnesses (OpenCode, Claude Code, Google
Antigravity, Codex) to a project so the agent can edit HyperFrames files while the user watches
the video and timeline. The requirements were: never store or copy harness credentials, read
real model lists from each harness (including dependent mode/reasoning options), stream tool
calls and permission requests natively, survive crashes and restores, and stay data-driven so
more ACP harnesses and skills (Phase 4) can be added without rewriting the UI.

## Decision

### 1. `agent-host` is a separate Node 24 stdio sidecar

`services/runtime/src/agent-host.ts` speaks the same line-delimited JSON-RPC 2.0 framing as
`media-host` (`services/runtime/src/ipc.ts`). The Rune app owns a worker thread
(`apps/desktop/src/agent.rs`) that pipes stdin/stdout, logs stderr to
`<dataDir>/logs/agent-host.log`, and forwards `session.event` / `harness.updated`
notifications into `AgentUiState`. The desktop can override the runtime with `FRAMEKIT_NODE`
and `FRAMEKIT_AGENT_HOST_ENTRY` for tests and packaging.

Why not implement ACP in Rust? The official `@agentclientprotocol/sdk`, the bundled adapter
packages (`@agentclientprotocol/claude-agent-acp@0.119.2`,
`@agentclientprotocol/codex-acp@2.17.0`), and the harness CLIs are all JavaScript/native
processes. Keeping ACP in Node mirrors ADR 0003 and keeps the desktop crate free of protocol
churn.

### 2. Harnesses are data in `services/runtime/src/agent/harness.ts`

Each entry captures executable, version args, minimum/tested versions, install/update commands,
sign-in command, native args or bundled adapter package + env variable, and docs URL:

| Harness     | Launch                     | Minimum / tested | Sign-in                                  |
| ----------- | -------------------------- | ---------------- | ---------------------------------------- |
| OpenCode    | `opencode acp`             | `2.6.7`          | Terminal: `opencode auth login`          |
| Claude Code | bundled adapter + `claude` | `2.1.308`        | ACP terminal auth or `claude auth login` |
| Antigravity | `agy acp`                  | `1.5.1`          | Terminal: `agy acp --login`              |
| Codex       | bundled adapter + `codex`  | `0.132.0`        | Guidance: `codex login`                  |

Detection scans PATH plus GUI-safe known install directories (Homebrew, `~/.opencode/bin`,
`~/.bun/bin`, `~/.local/bin`, npm/bun globals, etc.), resolves symlinks, probes `--version` with
a timeout, parses prefixed/suffixed semver, and rejects non-executables. A manual **Locate**
path is validated live and stored per harness in settings (`harnessOverrides`); resetting to auto
removes the override.

Findings: real OpenCode 2.6.7 on the dev machine answers ACP with 105 model choices and config
option ids `model`, `effort`, `mode`; Claude 2.0.32 and Antigravity 1.4.10 are below the tested
gates so they render as `Outdated` with copyable update commands rather than failing. Codex is
not installed and shows `Not installed` with a copyable install command.

### 3. Credentials stay with the harness; Terminal sign-in is argv-only

Framekit never reads or writes harness credentials. `harness.sign_in` launches the harness's
own login command in the system Terminal by writing a user-only (`0700`) launcher script in
`<dataDir>/runtime/signin/` (argv array, environment exports, no untrusted shell interpolation)
and opening it with `open -a Terminal` (or `$TERMINAL`/`cmd start`). If the ACP probe advertises
a `terminal` auth method, its declared args/env are used instead. Codex has no terminal
hand-off and returns guidance mode (`started: false`) with its command. Auth state is polled
every 2 s for up to 15 min, cancellable; tests inject a fake terminal opener and record the
exact argv/script/mode. Sign-in launchers are deleted on completion, cancel, timeout, or exit.
The launcher opens the harness CLI, not a shell string built from user input.

### 4. Model catalog from ACP session config options

Models are not fetched from provider APIs. The probe runs `initialize`, reads `auth/status` when
advertised, then reads `session/options` (or a quiet `session/new`) and normalizes
`configOptions`: grouped select options are flattened (`Name · Group`), values are deduped,
`category` (`model`, `mode`, `thought_level`, `speed`, `model_config`) is preserved, boolean
options are kept, and legacy `models`/`modes` chunks are adapted when configOptions is absent.
Dependent options (e.g. reasoning levels change with the model) are re-read after every switch.

The catalog cache lives at `<dataDir>/agent-catalogs.json` with a 6 h TTL and 30 s → 1 m → 5 m →
15 m → 30 m failure backoff, serialized per harness. `models.refresh` forces a probe and clears
the error; a fresh cache serves without spawning the harness. Account emails returned by
`auth/status` are intentionally reduced to labels (no email addresses are stored or sent to the
UI). `session.set_model` resolves the model option's own `id` (not a hardcoded `"model"`), and
the desktop sends the selected option id when opening a session.

### 5. Sessions, permissions, transcripts, guidance

- `session.open` validates the project folder (must contain `.framekit/project.json`), spawns
  the harness with explicit env and minimal client capabilities (no fs/terminal), initializes
  ACP, checks auth, then uses `session/load` when resuming an existing id and the agent
  advertises `loadSession`, otherwise `session/new`. It applies desired config options and
  persists `.framekit/agent.json` (`harness`, `model`, `sessionId`).
- ACP updates normalize into `user_prompt`, `message_chunk`, `thought_chunk`, `plan`,
  `config_options`, `mode_update`, `usage`, `notice`, `permission_request`,
  `permission_resolved`, `session_error`, `turn_complete`. `tool_call` and `tool_call_update`
  are dropped (`null`) and never sent to the desktop or persisted (ADR 0025). `user_prompt` and
  the normalized events append to `.framekit/sessions/<sessionId>.jsonl`; corrupt tail lines are
  skipped with a warning on restore.
- Permission requests are held by `agent-host` (`permission.request` in the event stream) and
  answered by `permission.respond { permissionId, optionId }` or `{ cancel: true }`. Options map
  exactly to the ACP option ids (`allow_once`, `allow_always`, `reject_once`, …). "Always allow"
  is never persisted by Framekit; pending permissions resolve as cancelled on stop, crash, or
  close. Tool titles, kinds and raw command input never leave `agent-host`; permission cards
  are generic and carry only permission id + options (ADR 0025).
- Cancel sends ACP `session/cancel` and resolves pending permissions; a stopped turn ends with
  `turn_complete { stopReason: "cancelled" }`. Process exit kills the process group, emits
  `session_error { code: "process_exited", stderrTail }` (stderr redacted for emails/tokens/
  secrets) and `turn_complete { stopReason: "error" }`; the transcript stays and the dock offers
  **Restart session**.
- `session.restore` reads `.framekit/agent.json` + the JSONL transcript; the desktop replays
  events without re-surfacing historical permission cards. The first prompt of a fresh live
  session prepends `<framekit_instructions>` read from
  `apps/desktop/resources/prompts/agent-guidance.md`; guidance is tracked per live session and
  not resent. Phase 4 replaces this with per-harness system guidance + skills context.
- Attachments are copied into project `references/` by Rust (`framekit-core::references`, safe
  sanitized unique names, 25 MB per file, 10 per prompt, existing references reused, http(s)
  links validated). `agent-host` builds ACP content blocks: images become `image` blocks only
  when the harness advertises `promptCapabilities.image`, otherwise `resource_link`; video/
  audio/other files are `resource_link` + metadata text; URLs become text with a fetch hint.
  Paths are validated to stay inside the project folder.

### 6. Native dock and Agents screen

The workspace is now topbar + (`main column | agent dock`). The dock defaults to 360 px
(tokens `AGENT_DOCK_WIDTH`, resizable 300–520 px via a draggable divider, persisted in settings),
is collapsible from its header or **View → Toggle Agent Dock** / `Cmd/Ctrl+J`, and shows:
harness menu (status dot + card list), searchable model picker dialog (all 105+ models, grouped
by provider, searchable by name/id/group, refresh hint when cached), dependent option menus/
toggles, New session, collapse; chat timeline with right-aligned user bubbles + attachment chips,
Markdown assistant messages, collapsible thought blocks, expandable tool activity rows with
redacted input/output, plan checklist, notices, errors with redacted stderr + Restart/Copy,
usage; inline permission cards (Allow once / Always allow / Deny / Dismiss; Esc cancels/dismisses);
multiline composer with Cmd/Ctrl+Enter send (Enter inserts newline), Attach references (native
file dialog), Add link, chips, Send/Stop/Restart, and honest blocked states for signed-out/
outdated/missing/error harnesses plus transcript restore ("Resume & send").

The Agents screen replaces its placeholder with four harness cards (state pill, path/version,
tested version, model count/current preview, account label, actions Connect in Terminal / How
to sign in / Copy sign-in / Refresh models / Open in chat / Copy update / Copy install / Recheck /
Locate… / Docs / Sign out / Diagnostics toggle + Copy diagnostics). Locate uses the native file
dialog and stores the override only after validation. Settings embeds a compact Agents section
with Sign in/Cancel and **Manage agents**. Onboarding step 2 includes the Agent setup card with
the same real statuses, Use buttons, sign-in/update/install actions, and the selected harness's
real model summary; Home's setup strip marks Agent ready when any harness is ready (lazy
background scan starts on Home/Agents/onboarding/workspace poll).

A compact transport bar hides skip-start/skip-end, fps, and the volume slider below 720 px of
main-column width so the dock never pushes player controls under the divider at 1120×720.

### 7. Data model additions

- Settings schema **v3** adds `agentHarness`, `agentModels` (harness → model id),
  `harnessOverrides` (harness → executable path), `agentDockWidth` (360, clamped 300–520),
  `agentDockCollapsed`. v1/v2 files load with defaults.
- New core modules: `references` (attachment copy + URL validation) and `agent_prefs`
  (`.framekit/agent.json` read/write, transcript parsing with corrupt-line warnings).
- Project files: `.framekit/agent.json`, `.framekit/sessions/<id>.jsonl`; data dir:
  `agent-catalogs.json`, `runtime/signin/`, `logs/agent-host.log`.

## Consequences

- Harnesses can be added by extending `harness.ts` (or later feeding the ACP registry into it)
  without touching Rust; the Agents screen and dock render any number of cards/options.
- Credentials remain with the user's harness; sign-in is observable and cancellable but never
  proxied. Users on unsupported/old harness versions get concrete update guidance instead of
  opaque failures.
- The real dev-machine smoke (OpenCode 2.6.7, 105 models) is read-only for scanning and uses the
  fake ACP harness for the full desktop roundtrip; a real Claude/Codex/agy login is not exercised
  by automated tests.
- Phase 4 must replace the simple guidance prompt with the skills catalogue, add the local
  `framekit` CLI wrapper, and make the dock reflect project file changes; Phase 5–7 icons/screens
  remain placeholders.
