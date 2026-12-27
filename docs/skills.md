# Skills

> **UI status:** the desktop Skills screen is a **coming soon** placeholder for now (third-party
> skill folder support is still being validated), and the agent dock no longer shows the Skills
> chip/popover. The skill loader, bundled skills, context injection and `framekit skill …` CLI
> described below remain fully functional.

Framekit agents are driven by **Agent Skills** folders: a `SKILL.md` with YAML front matter
(`name`, `description`) plus an optional `framekit.json` manifest. Active skills are listed in
the `<framekit_context>` block of every agent session, and the agent reads full instructions
with `framekit skill get <uid|name>`.

## Bundled skills

Bundled resources live in `apps/desktop/resources/skills/` and ship inside the app. They are
locked (always enabled) and cannot be removed or disabled:

| UID                             | What it covers                                                                       |
| ------------------------------- | ------------------------------------------------------------------------------------ |
| `framekit/core`                 | Framekit policy: mandatory HyperFrames use, offline rules, CLI loop, file boundaries |
| `framekit/hyperframes`          | HyperFrames render contract and work loop                                            |
| `framekit/hyperframes-cli`      | HyperFrames CLI commands and JSON output                                             |
| `framekit/hyperframes-registry` | HyperFrames blocks/components registry                                               |
| `framekit/media-use`            | Media lookup/generation guidance (offline paths only in Framekit)                    |

The HyperFrames family is synced from the official repository at tag `v0.10.63` (the version
pinned in `services/runtime/package.json`). The sync script rewrites network-oriented commands
for Framekit and records hashes:

```sh
node scripts/sync-hyperframes-skills.mjs --sync   # fetch pinned tarball, patch, vendor
node scripts/sync-hyperframes-skills.mjs --check  # offline drift/hash/patch check
```

- Upstream `npx hyperframes …` becomes `framekit hf …`.
- Plugin/usage-beacon/community-install instructions are stripped from `SKILL.md`; the remaining
  text is kept as upstream shipped it, plus a recorded Framekit offline note.
- `scripts/hyperframes-skills.lock.json` stores the upstream tag, commit, license (Apache-2.0)
  and SHA-256 for every vendored file. `--check` fails on any drift.

Patches recorded in the lock (all reapplied on `--sync`):

- `framekit-offline-cli-v1` — `npx hyperframes` → `framekit hf`, strip plugin/usage-beacon/
  community-install lines, inject the offline Framekit CLI note.
- `framekit-tts-override-v1` — rewrite HyperFrames/framekit-wrapper TTS commands to
  `framekit tts`, replace Python `kokoro-onnx` install instructions with the Framekit Kokoro
  component note, and add local-TTS notes to `media-use/SKILL.md` and the TTS reference docs.
  `framekit hf tts` is blocked at runtime with a hint to use `framekit tts`.

`framekit/core` (bundled, locked) documents `framekit tts`, `--list-voices`, where voice files go
(`assets/voice/`) and the root-level `<audio class="clip">` insertion snippet so agents can create
voiceovers even without the Voices dialog.

When bumping HyperFrames, update the dependency in `services/runtime/package.json`, set the
version/tag in `scripts/sync-hyperframes-skills.mjs`, run `--sync`, and commit the lock and
vendored files together.

## User skills and layers

Skills load from three layers, in order: **bundled** (`<resources>/skills`), **user**
(`<dataDir>/skills`), and optional **project** (`<project>/skills`). Duplicate uids in later
layers are skipped with a warning; ids under the reserved `framekit/` owner are rejected outside
the bundled layer.

User skills must live in `<dataDir>/skills/<owner>/<name>/` (or be installed from a folder via
**Skills → Add skill…**).

`framekit.json`:

```json
{
  "id": "acme/house-style",
  "version": "1.0.0",
  "title": "House Style",
  "description": "Warm editorial grading for product films.",
  "source": "user",
  "license": "MIT",
  "requires": ["framekit/core"],
  "tags": ["style"],
  "defaultEnabled": true,
  "locked": false,
  "priority": 60,
  "tools": ["framekit look"]
}
```

- `id` is required when `framekit.json` is present and must match `owner/name` (lowercase
  letters, digits and hyphens). Without `framekit.json`, the id defaults to `local/<name>`.
- `requires` are resolved topologically: dependencies come first in the catalogue and active
  order; a skill whose requirement is disabled/missing is omitted from agent context with a
  warning.
- Skills with a lower `priority` come earlier (after dependencies). `framekit/core` is `0`.
- Locked bundled skills ignore `disabled` state. Other skills can be toggled; disabling is
  stored in `<dataDir>/skills-state.json` (`disabled` array), written atomically.
- Disabled or inactive skills are hidden from `framekit skill list/get/path` and never appear
  in the injected context.

## Installing a skill folder

**Skills → Add skill…** picks a folder, validates it, copies it into
`<dataDir>/skills/<owner>/<name>/` and enables it. Validation rejects missing/malformed front
matter, invalid metadata/ids, unknown requirements, duplicate ids, reserved `framekit/` ids,
symlinks, absolute/`..` paths, more than 400 files or more than 20 MB. Installed skill scripts
are never executed automatically. Removing a user skill moves its folder to
`<dataDir>/trash/skills/<owner>-<name>`.

Project-level overrides and project skills are supported by the loader and CLI. The desktop Skills
screen is currently a coming-soon placeholder; bundled and user layers still load for agent
context and the CLI.

## Context injection

On the first prompt of a session, the agent receives:

1. System guidance from `apps/desktop/resources/prompts/system.md` — passed natively as ACP
   `sessionCapabilities.systemPrompt` when the harness advertises it (Claude Code and Codex
   adapters do), otherwise as a one-time `<framekit_instructions>` block.
2. `<framekit_context>` built by `crates/framekit-core/src/agent_context.rs`: project name,
   aspect/canvas/fps/duration, active skill catalogue + mandatory video policy line, TTS
   installed status, references in `references/`, the current timeline selection (if any) and
   the current model.

On later prompts, a `<framekit_context_note>` is sent only when the context fingerprint changed
(skills enabled/disabled/installed, references added/removed, selection, project facts, TTS
state). After ACP `compaction_update` completes, the full `<framekit_context>` is sent again on
the next prompt. Told state (`guidanceSent`, `contextFingerprint`, `contextSnapshot`) is stored
in `.framekit/agent.json`, so resuming a session does not repeat unchanged context while a brand
new session gets it once.

## Offline policy

Active skills and `framekit/core` require offline work: never `npx`, no remote scripts/fonts or
media, and no cloud/share/upgrade/usage commands. `framekit hf` blocks network-oriented
HyperFrames subcommands (`cloud`, `lambda`, `cloudrun`, `share`, `publish`, `upgrade`, `update`,
`usage`, `events`, `feedback`, `skills`, `browser install`, etc.) with an `offline_command`
error, and runs HyperFrames with telemetry/update checks disabled and an isolated config
directory.

Skills are data: adding a folder is enough to extend what agents know — no UI or prompt code
needs to change.

## Music/audio guidance in core

`framekit/core` (v0.3.0) documents `framekit audio add --file <path> --start <s> --name <label>`
(requires the video engine), root `<audio class="clip">` rules (direct child of the composition
root, unique ids, lanes, `data-volume`, `muted`, `data-media-start` trim), and a strict policy:
never remove, overwrite, retime, mute, trim or change the volume of the user's music or
voiceovers unless asked; never fetch external audio. The `framekit_context` block lists audio
files and clip summaries (trim/volume/muted/lane) with change notes when they change.

## Timeline selection guidance

`framekit/core` v0.4.0 documents the structured `Timeline selection:` context (clip id/label/kind/
range/source trim/file/selector/optional `data-hf-id` plus playhead timecode/frame), says it
reflects selection at send time only, and tells agents to honour clearing, use the clip id/selector
for direct edits, avoid locked clips/sections, keep same-lane clips non-overlapping, and verify
edits with `framekit hf lint` / `framekit look`. Direct timeline edits detach expression-backed
timing attributes to numeric values.
