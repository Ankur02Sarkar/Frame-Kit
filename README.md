# Framekit

Framekit is a native desktop studio for agent-made video, built with [Rune](https://github.com/anomalyco/rune) (Rust). Connect your own coding-agent harness (OpenCode, Claude Code, Google Antigravity, Codex), pick one of its models, and prompt it to build [HyperFrames](https://github.com/heygen-com/hyperframes) videos with your references, templates, music and local Kokoro voiceovers — then review and export without leaving the app.

The marketing website (`apps/web`, React Router 8 + Tailwind v4 + shadcn/ui + Outfit) and release API (`apps/api`, Hono on Cloudflare Workers) power downloads, docs, templates, changelog and third-party licenses from real GitHub releases and repository assets.

**Status:** Phase 10 complete — the Rune desktop studio has the project library, managed video engine (Chrome headless shell + FFmpeg), draft preview rendering, native player, frame-strip timeline, MP4 export, ACP agent harnesses with chat dock/permissions, the Skills system (bundled Framekit Core + official HyperFrames `0.10.63` skills, user folder skills, offline `framekit` CLI, context injection, Project issues loop), Templates (four original HyperFrames templates, gallery, typed use-template form, value baking, template-aware context), **Local TTS** (one-click Kokoro-82M q8 ONNX, 28 English voices, native previews, composer/result playback, `framekit tts`, context/guidance and voiceover clips), **Music & audio** (music library `.framekit/audio.json`, two bundled CC0 loops, preview playback, Music & audio dialog, timeline audio inspector, trim-aware waveforms, `framekit audio add`, agent audio context), **timeline editing + selection context** (drag move/trim with snapping, flags, delete confirmation, track reorder, structured clip/timecode context + composer chip + Ask agent, undo/redo snapshot history with conflict protection), **live scrub preview** (`Live` toggle / Settings; headless Chrome over CDP with injected HyperFrames runtime, JPEG frames on the Rune stage, muted playback clock, coalesced seeks, automatic fallback to rendered draft when unsupported, benchmark `bun run live:bench` passed), and **packaging/release** (Rune bundle with staged Node 24 runtime + compiled sidecars, original app icons, packaged resource discovery, `rune bundle` CI/release workflows with checksums + manifest, redacted rotating logs, full diagnostics with Copy/Save/Open report, opt-in update check + manual release link, third-party notices generator and Settings license dialog), and the **marketing website + release API** (landing page with real app captures, platform-aware download page backed by `/api/releases/latest` with 15-minute/24-hour stale caching and 302 redirects, docs quickstart, templates showcase, changelog, licenses page, shared design tokens and theme toggle, real assets synced from the repo, and headless visual QA). See [docs/adr](docs/adr), [docs/web.md](docs/web.md), [docs/release.md](docs/release.md), [docs/release-checklist.md](docs/release-checklist.md), [docs/licenses.md](docs/licenses.md), [docs/live-preview.md](docs/live-preview.md), [docs/timeline-editing.md](docs/timeline-editing.md), [docs/audio.md](docs/audio.md), [docs/tts.md](docs/tts.md), [docs/templates.md](docs/templates.md), [docs/skills.md](docs/skills.md) and [docs/cli.md](docs/cli.md).

## Structure

```text
apps/
  desktop/   Rune desktop app (framekit-desktop): shell, project library, workspace player/timeline/agent dock/Project issues/voiceover dialog, Templates + Voices + Skills + Agents screens, export, settings, onboarding, media + agent + tts supervisors, release/update/license/diagnostics state; resources include fonts, system prompt, bundled skills, four templates, Kokoro voice catalog, bundled music and licenses/notices.json; icons/ holds png/icns/ico
  web/       React Router 8 + Tailwind v4 + shadcn/ui + Outfit marketing site (worker framekit-web): routes /, /download, /docs, /templates, /changelog, /legal/licenses; generated template data + synced app/template captures; tests + web QA script
  api/       Hono 5 release API (worker framekit-api): /api/health, /api/releases/latest, /api/releases?limit=N, /api/download/:target; GitHub normalization, cache + stale-if-error, ETag/304, GITHUB_REPO/GITHUB_TOKEN bindings, tests
crates/
  framekit-core/  Pure Rust domain crate: paths (incl. packaged resource/node discovery), settings v6, projects, store, scaffold, components, timeline parser, watcher, render queue, preview, exports, bridge, references, skills, templates, tts, voiceover, audio, audio clip editor, timeline edit/history, agent context, agent prefs, setup, diagnostics, logging, update, licenses, tokens
services/
  runtime/   @framekit/runtime (Node 24): stdio JSON-RPC media-host (HyperFrames render/check/lint/look, normalized audio probe/waveform), agent-host (ACP harness detection, auth, catalogs, sessions, permissions, context/compaction, transcripts incl. audio), tts-host (offline Kokoro-82M q8 synthesis, preview cache, chunking, PCM16 WAV), `framekit` CLI (skill/hf/look/render/project/template/tts/audio + shims), IPC, Phase 0 spikes
design/      tokens.json — single source for Rust and CSS design tokens
scripts/     design token generator, HyperFrames skills sync/lock verifier, template preview renderer, app icon generator, runtime staging, bundle verifier, release manifest, third-party notices generator
packaging/   node-runtime.json (Node 24.24.0 per-target URLs + SHA-256) and licenses.json (notice manifest)
docs/adr/    Architecture decision records
docs/snapshots/phase-1/  Reviewed dark/light headless reference snapshots (shell)
docs/snapshots/phase-2/  Reviewed workspace/player/timeline/export/engine snapshots
docs/snapshots/phase-3/  Reviewed Agents/dock/chat/permission/model-picker snapshots
docs/snapshots/phase-4/  Reviewed Skills/dock-skills/issues-dialog snapshots
docs/snapshots/phase-5/  Reviewed Templates gallery/detail/form/empty/error snapshots
docs/snapshots/phase-6/  Reviewed Voices/voiceover snapshots
docs/snapshots/phase-7/  Reviewed Music/audio/timeline inspector snapshots
docs/snapshots/phase-8/  Reviewed timeline editing/selection snapshots
docs/snapshots/phase-8b/ Reviewed live preview stage/fallback snapshots
docs/snapshots/phase-9/  Reviewed Settings updates/repair, licenses and diagnostics dialog snapshots
docs/snapshots/phase-10/ Reviewed website screenshots + qa-report.json (routes and download/changelog states, dark/light, 1440/390)
docs/templates.md         Template authoring, variable schema, clone semantics and previews
docs/tts.md               Local Kokoro TTS component, voice catalog, tts-host, CLI, voiceovers
docs/audio.md             Music library, bundled loops, root audio clips, inspector, conflict policy and audio context
docs/timeline-editing.md  Selection context chip, drag/trim/flags/reorder/delete, history undo/redo and conflict policy
docs/live-preview.md      Live scrub preview engine, benchmark gate, controls and fallback
docs/release.md           Packaging layout, runtime staging/resolution, CI/release workflows, update check, diagnostics and notices
docs/release-checklist.md Automated + clean-VM manual release checklist and publishing steps
docs/licenses.md          Third-party notice manifest, generator checks and license notes
docs/web.md               Website routes, release API contract/caching, asset sync, QA and commands
docs/skills.md            Skill authoring, bundled HyperFrames sync and context injection
docs/cli.md               Agent-facing `framekit` CLI reference
test-fixtures/           Checked-in MP4/WAV + HyperFrames fixture projects for tests
```

The repository uses Bun/Turborepo for the JS/TS workspace (`apps/*`, `services/*`) and a root Cargo workspace for Rust (`apps/desktop`, `crates/framekit-core`).

## Requirements

- **Rust** 1.99.1 + Cargo
- **Rune CLI** (from the pinned Rune checkout): `cargo install --path "/Users/ankur/Web Dev/Projects/rune/crates/rune-cli"` (or pinned `cargo install --git https://github.com/anomalyco/rune --rev 080b6271e3f0d3e15b2d7c0a718265217a6a8084 rune-cli`); ensure `~/.cargo/bin` is on `PATH`
- Optional: Dioxus CLI `0.7.10` for `rune dev` hot patching (`cargo install dioxus-cli --version 0.7.10 --locked`). Without it, use `rune dev --mode restart` / `cargo run`. Note `/usr/local/bin/dx` on this machine is Deno's `dx`, not Dioxus.
- **Node.js 24+** (runtime sidecars, tests) and **Bun 1.4.5** (workspace installs)
- **macOS/Windows/Linux** Rust toolchain. The app installs its own Chrome headless shell `158.0.8127.107` and FFmpeg/FFprobe `6.1.1` into `<dataDir>/runtime/components/`; tests and Phase 0 spikes may use the system FFmpeg/HyperFrames Chrome cache when present.

## Setup

```sh
bun install
```

For Rust in this environment, `cargo` fetches the pinned Rune crate from GitHub (or uses a local mirror/offline cache). `rune check` validates the pin.

## Commands

Run from the repository root unless noted:

| Command                                                                                                                             | Description                                                                                                                                                                                                                        |
| ----------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `bun run tokens:generate`                                                                                                           | Regenerate Rust + CSS tokens from `design/tokens.json`                                                                                                                                                                             |
| `bun run tokens:check`                                                                                                              | Fail if generated tokens are stale                                                                                                                                                                                                 |
| `bun run skills:check`                                                                                                              | Verify bundled HyperFrames skills lock/hashes/offline patches (`node scripts/sync-hyperframes-skills.mjs --check`)                                                                                                                 |
| `bun run runtime:test`                                                                                                              | Run runtime tests (IPC, media-host lint/render/look/export/cancel/waveform, agent-host harness/ACP/session/permission/crash tests, Phase 0 spikes), serialized (`--test-concurrency=1`) because HyperFrames locks renders per user |
| `bun run runtime:build`                                                                                                             | Compile `services/runtime` TypeScript to `dist/` (`tsc -p tsconfig.build.json`)                                                                                                                                                    |
| `bun run licenses:generate` / `bun run licenses:check`                                                                              | Regenerate / verify `THIRD_PARTY_NOTICES.md` and bundled `licenses/notices.json` from `packaging/licenses.json` + `cargo metadata`                                                                                                 |
| `bun run stage:runtime -- --target macos-x64 --out target/bundle-runtime/macos-x64`                                                 | Stage Node 24.24.0 + compiled runtime + hoisted production `node_modules` for a bundle target                                                                                                                                      |
| `bun run verify:bundle -- --app target/bundle/Framekit.app --target macos-x64`                                                      | Verify a packaged bundle headlessly from a clean `FRAMEKIT_HOME` (resources, runtime imports, snapshot, bundled CLI)                                                                                                               |
| `bun run web:assets:check` / `bun run web:assets:sync`                                                                              | Verify / regenerate website template covers, previews, real app captures, icons, fonts and notices from repository sources                                                                                                         |
| `bun run web:qa`                                                                                                                    | Headless Chrome visual/accessibility QA of the website against a fixture release API; writes 36 PNGs + `qa-report.json` to `docs/snapshots/phase-10/`                                                                              |
| `bun --filter api test` / `bun --filter web test`                                                                                   | API release normalization/cache/redirect tests and web platform/API-client/SSR view tests                                                                                                                                          |
| `node scripts/release-manifest.mjs --dir <dir> --tag <tag> --out release-manifest.json`                                             | Write `.sha256` sidecars and a release manifest for collected artifacts                                                                                                                                                            |
| `cargo run -p framekit-desktop`                                                                                                     | Launch the Rune desktop window                                                                                                                                                                                                     |
| `cargo test --workspace`                                                                                                            | Rust domain + headless Rune tests (store, settings, timeline parser, downloader, queue, player/timeline, Agents/dock UI, desktop→agent-host fake-harness roundtrip; opt-in real render roundtrip)                                  |
| `cargo test -p framekit-desktop --features spike`                                                                                   | Also run Phase 0 Rune capability spike tests (Player/Thumbnails, subprocess channel, etc.)                                                                                                                                         |
| `cargo clippy --workspace --all-targets -- -D warnings`                                                                             | Rust lint (clean)                                                                                                                                                                                                                  |
| `cargo fmt --all -- --check`                                                                                                        | Rust formatting check                                                                                                                                                                                                              |
| `rune check`                                                                                                                        | Verify Rune pin/patches and `cargo check`                                                                                                                                                                                          |
| `(cd apps/desktop && rune bundle --dry-run --json)`                                                                                 | Validate bundle plan/resources without building or signing                                                                                                                                                                         |
| `cargo run -p framekit-desktop -- --snap target/snaps/home.png --scene home-projects --size 1440x900 --tree target/snaps/home.json` | Headless PNG + element tree (see scenes below; also `--size 1120x720`, `--theme light`, `--chrome`)                                                                                                                                |
| `bun run check` / `bun run lint` / `bun run format`                                                                                 | Biome lint/format/import sorting (JS/TS/JSON/CSS; bundled GSAP/fonts and generated files are excluded)                                                                                                                             |
| `bun run dev`                                                                                                                       | Start both existing Cloudflare dev servers (web 5173, api 8787)                                                                                                                                                                    |
| `bun run build`, `bun run check-types`                                                                                              | Build / typecheck workspace apps                                                                                                                                                                                                   |

### Desktop scenes and reference snapshots

Headless scenes (`--list-scenes` prints them): Phase 1 shell scenes (`home-empty`, `home-projects`, `home-broken`, `project`, `templates`, `voices`, `skills`, `agents`, `settings`, `onboarding`, `onboarding-step2`, `onboarding-step3`, `new-project`, `rename`, `confirm-delete`, `toast`) plus Phase 2 (`workspace-no-engine`, `workspace-installing`, `workspace-no-preview`, `workspace-preview`, `workspace-playing`, `workspace-rendering`, `workspace-stale`, `workspace-error`, `export-dialog`, `export-progress`, `settings-components`, `settings-components-installed`, `onboarding-engine`) and Phase 3 (`agents-signing-in`, `agents-diagnostics`, `agents-error`, `onboarding-agent`, `settings-agents`, `dock-empty`, `dock-chat`, `dock-streaming`, `dock-permission`, `dock-model-picker`, `dock-signed-out`, `dock-missing`, `dock-outdated`, `dock-error`, `dock-crash`), Phase 4 (`skills-hyperframes`, `skills-extras`, `skills-disabled`, `skills-empty-extras`, `dock-skills-popover`, `dock-project-updated`, `issues-dialog`, `issues-unavailable`) and Phase 5 (`templates-detail`, `templates-social`, `templates-list-detail`, `templates-filter`, `templates-form`, `templates-form-errors`, `templates-form-media`, `templates-form-large`, `templates-empty`, `templates-error`) Phase 6 (`voices-missing`, `voices-installing`, `voices-repair`, `voices-preview`, `voices-generating`, `voices-result`, `voices-error`, `voices-remove-confirm`, `voiceover-dialog`, `voiceover-result`, `voiceover-unavailable`, `home-setup-voice`), Phase 7/8/8b scenes (music library/timeline, live stage/fallback, timeline selection/drag/delete/music) and Phase 9 (`settings-update`, `settings-update-current`, `settings-update-error`, `settings-repair`, `home-repair`, `licenses-dialog`, `diagnostics-dialog`). The bare `agents`, `skills`, `templates` and `voices` scenes render the real Agents, Skills, Templates and Voices screens.

Use an isolated data folder for snapshots so they never touch your real library:

```sh
FRAMEKIT_HOME=/tmp/framekit-snap cargo run -p framekit-desktop -- \
  --snap target/snaps/home-dark.png --scene home-projects --size 1440x900 --scale 1 --theme dark --chrome
```

Reviewed reference snapshots live in [`docs/snapshots/phase-1/`](docs/snapshots/phase-1/) through [`docs/snapshots/phase-9/`](docs/snapshots/phase-9/). Phase 9 snapshots were rendered with `FRAMEKIT_APP_RESOURCES=apps/desktop/resources` and `FRAMEKIT_NODE=target/bundle-runtime/macos-x64/node/node` so the license dialog and diagnostics report show bundled data and Node 24.24.0.

### Desktop app architecture (Phase 5)

- `apps/desktop/src/main.rs` — `AppSpec`, scenes, native menu wiring, fonts and color scheme.
- `apps/desktop/src/state.rs` — `AppState`, `Startup`, headless scenes, toast expiry and poll loop.
- `apps/desktop/src/actions.rs` — shared state transitions used by buttons, dialogs, menus and tests.
- `apps/desktop/src/theme.rs` — dark/light `Palette` mapped from tokens into `rune-kit::Kit`; bundled font bytes.
- `apps/desktop/src/menu.rs` — native File / View / Help menus (New Video `Cmd/Ctrl+N`, Settings `Cmd/Ctrl+,`, appearance, toggle sidebar, toggle agent dock `Cmd/Ctrl+J`, run setup again).
- `apps/desktop/src/media.rs` — Node media-host supervisor thread (stdin commands, stdout JSON-RPC, stderr log to `<dataDir>/logs/media-host.log`) and background event channel.
- `apps/desktop/src/workspace.rs` — workspace state: preview cache key/auto render, render queue dispatch, native `Player` sync/time restore, transport actions, timeline zoom/scrub/follow, thumbnails, waveforms, export dialog/history, component install/verify/remove.
- `apps/desktop/src/agent.rs` — Node `agent-host` supervisor thread (stdio JSON-RPC, stderr log to `<dataDir>/logs/agent-host.log`) and DTOs for harness cards/catalogs/sessions/events.
- `apps/desktop/src/agent_state.rs` — harness cards/catalog state, dock session lifecycle, prompt send/cancel/permission/attachment actions, context payload for prompts, transcript restore, error mapping, Phase 3 scene fixtures.
- `apps/desktop/src/skills_state.rs` + `apps/desktop/src/views/skills.rs` — Skills screen state/actions (install from folder, enable/disable, remove) and dock skills chip/panel.
- `crates/framekit-core/src/skills.rs` — skill front matter/manifest loading, validation, layers, dependency ordering, state, folder install/remove.
- `crates/framekit-core/src/agent_context.rs` — deterministic `<framekit_context>` block, fingerprint, change diff.
- `services/runtime/src/cli/` + `bin/framekit.mjs` — agent-facing CLI and shims; `src/media/hyperframes.ts` shares managed env/args with media-host.
- `scripts/sync-hyperframes-skills.mjs` + `scripts/hyperframes-skills.lock.json` — pinned HyperFrames skill sync and drift check.
- `crates/framekit-core/src/templates.rs` — template manifest/HTML contract validation, typed variable validation, safe value application, clone + `.framekit/template.json`, AGENTS/design generation.
- `apps/desktop/src/templates_state.rs` + `apps/desktop/src/views/templates.rs` — Templates catalogue/covers/filters/preview player, use-template form, clone flow and dialog.
- `apps/desktop/resources/templates/` — Launch Promo, Social Reel, Kinetic Title, List Explainer with local fonts/GSAP, covers and previews; `scripts/render-template-previews.mjs` regenerates covers/previews.
- `apps/desktop/src/views/workspace.rs` — topbar (project actions, Agent toggle, preview status, Export…), Stage (player/error/no-preview/rendering/engine setup), compact-aware transport bar, timeline dock, export dialog, workspace keyboard shortcuts (incl. `Cmd/Ctrl+J` and Escape for dock popups/permissions).
- `apps/desktop/src/views/agent_dock.rs` — workspace agent dock (harness menu, model picker trigger + searchable model dialog, dependent option menus, chat timeline, permission cards, composer/attachments) and its resize handle.
- `apps/desktop/src/views/agents.rs` — Agents screen cards/actions/diagnostics and Settings Agents section.
- `apps/desktop/src/views/` — custom titlebar-aware rail shell, Home/Projects, workspace + agent dock, Agents, Settings (Agents + Components), Onboarding (engine + agent steps), placeholders, dialogs (incl. Add link reference), shared widgets.
- `apps/desktop/src/tests.rs` — Phase 1 headless UI tests (`T1-*`) and Phase 2 video pipeline tests (`T2-*`, incl. opt-in real desktop→media-host preview+export).
- `apps/desktop/src/agent_tests.rs` — Phase 3 tests (`p3_*`): Agents/onboarding/settings wiring, dock layout/resize/collapse/shortcut, model picker, chat/tool/plan/permission/crash views, transcript restore, and a real desktop→agent-host roundtrip against the fake ACP harness.
- `apps/desktop/src/phase4_tests.rs` — Phase 4 tests (`p4_*`): bundled catalogue/lock, folder install/enable/remove, Skills screen clicks, context payload, issues lint/check events, watcher timeline refresh, dock skills panel/notice, layout fit.
- `apps/desktop/src/phase5_tests.rs` — Phase 5 tests (`p5_*`): gallery/filter/detail/empty/error, form validation/media copy/clone → workspace with pre-filled agent prompt, Escape/Enter, large-form scroll, scene fit.
- `apps/desktop/src/phase6_tests.rs` — Phase 6 tests (`p6_*`): Voices screen states/search/default/speed/remove/setup/onboarding/settings wiring, voiceover insertion into a workspace project (clip, lanes, duration extension, rollback), dialog prefill/Escape/unavailable, and a real tts-host roundtrip (generate → preview cache → insert) when the cached Kokoro model is available.
- `apps/desktop/src/phase7_tests.rs` — Phase 7 tests (`p7_*`): Music & audio dialog states/engine action, WAV/compressed import rules, add at playhead, reference-protected removal, preview playback, bundled CC0 loop import, timeline audio inspector volume/mute/trim/duplicate/replace/remove, project duration extension, probe error/retry and voiceover section, agent audio context + core skill policy, and 1120×720 fit.
- `apps/desktop/src/phase8_tests.rs` — Phase 8a tests (`p8_*`): selection chip/Ask agent/timecode/Escape/prompt context+clear, pointer drag move/trim/snap/undo/redo buttons+shortcuts, invalid overlap/conflict/expression detach, clip flags/lock/delete-confirm/track reorder/history persistence across reopen, and scene fit at 1440×900 and 1120×720.
- `crates/framekit-core/tests/timeline_edit_test.rs` — Phase 8a core: minimal-diff edits with markup preservation + HyperFrames lint, overlap/range/media/lock/expression guards, history undo/redo/conflict/duplicate exclusion, selection context snapshot/diff.
- `apps/desktop/src/phase8b_tests.rs` — Phase 8b tests (`p8b_*`): schema v5 + Settings toggle, live open params/seek coalescing/frame decode, live playback clock/seek/step/loop/toggle, fallback banner + Retry reopen, live scenes/docked compact keys.
- `services/runtime/src/live/preview.ts` + `test/live-preview.test.ts`: loopback server/runtime injection/CDP engine; Chrome-dependent tests skip when unavailable; `scripts/bench-live-preview.mjs` writes `docs/live-preview-gate.json`.
- `apps/desktop/src/runtime_paths.rs` — packaged sidecar resolution (`FRAMEKIT_*` overrides → `<app_resources>/runtime/{node,dist}` → dev `services/runtime/src`); `framekit_core::paths::app_resources_dir_for` handles macOS/Windows/Linux bundle layouts; `bundled_node_candidates` finds the staged Node binary.
- `apps/desktop/src/release_state.rs` — `UpdateUi` background/manual checks, `install_fake_update` scene/test helper, full `diagnostics_report` (component/harness rows + redacted logs), Copy/Save/Open-report actions, bundled license loading, `open_external_url`.
- `crates/framekit-core/src/{logging,update,licenses}.rs` — redacted 1 MiB × 1 rotation log writer, GitHub-release update parsing/version compare with HTTPS/loopback enforcement, bundled notices loader.
- `crates/framekit-core/src/diagnostics.rs` — full `diagnostics_report(DiagnosticsInput)` plus `diagnostics_text` compatibility.
- `apps/desktop/src/views/settings.rs` + `views/dialogs.rs` — Settings order (Appearance, Updates, Projects folder, Agents, Voice, Video engine, Setup checklist, Diagnostics, About), repair alert (`settings-repair-alert` / `settings-repair-engine`), update card/banner (`settings-updates`, `settings-update-check`, `settings-update-available`, `settings-update-open`, `settings-update-copy`, `settings-update-latest`, `settings-update-error`), Diagnostics buttons (`settings-open-diagnostics`, `settings-save-diagnostics`, `settings-copy-diagnostics`), Licenses button (`settings-licenses`), dialogs `licenses-dialog-dialog` and `diagnostics-dialog-dialog`; Help menu adds Check for Updates / Diagnostics Report… / Third-party Licenses….
- `packaging/{node-runtime,licenses}.json`, `scripts/{stage-runtime,verify-bundle,release-manifest,generate-app-icon,build-third-party-notices}.mjs`, `.github/workflows/{ci,release}.yml`, `apps/desktop/icons/framekit.{png,icns,ico}` — packaging/release pipeline and notices.
- `apps/desktop/src/phase9_tests.rs` — Phase 9 tests (`p9_*`): update card/banner/error, license dialog entries + Escape, diagnostics report/redaction/copy/save keys, component repair detection + Settings alert/actions, icon assets, packaging manifests.

### Data and project folders

- **Data dir:** `FRAMEKIT_HOME` override → macOS `~/Library/Application Support/Framekit` → Windows `%APPDATA%/Framekit` → Linux `$XDG_DATA_HOME/framekit`. Override `FRAMEKIT_APP_RESOURCES` to simulate bundled resources in tests.
- **Settings:** `<dataDir>/settings.json` — `schemaVersion: 6`, `theme` (`system|light|dark`), `projectsDir` (`null` = default), `railExpanded`, `railWidth` (176–264 px; default 208; collapsed 64), `onboardingComplete`, `lastScreen`, `lastProjectId`, `autoPreview`, `homeLayout`, `previewDebounceMs` (default 800), `lastExportQuality` (`looks` default), `timelineHeight`, `timelineCollapsed`, `agentHarness`, `agentModels` (harness → model id), `harnessOverrides` (harness → executable path), `agentDockWidth` (360; clamped 300–520), `agentDockCollapsed`, `defaultVoice`, `ttsSpeed`, `livePreview` (off by default), `checkForUpdates` (off by default; opt-in startup update check). Older schemas load with defaults. Written atomically; corrupt files are quarantined as `settings.json.corrupt-<timestamp>` with a visible warning toast.
- **Projects:** default `<dataDir>/projects`; each project is `<projectsDir>/<slug>-<shortid>/` with display name preserved (slashes/emoji allowed) and a filesystem-safe slug. Deleting moves the folder to the app-managed `<dataDir>/trash/` (recoverable).
- **Scaffold:** `index.html` (valid blank HyperFrames composition with GSAP 3.14.2 vendored at `assets/vendor/gsap.min.js` — offline, no network references), `design.md`, `AGENTS.md`, `.framekit/project.json`, `assets/`, `references/`, `renders/`, `preview/`, `.framekit/cache/`, `.framekit/sessions/`. A test runs `hyperframes lint --json` and expects zero errors and warnings.
- **Broken entries:** folders with missing/corrupt `.framekit/project.json` are listed under "Projects needing attention" instead of disappearing; they can be revealed or moved to trash.
- **Managed engine components:** `<dataDir>/runtime/components/<id>/<version>/` with `.framekit-component.json` receipts and executable SHA-256s. The bundled manifest pins per-target HTTPS URLs/sizes/hashes (`crates/framekit-core/resources/components.json`); downloads are staged, checksum-verified, safely extracted, atomically swapped, and can be verified/repaired/removed from Settings.
- **Preview and export caches:** `preview/cache/<cacheKey>.mp4` (immutable, played by the native player), `preview/preview.mp4` (atomically swapped canonical copy), `.framekit/cache/preview.json` (cache key, dimensions, fps, bytes, renderedAt), `.framekit/cache/waveforms/<sha256>-<bins>.json`, and `.framekit/renders.json` (export history with path/size/duration/dimensions/fps/quality/sha256). Exports are written to unique timestamped files under `renders/`.

### Design tokens and fonts

- `design/tokens.json` → `cargo` constants in `crates/framekit-core/src/tokens.rs` and CSS variables in `apps/web/app/generated/tokens.css`.
- **Outfit Variable** (UI/headings) and **IBM Plex Mono Regular/Medium** (timecode/code) are bundled under `apps/desktop/resources/fonts/` with their SIL OFL license files and wired via `AppSpec::fonts` / `families`.
- Dark/light palettes and layout metrics (including rail width limits) live in `design/tokens.json` and map through `apps/desktop/src/theme.rs`; light accent/mint/warning were tuned in Phase 1 for WCAG AA contrast on buttons and surfaces.

### Video pipeline (Phase 2)

- **Project watching:** `framekit-core::watcher` watches each open project (recursive `notify`), ignores `preview/`, `renders/`, `.framekit/`, `.hyperframes/`, `node_modules/`, `.git/`, `.turbo/` and temp files, and debounces edits (`previewDebounceMs`, 800 ms default) into one refresh.
- **Preview:** when the engine is ready and `autoPreview` is on, opening a project or editing files computes a content+version cache key and schedules a draft HyperFrames render (project fps, 1 worker). A stale preview stays playable while rendering; only a successful render swaps in the new versioned file and the player restores the previous time/play state.
- **Exports:** the export dialog offers Draft/Looks/Delivery quality and 24/30/60 fps, writes to `renders/<slug>_<timestamp>.mp4`, reports phase/percent progress, cancels cleanly (keeping earlier exports) and appends `.framekit/renders.json`. Export requests preempt previews in the single render queue.
- **Native player:** Rune `Player::file` on the versioned preview with play/pause, start/end, ±1 frame (`Player::step`), speed, volume/mute, loop, fit mode, fullscreen and mono timecode/fps. Shortcuts: Space/K play-pause, ←/→ step (Shift = 1 s), Home/End, M mute, L loop (inactive while a dialog is open or text field has focus).
- **Timeline:** parser reads HyperFrames `index.html` (`data-composition-id`, timed clips, track indexes, `data-composition-src`, media start/volume, section hidden/muted/locked, simple reference expressions), producing tracks/clips and non-fatal warnings. The dock shows a ruler, Rune `Thumbnails` frame strip for the visible window, clip lanes colored by track role, media-host waveforms for audio clips, a draggable playhead (`seek_fast` while dragging, exact `seek` on release), zoom/fit/follow and click selection readout (editing arrives in Phase 8).
- **media-host RPC:** `initialize`, `project.lint`, `preview.render`, `export.render`, `render.cancel`, `look`, `audio.probe`, `audio.waveform`. Rust passes managed Chrome/FFmpeg/ffprobe paths and private HyperFrames cache dirs; progress comes from HyperFrames `@hf-progress` lines. In development the desktop spawns `services/runtime/src/media-host.ts` with Node 24 (`FRAMEKIT_NODE` and `FRAMEKIT_MEDIA_HOST_ENTRY` override the binary/entry).

### Agent harnesses (Phase 3)

- **`agent-host` sidecar:** `services/runtime/src/agent-host.ts` (Node 24 stdio JSON-RPC 2.0; stdout protocol only, logs to stderr). Modules under `services/runtime/src/agent/`: data-driven harness definitions (`harness.ts`: OpenCode 2.6.7, Claude Code 2.1.308 via bundled `@agentclientprotocol/claude-agent-acp@0.119.2`, Antigravity 1.5.1, Codex 0.132.0 via bundled `@agentclientprotocol/codex-acp@2.17.0`), detection (`detect.ts`: PATH + GUI-safe install folders, symlinks, version probe/timeout), catalog normalization/cache (`catalog.ts`, 6 h TTL, 30 s→30 m backoff, `<dataDir>/agent-catalogs.json`), ACP connection/probe (`acp.ts`), sessions/transcripts (`session.ts`), Terminal sign-in launcher (`terminal.ts`, argv-only `0700` scripts in `<dataDir>/runtime/signin/`, polled every 2 s up to 15 min), attachments (`attachments.ts`), guidance (`guidance.ts`, `apps/desktop/resources/prompts/agent-guidance.md`) and redaction (`redact.ts`).
- **Methods:** `initialize`, `harness.scan`, `harness.locate`, `harness.sign_in`, `harness.cancel_sign_in`, `harness.logout`, `models.list`, `models.refresh`, `session.open`, `session.set_model`, `session.set_config_option`, `session.prompt`, `session.cancel`, `session.close`, `session.restore`, `permission.respond`, `diagnostics`, `shutdown`; notifications `harness.updated` and `session.event` (normalized events: `user_prompt`, `message_chunk`, `thought_chunk`, `tool_call`, `tool_call_update`, `plan`, `config_options`, `mode_update`, `usage`, `notice`, `permission_request`, `permission_resolved`, `session_error`, `turn_complete`). In development the desktop spawns `services/runtime/src/agent-host.ts` (`FRAMEKIT_NODE` / `FRAMEKIT_AGENT_HOST_ENTRY` override the binary/entry).
- **Credentials:** sign-in always runs the harness's own command in Terminal (or the adapter's ACP terminal auth method); Framekit never reads, copies or stores harness tokens. Login launchers are deleted on completion/cancel/timeout. Stderr tails, permission inputs and transcripts redact emails/tokens.
- **Models:** catalog options come from ACP `session/configOptions` (category `model`/`mode`/`thought_level`/`speed`), grouped options are flattened and deduped, legacy `models`/`modes` shapes adapted; `session.set_model` uses the model option's own id and refreshes dependent options.
- **Workspace dock:** 360 px default, drag 300–520 px, collapse via header/View menu/`Cmd/Ctrl+J`; searchable grouped model picker (105+ models); harness/status menu; chat timeline with Markdown, collapsible thinking, expandable tool rows, plan, notices, usage, errors with Restart; permission cards (Allow once/Always allow/Deny/Dismiss); multiline composer (`Cmd/Ctrl+Enter` send, Enter newline), attach references (`references/` copy), add link; blocked states for signed-out/outdated/missing/error; transcript restore ("Resume & send"). Main-column transport compacts below 720 px so controls stay clear of the dock at 1120×720.
- **Project files:** `.framekit/agent.json` (harness/model/sessionId), `.framekit/sessions/<sessionId>.jsonl` (append-only normalized transcript), `references/` (attachments, sanitized unique names, 25 MB / 10 per prompt).

### Skills, offline CLI and context loop (Phase 4)

- **Bundled skills:** `framekit/core` plus the official HyperFrames `0.10.63` core family (`framekit/hyperframes`, `-cli`, `-registry`, `media-use`) synced by `scripts/sync-hyperframes-skills.mjs` with recorded offline patches and a SHA-256 lockfile; all locked. See [docs/skills.md](docs/skills.md).
- **User skills:** **Skills → Add skill…** validates a folder (`SKILL.md` + optional `framekit.json`), copies it into `<dataDir>/skills/<owner>/<name>`, enables it and injects it into context; disable/enable persists in `<dataDir>/skills-state.json`; removal moves to `<dataDir>/trash/skills/`. Dependencies (`requires`) are ordered topologically.
- **`framekit` CLI (agent PATH):** `skill list/get/path`, `project info`, `hf <args>` (offline bundled HyperFrames wrapper with managed Chrome/FFmpeg, network subcommands blocked and telemetry/update checks disabled in an isolated config dir), `look --at` (still frames/contact sheet), `render` (atomic `renders/` output). `agent-host` creates per-session shims and a marked project `node_modules/.bin/hyperframes` shim so `npx hyperframes` works offline. See [docs/cli.md](docs/cli.md).
- **Guidance and context:** `apps/desktop/resources/prompts/system.md` is sent natively when the harness advertises `sessionCapabilities.systemPrompt`, else as a first-message `<framekit_instructions>` block. `<framekit_context>` (project facts, active skills + mandatory HyperFrames policy, TTS not installed, references, selection) is sent on the first prompt; `<framekit_context_note>` only when it changes; the full block is resent after ACP compaction. Told state persists in `.framekit/agent.json`.
- **Workspace loop:** watcher events refresh the timeline and mark preview stale, feed a “Project updated” dock notice, and trigger `project.lint` when the engine is installed. The topbar **Issues** pill opens a dialog with findings (severity, code, message, hint, relative file:line, snippet), **Recheck lint**, and a manual **Run full check** (`project.check`). The dock header shows a **Skills N** chip with an inline active-skills panel and link to the Skills screen.

### Templates (Phase 5)

- **Four bundled templates** under `apps/desktop/resources/templates/` (`launch-promo`, `social-reel`, `kinetic-title`, `list-explainer`) are complete offline HyperFrames projects with local Outfit/IBM Plex Mono `@font-face`, vendored GSAP, original placeholder media, a 640 px `cover.png` and a muted H.264 `preview.mp4`. All lint 0/0 and draft-render cleanly. See [docs/templates.md](docs/templates.md).
- **Gallery/detail:** search, aspect and length filters, cover cards, and a 340 px detail panel with a muted looping native `Player` preview (cover fallback), description, required skills, optional TTS note (List Explainer) and variable summary. Leaving the screen stops the preview.
- **Use-template dialog:** dynamic typed fields (text/longtext/color with swatches/number/boolean switch/enum chips/url/media pickers), inline field errors, scrollable body (450 px), Escape cancels/Enter creates. Media pickers filter by allowlist; chosen files are copied to `assets/template/<var>-<stem>-<hash>.<ext>`.
- **Clone:** values are baked into root `data-composition-variables` and safe fallbacks (HTML/JSON escaped), written to `.framekit/template.json`, and listed in AGENTS.md; source templates are never modified. Project metadata carries `template: {id, name, version}`.
- **Agent loop:** `<framekit_context>` lists template values and change notes report template value changes; after cloning the workspace opens with the agent dock expanded and the template prompt pre-filled in the composer (not sent). `framekit template info [--json]` reads the record.

### Timeline editing and selection context (Phase 8a)

- **Selection:** `ContextSelection` (`clip` or `timecode`) adds clip id/label/kind/track/range/
  source trim/file/selector/optional `data-hf-id` and playhead timecode/frame to agent context,
  TS parser accepts structured + legacy strings, composer shows a `TIMELINE` chip, `Ask agent`
  pre-fills an editable draft prompt; selection captures at prompt send and clears after success.
- **Direct edits:** shared `timeline_edit.rs` minimal attribute patches (`data-start`/duration/
  source trim/track index/`muted`/`hidden`/`data-locked`) with parser re-validation and guards;
  drag move/trim/lane change with snapping and live draft color, delete confirmation, adjacent
  track reorder, expression detach notice, locked clip/track protection.
- **History:** `.framekit/history` snapshots for `index.html` + `.framekit/project.json` on every
  timeline/audio edit; toolbar undo/redo buttons, Edit menu `mod+z` / `mod+shift+z`, conflict-safe
  restore ignoring volatile metadata timestamps, 50-entry cap, duplicate/render-key exclusion.
- **Layout:** narrow main column (`<760 px`, e.g. dock open at 1120×720) uses compact timeline
  toolbar and icon-only inspector controls; all Phase 8a scenes have 0 `--chrome` overlaps.
### Live scrub preview (Phase 8b)

- **Opt-in `Live` toggle** (timeline toolbar chip + Settings → About → Live scrub preview) persisted
  in schema v5 `livePreview`; default off. Requires the managed video engine.
- **Engine:** `media-host` `live.open`/`live.seek`/`live.close` serves the project over a
  loopback token URL with injected HyperFrames runtime + deterministic text rendering, launches
  managed headless Chrome with external hosts blocked and audio muted, seeks via
  `window.__player.renderSeek` (or `__timelines` fallback), and returns JPEG frames under
  `<dataDir>/runtime/live-preview/<session>/` (max edge 960, quality 82).
- **Stage/transport:** images decoded via Rune `ImageCache` drawn with `.pixels_fit`; top strip
  `Live preview · muted audio` plus time and ms/frame; transport play/pause, speed, loop, scrubbing,
  seek and frame stepping use a live clock; one in-flight seek with latest-time coalescing.
- **Fallback:** any open/seek failure, media-host exit, missing engine or 20 s timeout clears the
  frame, stops live playback, shows the rendered draft preview with a warning banner and **Retry
  live** button; the Phase 2 rendered preview remains the export/audio path.
- **Gate:** `bun run live:bench` measured median 63.5 ms / p95 79.6 ms, avg PSNR 31.84 dB, avg
  SSIM 0.9787, ~51 MB RSS on `render`, `tracks` and `launch-promo`; see
  [docs/adr/0015-live-preview-gate.md](docs/adr/0015-live-preview-gate.md) and
  [docs/live-preview-gate.json](docs/live-preview-gate.json). Reviewed snapshots in
  `docs/snapshots/phase-8b/` (4 scenes × dark/light × 1440×900/1120×720, 0 overlaps).

### Music and audio (Phase 7)

- **Library:** `assets/music` imports (50 MB cap, SHA-256 dedupe, sanitized names) recorded in
  `.framekit/audio.json`; bundled CC0 loops `ember-pulse.wav` and `paper-horizon.wav` from
  `apps/desktop/resources/music/` generated by `scripts/generate-audio-samples.mjs`.
- **Editing:** shared `crates/framekit-core/src/audio_clip.rs` minimal-diff root `<audio>`
  inserter/updater/remover/duplicator and lane chooser; `audio.rs` transactional project edits
  with SHA-256 conflict detection; shared HTML goldens under `test-fixtures/audio/html/` asserted
  by Rust and Node tests.
- **UI:** **Music & audio** dialog (`music-dialog`) for library, preview, add-at-playhead,
  bundled loops, voiceover assets and engine/error states; timeline toolbar **+ Music** and
  library buttons; inline audio clip inspector (`audio-inspector`) for volume/mute/trim/
  duplicate/replace/remove; trim-aware waveform slices and waveform errors with retry.
- **Agent/CLI:** `framekit audio add`, audio context block/change notes (music and voiceover files
  with clip trim/volume/muted/lane summaries) and `framekit/core` music policy/no-touch rules.

### Music and audio (Phase 7)

- **Library:** `assets/music` imports (50 MB cap, SHA-256 dedupe, sanitized names) recorded in
  `.framekit/audio.json`; bundled CC0 loops `ember-pulse.wav` and `paper-horizon.wav` from
  `apps/desktop/resources/music/` generated by `scripts/generate-audio-samples.mjs`.
- **Editing:** shared `crates/framekit-core/src/audio_clip.rs` minimal-diff root `<audio>`
  inserter/updater/remover/duplicator and lane chooser; `audio.rs` transactional project edits
  with SHA-256 conflict detection; shared HTML goldens under `test-fixtures/audio/html/` asserted
  by Rust and Node tests.
- **UI:** **Music & audio** dialog (`music-dialog`) for library, preview, add-at-playhead,
  bundled loops, voiceover assets and engine/error states; timeline toolbar **+ Music** and
  library buttons; inline audio clip inspector (`audio-inspector`) for volume/mute/trim/
  duplicate/replace/remove; trim-aware waveform slices and waveform errors with retry.
- **Agent/CLI:** `framekit audio add`, audio context block/change notes (music and voiceover files
  with clip trim/volume/muted/lane summaries) and `framekit/core` music policy/no-touch rules.

### Local TTS and voiceovers (Phase 6)

- **Component:** managed `kokoro` component (Kokoro-82M q8 ONNX, pinned HF revision, 32 files: 4 model/tokenizer + 28 voice `.bin`s) at `<dataDir>/runtime/components/kokoro/1.0.0/` with per-file SHA-256, progress/cancel, verify/repair/remove. Manifest adds multi-file component support and `.hf.co`/`huggingface.co` hosts. See [docs/tts.md](docs/tts.md).
- **`tts-host`:** Node 24 sidecar loads `kokoro-js` fully offline with the `patches/kokoro-js@1.2.1.patch` voices-dir patch (`FRAMEKIT_KOKORO_VOICES_DIR`), chunks scripts under 600 chars/120 words, synthesizes with 180 ms pauses, writes canonical 24 kHz mono PCM16 WAV without FFmpeg, caches previews under `tts-cache/previews/`, and supports cooperative cancel.
- **Voices screen:** missing hero with one-click install, installing progress/cancel, repair card, installed status (Verify/Remove), searchable voice library (28 English voices grouped by language, recommended/default badges, per-voice preview with cache), composer (default voice, speed presets + slider, script count, generate/cancel progress, result playback, project picker + start seconds + insert). Settings gains a Voice card; Home/onboarding show real voice readiness.
- **Workspace dialog:** `Voiceover…` opens a composer at the playhead (template `voiceover_script` prefill; blocked state opens Voices). Insertion adds a root-level `<audio class="clip">` before the root closing tag, copies the WAV + sidecar JSON to `assets/voice/`, chooses/reuses a non-overlapping track lane, extends root/project duration when needed, and refreshes workspace timeline/waveform/lint/preview.
- **Agent/CLI:** `framekit tts` (`--voice default`, `--speed`, `--output`, `--text-file`, `--metadata`, `--list-voices`, `--json`), blocked `framekit hf tts`, context `TTS:` lines + change notes, and patched vendored `media-use` TTS guidance.

### Phase 0 spikes

Spikes live under `services/runtime/spikes/` and are documented in `docs/adr/`:

```sh
cd services/runtime
node spikes/acp-spike.mjs                  # fake ACP agent end-to-end
node spikes/acp-spike.mjs --real opencode  # opt-in read-only OpenCode 2.6.7 probe
node spikes/hyperframes-spike.mjs          # lint + draft render + snapshot + ffprobe (0.10.63)
node spikes/kokoro-spike.mjs --download    # fetch pinned q8 model once, then offline synthesis
```

- Kokoro model files are cached in `services/runtime/.cache/kokoro` (git-ignored). The spike test skips if the model is absent; run with `--download` first.
- The Phase 0 spike still uses HyperFrames' own cache under `~/.cache/hyperframes/chrome`; the desktop app now passes managed component paths and a private `<dataDir>/runtime/hyperframes-cache` to media-host so renders use the installed Chrome headless shell `158.0.8127.107` and FFmpeg 6.1.1.
- Runtime services execute with Node 24. `.ts` files use Node's native type stripping; `services/runtime/build` emits `dist/` for packaging.

## Cloudflare apps

Each app has its own `cloudflare.config.ts` and is built with the Cloudflare Vite plugin (no Wrangler files). `apps/api` binds `GITHUB_REPO` (`Ankur02Sarkar/Frame-Kit`) and optional `GITHUB_TOKEN` (secret); `apps/web` binds `API_ORIGIN` (default `http://127.0.0.1:8787`, overridable with `FRAMEKIT_API_ORIGIN` for QA). The site has no service binding or dev proxy to the API. Authenticate once with `cf auth login`. Verify builds without deploying:

```sh
bun run --filter web deploy --dry-run
bun run --filter api deploy --dry-run
```

Bindings and Worker settings live in each app's `cloudflare.config.ts`; generated types go to `.cloudflare/types` and are ignored by Git. See [docs/web.md](docs/web.md) for the routes, release API contract/caching, asset sync and visual QA; release asset naming is normalized by the API and `scripts/release-manifest.mjs`, and the release workflow publishes the final manifest.

## Links

- [docs/snapshots/phase-1](docs/snapshots/phase-1) — reviewed headless shell snapshots
- [docs/snapshots/phase-2](docs/snapshots/phase-2) — reviewed workspace/player/timeline/export/engine snapshots
- [docs/snapshots/phase-3](docs/snapshots/phase-3) — reviewed Agents/dock/chat/permission/model-picker snapshots
- [docs/snapshots/phase-4](docs/snapshots/phase-4) — reviewed Skills/issues/dock snapshots
- [docs/snapshots/phase-5](docs/snapshots/phase-5) — reviewed Templates gallery/detail/form/empty/error snapshots
- [docs/snapshots/phase-10](docs/snapshots/phase-10) — reviewed website screenshots and QA report
- [docs/web.md](docs/web.md) — website routes, release API and visual QA
- [docs/templates.md](docs/templates.md) — template authoring, variable schema, cloning and previews
- [docs/tts.md](docs/tts.md) — local Kokoro TTS component/voices, tts-host, CLI and voiceover insertion
- [docs/audio.md](docs/audio.md) — music library, bundled CC0 loops, root audio editing, inspector, `framekit audio add` and agent audio context
- [docs/timeline-editing.md](docs/timeline-editing.md) — selection context, pointer drag/trim/snap, clip flags, track reorder, delete, history and conflict rules
- [docs/live-preview.md](docs/live-preview.md) — live scrub preview engine, gate benchmark, controls and fallback
- [docs/skills.md](docs/skills.md) — skills system and authoring guide
- [docs/cli.md](docs/cli.md) — agent-facing CLI reference
- [docs/adr/0001-desktop-rune.md](docs/adr/0001-desktop-rune.md)
- [docs/adr/0002-video-hyperframes.md](docs/adr/0002-video-hyperframes.md)
- [docs/adr/0003-agent-acp-node-host.md](docs/adr/0003-agent-acp-node-host.md)
- [docs/adr/0004-tts-kokoro.md](docs/adr/0004-tts-kokoro.md)
- [docs/adr/0005-components-and-packaging.md](docs/adr/0005-components-and-packaging.md)
- [docs/adr/0006-design-tokens.md](docs/adr/0006-design-tokens.md)
- [docs/adr/0007-rune-capabilities.md](docs/adr/0007-rune-capabilities.md)
- [docs/adr/0008-video-pipeline.md](docs/adr/0008-video-pipeline.md)
- [docs/adr/0009-agent-host.md](docs/adr/0009-agent-host.md)
- [docs/adr/0010-skills-context-loop.md](docs/adr/0010-skills-context-loop.md)
- [docs/adr/0011-templates.md](docs/adr/0011-templates.md)
- [docs/adr/0012-tts-host.md](docs/adr/0012-tts-host.md)
- [docs/adr/0013-music-audio.md](docs/adr/0013-music-audio.md)
- [docs/adr/0014-timeline-editing-history.md](docs/adr/0014-timeline-editing-history.md)
- [docs/adr/0015-live-preview-gate.md](docs/adr/0015-live-preview-gate.md)
- [docs/adr/0016-packaging-runtime.md](docs/adr/0016-packaging-runtime.md)
- [docs/adr/0017-web-release-api.md](docs/adr/0017-web-release-api.md)

### Packaging, diagnostics and updates (Phase 9)

- **Bundle:** `apps/desktop/rune.toml` sets icon/copyright/min_macos; the release command adds the staged runtime via `--resource <stage>:resources/runtime`. See `docs/release.md` for layouts, staging, pruning, resource discovery and CI/release workflows.
- **Runtime resolution:** `apps/desktop/src/runtime_paths.rs`; packaged bundles launch `<app_resources>/runtime/node/node` with `runtime/dist/*.js`; dev uses `node` + `services/runtime/src/*.ts`; overrides `FRAMEKIT_NODE`, `FRAMEKIT_MEDIA_HOST_ENTRY`, `FRAMEKIT_AGENT_HOST_ENTRY`, `FRAMEKIT_TTS_HOST_ENTRY`.
- **Logs/diagnostics:** `<dataDir>/logs/*.log` rotated at 1 MiB with one backup and redacted (emails/tokens/URL creds); Settings Diagnostics inline report + `diagnostics-dialog-dialog` (Open report / Copy / Save…) plus Help → Diagnostics Report…; reports include Node/runtime version, components with installed/repair/missing states + paths/bytes, harness rows, and last 40 redacted lines per log.
- **Components:** `refresh_component_statuses` uses `status_deep`; RepairNeeded surfaces in the Settings top alert (`settings-repair-alert`, `settings-repair-engine`), the component row (Repair + Remove) and Home setup strip (`Repair needed` pill).
- **Updates:** `framekit_core::update` + `release_state.rs`; `checkForUpdates` default off; manual Check now (Settings/Help) always available; banner with version, release URL, Copy link and Open release page; `FRAMEKIT_UPDATE_URL` override for tests/mirrors.
- **Licenses:** `packaging/licenses.json` → `THIRD_PARTY_NOTICES.md` + `apps/desktop/resources/licenses/notices.json`; `bun run licenses:check` validates runtime package versions/licenses, skill LICENSE files and required artifacts; Settings → About → View notices opens `licenses-dialog-dialog`.
