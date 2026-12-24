# `framekit` CLI (for agents)

Framekit puts a `framekit` executable on every agent session's `PATH` and creates a managed
`<project>/node_modules/.bin/hyperframes` shim so `npx hyperframes` resolves locally offline.
The CLI is implemented in `services/runtime/src/cli/` and works under Node 24 (no network).

## Commands

```
framekit skill list [--json] [--project <dir>]
framekit skill get <uid|name> [--json]
framekit skill path <uid|name>
framekit project info [--json] [--project <dir>]
framekit template info [--json] [--project <dir>]
framekit hf <hyperframes args…>
framekit look --at <seconds[,seconds…]> [--out <dir>] [--json] [--project <dir>]
framekit render [--quality draft|looks|delivery] [--fps N] [--output <file>] [--json] [--project <dir>]
framekit tts <text | --text-file <file>> [--voice <id|default>] [--speed 0.5-2.0]
             [--output <file.wav>] [--metadata <file.json>] [--json] [--project <dir>]
framekit tts --list-voices [--json]
framekit audio add --file <path> [--name <label>] [--start <s>] [--duration <s>]
                   [--volume 0-1] [--json] [--project <dir>]
```

- Project commands resolve the nearest parent folder containing `.framekit/project.json`, or
  use `--project <dir>`.
- `skill list` prints only **active** skills in dependency order (`framekit/core` first) as
  `uid — description`; `--json` returns `{ ok, count, skills: [{ uid, name, title, description,
  version, source, requires, tools, locked, layer }] }`.
- `skill get` prints the raw `SKILL.md`, followed by a footer with the skill uid, folder and
  file list. `--json` returns `{ ok, uid, name, title, description, version, folder, body,
  files }`. Lookup accepts an exact uid, a bare name (`hyperframes`) or a name suffix; ambiguous
  names fail with the matching uids. Disabled or inactive skills return exit code 3.
- `skill path` prints the skill folder.
- `project info --json` returns `{ id, name, projectDir, aspect, width, height, fps, duration,
  engine: { chromium, ffmpeg }, skills }`.
- `template info` reads `.framekit/template.json` from a project cloned from a bundled template
  and returns `{ templateId, templateName, templateVersion, prompt, appliedAt, projectDir,
  variables: [{ id, label, kind, value }] }`. Projects without a template record fail with
  exit code 1 (`validation_error`).
- `hf` passes args to the bundled HyperFrames CLI (`node_modules/hyperframes/bin/hyperframes.mjs`)
  with managed Chrome/FFmpeg paths and private caches. Network-oriented subcommands are blocked
  (`cloud`, `lambda`, `cloudrun`, `share`, `publish`, `upgrade`, `update`, `usage`, `events`,
  `feedback`, `skills`, `open`, `catch-up`, `login`, `auth`, `browser install`).
- `look` runs `snapshot --at <times> --no-end --output <dir> --json --no-browser-gpu`, default
  output `<project>/preview/looks`, and returns `{ ok, outputDir, frames, contactSheets }`.
- `render` renders via HyperFrames to a temp `.part` file and renames atomically to `--output`
  or a unique `renders/<slug>_<UTC timestamp>.mp4`. It never touches the preview cache or the
  desktop export history. Quality defaults to `draft`, fps defaults to project fps.
- `tts` synthesizes a local Kokoro voiceover through `tts-host` (install Kokoro in Framekit →
  Voices first; missing/repair-needed exits 2). Text comes from positional arguments,
  `--text-file <path>` or `--list-voices`; validation rejects empty scripts (>20,000 chars),
  unknown voices (listing valid ids), and speeds outside 0.5–2.0 (exit 1). `--voice default` or
  omitted resolves project → app setting → `af_heart`; `--speed` defaults to the saved
  `ttsSpeed`. Output defaults to a unique `<project>/assets/voice/<slug>-<timestamp>.wav` when
  inside a project (`--output` is required outside one). `--json` returns `{ ok, path, voice,
  voiceName, speed, sampleRate: 24000, channels: 1, bitsPerSample: 16, durationSeconds, samples,
  bytes, chunks, chars, elapsedMs, metadataPath, projectDir }`. When the output is under the
  project's `assets/voice/` (or `--metadata <file>` is passed), a sibling `.json` sidecar records
  schemaVersion, id, clipId (null), file, text, voice, speed, durationSeconds, startSeconds (0),
  sampleRate/channels/bitsPerSample, bytes, createdAt and source. Progress lines go to stderr;
  cancel with Ctrl-C. The command only synthesizes audio — it never edits `index.html` (agents
  insert a root-level `<audio class="clip">` per `framekit/core`). `--list-voices --json` returns
  `{ ok, installed, defaultVoice, engine, sampleRate, voices: [{ id, name, language,
  languageLabel, gender, overallGrade, recommended, sampleText, file, sizeBytes, installed,
  isDefault }] }`.
- `hf tts` is blocked with an offline hint to use `framekit tts` instead.
- `audio add` imports a local music file (`mp3, m4a, aac, wav, flac, ogg`, max 50 MB) into
  `<project>/assets/music` with metadata in `.framekit/audio.json`, probes it with managed
  FFprobe, inserts a root-level `<audio class="clip">` clip at `--start` (default 0, full media
  duration unless `--duration`, volume 0-1 default 1, `data-name` from `--name` or title) on a
  free music lane, and extends root/project duration if the clip overruns. It never edits
  existing clips. `--json` returns `{ ok, clipId, file, title, start, duration, trackIndex,
  volume, metadataPath, extendedDuration, projectDir }`. Exit 1 for validation (duration >
  media, bad volume/start/format, no project, conflict) and 2 when FFmpeg/FFprobe is not
  installed (install in Settings -> Components). Same-file imports reuse the library entry.

## Exit codes and errors

| Exit | Meaning                                                                           |
| ---- | --------------------------------------------------------------------------------- |
| 0    | Success                                                                           |
| 1    | Validation error, offline-blocked command, render/look failure                    |
| 2    | Missing component or video engine (install from Framekit → Settings → Components) |
| 3    | Skill not found, ambiguous or disabled                                            |

With `--json`, failures print `{ "ok": false, "error": { "code", "message", "hint" } }` to
stdout. Human mode writes `framekit: <code>: <message>` plus an optional `hint:` line to stderr.
Codes include `validation_error`, `offline_command`, `component_missing`, `render_failed`,
`not_found`, `skill_disabled`.

## Environment

| Variable                   | Purpose                                                                                               |
| -------------------------- | ----------------------------------------------------------------------------------------------------- |
| `FRAMEKIT_HOME`            | Data directory override (otherwise platform Application Support / APPDATA / XDG)                      |
| `FRAMEKIT_APP_RESOURCES`   | App resources directory (contains `skills/`); defaults to the repo dev resources / packaged resources |
| `FRAMEKIT_HYPERFRAMES_CLI` | Override the HyperFrames CLI entry (tests / packaging)                                                |
| `FRAMEKIT_TTS_HOST_ENTRY`  | Override the `tts-host` entry script for CLI/desktop TTS tests                                        |
| `FRAMEKIT_NODE`            | Override the Node 24 binary used for sidecars                                                         |

`agent-host` creates a per-session shim directory under
`<dataDir>/runtime/session-bin/<token>/` containing POSIX and `.cmd` wrappers for `framekit`
and `hyperframes`, prepends it and Node's directory to the harness `PATH`, and sets
`FRAMEKIT_HOME`, `FRAMEKIT_APP_RESOURCES` and `FRAMEKIT_PROJECT_DIR`. The directory is removed
when the session closes, crashes, or when `agent-host` next starts. The project shim is refreshed
only when missing or carrying the `# framekit-managed-shim` marker, so an existing local
`hyperframes` binary is never overwritten.

## Examples

```sh
framekit skill list --json
framekit skill get framekit/hyperframes
framekit project info --json
framekit template info --json
framekit hf lint --json
framekit hf check --json
framekit look --at 0,1.5 --out preview/looks --json
framekit render --quality draft --json
framekit tts --list-voices --json
framekit tts "Welcome to Framekit" --voice default --json
framekit tts --text-file script.txt --output narration.wav --metadata narration.json
framekit audio add --file music.mp3 --name "Launch Theme" --start 1.5 --volume 0.6 --json
```
