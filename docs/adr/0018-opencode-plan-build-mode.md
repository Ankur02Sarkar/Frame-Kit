# 0018 — OpenCode Plan/Build mode selector

- Status: Accepted (pre-release fix pass, Phase 2)
- Date: 2026-12-27

## Context

OpenCode exposes its session mode over ACP as a `mode` select config option (category
`mode`) with `plan` and `build` choices. Phase 3 showed that option only as a generic
dependent-option dropdown and only after a live session existed, and `session.open`
forwarded only the model in `configOptions`. A new OpenCode chat therefore started in
OpenCode's own default mode, and the first prompt (which may edit files) could run in
Build even when the user expected planning first.

## Decisions

- **Plan is the default.** Every new OpenCode dock starts with canonical mode `plan`
  (dock creation, session reset, harness switch, restart, project reopen). Mode is not
  persisted in settings; a new chat always returns to Plan. While a live session exists,
  its actual mode is reflected from the ACP config option and `mode_update` events.
- **Composer selector.** When OpenCode is the selected ready harness and its config
  options include a select mode option offering Plan and Build choices (matched
  case-insensitively by value), the composer box shows a compact `Mode · Plan | Build`
  segmented control (`dock-mode-selector`, `dock-mode-plan`, `dock-mode-build`). The
  generic `mode` dropdown is omitted for OpenCode in this case; other options
  (`effort`/`thought_level`, `speed`) and other harnesses keep the generic menu.
- **Under the hood.**
  - `session.open` receives `configOptions` containing the model option and, for
    OpenCode, the mode option id → selected mode value (after the model entry, so mode
    wins if a model change resets dependent options). The host already applies every
    entry via `session.set_config_option` after `session/new`/`session/load`, so the
    first prompt runs in Plan without a protocol change.
  - Before a session exists (or on a restored transcript) selecting Plan/Build only
    updates the desired mode; the next `session.open` sends it, including resumes.
  - On a live session the selector sends `session.set_config_option` with the mode
    option id and actual advertised choice value. The selector is optimistic and
    disabled while the session is opening, a turn is running/stopping, or the mode call
    is in flight. On error it reverts to the previous mode and shows “Could not switch
    agent mode”. Responses and `mode_update` events re-sync the selector.
- **Catalog hydration keeps the selector visible.** When a dock is created (project open,
  reopen after leaving, transcript restore), reset by New session, or a models response arrives
  and the dock has no live session, its config options are hydrated from the loaded/cached
  catalog. The existing chosen model and the pre-session `open_code_mode` are preserved, so the
  Plan | Build selector and friendly model label render immediately instead of waiting for a
  catalog refresh or `session.open`.
- **No settings schema bump and no runtime protocol change.** The fake ACP harness
  models OpenCode's Plan/Build mode option (default Build, so tests prove Plan is sent)
  and records the active mode on each prompt.

## Consequences

- OpenCode agents always begin new work in Plan and only edit after the user switches to
  Build (or the agent changes mode and reports it via `mode_update`).
- Restored OpenCode transcripts show Plan as the default and re-send Plan on resume;
  users can select Build before resuming.
- Other harnesses are unchanged; their mode/option handling remains the generic
  dependent-option menu.
