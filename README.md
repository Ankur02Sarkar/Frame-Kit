# Framekit

Framekit is a native desktop studio for agent-made video, built with [Rune](https://github.com/anomalyco/rune) (Rust). Connect your own coding-agent harness (OpenCode, Claude Code, Google Antigravity, Codex), pick one of its models, and prompt it to build [HyperFrames](https://github.com/heygen-com/hyperframes) videos with your references, templates, music and local Kokoro voiceovers — then review and export without leaving the app.

The marketing site and release API are the existing Cloudflare Workers in `apps/web` and `apps/api`; they will be redesigned in Phase 10.

**Status:** Phase 2 complete — launchable Rune desktop shell with project library, managed video engine (Chrome headless shell + FFmpeg), draft preview rendering, native player with full transport controls, frame-strip thumbnail timeline with tracks/waveforms, MP4 export history, and Settings/onboarding engine setup. Agent harnesses, skills, templates and TTS arrive in their planned phases. See [PLAN.md](PLAN.md) for the phased delivery plan and [docs/adr](docs/adr) for decisions.

## Structure

```text
apps/
  desktop/   Rune desktop app (framekit-desktop): shell, project library, workspace player/timeline, export, settings, onboarding, media supervisor
  web/       React Router 8 + Tailwind v4 + shadcn/ui + Outfit site (worker framekit-web)
  api/       Hono 5 API (worker framekit-api)
crates/
  framekit-core/  Pure Rust domain crate: paths, settings v2, projects, store, scaffold, components, timeline parser, watcher, render queue, preview, exports, bridge, setup, diagnostics, tokens
services/
  runtime/   @framekit/runtime (Node 24): stdio JSON-RPC media-host (HyperFrames render/lint/look, audio probe/waveform), IPC, Phase 0 ACP / Kokoro spikes
design/      tokens.json — single source for Rust and CSS design tokens
scripts/     design token generator, future sync/license helpers
docs/adr/    Architecture decision records
docs/snapshots/phase-1/  Reviewed dark/light headless reference snapshots (shell)
docs/snapshots/phase-2/  Reviewed workspace/player/timeline/export/engine snapshots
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

| Command                                                                                                                             | Description                                                                                                                                                                    |
| ----------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `bun run tokens:generate`                                                                                                           | Regenerate Rust + CSS tokens from `design/tokens.json`                                                                                                                         |
| `bun run tokens:check`                                                                                                              | Fail if generated tokens are stale                                                                                                                                             |
| `bun run runtime:test`                                                                                                              | Run runtime IPC, media-host tests (lint/render/look/export/cancel/waveform) and Phase 0 spikes, serialized (`--test-concurrency=1`) because HyperFrames locks renders per user |
| `cargo run -p framekit-desktop`                                                                                                     | Launch the Rune desktop window                                                                                                                                                 |
| `cargo test --workspace`                                                                                                            | Rust domain + headless Rune tests (store, settings, timeline parser, downloader, queue, player/timeline, UI layout; opt-in real render roundtrip when Chrome/FFmpeg exist)     |
| `cargo test -p framekit-desktop --features spike`                                                                                   | Also run Phase 0 Rune capability spike tests (Player/Thumbnails, subprocess channel, etc.)                                                                                     |
| `cargo clippy --workspace --all-targets -- -D warnings`                                                                             | Rust lint (clean)                                                                                                                                                              |
| `cargo fmt --all -- --check`                                                                                                        | Rust formatting check                                                                                                                                                          |
| `rune check`                                                                                                                        | Verify Rune pin/patches and `cargo check`                                                                                                                                      |
| `(cd apps/desktop && rune bundle --dry-run --json)`                                                                                 | Validate bundle plan/resources without building or signing                                                                                                                     |
| `cargo run -p framekit-desktop -- --snap target/snaps/home.png --scene home-projects --size 1440x900 --tree target/snaps/home.json` | Headless PNG + element tree (see scenes below; also `--size 1120x720`, `--theme light`, `--chrome`)                                                                            |
| `bun run check` / `bun run lint` / `bun run format`                                                                                 | Biome lint/format/import sorting (JS/TS/JSON/CSS; bundled GSAP/fonts and generated files are excluded)                                                                         |
| `bun run dev`                                                                                                                       | Start both existing Cloudflare dev servers (web 5173, api 8787)                                                                                                                |
| `bun run build`, `bun run check-types`                                                                                              | Build / typecheck workspace apps                                                                                                                                               |

### Desktop scenes and reference snapshots

Headless scenes (`--list-scenes` prints them): Phase 1 shell scenes (`home-empty`, `home-projects`, `home-broken`, `project`, `templates`, `voices`, `skills`, `agents`, `settings`, `onboarding`, `onboarding-step2`, `onboarding-step3`, `new-project`, `rename`, `confirm-delete`, `toast`) plus Phase 2 scenes: `workspace-no-engine`, `workspace-installing`, `workspace-no-preview`, `workspace-preview`, `workspace-playing`, `workspace-rendering`, `workspace-stale`, `workspace-error`, `export-dialog`, `export-progress`, `settings-components`, `settings-components-installed`, `onboarding-engine`.

Use an isolated data folder for snapshots so they never touch your real library:

```sh
FRAMEKIT_HOME=/tmp/framekit-snap cargo run -p framekit-desktop -- \
  --snap target/snaps/home-dark.png --scene home-projects --size 1440x900 --scale 1 --theme dark --chrome
```

Reviewed reference snapshots from Phase 1 live in [`docs/snapshots/phase-1/`](docs/snapshots/phase-1/); Phase 2 workspace/player/timeline/export/engine captures live in [`docs/snapshots/phase-2/`](docs/snapshots/phase-2/).

### Desktop app architecture (Phase 2)

- `apps/desktop/src/main.rs` — `AppSpec`, scenes, native menu wiring, fonts and color scheme.
- `apps/desktop/src/state.rs` — `AppState`, `Startup`, headless scenes, toast expiry and poll loop.
- `apps/desktop/src/actions.rs` — shared state transitions used by buttons, dialogs, menus and tests.
- `apps/desktop/src/theme.rs` — dark/light `Palette` mapped from tokens into `rune-kit::Kit`; bundled font bytes.
- `apps/desktop/src/menu.rs` — native File / View / Help menus (New Video `Cmd/Ctrl+N`, Settings `Cmd/Ctrl+,`, appearance, toggle sidebar, run setup again).
- `apps/desktop/src/media.rs` — Node media-host supervisor thread (stdin commands, stdout JSON-RPC, stderr log to `<dataDir>/logs/media-host.log`) and background event channel.
- `apps/desktop/src/workspace.rs` — workspace state: preview cache key/auto render, render queue dispatch, native `Player` sync/time restore, transport actions, timeline zoom/scrub/follow, thumbnails, waveforms, export dialog/history, component install/verify/remove.
- `apps/desktop/src/views/workspace.rs` — topbar (project actions, preview status, Export…), Stage (player/error/no-preview/rendering/engine setup), transport bar, timeline dock (ruler, frame strip, track/clip lanes, waveforms, readout), export dialog and workspace keyboard shortcuts.
- `apps/desktop/src/views/` — custom titlebar-aware rail shell, Home/Projects, workspace, Settings (incl. Components), Onboarding (engine step), placeholders, dialogs, shared widgets.
- `apps/desktop/src/tests.rs` — Phase 1 headless UI tests (`T1-*`) and Phase 2 video pipeline tests (`T2-*`, including the opt-in real desktop→media-host preview+export roundtrip).

### Data and project folders

- **Data dir:** `FRAMEKIT_HOME` override → macOS `~/Library/Application Support/Framekit` → Windows `%APPDATA%/Framekit` → Linux `$XDG_DATA_HOME/framekit`. Override `FRAMEKIT_APP_RESOURCES` to simulate bundled resources in tests.
- **Settings:** `<dataDir>/settings.json` — `schemaVersion: 2`, `theme` (`system|light|dark`), `projectsDir` (`null` = default), `railExpanded`, `railWidth` (176–264 px; default 208; collapsed 64), `onboardingComplete`, `lastScreen`, `lastProjectId`, `autoPreview`, `homeLayout`, `previewDebounceMs` (default 800), `lastExportQuality` (`looks` default), `timelineHeight`, `timelineCollapsed`. v1 files load with defaults. Written atomically; corrupt files are quarantined as `settings.json.corrupt-<timestamp>` with a visible warning toast.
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

Each app has its own `cloudflare.config.ts` and is built with the Cloudflare Vite plugin (no Wrangler files). Authenticate once with `cf auth login`. Verify builds without deploying:

```sh
bun run --filter web deploy --dry-run
bun run --filter api deploy --dry-run
```

Bindings and Worker settings live in each app's `cloudflare.config.ts`; generated types go to `.cloudflare/types` and are ignored by Git.

## Links

- [PLAN.md](PLAN.md) — product, architecture, phases and test catalogue
- [docs/snapshots/phase-1](docs/snapshots/phase-1) — reviewed headless shell snapshots
- [docs/snapshots/phase-2](docs/snapshots/phase-2) — reviewed workspace/player/timeline/export/engine snapshots
- [docs/adr/0001-desktop-rune.md](docs/adr/0001-desktop-rune.md)
- [docs/adr/0002-video-hyperframes.md](docs/adr/0002-video-hyperframes.md)
- [docs/adr/0003-agent-acp-node-host.md](docs/adr/0003-agent-acp-node-host.md)
- [docs/adr/0004-tts-kokoro.md](docs/adr/0004-tts-kokoro.md)
- [docs/adr/0005-components-and-packaging.md](docs/adr/0005-components-and-packaging.md)
- [docs/adr/0006-design-tokens.md](docs/adr/0006-design-tokens.md)
- [docs/adr/0007-rune-capabilities.md](docs/adr/0007-rune-capabilities.md)
- [docs/adr/0008-video-pipeline.md](docs/adr/0008-video-pipeline.md)
