# ADR 0010 — Skills, offline CLI, context injection and the project check loop

- Status: Accepted (Phase 4)
- Date: 2026-12-24

## Context

Phase 4 had to guarantee that every agent session uses HyperFrames skills, can validate and
render offline through Framekit's managed engine, and receives project/skills context without
repeating it every turn. The original plan assumed seven official HyperFrames skills from the
local `~/.agents/skills` folder. Those seven (`hyperframes-core`, `hyperframes-animation`,
`hyperframes-creative`, `hyperframes-media`, …) are a retired upstream set: commit `68822931`
(2026-10-21, before tag `v0.10.63`) replaced them with four core skills (`hyperframes`,
`hyperframes-cli`, `hyperframes-registry`, `media-use`) plus on-demand/community skills.
The current `hyperframes@0.10.63` upstream skills also assume network access: they instruct
agents to run `npx hyperframes`, send a usage beacon (`events --skill=…`), check plan usage,
run plugin paths and use cloud sharing.

## Decisions

1. **Bundle the four current upstream core skills at `v0.10.63`** under
   `apps/desktop/resources/skills/hyperframes/<name>/` plus `framekit/core`. Do not ship the
   retired seven. Ids are `framekit/core`, `framekit/hyperframes`, `framekit/hyperframes-cli`,
   `framekit/hyperframes-registry`, `framekit/media-use`; all five are locked and enabled.
2. **Recorded offline patches, verified by lockfile.** `scripts/sync-hyperframes-skills.mjs --sync`
   fetches the pinned tag tarball, copies the four folders, rewrites `npx hyperframes` → `framekit hf`
   (all text files), strips plugin/usage-beacon/community-install lines from each top-level
   `SKILL.md` and injects a recorded Framekit CLI note. `framekit.json` metadata and the
   Apache-2.0 `LICENSE` are added. `scripts/hyperframes-skills.lock.json` stores tag, commit,
   license and SHA-256 of every vendored file; `--check` fails on drift or version mismatch
   with `services/runtime/package.json`.
3. **HyperFrames runs fully offline.** `HYPERFRAMES_NO_UPDATE_CHECK`, `HYPERFRAMES_NO_TELEMETRY`,
   `HYPERFRAMES_NO_AUTO_INSTALL`, `HYPERFRAMES_NO_PREVIEW_DISCOVERY`, `HYPERFRAMES_SKIP_SKILLS`
   are set for every CLI/media-host invocation. A private `<dataDir>/runtime/hyperframes-config/`
   is created with an empty `config.json`/`install-state.json` _before_ launching so the CLI
   cannot seed cached update/skills metadata from the user's `~/.hyperframes`. Network-oriented
   `framekit hf` subcommands are refused (`offline_command`, exit 1).
4. **Skills are pure data in `crates/framekit-core/src/skills.rs`.** Layers bundled → user
   (`<dataDir>/skills`) → project; manifests (`framekit.json`) + `SKILL.md` front matter;
   deterministic validation (ids, traversal, symlinks, 400 files, 20 MB, unique ids, reserved
   `framekit/` owner); dependency topological ordering by `requires` then priority; disabled
   state in `<dataDir>/skills-state.json`; folder install copies into app data and removes to
   `<dataDir>/trash/skills/`. The Node CLI mirrors the same rules for the active catalogue.
5. **Context is built in Rust and sent once per state.** `framekit-core::agent_context` builds
   a deterministic `<framekit_context>` block (project facts, active skills + mandatory
   HyperFrames policy, TTS not installed, references, selection, model) plus a fingerprint.
   `agent-host` sends it with the first prompt, sends `<framekit_context_note>` only when the
   snapshot changes, re-sends the full block after an ACP `compaction_update` completes, and
   persists told state (`guidanceSent`, `contextFingerprint`, `contextSnapshot`) in
   `.framekit/agent.json`. Resuming a session reuses told state; a new session starts fresh.
6. **Native system prompt when advertised.** The ACP SDK and both bundled adapters expose
   `sessionCapabilities.systemPrompt`. When advertised, `system.md` is sent with
   `{ mode: "append", content: [...] }` on `session/new`/`session/load`; otherwise it is sent as
   a one-time `<framekit_instructions>` block on the first prompt. We also advertise client
   `session.compaction` and normalize `compaction_update`.
7. **Per-session and per-project shims.** `agent-host` creates a temporary `PATH` directory per
   session (`framekit`, `hyperframes`), adds `FRAMEKIT_HOME`, `FRAMEKIT_APP_RESOURCES`,
   `FRAMEKIT_PROJECT_DIR`, and writes a marked `<project>/node_modules/.bin/hyperframes` shim.
   Session shims are deleted on close/crash and cleaned at startup; the project shim never
   overwrites a non-Framekit local binary. This makes `npx hyperframes …` inside a project
   resolve locally without network.
8. **Issues surface uses existing lint plus explicit `check`.** Media-host gains `project.check`
   (`hyperframes check --json`); the workspace requests `project.lint` after opens/changes,
   shows an `Issues` topbar pill and dialog with findings (file relative to project, line,
   hint, snippet) and a manual **Run full check** action. Lint auto-runs only when the engine is
   installed; otherwise the dialog explains how to set it up. _(Superseded in fix pass 8a: the
   desktop Issues pill, dialog and lint/check requests were removed; `project.lint` and
   `project.check` remain media-host/CLI methods used by the agent workflow.)_
9. **Watcher updates the workspace live.** Debounced watcher events pass changed relative paths
   to the dock (“Project updated”) and refresh the timeline from disk and schedule
   auto-preview rendering. The chat prompt clears the notice.

## Consequences

- Adding a skill is dropping a folder (or using **Add skill…**); catalogue, CLI and context pick
  it up with no code changes.
- `docs/adr/0009` and earlier Phase 3 docs mention “skills arrive in Phase 4”; the guidance file
  is now `apps/desktop/resources/prompts/system.md`.
- Tests run fully offline: lock/drift, CLI, context/compaction/native system prompt, session
  shims, skill-loop end-to-end against the fake ACP harness; the real OpenCode smoke remains
  opt-in/manual.
- Template variables, timeline selection context, TTS and music remain later phases; the context
  schema already carries `selection` and TTS fields so those phases fill them in without
  restructuring.
