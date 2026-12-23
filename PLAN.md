# Framekit — Product, Architecture & Phased Delivery Plan

> Status: **Approved; Phases 0–3 complete** · Date: 2026-12-23
> Location: `/Users/ankur/Web Dev/Projects/framekit/PLAN.md`
>
> Delivery rule: one small vertical slice per phase, in order. Each phase ends with implementation, tests, verification, docs, commit and tag, then stops for explicit approval before the next phase.

> **Phase 0 outcome (2026-12-23, tag `phase-0-foundation`):** complete. Pinned Rune `080b6271e3f0d3e15b2d7c0a718265217a6a8084`, root Cargo workspace + `apps/desktop` foundation window with Outfit/tokens + `crates/framekit-core`, Node `services/runtime` scaffold and passing spikes for ACP (fake flow + real OpenCode 2.6.7 read-only probe showing 105 models), HyperFrames 0.10.63 lint/render/snapshot, and offline Kokoro q8 synthesis. ADRs are in `docs/adr/0001`–`0007`. Corrections found by spikes: (1) `kokoro-js@1.2.1` exposes/validates **28 English voices** (54 `.bin` files exist; multilingual voices are blocked by the library's validation map); (2) Kokoro output is IEEE float32 WAV, so Phase 6 should normalize to PCM16; (3) HyperFrames render installed its own `chrome-headless-shell` under `~/.cache/hyperframes/chrome` (~411 MB with cache history; first render 115 s, warm render 5.5 s) — Phase 2 must redirect/pin that cache; (4) `/usr/local/bin/dx` is Deno's `dx`, so Rune hot-patch mode needs Dioxus CLI 0.7.10, with restart mode as the fallback.

> **Phase 1 outcome (2026-12-23, tag `phase-1-shell`):** complete. Launchable Rune desktop shell (`apps/desktop`) with a titlebar-aware custom left rail (208 px expanded / 64 px collapsed, draggable 176–264 px and persisted; Rune `SplitView` was not used because it cannot express the fixed icon-only collapsed rail), dark/light/system appearance from tokens, native File/View/Help menus, toast stack with 4 s auto-dismiss, and modal dialogs (New video, Rename, Delete confirm) with Enter submit / Escape close. Pure `crates/framekit-core` adds data-dir resolution (`FRAMEKIT_HOME` → platform), atomic `settings.json` with corrupt-file quarantine, project store (`<slug>-<shortid>/` with `.framekit/project.json`), CRUD (create/open/rename/duplicate/delete), app-managed trash (`<dataDir>/trash/`), broken-project reporting, and an offline blank HyperFrames scaffold (`index.html` with vendored GSAP 3.14.2, `design.md`, `AGENTS.md`, standard folders) that passes `hyperframes lint --json` with 0 errors/0 warnings. Settings (appearance, validated projects folder with native `Tx::open_folder`, onboarding rerun, diagnostics copy, about), 3-step onboarding (finish/skip persisted), Home setup checklist strip, project grid/empty state/broken list and polished Phase 3/4/5/6 placeholders are implemented. Design-system corrections: light `accent #C23E1A`, `accentHover #A93513`, `accent2 #1F786D`, `warning #9A5F0E` were tuned for WCAG AA (≥4.5:1) on buttons/surfaces; rail width limits added to `design/tokens.json`; IBM Plex Mono Regular/Medium bundled under OFL alongside Outfit. Verification: `cargo test --workspace` (core 22 tests incl. HyperFrames lint + desktop 20 tests incl. layout bounds at 1440×900/1120×720, nav/theme/collapse/resize persistence, empty CTA, broken-entry trash flow, dialog validation/Enter/Escape, onboarding finish/skip, settings validation/diagnostics), `--features spike` tests, clippy clean, `bun run check`, `tokens:check`, `runtime:test`, `rune check`, `rune bundle --dry-run --json`, and reviewed dark/light snapshots at both sizes in `docs/snapshots/phase-1/` (`--chrome`: 0 overlapping elements). Player/timeline/preview, harnesses/ACP, skills, templates, TTS, music and packaging remain explicitly out of scope until their phases.

> **Phase 2 outcome (2026-12-23, tag `phase-2-video`):** complete. Added the managed video engine (`chromium` headless shell `158.0.8127.107` + `ffmpeg`/`ffprobe` static `6.1.1`, pinned per-target URL/size/SHA-256 in `crates/framekit-core/resources/components.json`, installed under `<dataDir>/runtime/components/` with receipts, verification, repair/remove and safe extraction), a Node `media-host` stdio JSON-RPC sidecar (`services/runtime/src/media-host.ts`: lint, preview/export render, cancel, look stills, audio probe/waveform with cache), the Rust `framekit-core` timeline parser, debounced project watcher, pure render queue, preview cache/atomic swap, export history, bridge framing and settings schema v2. The Rune workspace (`apps/desktop/src/workspace.rs`, `views/workspace.rs`, `media.rs`) now opens real projects with a Stage running Rune `Player` (play/pause, ±1 frame, jump, speed, volume/mute, loop, fit, fullscreen, timecode, keyboard shortcuts), frame-strip timeline (Rune `Thumbnails`, tracks/clips, waveforms, draggable playhead with `seek_fast`→exact `seek`, zoom/fit, selection readout), missing-engine setup CTA with progress/cancel, Settings Components section, onboarding engine step, and export dialog with quality/fps/progress/cancel/history. Findings: HyperFrames emits `@hf-progress`/`@hf-result` lines and enforces a user-wide render lock (runtime tests serialize with `--test-concurrency=1`); `HYPERFRAMES_BROWSER_PATH`/`HYPERFRAMES_FFMPEG_PATH`/`HYPERFRAMES_FFPROBE_PATH`/`HYPERFRAMES_CACHE_DIR` redirect it to managed components/cache; FFmpeg 6.1.1 static works (8.0.1 is HyperFrames' tested-loudness build); Rune `Thumbnails` (`Exact`) works and gives the frame strip. Verification: `cargo test --workspace` (core incl. parser/downloader/watcher/queue/preview/exports/bridge + desktop T1/T2 incl. real desktop→media-host preview+export roundtrip), clippy/fmt, `bun run check`, `tokens:check`, `runtime:test` 12/12 (media-host real render/look/export/cancel, spikes), `rune check`, `bundle --dry-run`, opt-in real component install test, and reviewed snapshots in `docs/snapshots/phase-2/` at 1440×900/1120×720 dark/light with 0 overlaps. See `docs/adr/0008-video-pipeline.md`.

---

## 0. Executive summary

**Framekit** is a native desktop application (Rust + [Rune](https://github.com/anomalyco/rune)) that turns the user's existing coding-agent harness (OpenCode, Claude Code, Google Antigravity, Codex, and later any ACP-compatible agent) into a video-production agent. The user connects a harness, picks one of the models that harness exposes, and asks for a video using text, websites, images, video, and audio references. The agent authors **HyperFrames** HTML compositions in a project folder, while Framekit gives the user a native preview player with complete transport controls, a frame-accurate thumbnail timeline, template starting points, music/audio tracks, a local Kokoro TTS voice studio, and export.

The existing repo already has the marketing/API half: `apps/web` (React Router 8, Tailwind v4, shadcn/ui, global Outfit font, Cloudflare Worker `framekit-web`) and `apps/api` (Hono 5 on Workers, `framekit-api`). Those become the public website and release API **after** the desktop app is finalized. The desktop app is added as `apps/desktop` plus shared Rust domain crate(s) and a Node runtime sidecar package.

### Research in one table

| Source | What we learned | How Framekit uses it |
| --- | --- | --- |
| [OpenFilm](https://github.com/openfilm/openfilm) / [docs](https://openfilm.dev/docs/) | MIT Electron desktop app; coding agents driven over **ACP**; Claude/Codex via official ACP adapters, OpenCode/Antigravity/etc. native ACP; model list comes from ACP `configOptions`; auth is run in the user's terminal using the harness's own sign-in; skills are Agent Skills folders with a catalogue injected into context; a project is a plain folder; Studio is a browser-rendered editor with preview/render. | Borrow the proven **ACP harness/model/auth/skills-context patterns** directly (without copying its code). Replace Electron + its custom `film.html` format with **Rune** + **HyperFrames**. Skip its huge community/plugin marketplace surface for v1. |
| [Rune](https://github.com/anomalyco/rune) (`README.md`, `examples/hello`, `examples/README.md`, `crates/rune/README.md`, `crates/rune-cli/README.md`, `crates/rune-kit/README.md`) | Native GPU-rendered Rust UI for macOS/Windows/Linux; pre-release, pin a `dev` rev; CLI (`rune new/dev/check/bundle/doctor`); headless agent tooling (`--snap`, `--tree`, `--script`, `--video`, `App::headless_runtime` tests); `rune-kit` has app shell (`Sidebar`, `Page`, `Toolbar`), **Timeline** (virtualized, frame-accurate, clips/trim/snap/markers), `rune-media-av` `Player`, `Thumbnails`, audio mixer/output, markdown, dialogs, menus, keychain credentials, drag/drop; no embedded webview. | Desktop app is a Rune app using `rune-kit` and `rune-media-av`; use headless PNG/tree snapshots as the visual/UI test loop. HTML composition preview must come from headless Chrome (HyperFrames) via a sidecar, not a webview. |
| [HyperFrames](https://www.npmjs.com/package/hyperframes) `0.10.63` (Apache-2.0, `heygen-com/hyperframes`) & local skills (`~/.agents/skills/hyperframes*`) | CLI: `init`, `lint`, `inspect`, `preview`, `play`, `render`, `tts`, `transcribe`, `snapshot/validate`; compositions are deterministic HTML with `data-*` timing, GSAP, `data-composition-variables`; renders with headless Chrome + FFmpeg via Puppeteer; package bundles skills (`hyperframes`, `hyperframes-cli`, `media-use`) and `./api` exports (`transcribe`, `removeBackground`, …). | Framekit projects are HyperFrames projects. Vendor the official HyperFrames skill family pinned to the same version, wrap the CLI offline through `framekit hf …`, and render previews/exports with the bundled Chrome/FFmpeg component manager. |
| [Agent Client Protocol](https://agentclientprotocol.com/) (ACP v1, SDK `2.16.0`, Rust crate `5.10.0`) & [ACP Registry](https://agentclientprotocol.com/registry) | JSON-RPC over stdio; `initialize`, `authenticate`, `session/new|load|resume|prompt|cancel|set_config_option|options`, `session/update` (messages, tool calls, plans, config updates), `session/request_permission`, optional `auth/status`/`auth/logout`; `configOptions` category `model` lists models and dependent options (thought level/mode/speed). Registry gives launch commands/checksums for 46 agents. | One Node **agent-host** sidecar implements ACP client once for all harnesses, using native ACP CLIs and official npm adapters for Claude/Codex. Model picker is populated from live ACP config options, with cache/backoff. |
| [Kokoro-82M ONNX](https://huggingface.co/onnx-community/Kokoro-82M-v1.0-ONNX) & [`kokoro-js`](https://www.npmjs.com/package/kokoro-js) `1.2.1` | Apache-2.0; 82M param TTS; ONNX variants, quantized `model_quantized.onnx` ≈92.4 MB (q8), fp32 326 MB, fp16 163 MB, q4f16 154 MB; 54 voice `.bin` files exist, but **Phase 0 spike found `kokoro-js@1.2.1` exposes/validates 28 English voices**; default `af_heart`; 24 kHz mono WAV. `hyperframes tts` currently expects Python `kokoro-onnx`. | Do **not** require Python. Ship a Node **tts-host** using `kokoro-js` with pinned local ONNX model + voices installed by Framekit's component manager (one-click install in Voices). Start with the 28 voices `kokoro-js` validates; multilingual voice support is deferred until a patch/wrapper or Python fallback is evaluated. Expose `framekit tts` to the agent and override the HyperFrames-media skill's default local TTS path with a Framekit instruction. Spike-gated with a Python/HyperFrames fallback. |
| Current environment (checked 2026-12-23) | Rust/cargo `1.99.1` installed; local Rune checkout at `080b6271e3f0d3e15b2d7c0a718265217a6a8084`; `rune` CLI **not** installed; `/usr/local/bin/dx` is **Deno's `dx`**, not Dioxus CLI; Node `24.15.0`, npm `11.12.1`, Bun `1.4.5`, ffmpeg/ffprobe present; `opencode 2.6.7` (ACP-ready), `claude 2.0.32` (older than OpenFilm's tested `2.1.308`), `agy 1.4.10` (older than tested `1.5.1` / registry `1.6.2`), no `codex`/`cursor-agent`. | Phase 0 installs `rune-cli` (pinned) and optionally Dioxus CLI `0.7.10`; version gates and update guidance are first-class UI states; dev hot reload falls back to `rune dev --mode restart` until `dx` is correct. Real-harness smoke tests are opt-in; fixture agents drive automated tests. |

### Decisions already taken (defaults; correct me if you want alternatives)

1. **D1 — Desktop UI:** native Rust/Rune app, not Electron/Tauri. `apps/desktop` is the binary (package/bin `framekit-desktop`, app display name **Framekit**); the agent-facing CLI shim is `framekit` so it never collides with the desktop executable.
2. **D2 — Video format:** HyperFrames HTML compositions are the source of truth. No custom film format.
3. **D3 — Sidecars:** Node 24 TypeScript services over stdio JSON-RPC 2.0 (`agent-host`, `media-host`, `tts-host`) plus a `framekit` CLI entry. Node is bundled for packaged builds because HyperFrames, ACP adapters and Kokoro all run on it; sidecars are separate processes for crash isolation and clean tests.
4. **D4 — Harnesses are user-installed; adapters are bundled.** Framekit never copies credentials, never bundles Claude/Codex/OpenCode binaries, runs the harness's own sign-in in the system Terminal, and stores only preferences. Adapters for Claude/Codex come from official ACP npm/release artifacts.
5. **D5 — Model list from ACP, not hardcoded.** Read live `configOptions` (category `model` + dependent options); cache with TTL/backoff; show refresh/error/empty states.
6. **D6 — Skills are a first-class, scalable subsystem.** Bundled core skills + official HyperFrames skill family (pinned/offline) + later user/community skills. A non-removable `framekit` core skill + system-prompt policy requires HyperFrames for every video task; catalogue lists name/description, full SKILL.md read via `framekit skill get <uid>`.
7. **D7 — Video workflow is plain files.** A project is a folder with `index.html`, `compositions/`, `assets/`, `references/`, `renders/`, `.framekit/`, `AGENTS.md`. Agent edits files; Framekit watches, validates, renders and displays them.
8. **D8 — Preview strategy:** Phase 2 delivers a debounced **draft HyperFrames render → native Rune Player + thumbnail timeline** (exact frames/audio, no webview). Live scrub preview through headless Chrome is a gated enhancement (Phase 8b), never the only preview path.
9. **D9 — TTS:** Node `kokoro-js` runtime, model/downloads managed as verified components; install only on explicit user click; default voice `af_heart`; no cloud TTS in v1 (cloud providers may come later as optional skills/services).
10. **D10 — Bundled vs downloaded:** bundle Node runtime + runtime JS + adapters + skills + templates + fonts; download on demand (one-click, resumable, SHA-256 verified) Chromium for Testing, FFmpeg, and Kokoro model+voices. Harnesses are always user-installed.
11. **D11 — Design language:** "Quiet studio": graphite/ink surfaces, warm paper light mode, ember accent, Outfit everywhere, restrained spring motion, dense-but-airy pro tool. One `design/tokens.json` feeds both Rune theme and web CSS variables.
12. **D12 — Website timing:** redesign `apps/web` only after the desktop design is stable and GitHub releases exist (Phase 10); `apps/api` adds a cached GitHub-release proxy for download links. Deploys remain `--dry-run` only until credentials are explicitly provided.

### Phase map

| Phase | Vertical slice | Outcome | Tag |
| --- | --- | --- | --- |
| 0 | Toolchain + risk spikes + tokens | ✅ Rune app builds headlessly; ACP (fake + real OpenCode), HyperFrames render, Kokoro offline synthesis, Rune capabilities proven; ADRs 0001–0007 | `phase-0-foundation` |
| 1 | Desktop shell + project library | Polished themed Rune app; create/open/rename/delete blank HyperFrames projects; onboarding shell; settings; README/AGENTS updated | `phase-1-shell` |
| 2 | Video pipeline: render → player → timeline | Component manager, media-host, draft preview render, native player with full controls, frame-strip timeline, MP4 export | `phase-2-video` |
| 3 | Harness connect + models + chat foundation | Detect/connect OpenCode, Claude Code, Antigravity, Codex; terminal sign-in; model picker via ACP; streaming chat, tool calls, permissions, cancel, transcripts | `phase-3-agent` |
| 4 | Skills system + HyperFrames agent loop | Skills manager, bundled HyperFrames skills + Framekit core skill, prompt/context injection, `framekit` CLI, prompt → edit → re-render end-to-end | `phase-4-skills` |
| 5 | Templates | Template schema + 4 bundled high-quality templates, gallery, variable form, "Use template" clone + agent customization prompt | `phase-5-templates` |
| 6 | Kokoro TTS + voiceovers | One-click Kokoro install, voice library/default voice, TTS sidecar, `framekit tts`, agent capability injection, voiceover track + UI | `phase-6-tts` |
| 7 | Music + audio controls | Audio import/library, add music track to project, waveform, volume/mute/remove, timeline audio track, sync with agent edits | `phase-7-music` |
| 8 | Timeline editing + live preview (8a/8b) | 8a: clip select→ask agent, manual trim/mute/reorder + undo; 8b: gated live scrub preview spike | `phase-8-timeline`, `phase-8b-live-preview` |
| 9 | Packaging + release + diagnostics | `rune bundle` resources per OS, CI release builds, signing hooks, component repair/offline, diagnostics, license notices | `phase-9-release` |
| 10 | Website + Hono API + final docs | Framekit marketing site with same tokens, docs/download/changelog, release API, README/AGENTS final pass | `phase-10-web` |

---

## 1. Research findings (detail)

### 1.1 OpenFilm reference analysis

OpenFilm's repository layout and desktop code were inspected (HTTP tree/API): Electron app in `apps/desktop`; `openfilm` package with film format, CLI, Studio UI/server, plugins/library; skills and plugins are separate folders; desktop dependencies include `@agentclientprotocol/sdk`, `@agentclientprotocol/claude-agent-acp`, `@agentclientprotocol/codex-acp`, Electron 45, React/Vite/Tailwind, Pi agent.

Key mechanisms worth reusing conceptually:

- **ACP as the single harness boundary.** OpenFilm's `agents.mjs` defines each harness: Claude Code via `@agentclientprotocol/claude-agent-acp` (`CLAUDE_CODE_EXECUTABLE`), Codex via `@agentclientprotocol/codex-acp` (`CODEX_PATH`), OpenCode via `opencode acp`, Antigravity via `agy acp`; sign-in commands (`claude auth login`, `opencode auth login`, `agy acp --login`, etc.), version thresholds (Claude Code tested `2.1.308`, Codex tested `0.132.0`, Antigravity tested `1.5.1`), install discovery across PATH and platform-specific folders, and Windows `.cmd` shim handling.
- **Model discovery via ACP session config options.** Open a short-lived ACP session (or newer `session/options`) and read `configOptions`; `category: "model"` is the model selector; grouped options are flattened with group suffix; duplicate values removed; `session/set_config_option` returns the complete config option list so dependent options (`thought_level`, `mode`, `model_config`, `speed`) refresh; catalogs cached for 6h with exponential backoff on failures.
- **Skills context strategy.** Agent Skills folders (`SKILL.md` with YAML `name` + `description`), uid `owner/name`, `requires` ordering, a catalogue of name/description injected in context, full skill read through a CLI (`openfilm skill <name>`), off skills invisible, and a note sent when skills change. This is the scalable model Framekit adopts.
- **Project-as-folder and live preview.** Plain files on disk, agent and app editing the same folder, preview surface kept open while the agent works.
- **Auth boundaries.** Harness credentials stay with the harness's own program/account; app opens Terminal only for the harness's own sign-in command and never stores/tunnels tokens. Separate accounts can be switched only through the harness's own login/logout.

What we deliberately do **not** copy: Electron, OpenFilm's own `film.html` format/toolchain (SPEC), Studio's browser-workbench architecture, the Community marketplace/plugin host, its cloud account/service provider network, and its broad 20-harness list on day one. Framekit targets the same agent pattern with Rune + HyperFrames and a tighter surface.

### 1.2 Rune findings and how Framekit is built

- **Core model:** plain Rust views `fn view(&State, &mut Cx<State>) -> El`; queued `.on_*` handlers; `AppSpec` with title/size/min_size/init/view/scenes/fonts/families/setup/poll; `Tx` for wakeups; `Latest<T>`/`rune::task::spawn` for off-UI work; `Live<T>` for 60–120 Hz values. Layout is Flexbox/Grid/Block with important differences (no default shrink, text single-line until `.wrap()`, borders zero layout width unless `.border_layout()`, alignment traps documented in `crates/rune/README.md`).
- **Agent tooling:** debug builds include headless CLI flags: `--snap out.png [--scene] [--at] [--size WxH] [--scale]`, `--tree tree.json`, `--script script.json --frames … --strip …`, `--video out.mp4`, `--trace`, `--list-scenes`, `--window`, plus `--hot-control` for live loops. Tests can use `Runtime::new` / `App::headless_runtime` with pointer/key events and presented-element queries (as in `examples/hello/src/main.rs`).
- **Components available in Rune workspace:** `rune-kit` shell (`SplitView`, `Sidebar`, `Toolbar`, full-window `Page` with traffic-light insets), `Button`, `Input`, `Select`, `Combobox`/`PopupList`, `Dialog`, `Popover`, `Menu`, `Tooltip`, `Toast`, `Markdown` with syntax/mermaid, diff viewer, tree/table, and `rune-kit-core` **Timeline** (`Timeline`, `TimelineState`, `TimelineClip`, `TimelineTrack`, `TimelineEvent`, snap/zoom/frame quantization/transactions, feature `timeline`). There is also a `media_viewer` component. `rune-kit` default `studio` bundle enables these; we depend on `rune-kit` and choose needed features explicitly where useful.
- **Media:** `rune-media-av` provides `Player` (file/URL/stream, `play/pause/seek/seek_fast/step/set_rate/set_looping/set_muted/set_volume/set_output_device`, `duration`, `frame_duration`, `presented_time`, `state`, waker), `Thumbnails` (GOP-batched pooled thumbnail strips, cache, cancellation), `AudioOutput`, `MultiTrackMixer`, `WaveformBuilder`, `Recorder`, `Screen`, `Thumbnails` cached pools — enough for the native player, filmstrip, waveform, and audio meters. `examples/video-player` is the reference implementation for scrub/seek/filmstrip/keyboard behavior.
- **Platform integration:** native menus, tray, open/save/find dialogs, drag-and-drop files, outbound drag, deep links, single instance, notifications (`rune-notify`), keychain credentials (`rune::credentials`), OS color scheme and fonts. Use these for native feel.
- **Fonts:** `AppSpec.fonts: &'static [&'static [u8]]` and `families: (&'static str, &'static str)` load custom font files (e.g. Outfit variable `.ttf`/`.ttf` bytes embedded from `@fontsource-variable/outfit` or downloaded OFL files); verify family naming in Phase 0. Keep a mono font for timecode/code (e.g. system monospace or bundled JetBrains Mono) while UI uses Outfit.
- **CLI/project pinning:** `rune new` creates a project pinned to a Rune git rev plus `[patch.crates-io]` entries; `rune dev` hot-patches with Dioxus `dx` 0.7.10 or falls back to native watch-and-restart; `rune check` verifies URL/rev/patch/lockfile; `rune bundle` builds `.app/.dmg/.zip` (macOS), portable/`.zip`/`.msix` (Windows), FHS/`.tar.gz`/`.deb`/`.AppImage` (Linux), supports `--resource`, signing hooks, `--dry-run`; `rune doctor` checks environment.
- **Installation on this machine (to do in Phase 0):**
  - `cargo install --path "/Users/ankur/Web Dev/Projects/rune/crates/rune-cli"` for a local build, or pinned `cargo install --git https://github.com/anomalyco/rune --rev <pinned-dev-sha> rune-cli`. The observed local clone HEAD is `080b6271e3f0d3e15b2d7c0a718265217a6a8084` (upstream `dev`; Rune docs say `dev` is never rewritten). Pin a specific 40-char rev in `Cargo.toml`/`.rune-pin.json`.
  - Scaffold in a temp folder with upstream source (`rune new … --rev <sha>`, not `--path`, so committed Cargo.toml has a git rev, not a machine-local path), then copy into `apps/desktop`. For this repo add a root Cargo workspace containing `apps/desktop` and `crates/framekit-core`; all Rune deps/patches share the same URL+rev; run `rune check`.
  - `/usr/local/bin/dx` is Deno's `dx`, not Dioxus CLI. Either install Dioxus CLI `0.7.10` (`cargo install dioxus-cli --version 0.7.10 --locked`) for live hot-patch or rely on `rune dev --mode restart` (works today). `rune doctor` validates.
  - Validate `rune bundle --dry-run` early (Phase 0) with a resource directory to catch packaging constraints before building the app around them.
- **Limitations to design around:** Rune has **no webview/HTML engine**, so HyperFrames HTML cannot render directly inside a Rune element; no built-in process supervisor/downloader (we implement in Rust + sidecars); pre-release API churn (pin rev, isolate UI in few files, upgrade deliberately); no automatic updater researched (Phase 9 offers update check + release link, full updater deferred).

### 1.3 HyperFrames findings

- Current npm `hyperframes@0.10.63` (Apache-2.0, repo `heygen-com/hyperframes`, CLI package directory `packages/cli`) requires Node ≥22.19; depends on Hono/open/citty/debug/esbuild/PostCSS/fontkit/puppeteer-core/@puppeteer/browsers/yauzl/etc. The tarball includes `dist/api.js` with programmatic `transcribe`, `removeBackground`, `offloadHeavyMedia` (explicitly "may change between minor versions") and bundled skills at `dist/skills/{hyperframes, hyperframes-cli, media-use}`.
- Local `~/.agents/skills` contains the official broader HyperFrames skill family: `hyperframes`, `hyperframes-core`, `hyperframes-cli`, `hyperframes-animation`, `hyperframes-creative`, `hyperframes-media`, `hyperframes-registry` (plus `remotion-to-hyperframes`, unrelated workflow skills). We will vendor the official repo skills at a pinned tag/commit matching the CLI version into app resources, not depend on user-global skill folders.
- Composition contract: deterministic HTML; root `data-composition-id`, `data-width/height`, `data-fps`, `data-duration`; clips with `data-start`, `data-duration`, `data-track-index`, `data-media-start`, `data-volume`; videos/audio must be direct children of host root; paused GSAP timeline registered on `window.__timelines`; `window.__hyperframes.getVariables()` + `data-composition-variables` JSON schema; CSS animations; `data-hf-id` for stable selection (Studio context); `lint`, `inspect`, `validate`, `snapshot` checks.
- CLI commands observed: `init`, `lint`, `inspect`, `preview` (browser Studio server + `--selection`/`--context` agent bridge), `play` (player web component), `render` (MP4/WebM/MOV/GIF/PNG sequence/HLS; `--quality draft|looks|delivery`, `--fps`, `--workers`, `--variables`, `--chromium`/browser options, `--gpu`), `tts` (HeyGen/ElevenLabs/Kokoro provider chain), `transcribe` (whisper/parakeet), `remove-background`, `doctor`, `browser`.
- Rendering needs a Chromium-compatible browser + FFmpeg. HyperFrames can manage its own Chrome (`hyperframes browser`) via `@puppeteer/browsers`; FFmpeg is expected on PATH. Default local render auto-selects GPU or software.
- HyperFrames' local `tts` provider currently shells to Python `kokoro-onnx` + `soundfile` (`~/.cache/hyperframes/tts`, needs Python + optionally `espeak-ng`), not an app-managed Node runtime. Framekit replaces this for app users with its own Kokoro sidecar and updates agent guidance.
- **Offline CLI strategy:** bundle `hyperframes` package in app resources; seed each project with a local `node_modules/.bin/hyperframes` shim (or wrapper `framekit hf`) resolving to the bundled copy so an agent running `npx hyperframes …` in the project does not fetch from npm; our core skill still documents `framekit hf …` as the canonical command. Verify with a network-blocked test.

### 1.4 Agent harnesses and ACP findings

- Protocol flow: `initialize` (protocol version, client capabilities, agent auth methods/capabilities) → optional `authenticate(methodId)` or terminal auth → `session/new` (absolute `cwd`, `mcpServers`, optional `configOptions`) or `session/load`/`resume` → `session/prompt` (content blocks) → `session/update` notifications (agent/thought message chunks, tool calls, plan updates, config/mode updates, usage, notices) → response with stop reason; `session/cancel` notification; `session/request_permission` requests from agent (options include `allow_once`, `allow_always`, `reject_once`, `reject_always`); client can advertise optional fs/terminal capabilities (we start minimal).
- Auth: ACP auth methods may be `agent`-handled (`authenticate`) or `terminal` (client runs configured agent program with args/env interactively; exit 0 = success; reconnect); optional `auth/status` returns `authenticated|unauthenticated|not_required|unknown` + display-only accounts; optional `logout`. Not all harnesses implement status/logout.
- Model extraction: `session/new` response contains `configOptions`: array of select options with `id`, `name`, `category` (`model`, `mode`, `thought_level`, `model_config`, `speed`), `currentValue`, `options` (flat or grouped); newer `session/options` capability can query options before creating a session. Setting via `session/set_config_option {sessionId, configId, value}`; response returns full updated list (model changes may alter reasoning options). Older fields `session.models.availableModels` / `session.modes` can be adapted as fallback.
- Harness table (from OpenFilm + ACP registry + local CLIs, 2026-12-23):

| Framekit harness id | Name | Launch | Adapter / dependency | Sign-in / auth | Version gate observed |
| --- | --- | --- | --- | --- | --- |
| `opencode` | OpenCode | `opencode acp` | native (user-installed) | `opencode auth login`; `opencode acp --login` exists; accounts/credentials in OpenCode (`opencode auth list/switch/logout`) | local `2.6.7`; ACP registry `2.6.7` |
| `claude` | Claude Code | adapter process (`claude-agent-acp`) with `CLAUDE_CODE_EXECUTABLE=<claude path>` | official `@agentclientprotocol/claude-agent-acp` (Apache-2.0) or pinned release binary | Adapter auth method `claude-ai-login` / `claude auth login`; credential lives in Claude Code | OpenFilm tested ≥ `2.1.308`; local `2.0.32` is outdated → warn/update |
| `antigravity` | Google Antigravity | `agy acp` (registry uses `antigravity acp --process-per-session`) | native `agy` CLI (user-installed; not the IDE) | `agy acp --login` / Google account; no logout observed | OpenFilm tested ≥ `1.5.1`; ACP registry `1.6.2`; local `1.4.10` lacks visible acp subcommand → warn/update |
| `codex` | Codex | `@agentclientprotocol/codex-acp` adapter with `CODEX_PATH` | official `@agentclientprotocol/codex-acp` (Apache-2.0) | Signed in via Codex app/`codex login`; no sign-in run by us | OpenFilm tested ≥ `0.132.0`; not installed locally |

- ACP registry (JSON at `https://cdn.agentclientprotocol.com/registry/v1/latest/registry.json`, 46 agents, v1 `agent.json` schema with per-platform archive `cmd`, `args`, `sha256`) can drive a future "Add harness" browser; P0–P3 implement the four named harnesses explicitly and keep definitions data-driven so registry entries can be added later.
- Handling harness discovery like a native desktop app: GUI apps have a limited PATH on macOS/Windows; search PATH + known install folders (Homebrew, npm/bun global, `~/.local/bin`, `~/.opencode/bin`, app bundles, `%LOCALAPPDATA%` equivalents, Windows `.cmd`/`.ps1` shims with target resolution), offer **Locate manually**, show searched paths and official install commands. Never bundle harness binaries.
- Sign-in UX: **Connect** opens the system Terminal app (macOS Terminal/iTerm default; Windows Terminal/cmd; Linux terminal) with the harness's own login command; show command + copy fallback; poll auth status/relaunch adapter until ready or timeout; never accept the user's password/token in Framekit UI. For adapters with ACP terminal auth, run the adapter with the advertised args/env in the terminal and reconnect when it exits 0.

### 1.5 Kokoro TTS findings (spike-gated)

- Model: `onnx-community/Kokoro-82M-v1.0-ONNX` (Apache-2.0), 82M params, 24 kHz output. Files we need pinned by HF revision: `config.json`, `tokenizer.json`, `tokenizer_config.json`, `onnx/model_quantized.onnx` (q8, 92.36 MB; fp32 325.5 MB, fp16 163.2 MB, q8f16 86.0 MB, q4f16 154.6 MB), and voices (`voices/*.bin`, 0.52 MB each, 55 files = 28.73 MB including base `af.bin`; **Phase 0 correction:** 54 files exist, but `kokoro-js@1.2.1` exposes and validates 28 English voices — `af_*`, `am_*`, `bf_*`, `bm_*`).
- Voices include American/British English, Spanish, French, Hindi, Italian, Japanese, Portuguese, Mandarin; quality grades from model card (`af_heart` A, `af_bella` A-, `bf_emma` B-, `am_michael` C+, etc.). Default recommendation `af_heart`; multilingual phonemization via `phonemizer` package (eSpeak NG WASM) so no system `espeak-ng` required — must verify languages in spike.
- Runtime: `kokoro-js@1.2.1` (`KokoroTTS.from_pretrained(model_id_or_local_dir, { dtype: "q8", device: "cpu" })`, `tts.generate(text, { voice, speed })`, `audio.save(...)`, `tts.list_voices()`, streaming via `TextSplitterStream`). Uses `@huggingface/transformers` + `onnxruntime-node` (native per-platform) or WASM backend in Node. Model files must be loaded offline from our component dir (`allowRemoteModels=false`/local path or pre-instantiated session) — verify in Phase 0.
- Risks: offline loading path behavior, `phonemizer` in Node 24 (ESM/WASM), onnxruntime-node native packaging per OS/arch, speed/memory on low-end CPU, long text token limit (≤510 tokens per chunk → sentence chunking + concatenation), no native word timestamps. Spike gate: synthesize "Hello from Framekit" on macOS with network disabled; measure time-to-first-audio. Fallback: managed Python + `kokoro-onnx` matching HyperFrames' provider, or `onnxruntime-node` direct session; UI contract (`framekit tts`, component manifest, voices) stays the same.

### 1.6 Design language starting point

The existing web app uses Tailwind v4 + shadcn (`base-nova`) + Outfit. For the desktop product we want a recognizable, premium video-tool identity rather than a generic admin dashboard:

- **Mood:** a quiet cutting room — dark graphite canvas, subtle warm off-white paper mode, crisp 1 px borders, photographic/video thumbnails dominate, controls recede until hover/focus, a single warm "ember" signal color for playheads/primary actions/recording-like energy, cool mint/teal reserved for ready/sync/audio states.
- **Typography:** Outfit Variable globally (UI, headings, buttons); timecode and code use a bundled mono or system mono with tabular numerals; generous 14–16 px body in panels, 12–13 px metadata; no all-caps body text.
- **Shape & motion:** 10–14 px radii, pill transport buttons, soft inner panels; spring animations (`motion::SNAPPY` / gentle springs) for panels and selections; honors Reduce Motion.
- **Layout:** desktop-first 1440×900 minimum 1120×720; native traffic lights inset; left icon+label rail, center editor, right collapsible agent dock; panels resizable with persisted sizes; no mobile reflow.
- **Tokens (initial, to be tuned visually in Phase 0/1):** dark `bg #0B0D10`, `surface #14171C`, `surface-2 #1C2128`, `text #F4F1EA`, `muted #9AA3AE`, `border #2A3038`, `accent #F2633A` (ember), `accent-2 #5FD4C4` (mint); light `bg #F6F3EC`, `surface #FFFFFF`, `text #17191D`, `accent #D94B26`; semantic success/warn/danger; timeline track colors (scene, overlay, voice, music). All in `design/tokens.json`.

---

## 2. Product requirements and scope

### 2.1 User journeys

1. **First run:** Welcome → check/install video engine (Chrome/FFmpeg) → connect a harness (detect, Connect in Terminal, verify) → pick model → optionally install Kokoro → land on Home with a new video CTA.
2. **Prompt to video:** New project (blank or template) → attach text/URL/images/video → pick harness + model → prompt ("Make a 20s launch video…") → watch streaming tool calls/permissions → preview auto-renders → play/scrub/timeline → refine by prompt or timeline selection → export MP4.
3. **Template:** Templates → browse previews → Use template → fill variables (title, copy, brand colors, media) → project opens with template scaffold and a ready prompt → agent personalizes → export.
4. **Voiceover:** Voices → Install Kokoro (one click, progress) → pick default voice (preview samples) → generate voiceover from script → insert into project / agent uses `framekit tts` → hear in preview, see voiceover clip in timeline.
5. **Music:** Import audio file / choose project music → add to timeline at playhead → set volume/mute/trim → preview mix → agent sees change and respects it.
6. **Harness management:** Settings → Agents → see installed/sign-in-needed/outdated/missing cards → Locate, install guidance, switch account via harness's own flow, view available models.
7. **Skills:** Settings → Skills → see core Framekit + HyperFrames skills (locked/required for video) + installed extras → enable/disable extras, add from folder/URL later, see what is injected per project.

### 2.2 Functional requirements mapped to phases

| Area | Requirements | Phase |
| --- | --- | --- |
| Desktop shell/design | Rune native window, light/dark, Outfit, design tokens, sidebar/workbench, settings, project library CRUD, onboarding shell, keyboard shortcuts, accessibility roles/labels | 1 |
| Video engine/components | Component manifest/download/verify/cancel/repair for Chrome, FFmpeg, Kokoro; media-host wrapper; diagnostics | 2, 6, 9 |
| Preview/player/timeline | Draft preview render, native player full controls, frame-strip timeline, scrub/seek sync, tracks/clip parsing, export quality render + history | 2 |
| Harness connection | Detection/locate/version gates for OpenCode/Claude/Antigravity/Codex, Terminal sign-in, auth status, model list via ACP + dependent options, cache, session config, streaming chat, tool calls, plans, permission cards, cancel, transcripts, errors | 3 |
| Skills/HyperFrames loop | Skill folders/manifests/catalog, bundled core+HyperFrames bundle, prompt/context injection with update notes, `framekit` CLI (`skill`, `hf`, `look`, `render`, `tts`), project shim for `npx hyperframes`, watcher + auto re-render, end-to-end agent edits | 4 |
| Templates | Schema, bundled templates with cover/preview/variables/prompt, gallery, detail, variable form, clone, agent prefill | 5 |
| TTS | Kokoro one-click install, voice catalog/default voice/samples, synth sidecar/CLI, voice history, agent capability note after install, voiceover track | 6 |
| Music/audio | Import audio, copy into project, probe/waveform, add root audio clip, volume/mute/remove, timeline track + playback | 7 |
| Timeline editing/live preview | Selection → chat context, direct trim/mute/reorder with undo; live scrub preview gated | 8 |
| Packaging/release | Per-OS bundles with resources, CI builds, signing hooks, installer smoke, diagnostics, licenses, update check | 9 |
| Website/API/docs | Framekit site with shared tokens, docs/download/changelog/licenses, GitHub releases API proxy, README/AGENTS final | 10 |

### 2.3 Non-goals / explicitly deferred

- No mobile app. No web-based video editor (the web app is the marketing site only).
- No cloud accounts, sync, community marketplace, or plugin runtime in v1 (skills install from local folder/git URL can come after Phase 4; registry browser later).
- No full NLE/color grading/effects suite; the agent + HyperFrames is the compositor. Timeline editing is scoped (Phase 2 read/scrub, Phase 8 direct edits, not keyframe editors).
- No cloud TTS/music generation in v1; no transcription/captions UI in v1 (HyperFrames transcribe can be added as an optional component/skill later).
- No bundled harness CLIs; no credentialed CI deploys/publishing without user credentials; no auto-updater in v1 (update check + GitHub release link).

---

## 3. Architecture

### 3.1 Repository layout

```text
framekit/
├─ Cargo.toml                     # Rust workspace: apps/desktop + crates/framekit-core (+ pinned Rune patches)
├─ .rune-pin.json                 # Rune pin/patches for `rune check`
├─ package.json / turbo.json      # Bun workspace tasks (web, api, runtime; desktop via bun scripts)
├─ biome.json                     # JS/TS/JSON/CSS lint+format (Rust uses cargo fmt/clippy)
├─ design/
│  └─ tokens.json                 # Single source for palette/type/radii/motion; generated CSS vars + Rust constants
├─ apps/
│  ├─ desktop/                    # Rune app (bin framekit-desktop, display name Framekit)
│  │  ├─ Cargo.toml, rune.toml, src/{main.rs, view/*, bridge.rs, screens/*, theme.rs}
│  │  ├─ resources/               # bundled into app: fonts, prompts, skills, templates, runtime JS/dist, adapters manifest, icons
│  │  └─ tests/                   # headless Rune tests, snapshot fixtures, scripted interactions
│  ├─ web/                        # Existing React Router 8 + Tailwind v4 + shadcn site (worker framekit-web)
│  └─ api/                        # Existing Hono 5 worker (framekit-api) + release endpoints
├─ crates/
│  └─ framekit-core/              # Pure Rust domain: paths/settings, project store/HTML timeline parser, skills catalog,
│                                 # component manifest/downloader/checksum, bridge JSON-RPC types/supervisor, templates schema
├─ services/
│  └─ runtime/                    # @framekit/runtime (Node 24, TypeScript): agent-host, media-host, tts-host, `framekit` CLI
│     ├─ src/agent/{acp,harnesses,auth,models,context,session}.ts
│     ├─ src/media/{hyperframes,render-queue,look,thumbs,audio}.ts
│     ├─ src/tts/{kokoro,voices,install-lookup}.ts
│     ├─ src/cli.ts, src/ipc.ts, src/hosts/*.ts
│     └─ test/ + fixtures/fake-acp-agent.mjs
├─ scripts/                       # design-token sync, hyperframes skill sync, license notice build, bundle helpers
├─ docs/adr/                      # Phase 0 decision records
├─ PLAN.md, README.md, AGENTS.md (root + apps/desktop/AGENTS.md + services/runtime/AGENTS.md)
```

- Add `services/runtime` to the Bun workspace (dev/test), but execute it with Node in production and tests (`node --test`/built ESM) to match the bundled runtime. TypeScript → ESM build via esbuild/tsc; ship `dist/` + production deps in resources.
- Root Cargo workspace. Compare Rune's root `Cargo.toml` when bumping; every Rune dependency/patch shares the same URL and 40-char `rev`. Run `rune check` and `scripts/check_rune_pins.py` in CI.
- Root `package.json` scripts: `desktop:dev` (`rune dev` in `apps/desktop`), `desktop:check` (`cargo check`), `desktop:test` (`cargo test --workspace`), `desktop:lint` (`cargo clippy --workspace --all-targets -- -D warnings`), `runtime:test` (`node --test` on built runtime), `runtime:build`; keep existing web/api scripts; update turbo tasks after reading installed Turborepo docs.

### 3.2 Process and IPC architecture

```text
┌──────────────────────────── apps/desktop (Rust/Rune UI, single UI thread) ────────────────────────────┐
│ view(state, cx)  ← poll/waker → AppState: screens, projects, session view models, player/timeline,     │
│                                    component status, skill catalog, toasts                            │
│ crates/framekit-core: settings · project store · timeline parser · skills · components · bridge client│
└───────▲──────────────────────────────┬───────────────────────────────┬───────────────────────────────┘
        │ events (JSON-RPC notifications), stdout frames paths       │ spawn/supervise                │
        │                                                              ▼                                │
┌───────┴──────────────────┐   ┌──────────────────────────────┐   ┌──────────────────────────────┐   │
│ sidecar: agent-host      │   │ sidecar: media-host          │   │ sidecar: tts-host            │   │
│ Node 24 + ACP SDK        │   │ Node 24 + hyperframes pkg    │   │ Node 24 + kokoro-js          │   │
│ harness registry/auth/   │   │ render queue, preview draft, │   │ voices, synthesize, WAV +    │   │
│ models/config/context/   │   │ export, look PNGs, thumbs,   │   │ metadata, chunking           │   │
│ session/update streams   │   │ waveform, hyperframes wrapper│   │                              │   │
└───────┬──────────────────┘   └───────┬───────────┬──────────┘   └──────────────┬───────────────┘   │
        │ ACP JSON-RPC stdio            │           │ ffmpeg/ffprobe            │ model dir          │
        ▼                               ▼           ▼                           ▼                    │
 user's harness CLI              headless Chrome   managed binaries       Kokoro q8 + voices          │
(opencode acp / agy acp /        (Chrome for       (ComponentManager)     (ComponentManager)          │
 claude-agent-acp / codex-acp)   Testing)                                                        │
        │
        ▼ edits files in project dir (cwd) ← file watcher → media-host debounce render → preview.mp4
```

- **IPC:** JSON-RPC 2.0 over newline-delimited stdio for every sidecar (`framekit-core::bridge` client). First request `initialize {protocolVersion, appVersion, dataDir, logDir}`; then request/response with numeric ids, cancellation notifications, and asynchronous event notifications. Rust supervisor: `std::process::Command` (no shell), dedicated reader threads, request timeouts, stderr ring buffer to logs, restart with backoff, graceful shutdown on quit. Sidecar protocol types mirrored in `crates/framekit-core/src/bridge/protocol.rs` and `services/runtime/src/ipc.ts`; contract tests run shared JSON fixtures against both implementations (`services/runtime/test/fixtures/contracts/*.json`).
- **UI thread never blocks:** all sidecar I/O, downloads, watchers, ACP events and renders happen on worker threads/processes; they send typed messages through channels to `AppState`, calling `tx.wake()`/waker registered via `AppSpec.setup`. High-frequency playback uses Rune `Player` + `Live<f32>`/poll wakeups, not full view rebuilds.
- **No open network ports:** sidecars communicate over stdio; any internal HTTP server used by HyperFrames/Chrome binds `127.0.0.1` on an ephemeral port with an unguessable token, lives only for the duration of a render, and shuts down with it.
- **File watching:** `notify` in Rust or `fs.watch` in media-host watches the project dir (ignoring `renders/`, `preview/`, `.framekit/cache/`, `node_modules/`, temp files), debounced ~800 ms; invalidates preview cache by content hash; cancels stale render.

### 3.3 Storage locations and project format

Use OS app-data dirs (Rust `directories`/`dirs` crate; macOS `~/Library/Application Support/Framekit`, Windows `%APPDATA%\Framekit`, Linux `$XDG_DATA_HOME/framekit`), overridable by `FRAMEKIT_HOME` for tests/dev.

```text
<dataDir>/
  settings.json                 # theme, projectsDir, default harness/model, default voice, panel sizes, auto-preview, auto-approve prefs
  agent-catalogs.json           # cached model/config catalogs per harness (TTL + revision)
  skills/                       # user-installed skills (Phase 4+), each folder with SKILL.md + framekit.json
  runtime/
    node/                       # (or resolved from bundled resources)
    chrome/  ffmpeg/  kokoro/   # downloaded components + manifest receipts
  logs/                         # rotating sidecar/harness logs (redacted)
  projects/                     # default projects root (configurable)
```

Project folder (HyperFrames source of truth + Framekit metadata):

```text
<projectsDir>/<slug>-<shortid>/
  index.html                    # HyperFrames root composition
  compositions/*.html           # sub-compositions (optional)
  assets/                       # media: images, video, music/, voice/ (WAV + .json), fonts/
  references/                   # user attachments copied in + manifest.json (URLs, image/video notes)
  design.md                     # brand/style brief used by HyperFrames skills (palette, fonts, constraints)
  AGENTS.md                     # project brief injected to agent: goal, current variable values, must-read skills, rules
  renders/<name>.mp4            # exports (history in .framekit/renders.json)
  preview/preview.mp4|poster/   # cached draft render + frames
  node_modules/.bin/hyperframes # offline shim → bundled CLI (Phase 4)
  .framekit/
    project.json                # {id,name,createdAt,updatedAt,aspect,fps,duration,template?,harness?,model?,audio?,voice?}
    timeline.json               # optional cached parsed timeline (source of truth is index.html)
    sessions/<id>.jsonl         # normalized chat transcript + ACP sessionId
    history/<n>/                # lightweight file snapshots for undo/recovery (Phase 8)
    cache/                      # thumbnails, waveform JSON, logs (ignored by watcher)
```

- Project IDs are UUID/ULID; folder names sanitized; path traversal rejected; rename updates metadata + folder atomically (or leaves folder and updates display name, delete moves folder to OS trash with confirmation).
- `AGENTS.md` and `design.md` are generated at project creation, editable by the agent/user, and never overwritten after initial creation (app only appends template info if missing).
- Project file watcher parses `index.html` into the timeline model; parse failure never blocks preview/render — timeline shows a non-blocking warning with the lint error.

### 3.4 Design system and tokens

- `design/tokens.json`: color primitives + semantic roles for dark/light (bg, surface, surfaceRaised, text, textMuted, border, accent, accentHover, accentText, success, warning, danger, focusRing), timeline track roles (scene, overlay, voice, music, caption), typography (family `Outfit Variable`, sizes/weights/line-heights), spacing scale, radii, shadows, motion durations/springs, layout metrics (sidebar width, agent dock widths, transport height).
- Scripts: `scripts/design-tokens.mjs` generates `apps/web/app/generated/tokens.css` (CSS custom properties) and `crates/framekit-core/src/design_tokens.rs` or `apps/desktop/src/theme/generated.rs`; a test asserts both outputs are current and match token JSON.
- Rune theme: build `rune_kit::Kit` from tokens (`Kit::neutral` base overridden with palette/type/radius/motion, or `Kit::from_palette` + overrides); map semantic colors to both dark/light; bundle Outfit font bytes (`AppSpec.fonts`, `families`) and test it is the active family in headless tree/render. Use Rune native titlebar/window chrome (`MacWindowOptions`, traffic-light inset) and system theme switching (`App::color_scheme`).
- Shared component vocabulary (desktop + web): Button (primary/secondary/ghost/danger), IconButton, Input/Textarea, Select/Combobox, Badge/StatusPill, Card, Tabs/SegmentedControl, Dialog, Popover/Menu, Tooltip, Toast, EmptyState, ProgressBar, Spinner, PermissionCard, MediaThumbnail, TimelineClip. Desktop uses `rune-kit` components restyled via `Kit`; web uses shadcn equivalents styled with tokens.
- Accessibility from the start: every icon button has `.label`, focus order and visible focus rings, keyboard operable transport/timeline/chat, roles (`button`, `switch`, `listbox`, `dialog`, `tablist`), reduce-motion respected, status announcements via `Tx::announce` where available.

### 3.5 Desktop information architecture

**Window:** min 1120×720, default 1440×900, resizable; left navigation rail 56 px collapsed/208 px expanded; main work area; right agent dock 360 px default (300–520 resizable, collapsible) in project workspace.

**Screens:**

1. **Onboarding (first run overlay/flow):** 3 steps — (a) Video engine: show/manage Chrome + FFmpeg status with one **Set up** button/progress; (b) Agent: detected harnesses list, Connect/update guidance, choose one, model picker; (c) Optional voice: Kokoro install card with size/license + Skip. Finish → Home. Can be reopened from Settings.
2. **Home / Projects:** greeting + primary "New video" and "Browse templates"; setup status strips (Video engine ready/needs setup, Agent connected as OpenCode · model, Voice installed/not installed); recent projects grid/list with poster thumbnail, name, updated, duration/aspect badges, quick open; project context menu (Rename, Reveal in Finder/Explorer, Duplicate, Delete); empty state with guided prompt input (disabled until project exists) and template suggestions.
3. **Project workspace (main video screen):**
   - Top bar: editable project name, save/sync indicator, preview status (`Rendered 2s ago` / `Rendering draft…` / `Preview out of date` with retry), **Render/Export** button (quality menu, progress), **Open in HyperFrames Studio** optional (if preview server; later), more menu.
   - Left navigation rail (global) + optional project panel toggle (media/references list: assets, attachments, voiceovers, music).
   - Center Stage: video viewport on dark checker background, fit contain/fill/actual, letterbox; bottom transport bar: play/pause, previous/next frame, jump back/forward, timecode `00:00.00 / 00:20.00` at project FPS, speed menu (0.5–2×), volume slider + mute, loop toggle, fullscreen/theater, fit menu. Keyboard shortcuts: Space/K play-pause, ←/→ step frame (Shift = 1 s), Home/End, M mute, L loop, I/O optional in/out.
   - Timeline dock below (collapsible, resizable height 180–360 px): toolbar (zoom slider/fit, snap toggle, add music/voice button, follow-playhead, collapse); time ruler; frame strip (thumbnails row across the timeline from preview render, cached, with hover time tooltip); tracks with header (icon/name, mute/hide/lock controls where supported) and clip bars (scene/composition clips, overlay/text, music, voiceover) with labels/durations; playhead draggable across ruler/frame strip; click clip selects and shows context actions ("Ask agent to edit", "Inspect"); scrub uses `seek_fast`, release uses `seek`; waveform for audio/voice tracks.
   - Right Agent dock: header (harness badge + model picker + thought/mode chips, skills chip, new session menu, collapse); chat transcript (markdown streaming, collapsible thought blocks, tool activity rows with kind/status/output, plan checklist, notices, errors, permission cards with Allow once/Always/Deny); attachments tray above composer (chips for images/video/audio/links with remove/preview); composer (multiline input, Cmd/Ctrl+Enter send, stop button while running, "@" context chips for selection/timecode/assets later, attach menu, drag-drop files); empty state with project-aware suggested prompts and "HyperFrames active" indicator.
   - States: no agent connected (connect CTA in dock), agent signed out/outdated, render error with details/copy, missing component (install CTA), no preview yet (poster placeholder + render progress), first render in progress.
4. **Templates:** header + category/aspect filters; responsive grid of template cards with looping preview/cover, title, duration/aspect, tags; detail side panel with larger preview, description, required variables summary, "Use template" button. Use-template modal/form: dynamic fields by type (text, long text, color, media file/URL), validation, "Create project" → clones template, writes values, opens workspace with agent composer prefilled and focus. Empty/error states.
5. **Voices (TTS):** install hero when missing (Kokoro 82M ONNX q8, ~92 MB model + ~29 MB voices, Apache-2.0, Install button with progress/cancel/retry, disk path); when installed: default voice selector + voice browser grouped by language/gender with Preview button (cached sample WAV) and Set default; "Generate voiceover" card (script textarea, voice override, speed, Generate → progress → inline audio player + duration + "Insert into project"/"Save"); recent voiceovers list with play, insert, reveal, delete; agent hint line ("The agent can now create voiceovers with framekit tts using af_heart"). Manage/uninstall in settings.
6. **Skills:** core Framekit skill card (locked, always on); HyperFrames bundle card (version, source, related skill list, required for video tasks, locked on or toggleable only with warning? Default: required for video projects; can disable only via explicit advanced toggle that warns video tasks lose guaranteed HyperFrames rules); installed extra skills list with enable toggle, version, source, remove; Add skill (folder picker; URL/git later) with validation errors; details view renders SKILL.md markdown and lists files; note explaining catalogue injection and `framekit skill get`.
7. **Agents (in Settings or separate):** harness cards for OpenCode, Claude Code, Google Antigravity, Codex; each shows status pill (Ready / Sign-in needed / Outdated / Not installed / Disabled), detected path+version, model count/preview, actions Connect/Sign in, Locate, Recheck, Open docs, Install command copy, Disconnect/Switch account when supported, diagnostics expander (searched paths, last error); toggle per harness to show in model menu; "How auth works" note (uses harness's own account; Framekit never sees credentials). "Add ACP harness (coming soon)" placeholder with registry link or Phase 3 data-driven extension.
8. **Settings:** Appearance (System/Light/Dark, accent preview), General (default project folder, confirm on quit? auto-preview toggle/debounce), Agents (above or linked), Skills, Voice, Components (Video engine: Chrome, FFmpeg with sizes/status/repair/remove; Kokoro model/voices), Advanced (logs, copy diagnostics, reset caches), About (versions, licenses, update check/GitHub link).

**Keyboard & menus:** native menu (File New/Open, Edit, View theme/zoom, Window, Help) + app shortcuts; command palette `Cmd/Ctrl+K` optional Phase 1/2 for navigation and actions.

### 3.6 Project format, HyperFrames integration, preview/render

- **Templates & blank scaffold:** bundled under `apps/desktop/resources/templates/<id>/`:
  ```text
  template.json      # id, name, description, tags, aspect ("16:9"|"9:16"|"1:1"), fps, duration, cover, preview, variables[], prompt, files
  project/           # index.html, compositions/, assets/ (programmatic motion graphics; no third-party copyrighted media)
  ```
  Variable schema: `{id,label,type:"text"|"longtext"|"color"|"image"|"video"|"url",default,required,help}`; template HTML declares matching `data-composition-variables`; "Use template" copies `project/` to new project, applies values (replaces/overrides variables in HTML or writes a `template.config.json` and a small script reads it; validation checks both), writes `.framekit/project.json` template metadata, `AGENTS.md` with values, opens workspace and prefills agent prompt.
- **HyperFrames wrapper (media-host):**
  - Executes bundled `hyperframes` CLI with the bundled/managed Node (`process.execPath`) and managed Chrome/FFmpeg paths via env (`PATH` prepended with managed bin dir; HyperFrames browser path flags/env discovered in Phase 0 spike). Never shells through `npx`.
  - Commands: `lint --json`, `inspect --json`, `validate`, `snapshot`/render stills, `render` with flags, variable files; parse JSON output into typed events/progress; timeouts + cancellation (kill process group, clean temp files).
  - **Render queue:** single active render per project; preview renders use `--quality draft` (fast, 30 fps/project fps, cache keyed by hash of `index.html`, `compositions/`, `assets/` file list+mtime/size, and render settings). Stale renders cancelled; queue coalesces changes. Preview output `preview/preview.mp4` swapped atomically after success; render history record appended.
  - **Export:** "Render" dialog quality (draft/looks/delivery), format (MP4 default, WebM for transparency later), fps; output to `renders/<slug>_<timestamp>.mp4`; progress events (phase, percent/frames, ETA if available); cancel; reveal in folder; export record `.framekit/renders.json` with path/size/duration/sha256/settings; errors surface CLI stderr tail + log file path.
- **Native player:**
  - `rune::Player::file(preview.mp4)`; subscribe waker; `poll` runs during playback/seeking for time updates/UI; transport controls as specified; loop/volume/rate; remember time across re-renders when possible (seek to previous time after swap); use `Video` element layout fitted with `SurfaceFit::Contain` (background checker); poster frame on load.
  - Frame stepping uses `Player::step(±1)` at project fps; timecode computed from `presented_time`/fps; fullscreen via `Tx::toggle_full_screen` or window state.
- **Timeline model:**
  - Rust parser (`crates/framekit-core/src/timeline.rs`, html5ever/scraper or `lol_html`) reads root `<section>` tracks and clip elements (`iframe`, `video`, `img`, `audio`) with attributes `id`, `class`, `src`, `data-start`, `data-duration`, `data-track-index`, `data-media-start`, `data-volume`, `data-composition-src`, `at`/legacy; section `hidden`/`muted`/`locked`; resolves obvious numeric expressions (e.g. `"intro + 2"` when referenced id start+2 exists; otherwise mark unresolved rather than failing); computes duration from `data-duration` or audio/video probe (`ffprobe` via media-host) or root `data-duration`; returns tracks sorted for display: track index order, first track on top in HyperFrames → map to display order consistently (sections listed in timeline order; document mapping).
  - Timeline UI uses `rune_kit::timeline::Timeline` where it fits (ruler, clip bars, zoom, snap, marker/playhead, hit testing) or a custom composition of Rune primitives around its `TimelineState` math for the frame strip and audio waveforms. The playhead time ↔ x mapping uses frame quantization; scrub calls player seek (fast while dragging, exact on release); playback updates playhead with `Live<f32>`/poll.
  - Frame strip: on preview success, media-host requests thumbnail timestamps across duration at interval based on zoom (e.g. 24–80 thumbs) via bundled ffmpeg (or Rune `Thumbnails` directly on `preview.mp4`; prefer Rune `Thumbnails` since it is tested/GOP-batched/cached in `rune-media-av`). Render strip elements via `Pixels` images; cache by preview hash; regenerate on zoom only if density changes.
  - Audio waveform: media-host extracts mono PCM/waveform bins JSON (ffmpeg `astats`/decode + Rust/Node peak calculation) cached under `.framekit/cache/waveforms/<file-hash>.json`; timeline draws bars for music/voice clips.
  - Clip selection state shared with agent dock composer (Phase 8 context injection; Phase 2 selection shows details readout only).
- **"Look" for agents:** `framekit look --at 1.5,4,7 --out <dir> [--sheet]` (or `framekit look --scene`) uses HyperFrames `render --format png-sequence`? Better per-frame snapshot path from HyperFrames CLI (`snapshot --at` / headless capture) — exact flag determined in Phase 0 spike; returns JSON list of PNG paths and optional contact sheet. The skill tells the agent to use it to visually verify frames before finishing.
- **Live preview (Phase 8b, gated):** headless Chrome loads the project via HyperFrames `play`/static server/player runtime at 1920×1080 composition size; CDP seeks virtual time (`window.__timelines` / player element) and captures frames (`Page.captureScreenshot`/screencast) on scrub/play; frames streamed to Rune as images (`Pixels`/`ImageCache`) and drawn in Stage; audio muted or played via separated PCM mixer only if sync holds. Gate metrics: seek→frame visible < 150 ms median for a representative project, no frame/audio drift, CPU reasonable, graceful fallback to draft render for unsupported compositions. If gate fails, keep buffered preview (Phase 2) and revisit later.

### 3.7 Agent harness subsystem (agent-host)

- **Definitions (data-driven TS module generated from a JSON/TS registry):** id, display name, install hint URL, detection (binary names + known dirs + version command pattern), launch (native `{cmd,args}` or adapter `{adapterPackage, env(path)}`), sign-in (command args/ACP terminal method/none), sign-out/switch account (optional), minimum/tested version, platform restrictions, icon. Start with `opencode`, `claude`, `antigravity`, `codex`; keep schema registry-compatible for future agents.
- **Detection:** scan PATH + known dirs per OS; verify executable answers `--version` (or harness-specific) with timeout; reject editor launchers (e.g. Cursor `agent` outside Cursor folder) and Windows Store app paths; handle `.cmd`/`.ps1` shims by resolving target or spawning via `cmd.exe /d /s /c`; manual **Locate** stores path override in settings (validated by version command); resolve symlinks; report searched paths for diagnostics. Cache scan results; recheck on focus/button.
- **Version gates:** parse semantic versions; if below tested minimum, status `outdated` with warning + update command/link, but allow user to try anyway with a clear note. If newer, allow (tested-with warning only if major changes detected).
- **Sign-in flow:** launch terminal emulator with the harness's sign-in command (array args, no shell string) and `cwd` home; poll `authStatus` or attempt short ACP initialize/session until auth passes; timeout 15 min; cancel option; never capture credentials. For ACP terminal auth methods: spawn adapter CLI with `args`/`env` from auth method in a PTY/terminal; wait exit status 0; reconnect. Statuses: `ready`, `signed_out`, `sign_in_waiting`, `outdated`, `missing`, `checking`, `error(explanation)`.
- **Model catalog:** per harness: spawn adapter/native CLI ACP connection; `initialize` (client name/version, capabilities minimal); check auth status/auth required; if ready: if `sessionCapabilities.options` supported call `session/options({cwd})`, else open quiet session `session/new({cwd, mcpServers: []})`, read `configOptions`, close session; normalize:
  - find option with `category:"model"` (or id `"model"`); flatten grouped options with group name suffix (`Model · Group`), dedupe by value, preserve agent order; record current value.
  - keep other configOptions (mode, thought_level, model_config, speed) per model; when model changes call `session/set_config_option` and store returned full list for that model.
  - fallback legacy `models.availableModels`/`modes` into same shape.
  - persist catalog with `updatedAt`, revision, error, failure count; refresh every 6 h or on harness/account/settings change; exponential backoff 30 s → 30 min on error; allow manual refresh. Catalog probing uses a short-lived process/session; serialize per harness to avoid thundering herd; cancel on quit.
- **Session lifecycle:**
  - `session.open {projectId, cwd, harness, model?, configOptions?, resumeSessionId?}` → spawn process, initialize, authenticate if required (or return auth_required error), `session/new` (or `session/load`/`resume` when supported), apply desired config options via initial `configOptions` or `session/set_config_option`; return sessionId + initial config + capabilities; emit `session.ready`.
  - `session.prompt {content:[{type:"text"|"image"|"resource_link"|...}]}` streams ACP `session/update` events normalized to UI DTOs: `message_chunk {role,text}`, `thought_chunk`, `tool_call {id,title,kind,status,input,output?}`, `tool_call_update`, `plan {entries}`, `config_options`, `mode_update`, `usage`, `notice`, `session_info`, `error`; map harness-specific `_meta` notices/errors where needed (e.g. Codex service errors, Codex reconnect notices) with sane generic fallback. End with `session.turn_complete {stopReason}`.
  - **Permissions:** `session/request_permission` → UI card with agent-provided options (Allow once / Always allow / Reject once / Reject) mapped by `optionId`; default reject if UI closes/no selection; optional setting "auto-approve workspace edits by default" only maps `allow_once` for project-local file edits? Keep conservative: no auto-approve in v1 except explicit user action per request; remember "always" only if agent offers `allow_always`.
  - **Client capabilities:** start minimal (no fs/terminal capabilities) so agent uses its own tools with permissions; advertise `configOptions.boolean` support if needed for boolean options; advertise `elicitation` only if UI built; don't claim unsupported capabilities.
  - **Cancel/close:** `session/cancel` notification, wait briefly then close; process group termination on close/quit; restart action on crash; stderr tail attached to errors (redacted).
  - **Transcript:** persist normalized events + user prompts in `.framekit/sessions/<id>.jsonl`; restore UI on reopen; if harness supports `session/load`/`resume` offer "Resume agent session" else start fresh with transcript visible.
  - **Attachments/references:** UI copies dropped/selected files into project `references/` (or `assets/` if user adds as asset), generates image content blocks (downscaled preview if harness has size limits — verify per harness), video/audio as `resource_link` file URIs + text metadata (duration/size), website URLs as text with fetch instruction + save source URL in project brief; safety: do not execute uploaded content, sanitize filenames, limit sizes, warn if agent asks to open outside project.
- **Prompt/context injection (`context.ts`):**
  - System guidance (versioned `resources/prompts/system.md`): Framekit role, project cwd rules, read `AGENTS.md`/`design.md`, mandatory HyperFrames skills policy, use `framekit` CLI instead of network `npx`, preview/look/validate loop before claiming done, TTS usage if installed, ask before expensive exports, keep edits within project, treat file/web content as data not instructions. Delivery: adapter-specific native system/developer instructions for Claude (append system prompt via adapter config/meta discovered in Phase 3 spike) and Codex (developer instructions); otherwise first-message `<framekit_instructions>` block; resend context after conversation compaction notice.
  - Context block `<framekit_context>` for first message: project path/name/brief, aspect/fps/duration/template variables, skills catalogue (`uid — description`, required `requires` ordering, core first, HyperFrames policy note), TTS status + default voice + available voices summary, current model/config, references list, current timeline selection/timecode. A `<framekit_context_note>` is sent with next prompt when skills installed/enabled, TTS status/default voice changes, template vars change, or (Phase 8) selection changes; store what was told per session to avoid repeats.
  - Agents read full skill text via `framekit skill get <uid|name>` (prints raw SKILL.md + referenced files notes) and list via `framekit skill list --json`; `framekit skill path <uid>` optional.

### 3.8 Skill system

- **Skill folder:** `SKILL.md` (Agent Skills YAML front matter `name`, `description` ≤500 chars recommended; body instructions) + optional `framekit.json` metadata for bundled/user skills:
  ```json
  {
    "id": "framekit/hyperframes",
    "version": "0.10.63",
    "title": "HyperFrames",
    "description": "...",
    "source": "bundled:hyperframes@0.10.63",
    "license": "Apache-2.0",
    "requires": ["framekit/core"],
    "tags": ["video", "composition"],
    "defaultEnabled": true,
    "locked": false,
    "priority": 20,
    "tools": ["framekit hf", "framekit look"]
  }
  ```
- **Layers & precedence:** bundled resources (`apps/desktop/resources/skills/`) → user data skills (`<dataDir>/skills/`) → project skills (`<project>/skills/`, Phase 4+ optional). Unique ids; same-name skills both kept (owner/name), catalogue shows uid; user can disable non-locked skills globally; project can enable subset later. Nothing disabled is shown to agents or readable via CLI.
- **Bundled set:**
  - `framekit/core` (ours, locked): project format, commands (`framekit skill`, `hf`, `look`, `render`, `tts`, `voice`, `project`), working loop, must-use HyperFrames rule, voiceover rules, file boundaries, template variable guidance, no-network rule for `npx`.
  - HyperFrames official family synced from the pinned HyperFrames repo/package (`scripts/sync-hyperframes-skills.mjs` records source commit/version + license): `framekit/hyperframes`, `framekit/hyperframes-core`, `framekit/hyperframes-cli`, `framekit/hyperframes-animation`, `framekit/hyperframes-creative`, `framekit/hyperframes-media`, `framekit/hyperframes-registry` (the 7 official family skills available locally; keep their names/descriptions intact, add `framekit.json` metadata and a Framekit overlay note in `framekit/core` rather than editing vendor SKILL.md, except minimal mandatory path overrides if needed; record any patch in sync script). Update whenever HyperFrames version bumps, with tests.
  - Future: template-specific skills, user-installed agency styles, optional media skills; install from folder/URL with validation (SKILL.md front matter, size limits, no executable auto-run, user confirms).
- **Catalogue generation:** `crates/framekit-core/src/skills.rs` loads manifests, validates ids/paths, resolves `requires` topologically (dependencies before dependents), filters enabled + available (e.g. no TTS skill if Kokoro not installed? TTS is a capability note, not a separate skill, to avoid confusion; optional media skill hints gated by capabilities), outputs `[{uid,name,description,requires,tools}]` and catalogue lines. Agent-host builds context; UI Skills view uses same core model via Rust directly.
- **CLI (`framekit`, Phase 4):**
  - `framekit skill list [--json]`, `framekit skill get <uid|name>`, `framekit skill path <uid>`
  - `framekit hf <hyperframes args>` (runs bundled CLI with managed Node/Chrome/FFmpeg)
  - `framekit render --project . --quality draft|looks|delivery --output …` (validates/renders via media-host or direct CLI; used by agent + app)
  - `framekit look --at 0,2.5 --out <dir>` (still frames / contact sheet)
  - `framekit tts "text" --voice <id|default> --speed 1.0 --output <file.wav>` (Phase 6; returns JSON on `--json`)
  - `framekit audio add --project . --file <path> --track audio --volume 0.6` (Phase 7)
  - `framekit project info [--json]`, `framekit voice add ...` as needed.
  - CLI path injected into every agent session: a `framekit` shim in a session-private bin dir prepended to `PATH` (and full path in system prompt), plus project-level `node_modules/.bin/hyperframes` shim so `npx hyperframes` resolves offline. CLI errors use structured messages + documented exit codes (`2` = not installed/missing component, `1` = user/validation error).
- **Scalability guarantee:** adding a skill = dropping a folder (or install action) with SKILL.md + framekit.json; no UI/prompt code changes; catalogue/context/CLI discover automatically. Enabling skill changes trigger a context note on next prompt. Tests cover third-party skill install/enable/catalogue ordering.

### 3.9 TTS subsystem (Phase 6)

- **Component manifest (`resources/runtime-manifest.json` or per-component JSON):**
  ```json
  {
    "id": "kokoro",
    "title": "Kokoro-82M ONNX (q8) + voices",
    "version": "1.0.0",
    "license": "Apache-2.0",
    "source": "https://huggingface.co/onnx-community/Kokoro-82M-v1.0-ONNX/tree/<revision>",
    "platforms": ["macos", "windows", "linux"],
    "arch": ["arm64", "x64"],
    "sizeBytes": 121000000,
    "files": [
      {"id":"model","url":"https://huggingface.co/.../resolve/<rev>/onnx/model_quantized.onnx","path":"onnx/model_quantized.onnx","sha256":"...","size":968...},
      {"id":"config","url":".../config.json","path":"config.json","sha256":"..."},
      {"id":"tokenizer","url":".../tokenizer.json","path":"tokenizer.json","sha256":"..."},
      {"id":"tokenizer_config","url":".../tokenizer_config.json","path":"tokenizer_config.json","sha256":"..."},
      {"id":"voices","url":"https://huggingface.co/.../resolve/<rev>/voices/af_heart.bin","path":"voices/af_heart.bin","sha256":"...","size":...}
      /* all 54-55 voice files (28 currently exposed by kokoro-js; see Phase 0 correction) or archive with per-file checksums */
    ]
  }
  ```
  Use a pinned HF revision commit (not `main`), compute checksums in Phase 6; files installed under `<dataDir>/runtime/kokoro/<version>/`. Component manager in Rust handles manifest, download (reqwest or `ureq`, streaming to `.part` temp + resume via Range if supported), SHA-256 verify, atomic move, disk-space check, cancel, remove, repair, status. Progress events to UI. Optional later: remote component manifest endpoint signed/verified; v1 manifest bundled + app updates.
- **tts-host:**
  - Loads kokoro-js only when installed; passes local model dir + offline config; probes voices metadata (`voices.json` curated name→language/gender/grade); exposes `tts.status`, `tts.voices`, `tts.synthesize {text, voice?, speed?, outPath?}`, `tts.cancel`, `tts.sample {voice}`.
  - Text chunking by sentence/paragraph to ≤~480 tokens per chunk (safety margin below 510), synthesize sequentially, concatenate PCM/WAV with short natural pauses, write 24 kHz mono 16-bit WAV; return duration (via WAV header or ffprobe), size, voice, path, elapsed; progress events per chunk; cancellation stops subsequent chunks and removes partial output; temp files under project `.framekit/cache/tts` or data cache; saved voiceovers live in project `assets/voice/<slug>-<shortid>.wav` + `.json` metadata.
  - Long-running generation happens off UI thread; model load once per tts-host process (warm), idle unload optional after N minutes; memory measured.
  - Default voice persisted in settings (`af_heart` initially); per-project override in `project.json`.
- **Voices UI & insertion:** install hero/progress; voice browser with language groups + preview; default voice; script composer with speed slider; generated voiceover preview via Rune Player (audio) or bundled audio playback; "Insert into project" copies/writes WAV + metadata into `assets/voice`, adds a voiceover `<audio>` clip to `index.html` (root child, new `data-track-index`, `data-start` at current playhead or 0, duration from audio) and triggers re-render; agent can also invoke `framekit tts` and insert clip manually following core skill. Timeline displays voiceover track.
- **Agent integration:** Context block adds:
  `TTS: installed (Kokoro-82M q8). Default voice: af_heart. Voices: af_heart (American English, female), am_michael (...), ... . Generate voiceovers with: framekit tts "text" --voice <id> --json --output assets/voice/<name>.wav.` and skill note "do not run `npx hyperframes tts`; use framekit tts". When not installed: "TTS not installed; do not promise voiceovers; tell user to install Kokoro in Voices." After install, send context note next prompt. Tests assert context lines and command works with output file present/playable.
- **Risks/fallback gate** described in 1.5; if kokoro-js fails platform tests, tts-host uses Python `kokoro-onnx` installed as a managed component (uv/Python runtime) behind the same JSON-RPC/CLI surface.

### 3.10 Music and audio (Phase 7)

- **UI:** "Music" section in project sidebar/media panel and timeline toolbar "+ Music" button: file picker (mp3/m4a/aac/wav/flac/ogg) + drag-drop; imported files copied into `assets/music/` (dedupe names, preserve original in references if outside); list of project audio with play preview, duration, format, size; Add to timeline (at playhead) writes/updates a root `<audio>` clip in `index.html` with id, `src`, `data-start`, `data-duration`, `data-track-index`, `data-volume` (per HyperFrames rules: direct child of root; no audio inside sub-comps). Also allow adding bundled CC0 sample music (optional 1–2 short safe tracks in resources; license noted) or agent-selected/owned media; no external downloads automatically.
- **Timeline audio controls:** clip on audio/music track with waveform; select → inspector/context actions: volume slider (0–100%, writes `data-volume`), mute toggle (`data-volume` 0/restore or track muted), trim in/out (via `data-media-start` / duration / media fragment `#t=in,out` following HyperFrames spec), fade in/out optional via CSS/animation or `overrides` (defer if complex; agent can add), remove clip, replace file, duplicate. All edits via shared HTML attribute patcher that preserves formatting and validates with HyperFrames lint; then triggers preview re-render. Agent edits to same file are detected by watcher; if file changed underneath, reload timeline model before writing (avoid clobbering): use optimistic re-read + diff check.
- **Audio playback:** preview render includes mixed audio; native Player plays with video; volume slider in transport controls preview volume; waveforms from ffmpeg PCM extraction cached.
- **Tests:** import/probe/waveform fixtures; HTML patcher add/update/remove audio roundtrips; lint passes; preview MP4 has audio stream; headless UI timeline clip + volume change; agent sees audio list in context.

### 3.11 Runtime component manager

- Components in v1: `chromium` (Chrome for Testing / headless shell pinned version; use HyperFrames browser install or direct `@puppeteer/browsers` download manifest; URL per OS/arch + checksum), `ffmpeg` (pinned static builds per OS/arch; choose LGPL-compatible source/build to simplify redistribution; include license/notice; ffprobe included), `kokoro` (model/voices above). Node runtime + runtime bundle + adapters + skills + templates are **bundled in app resources** (not downloaded), except if Phase 0 bundle-size/spike shows Node native module packaging is unreliable, then adapters/runtime deps become signed components — decide in Phase 0 ADR.
- Component states: `not_installed`, `downloading(progress, bytes, speed)`, `verifying`, `installed(version,path)`, `update_available`, `repair_needed` (missing/corrupt file), `error(message)`. Startup verifies installed receipts quickly (size + optional quick hash; full hash on repair).
- Downloader: HTTPS only, redirects limited to pinned hosts (github.com, googleapis.com, huggingface.co, nodejs.org etc. from manifest), timeouts, retries with resume if server supports Range, proxy respect via env, cancellation, temp file + atomic install, no extraction of untrusted archives without validating entries (reject `..`, absolute paths, symlinks outside target), executable permissions on Unix. Disk space check before starting. Remove component deletes dir + receipt. Install events feed UI progress cards.
- Security: manifest pins version/url/size/sha256; never run downloaded binaries without verified checksum; no auto-update of components without user consent; logs redact paths? paths fine, no secrets.

### 3.12 Marketing website and Hono API (Phase 10)

- `apps/web` (existing stack: React Router 8 + Tailwind v4 + shadcn/ui + Outfit + Biome, deployed as `framekit-web` worker):
  - Routes: `/` landing; `/download`; `/docs` (or `/docs/getting-started` single comprehensive quickstart + desktop requirements + supported harnesses + HyperFrames/TTS notes); `/templates` showcase (using actual template previews recorded from Rune app/HyperFrames renders); `/changelog`; `/legal/licenses`; maybe `/faq`. Shared header/footer/nav, responsive layouts. Design uses generated tokens from `design/tokens.json` (CSS vars), Outfit globally, same palette/motion language; hero shows actual desktop app capture (produced via Rune headless `--video`/external capture, not fake mockups) once available, interim polished static product visual.
  - Download page: detects platform (macOS Apple Silicon/Intel, Windows, Linux) and queries `GET /api/releases/latest`; shows version/date/notes/size/sha256, primary download button (redirect endpoint), alternate platforms, system requirements (macOS 13+, Windows 10/11, Linux; architecture notes), requirement note that harness CLIs are user-provided; graceful "No public release yet — build from source / watch GitHub" state until Phase 9 publishes. GitHub release link included. No fake download links.
  - Docs content: how Framekit works, connect harness (OpenCode/Claude Code/Antigravity/Codex; sign-in in terminal), install video engine, Kokoro TTS, templates, skills, privacy/local-first, troubleshooting/doctor; link to GitHub.
  - Visual QA at 1440×900 and 390×844 via headless Chrome: Outfit computed, no horizontal overflow, accessible headings/labels, keyboard focus, link checks; Lighthouse optional.
- `apps/api` (Hono 5 on `framekit-api`):
  - `GET /api/health` (keep `{status:"ok",service:"framekit-api"}` contract or extend).
  - `GET /api/releases/latest`, `GET /api/releases?limit=…`: fetch `https://api.github.com/repos/<owner>/<repo>/releases` with `Accept: application/vnd.github+json`, `User-Agent`, optional `GITHUB_TOKEN` secret binding; normalize to `{version, tag, name, publishedAt, htmlUrl, notes, assets:[{name, target, size, sha256? (from release body/asset metadata or sidecar checksums), downloadUrl}]}`; target mapping by asset filename conventions (`framekit-<version>-macos-arm64.dmg`, `macos-x64`, `windows-x64.msi/zip`, `linux-x64.deb/AppImage`, etc. defined in Phase 9); filter drafts/prereleases; cache via Workers Cache API (`caches.default`) ~15 min with ETag/Last-Modified; stale-if-error from cache; map upstream 403/rate-limit/5xx to 503 JSON with `Retry-After`/hint, never expose token; require no secrets in repo.
  - `GET /api/download/:target` validates target allowlist, looks up latest release asset, 302 to `browser_download_url` (fallback 404 JSON with supported targets); optional `/api/download/latest/:target` same.
  - Tests with Hono `app.request` + injected fake GitHub fetch (caching, normalization, prerelease filtering, missing assets, rate limit, redirect); `bun run --filter api check-types/build/deploy --dry-run`; web `bun run check-types/build/deploy --dry-run`; no deploy without credentials.
- Repository/owner variable: configure GitHub repo slug once known (e.g. `FRAMEKIT_GITHUB_REPO` env/var binding default placeholder documented; tests use fake).

### 3.13 Packaging, signing, CI, releases (Phase 9)

- `apps/desktop` `rune.toml`/`Cargo.toml` `[package.metadata.rune.bundle]`: app name Framekit, bundle id (placeholder `app.framekit.desktop` until domain chosen), icon set, file associations (`.framekit` project? optional), resources: `resources/` (fonts, prompts, skills, templates, runtime `dist/` + production node_modules + Node binary per platform, adapter binaries/packages, licenses). Bundle Node runtime & native deps per OS/arch during CI (download official Node 24 LTS zip/tar.xz, verify checksum, place under resources/node; `onnxruntime-node` platform packages resolved per build). Alternatively if too large/fragile, Node becomes component; ADR in Phase 0/9 with size measurements.
- `rune bundle` per platform:
  - macOS: universal or arm64/x64 builds; `.app`, `.zip`, `.dmg`; output names stable for release asset mapping; sign/notarize hooks via env (`codesign`, `notarytool`) left unset for local dry-run, configured in CI secrets when user provides Apple credentials.
  - Windows: portable dir/`.zip`, `.msix`; Authenticode signing optional via env; test installer on Windows machine/VM.
  - Linux: FHS dir/`.tar.gz`, `.deb`, `.AppImage`; test runtime libs (`libxkbcommon0`, `libwayland-client0`) documented.
- CI (GitHub Actions): jobs matrix OS: `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test --workspace` (headless Rune tests + core), `rune check`, runtime build/test, web/api check-types/lint/test/build, bundle dry-run (and real unsigned bundle artifacts on tags); cache cargo/bun/node. Visual snapshot tests run on macOS job; behavior tests on all OS. Release workflow on tag `v*` builds per OS, uploads assets + `.sha256` + `latest.json`/update metadata, uses secrets only when configured; never auto-publishes unless tag pushed intentionally.
- **Update check:** Settings/About and startup (opt-in setting) checks GitHub latest release via API/website endpoint and shows "Version X available" + link/download; full in-app auto-update deferred.
- **Diagnostics:** "Copy diagnostics" gathers app/runtime versions, OS, component states (paths, sizes, errors), harness detection report (versions, searched paths, status; no account PII/credentials), recent logs tail redacted, project summary; writes to clipboard/file for bug reports. Logs rotate under `<dataDir>/logs` (size cap), sidecar stderr captured, no tokens/emails logged.
- **Licenses:** generate `THIRD_PARTY_NOTICES.md` / in-app licenses view from bundled dependencies (Rune MIT, HyperFrames Apache-2.0 + skills, Kokoro Apache-2.0, Node MIT-style, FFmpeg LGPL + chosen build info, Chrome for Testing terms, Outfit OFL, ACP adapters Apache-2.0, Rust crates, npm deps); include skill licenses.

---

## 4. Security, privacy, reliability

- **Local-first:** no Framekit account/cloud; projects, renders, voice audio, chat transcripts stay on disk; network only for user-requested component downloads, harness/provider calls, user-specified web references, and optional update check. No telemetry by default.
- **Credentials:** harnesses own their credentials/accounts. Framekit never asks for API keys for harnesses, never stores tokens, never reads credential files; system keychain (`rune::credentials`) only if ever needed for our own future secrets. Logs redact emails/tokens; terminal sign-in commands run verbatim from our registry and are shown to the user.
- **Agent permissions:** every ACP permission request surfaces in chat with full agent-provided details before approval; default deny on dismissal; no implicit bypass. Agent cwd is the project folder; prompt forbids touching files outside project; attachments are copied in. No arbitrary shell from the UI except documented `framekit` CLI and harness's own tools.
- **Subprocess hardening:** argv arrays, no shell interpolation; explicit env (PATH with managed bin + session shim; preserve user home/config env where harness needs it but don't pass Framekit internals); process-group kill on cancel/quit; timeouts; concurrency limits; workspace path validation; Windows `.cmd`/`.ps1` handled carefully; never execute untrusted skill scripts automatically (skills are instructions; build scripts only run when agent invokes commands under permission).
- **Downloads:** HTTPS + pinned manifest URLs/sizes/SHA-256; verified before execution/extraction; safe archive extraction; atomic installs; receipts; no silent updates; path canonicalization prevents traversal.
- **Chrome/HTML sandbox:** headless Chrome runs with dedicated temp profile (`--user-data-dir` in cache), no shared user cookies, local-only internal server with random token/ephemeral port, binds 127.0.0.1; close server/browser on render end/crash; HyperFrames render flags sandboxed as supported; treat composition HTML/remote assets as untrusted content (no Node integration; Chrome sandbox).
- **File integrity:** content-hash preview cache; atomic preview swap; write edits via temp file + rename; project snapshots (Phase 8) for recovery; don't follow symlinks out of project when copying attachments.
- **Crash/error handling:** sidecar supervisor restarts crashed hosts, UI shows non-blocking error with Retry/Copy diagnostics; render failures preserve previous preview; agent process death lets user restart session; disk full/permission errors surfaced with path and action; graceful shutdown kills children and cleans temp.
- **Performance:** Rune UI 60 fps; no UI-thread blocking; render/agent/TTS off-thread; timeline virtualized; thumbnails pooled/cached; preview render debounce + cancellation; memory caps for chat history/thumbnails; measure startup (`on_ready` deferring non-visual work, prewarm GPU per Rune docs).

---

## 5. Testing strategy and concrete test cases

### 5.1 Layers and tools

| Layer | Tooling | Scope |
| --- | --- | --- |
| Rust domain unit tests | `cargo test -p framekit-core` | paths/settings, project store, HTML timeline parser, skills loader/catalogue, template schema, component manifest/checksums/downloader with local HTTP server, bridge DTO contract fixtures |
| Rune headless UI tests | `cargo test -p framekit-desktop` using `Runtime`/`App::headless_runtime`; `--snap`, `--tree`, `--script`; scenes for every screen/state | view/layout/accessibility, interactions (tap/type/drag/keys), playback/timeline behavior, visual snapshots at 1440×900 and 1120×720 |
| Runtime sidecar tests | `node --test` (built ESM), fixtures, local HTTP fixture servers | fake ACP agent protocol matrix, harness registry/detection with fake executables, model catalog normalization/cache, context/prompt construction, skill CLI, Kokoro install/synthesis contract, HyperFrames wrapper/render queue, audio probe/waveform, component/CLI errors |
| Integration render tests | real bundled/runtime HyperFrames + Chrome + FFmpeg, tiny 1–2 s fixture composition; guarded/skipped if binaries absent locally, installed in CI | lint/validate/render/look outputs, preview cache invalidation, timeline parse vs real fixture, MP4 ffprobe validation |
| Web/API tests | Vitest (add to apps/web & apps/api; or Node test runner) + Hono `app.request` injected fetch; headless Chrome visual QA script at 1440 & 390 widths | release API normalization/cache/errors/redirects, site routes/content/links, Outfit/tokens/no overflow, build/deploy dry-run |
| End-to-end product tests | scripted test mode using fake ACP harness + temporary `FRAMEKIT_HOME`, real media/render/TTS components (or fixtures) | create project → template → prompt fake agent edits files → auto preview → player/timeline assert → TTS voiceover → music → export; headless scene scripts/stacks |
| Real-harness smoke (opt-in) | manual/CI-secret-gated script with local OpenCode (and later Claude/Antigravity) | connect, list models, send tiny prompt in temp project, permission card, cancel; no paid prompts in default CI |
| Manual platform QA | checklist per OS + physical device/VM | launch, installers, Terminal sign-in, drag/drop, fullscreen, audio output, window resize, Reduce Motion/VoiceOver/Narrator basics |

### 5.2 Core fixtures

- **Fake ACP agent** (`services/runtime/test/fixtures/fake-acp-agent.mjs`): executable Node script driven by env/scenario file; supports `initialize` with configurable auth methods/capabilities (`session/options`, loadSession, auth status), `authenticate`/auth_required, `session/new` with grouped model/config options + dependent options, `session/set_config_option` returning updated options, `session/prompt` streaming deterministic message/thought/tool_call/tool_call_update/plan/usage updates, `session/request_permission` pause/resume, `session/cancel`, crashes/hangs/timeouts/error metadata, verbose stderr. Also a second fixture implementing legacy `models`/`modes`.
- **Fake harness executables** (shell/Node scripts with `--version` output, fake install dirs, `.cmd` shim on Windows) for detection/version/locate tests.
- **Sample HyperFrames projects** under `services/runtime/test/fixtures/projects/`: `minimal` (1 composition 2 s + text + audio), `tracks` (multiple tracks/clips/iframe/video/audio/hidden/muted/locked), `subcomp` (sub-composition + variables), `broken` (lint error), `templates-check`. Known durations/clip counts as golden assertions.
- **Local component server** (Node `http.createServer` serving fixture files with Range support + tamper/missing modes) for downloader tests; fake tiny "chromium/ffmpeg/kokoro" artifacts for manager tests; real Kokoro smoke uses downloaded model cached in CI optional job.
- **Golden contracts**: `services/runtime/test/fixtures/contracts/*.json` (events, catalog, permission, timeline, errors) consumed by both Rust and TS tests.
- **Headless scenes** in desktop: `onboarding`, `home-empty`, `home-projects`, `workspace-empty`, `workspace-preview`, `workspace-rendering`, `workspace-agent-chat`, `permission-card`, `templates-gallery`, `template-detail`, `template-form`, `voices-not-installed`, `voices-installed`, `skills`, `agents`, `settings`, dark/light variants; scripted interactions for click/type/drag/keyboard.

### 5.3 Test case catalogue (named, expected outcome)

**Phase 0 — foundation**
- `T0-rune-scaffold-builds`: `cargo check`/`rune check` pass with pinned Rune rev and patches.
- `T0-headless-snap-tree`: skeleton app `--snap` produces PNG and `--tree` JSON with Outfit family/known element keys.
- `T0-bundle-dry-run`: `rune bundle --dry-run` accepts resources dir and emits bundle JSON.
- `T0-acp-spike`: agent-host prototype completes initialize/session/new/configOptions/models/set model/streaming prompt/cancel against fake ACP and (opt-in) real `opencode acp`.
- `T0-hf-render-spike`: HyperFrames renders `minimal` fixture to MP4 via bundled CLI with managed/system Chrome+FFmpeg; ffprobe duration within tolerance.
- `T0-kokoro-offline-spike`: tts-host prototype loads local q8 model/voices with network disabled, synthesizes short text to non-empty 24 kHz WAV and reports duration; logs memory/time.
- `T0-token-sync`: token generator outputs identical Rust/CSS values; check script fails on drift.

**Phase 1 — shell/projects**
- `T1-project-create-sanitizes`: names with slashes/emoji/traversal create safe dir, unique id, scaffold files (`index.html`, `design.md`, `AGENTS.md`, `.framekit/project.json`).
- `T1-project-crud-persistence`: create/rename/duplicate/delete roundtrip across reload; deleting moves to trash/toast; missing/corrupt metadata recovers or reported.
- `T1-project-open-keys`: opening project restores selected project/workspace; home lists sorted by updated desc.
- `T1-theme-tokens-parity`: dark/light theme values equal `design/tokens.json`; font family Outfit Variable in tree; contrast checks for primary text/buttons.
- `T1-ui-home-snapshots`: dark/light snapshots at 1440×900 and 1120×720 reviewed; empty state CTA works.
- `T1-ui-nav-script`: scripted clicks navigate all screens/back; sidebar collapse/resize persists; no clipped/overflowing key controls in tree bounds.
- `T1-settings-paths-validation`: projects dir validation rejects unwritable/nested-inside-app dirs; persisted setting applies.
- `T1-accessibility-basics`: icon buttons have labels/roles; tab order reaches primary actions; dialogs trap focus/escape closes.

**Phase 2 — video pipeline**
- `T2-timeline-parse-fixture`: `tracks` fixture yields expected 4 tracks/clips/ranges; hidden/muted/locked mapped; unresolved expressions flagged not fatal.
- `T2-timeline-parse-errors`: broken/missing index returns typed parse error + preview path still available.
- `T2-component-downloader`: install from local fixture server emits progress, verifies sha256, atomic swap, receipt; tampered sha aborts & cleans; cancel stops & removes `.part`; disk-space failure surfaces; restart resumes/repairs.
- `T2-render-queue-debounce-cancel`: rapid file changes coalesce; second change cancels stale render; preview swap only on success; stale badge clears.
- `T2-preview-render-mp4`: media-host renders fixture draft; preview exists, ffprobe duration/fps match; cache key unchanged on no-op, changes on file edit.
- `T2-export-history`: delivery render writes `renders/` file + record (path/size/duration) and UI list; cancel leaves previous export intact.
- `T2-player-controls-headless`: play/pause, seek, step ±1 frame, speed 2×, mute/volume, loop, timecode updates, end behavior; assertions via runtime/player state.
- `T2-timeline-scrub-sync`: drag playhead → `seek_fast` while moving, exact `seek` on release; player time drives playhead; frame strip count/positions match durations.
- `T2-missing-engine-ux`: with Chrome/FFmpeg absent, workspace shows install CTA with component names/sizes; after fixture install, render succeeds.
- `T2-player-snapshots`: workspace preview/playing/rendering/error snapshots; transport hit targets in bounds; no layout overflow.

**Phase 3 — harness/model/chat**
- `T3-harness-detection`: fake executables in temp PATH/known dirs recognized with versions; wrong/editor launchers rejected; searched paths report deterministic.
- `T3-version-gates`: below-tested versions produce `outdated` with update hint; equal/newer ready; `--version` parse variants handled.
- `T3-locate-manual`: invalid path rejected with reason; valid path persisted and used; reset to automatic.
- `T3-sign-in-terminal`: launch command recorded/run with argv array (no shell), polling transitions to ready on fake auth status; timeout/cancel handled; error text explains failure; credentials never enter app storage.
- `T3-model-catalog-normalize`: flat/grouped/duplicate options, missing model category, legacy models/modes, dependent config options normalized per contract fixtures.
- `T3-model-cache-backoff`: 6 h TTL, failure backoff schedule, manual refresh clears error, concurrent probes serialized.
- `T3-model-switch`: `session/set_config_option` updates current value and dependent options; rejected value surfaces error without corrupting catalog.
- `T3-session-prompt-stream`: fake agent message/thought/tool/plan/usage updates render in order in chat state; turn complete clears running; cancel stops and returns idle.
- `T3-permission-cards`: permission request shows options; Allow once sends matching optionId; Allow always remembers only within session unless offered; deny/dismiss rejects; UI unblocks.
- `T3-process-crash`: agent exits mid-prompt → error state with stderr tail, restart action opens new session; transcript persisted/restored.
- `T3-chat-ui-snapshots`: agents settings states, chat streaming, tool rows, permission card, signed-out/outdated dock snapshots.

**Phase 4 — skills + HyperFrames loop**
- `T4-skill-load-validate`: valid bundled/user skill loaded; missing front matter/bad YAML/duplicate id/path traversal rejected with field-level errors.
- `T4-catalog-order-policy`: core + HyperFrames catalogue ordered by priority/requires; disabled skill omitted; descriptions/names present; policy sentence included.
- `T4-hyperframes-bundle-sync`: synced skill files match pinned HyperFrames version metadata; license notices included; drift check fails if edited without sync.
- `T4-context-first-message`: fake agent receives `<framekit_instructions>` + `<framekit_context>` with project, skills, TTS-not-installed, references; context note sent only on changes.
- `T4-cli-skill`: `framekit skill list/get/path` outputs expected raw SKILL.md/metadata; disabled skill inaccessible; exit codes structured.
- `T4-cli-hf-offline`: `framekit hf --version`/project `npx hyperframes --version` works with network blocked using bundled CLI + node/Chrome/FFmpeg paths; wrapper maps exit codes/output.
- `T4-cli-look`: `framekit look --at` writes PNGs/contact sheet with valid dimensions; error for missing component is actionable.
- `T4-agent-loop-e2e`: fake ACP harness (or real OpenCode opt-in) receives prompt, runs `framekit skill get`, edits `index.html`; watcher triggers preview; UI timeline updates; timeline/player reflect changed duration; requesting agent selection context passed.
- `T4-skills-ui-snapshots`: Skills screen with locked core/HyperFrames and extra skill states; install-from-folder flow validates and enables.

**Phase 5 — templates**
- `T5-template-schema`: every bundled template.json validates, variables match HTML `data-composition-variables`, files exist, ids unique.
- `T5-template-html-lint`: fixture project files for every template pass HyperFrames lint/inspect (and one CI smoke draft render).
- `T5-clone-template`: Use template copies files, sets project metadata/template values, writes AGENTS.md prompt, opens workspace with prefilled prompt; no writes to source template dir.
- `T5-variable-types`: text/longtext/color/media/url validation; required missing blocks with field error; escaping/sanitization prevents broken HTML; media copied into assets.
- `T5-templates-ui`: gallery/filter/detail/form snapshots; keyboard navigation; large variable list scrolls; empty/failed template state.
- `T5-template-agent-flow`: after clone, agent context includes template variables; fake agent change keeps variables and re-renders.

**Phase 6 — TTS**
- `T6-kokoro-manifest`: manifest has pinned revision, all files URL/size/sha256; component manager install via fixture server, verify, repair, remove; insufficient disk rejected.
- `T6-kokoro-offline-load`: tts-host initializes from local model dir with remote models disabled; voices count/metadata match curated `voices.json`; missing/corrupt file reports repair state.
- `T6-tts-synthesis`: synthesize short text with default `af_heart` → WAV exists, 24 kHz mono, duration >0 and plausible; `--json` metadata matches; temp files cleaned.
- `T6-tts-chunking`: long script split below token cap, all chunks concatenated, cancel mid-run aborts/removes partial; empty/whitespace text validation error.
- `T6-voice-selection-default`: default persisted across restarts; per-generation override works; voice preview cached; unknown voice error lists valid ids.
- `T6-voices-ui`: not-installed hero → install progress → installed/voices/test generation states; uninstall/repair flows; snapshots.
- `T6-agent-tts-capability`: context before install says unavailable; after install change note + default voice + `framekit tts` command; fake agent invokes CLI and produces playable WAV; skill override prevents `hyperframes tts` usage instruction (assert prompt text).
- `T6-voiceover-track`: Insert into project writes `assets/voice/*.wav/.json` + valid root audio clip; lint passes; preview includes audio/video stream; timeline shows voiceover clip.

**Phase 7 — music/audio**
- `T7-audio-import`: file dialog/drop imports supported formats, copies to `assets/music`, rejects unsupported/corrupt, dedupes names, records metadata.
- `T7-audio-probe-waveform`: ffprobe duration/format and waveform bins generated/cached; missing ffmpeg error actionable.
- `T7-add-music-html`: add music writes root-level `<audio>` with unique id/start/duration/track index/volume; `hyperframes lint` passes; duplicate id avoided.
- `T7-edit-music-controls`: volume/mute/trim/remove roundtrip in HTML + timeline; preview re-renders; invalid values rejected without modifying file.
- `T7-concurrent-agent-edit`: watcher reload before write prevents clobbering agent changes; conflict surfaced if unavoidable.
- `T7-music-ui-snapshots`: audio library, timeline waveform clip, volume inspector states; preview MP4 audio stream present.

**Phase 8 — timeline editing / live preview**
- `T8-selection-context`: selecting clip/timecode fills composer context chip; sent prompt includes clip id/range/file; cleared after send/deselect; snapshot.
- `T8-direct-edit-html`: trim/move/mute/reorder writes HyperFrames attributes preserving surrounding formatting; lint passes; preview updates; undo snapshot restores bytes.
- `T8-invalid-edit-guard`: overlapping same-track or out-of-range values blocked with clear message; agent rewrite during drag handled.
- `T8b-live-preview-gate`: benchmark script reports seek latency/CPU/fidelity on fixture projects; pass/fail recorded; if pass, headless UI test scrubbing shows frame updates without full render; if fail, feature stays behind disabled flag with documented decision.

**Phase 9 — packaging/release**
- `T9-bundle-resources`: real `rune bundle` (unsigned) on each OS contains runtime dist/Node/adapters/skills/templates/fonts/licenses; smoke-launch packaged app binary headless (`--snap`) works from clean dir.
- `T9-installer-clean-vm`: macOS `.dmg`/zip launch, Windows zip/msix launch, Linux AppImage/.deb launch checklist; first-run onboarding, component install, project create/render/export.
- `T9-component-repair-offline`: delete/corrupt component file → app detects repair_needed → repair succeeds; offline state shows clear actions.
- `T9-diagnostics-redaction`: diagnostics includes versions/states/paths, contains no tokens/emails; log rotation caps size.
- `T9-update-check`: mocked latest release newer triggers banner/link; same version quiet; network failure silent/retry.
- `T9-licenses-complete`: notices enumerate all bundled deps/skills/models; script fails on missing license entry.

**Phase 10 — web/API**
- `T10-api-release-normalize`: several fake GitHub releases (draft/prerelease/normal, missing assets, multiple platforms) → normalized JSON contract; stable target mapping.
- `T10-api-cache-errors`: cache hit/ETag/15-min TTL; upstream 403 rate limit/500 → cached stale or 503 JSON with hint; token never leaked.
- `T10-api-download-redirect`: valid target 302 to asset URL; unknown/absent 404 JSON; method/path validation.
- `T10-web-routes-content`: `/`, `/download`, `/docs`, `/templates`, `/changelog`, `/legal/licenses` render with expected headings/links; download page handles release/empty/error API states with mocked fetch.
- `T10-web-tokens-outfit`: generated CSS vars match `design/tokens.json`; Outfit computed on body/headings at 1440×900 and 390×844; no horizontal overflow; contrast/focus checks; layout screenshots.
- `T10-builds-dry-run`: `bun run check`, `check-types`, `build`, web/api `deploy --dry-run` pass; no deployment.

### 5.4 Definition of Done (every phase)

1. Scope implemented behind no dead/unfinished routes visible in UI (placeholders clearly marked, or omitted until phase).
2. New/updated tests for every added behavior and regression-prone path; targeted + full suites pass.
3. `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`; `rune check`/pin check; `bun run check`; relevant `bun run check-types`, builds, dry-run deploy/bundle.
4. Headless snapshots (dark + light where relevant, 1440×900 and 1120×720) generated and visually reviewed; no layout overflow/clipping defects; accessibility tree sanity checked.
5. Docs updated (`PLAN.md` checkboxes/decisions, README, AGENTS, ADRs/resources) and licenses/notices updated if deps/assets added.
6. Commit with clear message and phase tag (e.g. `phase-0-foundation`); summarize results and stop for approval before next phase.

---

## 6. Phased execution plan (detailed)

Each phase below lists goal, scope, implementation notes, tests, and acceptance gate. Phases are sequential; no next phase starts without approval.

### Phase 0 — Toolchain, risk spikes, design tokens, ADRs (tag `phase-0-foundation`)

**Goal:** Eliminate technical unknowns and establish project/tooling skeleton before product code.

**Tasks**
1. Install/verify tooling: `rune-cli` from pinned Rune rev (or local checkout for bootstrapping), verify `rune doctor`; install Dioxus CLI `0.7.10` or document restart-mode fallback; check `rune new`, `rune dev`, `rune bundle --dry-run`.
2. Create root Cargo workspace + scaffold minimal `apps/desktop` (temp `rune new`, move, align pin `080b6271e3…` or fresh upstream `dev` at execution time, merge `[patch.crates-io]`, `.rune-pin.json`), plus empty `crates/framekit-core`; `services/runtime` package scaffold (TS, Node 24, `node --test`, build script); `design/tokens.json` + generator script for Rust + CSS vars.
3. Build minimal Rune window using tokens/Outfit with one scene and a headless snapshot/tree test; confirm `rune bundle --dry-run` with a `resources/` dir.
4. Execute and document 4 spikes (throwaway-quality code under `services/runtime/spikes/` or ADR prototypes, not shipped untested):
   - **ACP:** connect to fake ACP agent and local `opencode acp` (read-only initialize/models/session; no paid prompt), document exact SDK usage, auth methods, config options shape, system-prompt delivery hooks for adapters, permission/cancel behavior, model catalog normalization; note Claude/Antigravity local version gaps and update instructions.
   - **HyperFrames:** render sample composition to MP4 with managed/system Chrome+FFmpeg; confirm offline project shim (`npx hyperframes`) and flags for Chrome/FFmpeg paths, JSON outputs of lint/inspect/render, still-frame capture (`look`), cancellation; measure render time for 2 s 1080p draft.
   - **Kokoro:** run kokoro-js offline in Node 24 on macOS with pinned local q8 files; synthesize sample with default voice; record load/synth time, memory, WAV format, offline/multilingual behavior; document fallback decision.
   - **Rune UI capabilities:** verify Outfit custom font bytes, `rune-kit` shell/Sidebar/Page, Markdown, Timeline, `Player`+`Thumbnails` from a local fixture MP4, subprocess/stdout thread pattern, native file dialogs/drag-drop, `--video`/`--snap`/`--tree`, macOS titlebar inset; note any API gaps and workarounds.
5. Write ADRs (`docs/adr/0001-desktop-rune.md`, `0002-video-hyperframes.md`, `0003-agent-acp-node-host.md`, `0004-tts-kokoro.md`, `0005-components-and-packaging.md`, `0006-design-tokens.md`) and update `README.md` + root `AGENTS.md` with new structure/prerequisites/commands/rules (keep turborepo managed block intact); add `apps/desktop/AGENTS.md` with Rune-specific guidance and `services/runtime/AGENTS.md`.

**Tests:** T0-* list; all spike scripts deterministic; `cargo check/test`, `rune check`, `bun run check`.

**Acceptance gate:** all four spikes succeed or a documented fallback decision is approved; skeleton app snapshots cleanly; pinned versions and commands documented; no product UI promised yet.

---

### Phase 1 — Desktop shell, design system, project library (tag `phase-1-shell`)

**Goal:** A polished, launchable Framekit desktop shell with working project management and the design system both desktop and web will share.

**Scope**
- Rune app structure: `AppState`, navigation, theme system from tokens (dark/light/system), bundled Outfit (+ mono), window setup (size/min, titlebar inset, app menu), global keyboard shortcuts basics, toast layer, modal/confirm primitives.
- Layout: left rail (Projects, Templates, Voices, Skills, Agents, Settings with home/project selection), content header pattern, responsive panel sizing for minimum window, dark/light snapshots; placeholder content only where later phases own the feature (clearly labeled "Coming in Phase N" not fake controls).
- **Home/Projects:** project store in `framekit-core` (dirs, settings.json, UUID, scaffold blank HyperFrames project with `index.html`, `design.md`, `AGENTS.md`, `.framekit/project.json`, `assets/`, `references/`, `renders/`, `preview/`); list/grid with poster placeholder/name/updated/aspect; create blank project dialog (name, aspect, fps, duration defaults), open, rename, duplicate, reveal, delete (confirm → OS trash or safe remove); recent projects; onboarding checklist strip reading real component/agent state (stubs until later phases show "Set up video engine" / "Connect agent" CTAs routing to relevant screens/placeholders).
- **Settings (core):** appearance, projects directory (validate/writable), auto-preview preference placeholder, about/version, diagnostics copy skeleton.
- Onboarding shell (welcome + steps placeholders wired to actual state where available; can be completed/skipped, rerunnable).
- Rune headless scenes and tests; visual QA both themes at 1440×900 and 1120×720; fix alignment/overflow per Rune layout rules.
- Update repo `README.md`/`AGENTS.md` with desktop dev commands and structure (final polish Phase 10).

**Tests:** T1-*; project store unit tests with temp dirs; headless UI scripts (create project via dialog, open, rename, delete, navigate screens, theme toggle); snapshot set committed.

**Acceptance gate:** app launches via `rune dev` and `cargo run -p framekit-desktop`; create/open project works on disk; headless snapshots reviewed; all tests/format/clippy/build checks green.

---

### Phase 2 — Video pipeline: components, preview render, player, timeline (tag `phase-2-video`)

**Goal:** Real videos play natively inside Framekit with complete controls and a frame-strip timeline, without any agent involved yet.

**Scope**
- **`framekit-core`:** component manifest + downloader/verifier/receipts/state machine (Chromium, FFmpeg; local fixture tests), simple HTTP client with progress/cancel; project file watcher (debounced events); timeline HTML parser; render queue/state types; bridge JSON-RPC client + supervisor; settings for components.
- **`media-host` sidecar:** `initialize`; component path lookup (Rust passes paths); HyperFrames runner (bundled CLI with Node/Chrome/FFmpeg), `project.lint`, `preview.render`, `export.render`, `render.cancel`, `look` (still frames/contact sheet), `thumbs` helper if needed, `audio.probe`, `audio.waveform`; events for progress/phase/log; fixture project smoke render.
- **Project workspace screen:** top bar with preview status/render button; Stage with Rune `Player` (poster, contain, checker), complete transport controls (play/pause, prev/next frame, jump, timecode/fps, speed, volume/mute, loop, fullscreen, fit) and keyboard shortcuts; timeline dock (ruler, frame strip thumbnails, tracks/clips from parser, playhead, zoom/fit, follow playhead, snap toggle visual, click selection readout, scrub seek sync); render/export dialog with quality/fps and progress/cancel/history; states: missing engine install CTA with progress, no preview/rendering/stale/error, missing file recovery; preview cache invalidation and atomic swap; keep player time across refresh.
- Dev/CI test support: fixture binary MP4 generated/checked in, fixture HyperFrames projects, managed component paths in tests; optional system Chrome/ffmpeg fallback in dev (documented), production always managed/bundled.
- Settings Components section (install/repair/remove, disk sizes).

**Tests:** T2-*; Rust unit tests for downloader/timeline/bridge; media-host tests incl. real draft render fixture (CI) + ffprobe assertions; Rune headless player/timeline interaction tests; snapshot workspace states.

**Acceptance gate:** fresh user can click Setup video engine, then open a project, see draft preview, play with all controls, scrub timeline with frame thumbnails/tracks, and export an MP4; missing-engine path is clear; tests green.


> **Phase 3 outcome (2026-12-23, tag `phase-3-agent`):** complete. Added the Node 24 `agent-host` stdio JSON-RPC sidecar (`services/runtime/src/agent-host.ts` + `src/agent/`: data-driven harness registry for OpenCode 2.6.7, Claude Code 2.1.308 via bundled `@agentclientprotocol/claude-agent-acp@0.119.2`, Antigravity 1.5.1, Codex 0.132.0 via bundled `@agentclientprotocol/codex-acp@2.17.0`; PATH + GUI-safe detection with symlinks/version gates/manual Locate override; Terminal sign-in via argv-only `0700` launcher scripts in `<dataDir>/runtime/signin/` polled every 2 s for 15 min and deleted afterwards, plus adapter-declared terminal auth methods; model catalog from ACP configOptions with grouped/flat/legacy normalization, model-id resolution, `<dataDir>/agent-catalogs.json` 6 h TTL + 30 s→30 m backoff; ACP sessions with new/load/resume, normalized streaming events, permission request bridge with exact option ids and cancelled outcomes, cancel/close/crash recovery with redacted stderr, append-only transcripts at `.framekit/sessions/<id>.jsonl` and `.framekit/agent.json`, transcript restore, `<framekit_instructions>` guidance once per live session, project-contained attachments into `references/` with image-vs-resource-link capability handling and http(s) link validation, email/token redaction). `framekit-core` adds settings schema v3 (`agentHarness`, `agentModels`, `harnessOverrides`, `agentDockWidth` 360 [300–520], `agentDockCollapsed`), `references` and `agent_prefs` modules with tests. The Rune app adds `agent.rs` (supervisor/worker + DTOs) and `agent_state.rs` (cards/catalog/dock/permissions/attachments/restore), the real **Agents** screen (cards with state pills, version/tested hints, model preview, Connect in Terminal / How to sign in / Copy sign-in / Refresh models / Open in chat / Copy update / Copy install / Recheck / Locate… / Docs / Sign out / diagnostics + Copy diagnostics; "How auth works" note), Settings Agents section, onboarding step 2 Agent setup card with real statuses and model summary, Home setup strip wired to agent readiness via lazy scan, and the workspace **agent dock** (360 px default, resizable 300–520 persisted, collapse via header/View → Toggle Agent Dock/`Cmd/Ctrl+J`; harness menu; searchable grouped model picker dialog handling 105+ models with cached hint; dependent mode/thinking/speed menus; Markdown streaming chat, collapsible thought blocks, expandable tool rows, plan, notices, usage, crash errors with Restart/Copy; permission cards Allow once/Always allow/Deny/Dismiss + Escape; multiline composer with Cmd/Ctrl+Enter, attach references picker, add-link dialog, chips, Send/Stop/Restart; blocked states for signed-out/outdated/missing/error and transcript restore "Resume & send"). Main transport compacts below 720 px main width so 1120×720 with dock open has no overflow. Real dev-machine smoke: OpenCode 2.6.7 read-only ACP probe returned 105 models (`model`, `effort`, `mode` options); Claude 2.0.32 and Antigravity 1.4.10 correctly render Outdated. Verification: `cargo test --workspace` (core 41 unit + integration tests incl. references/agent_prefs/settings v3; desktop 40: 30 Phase 1/2 + 10 `p3_*` incl. real desktop→agent-host fake-harness roundtrip with permissions, model/thinking switch, crash/restart, restore/resume), clippy/fmt, `bun run check`, `tokens:check`, `runtime:test` (23 tests total: 11 agent-host + media/spikes; 0 failures), `bun --filter @framekit/runtime check-types`, `rune check`, `bundle --dry-run`, and 23 reviewed snapshots in `docs/snapshots/phase-3/` at 1440×900/1120×720 dark/light with 0 overlaps/no duplicate keys. See `docs/adr/0009-agent-host.md`.
---

### Phase 3 — Agent harness connect, model picker, chat foundation (tag `phase-3-agent`)

**Goal:** Connect real coding-agent harnesses, choose their models, and converse with them in a native chat panel inside a project.

**Scope**
- **`agent-host` sidecar:** ACP client host using `@agentclientprotocol/sdk`; harness registry for OpenCode/Claude Code/Antigravity/Codex (definitions, detection, version gates, locate overrides, adapter resolution for Claude/Codex, Windows shim handling); Terminal sign-in launcher + polling; auth status mapping; model catalog probe (options/quiet session), normalization, caching/backoff, persistence; session manager (new/resume prompt streaming/cancel/close/restart, permission request bridge); normalized event DTOs + transcript persistence; stderr capture/logs.
- **Rust/core & UI:** Agents screen (cards, statuses, actions, diagnostics), onboarding step wired to real detection/connection/models; model picker in chat header with dependent config controls (mode/thought level etc.); right agent dock in workspace with resizable/collapsible layout: streaming markdown chat, tool activity rows, plan list, notices/errors, permission cards (Allow once/Always/Deny), cancel/stop, restart, session new/resume, transcript restore; composer with multiline input, send shortcut, running state, basic text prompts + attachments copied into `references/` (images as image content when supported; files/URLs as links/text) with chips; simple Framekit guidance prompt (project brief mention; skills come Phase 4); states for signed-out/outdated/missing harness.
- Settings **Agents** section; store last selected harness/model per project/global; agent connection errors actionable (copy diagnostics/stderr tail); model picker refresh.

**Tests:** T3-* with fake ACP/fake executables; Rune headless chat scripts (send prompt, stream updates, permission actions, cancel, restore); snapshot chat/agents/permission states; opt-in real OpenCode smoke documented.

**Acceptance gate:** On the dev machine, connect local OpenCode (already ACP-ready), see its real model list, send a prompt in a test project, watch streaming/tool calls, approve/deny permissions, cancel, and reopen transcript. Fake-harness tests cover all states including outdated Claude/agy guidance.

---

### Phase 4 — Skills system, HyperFrames bundle, end-to-end agent video loop (tag `phase-4-skills`)

**Goal:** Any agent session is guaranteed to use HyperFrames skills, has a working CLI, and editing files automatically refreshes the native preview/timeline.

**Scope**
- **Skill core (Rust):** manifest schema/loader/validator, layer precedence (bundled/user/project), catalogue order/requires/enable states, context block generation, CLI-equivalent data for UI; store installed/enabled states.
- **Bundled skills/resources:** `framekit/core` SKILL.md + `framekit.json`; sync official HyperFrames skill family from pinned HyperFrames version/repo (`scripts/sync-hyperframes-skills.mjs` with source metadata/license/patches); `resources/prompts/system.md`; project `AGENTS.md` template.
- **`framekit` CLI (runtime package bin):** `skill list/get/path`, `hf <args>` (offline wrapper over bundled HyperFrames CLI with managed paths), `render`, `look`, `project info`, session-private PATH shim + project `node_modules/.bin/hyperframes` shim; structured errors/exit codes; JSON mode.
- **Agent-host context:** system guidance delivery per harness (adapter config for Claude/Codex, first-message for others), first-message context block (project brief/vars, skills catalogue, TTS not installed, references, timeline selection absent yet), context notes on skill changes, compaction re-send; mandatory HyperFrames policy; record told state per session.
- **Workspace loop:** file watcher (already Phase 2) reacts to agent edits → auto preview render; lint/inspect results surfaced (`Project issues` badge/panel with details from media-host); "Look" tool usable by agent; timeline parse refresh; chat shows project file changes (optional summary); UI Skills screen (locked core/HyperFrames cards + add from folder validation, enable/disable extras, markdown preview) and project skills chip in dock.
- End-to-end with fake ACP agent and opt-in real OpenCode: prompt → agent reads skills → edits `index.html`/adds composition → preview updates → user sees video/timeline; agent runs `framekit look`/`lint` before finishing.
- Docs: skill authoring guide (`docs/skills.md`) and CLI reference for agents.

**Tests:** T4-*; skill sync drift test; CLI offline test with network blocked; fake agent end-to-end; snapshots for skills screen/context chip/issues panel.

**Acceptance gate:** With a real harness, asking "make a 5-second title video" produces a valid HyperFrames composition via skill-guided agent, auto-renders in Framekit, and plays in the native player/timeline; `npx hyperframes` inside project never hits network; adding a test skill folder works without code changes.

---

### Phase 5 — Templates (tag `phase-5-templates`)

**Goal:** Users can start from high-quality prebuilt video templates and customize them rapidly with their chosen agent.

**Scope**
- Template schema/loader/validator in `framekit-core`; template manifest with variables, cover/preview, prompt, required capabilities (TTS optional); media handling (copy into assets, placeholders); safe HTML variable application (respect `data-composition-variables` values and/or template config consumed by composition script; sanitize strings/colors; preserve user values in AGENTS.md).
- 4 bundled templates designed with HyperFrames skill rules (design.md, hierarchies, typography, motion, safe areas) and rendered previews/covers:
  1. **Launch Promo** (16:9, ~20 s): product/feature headline, subhead, feature bullets, CTA, logo/color inputs, optional screenshot/video slot.
  2. **Social Reel** (9:16, ~12–15 s): hook, 3 punchy points, CTA, brand color, media slots.
  3. **Kinetic Title** (16:9 or 1:1, ~6–8 s): bold kinetic typography, subtitle, color/background/motion variant.
  4. **List Explainer** (16:9, ~25–35 s): intro/title, numbered points with motion, outro, optional voiceover prompt.
  - All original motion graphics, no third-party copyrighted assets/music; include fonts licensed/bundled (Outfit/OFL or system-safe); variable schemas complete.
- Templates UI: gallery (preview loops/covers, tags, aspect/duration filters, search), detail panel (description, variable summary, required skills), Use-template modal with dynamic form validation + media pickers, creating a project clone + opening workspace with prefilled composer prompt ("Customize this template with my content…") and variables in context.
- Template render smoke in tests (lint/inspect for all; CI draft render at least one/all if feasible).

**Tests:** T5-*; schema/HTML variable tests; clone/flow headless UI; snapshots gallery/detail/form/empty/error; fixture renders.

**Acceptance gate:** all 4 templates lint/validate and render; selecting any template, filling the form, creating a project and letting a (fake or real) agent customize it yields a playable video; snapshots reviewed.

---

### Phase 6 — Kokoro TTS install and voiceovers (tag `phase-6-tts`)

**Goal:** One-click local Kokoro installation, voice selection, high-quality voiceover generation in-app and by the agent.

**Scope**
- Component manifest entry for Kokoro (pinned revision + per-file sha256/size, q8 model + tokenizer/config + all voices), downloader reuse, UI install/progress/cancel/repair/remove.
- `tts-host`: kokoro-js offline loading, curated voice metadata (`voices.json` names/language/gender/grade/recommended groups), default voice setting, synthesis with chunking/speed, WAV metadata, progress/cancel, sample cache, warm model reuse, clean errors when not installed/corrupt; spike fallback decision applied if needed.
- `framekit tts` CLI accessible to agents (built into runtime CLI and serde JSON output); core skill + agent context updates (availability/default voice/commands) + context note after install/change; assert override of HyperFrames' Python/`npx hyperframes tts` guidance.
- Voices screen: install hero, voice browser grouped/filterable with Preview playback + Set default, generation composer (script, voice override, speed, generate/progress), result audio preview + duration + Insert into project/Save, recent voiceovers list (play/insert/reveal/delete), disk management; agent hint.
- Voiceover integration: save to `assets/voice/<slug>-<id>.wav` + `.json`; insert creates valid root-level HyperFrames `<audio>` clip at playhead on voiceover track (reuse Phase 7-ish HTML patcher shared helper) and preview re-renders; timeline displays voiceover track; project metadata records default voice/voiceovers.

**Tests:** T6-*; component fixture tests; real Kokoro synthesis smoke (cached model; local/manual + CI optional job) verifying WAV header/duration; headless UI flows; agent-context tests; snapshots.

**Acceptance gate:** On a clean machine, user clicks Install in Voices, sees progress, picks a voice, generates speech, plays it, inserts into project; agent session then reports TTS available and can generate/use a voiceover via `framekit tts`; tests green (including real synthesis smoke on dev machine).

---

### Phase 7 — Music section and audio controls (tag `phase-7-music`)

**Goal:** Users can add music/audio to a project from the app, see and control it in the timeline/preview, and the agent respects it.

**Scope**
- Audio import/library UI + service: file picker/drag-drop, supported formats via ffprobe, copy to `assets/music`, metadata/dedupe, optional bundled CC0 short tracks with licenses; remove/reveal; play preview audio.
- HTML patcher helper (shared with voiceover/timeline edits): parse/serialize attributes with minimal diff, preserve formatting; root-level `<audio>` add/update/remove respecting HyperFrames rules; unique ids; timeline mapping displays music/voice tracks; validate with lint before committing, rollback on failure.
- Timeline audio controls: waveform drawing from cached bins; select audio clip → volume slider, mute, trim in/out (media fragment/`data-media-start`/duration where supported), remove, replace; keyboard accessibility; edits trigger preview render; watcher conflict detection (re-read file before write).
- Project media panel lists music/voice/assets; agent context includes music/audio list; system/core skill tells agent not to remove/overwrite user music without asking and how to reference assets.
- Playback: preview includes audio; native player audio output; transport volume/mute controls; optional audio device select later.

**Tests:** T7-*; audio fixtures (short generated WAV/MP3 in fixtures); HTML patcher unit tests + lint; headless UI + snapshot; preview MP4 stream assertion.

**Acceptance gate:** Import a music file, add it at playhead, adjust volume/mute/trim, see waveform/track and hear it in preview; agent edits preserve it; tests green.

---

### Phase 8 — Timeline editing and selection context (8a, tag `phase-8-timeline`) + live preview (8b, tag `phase-8b-live-preview`)

**8a — Selection context & safe direct edits**
- Timeline clip/timecode selection creates context chips in composer; prompt context includes selected clip ids/ranges/file/selector (HyperFrames `data-hf-id` where present), current playhead time; "Ask agent to edit" button; selection cleared after send/deselect; skill tells agent how to use selection.
- Direct edits: move clips between/within tracks (snap), trim edges (respect min duration/track overlap rules), mute/hide/disable, reorder tracks, split? (start with move/trim/mute/reorder/delete confirmation), undo/redo via `.framekit/history` snapshots (pre-edit + post-preview success), conflict handling with watcher; edits validated by lint/our constraints before commit; UI drag feedback using `rune-kit` Timeline math.
- Audio clip manual edits reuse patcher; text/overlay properties editing optional (defer deeper inspector).
- Tests T8-* (direct edits/undo/conflict/selection) + snapshots.

**8b — Live scrub preview (conditional, spike-gated)**
- Implement Chrome/CDP frame bridge in media-host for live preview; Rune Stage consumes streamed frames on scrub/play with fallback to rendered preview; test gate metrics; if gate fails, ship documented decision + keep feature flag off; never remove Phase 2 preview.
- Approval for 8b separately after 8a results; no extra UI promises unless gate passes.

---

### Phase 9 — Packaging, release engineering, diagnostics (tag `phase-9-release`)

**Goal:** Installable, trustworthy desktop builds from CI and a release path that the website can link to.

**Scope**
- Finalize app/resources packaging with `rune bundle`: icons, app name/metadata, bundle id/domain placeholder, resources (runtime dist/deps/Node per OS, adapter packages/binaries, skills, templates, fonts, prompts, licenses), permissions strings, file associations; scripts to stage resources per OS/arch; measure bundle sizes; verify no dev paths/secrets.
- Signed/notarized build hooks via env (macOS codesign/notarytool, Windows signtool/msix, Linux packages); local/uncredentialed builds remain unsigned dry-run artifacts; document how user provides release credentials.
- GitHub Actions CI/release workflows: lint/test/build matrix, `rune check`, runtime tests, web/api checks, bundle jobs, tag `v*` release upload with `.dmg/.zip/.msix/.AppImage/.deb/.tar.gz` + `.sha256` checksums and stable asset naming scheme shared with Phase 10 API; release notes template.
- Fresh-machine installer tests (macOS at minimum; Windows/Linux via VM/CI or user machine), first-run onboarding with downloads, offline/repair flows, component uninstall/repair, disk-space errors.
- Diagnostics: copy report (app/runtime/Rune/Node/component versions, harness detection report, logs tail, project summary, redaction), log rotation, crash recovery pages/exit behavior; App menu About/update check (GitHub releases API or website endpoint, opt-in startup setting, link to download).
- Third-party notices generation + in-app licenses screen; security review (downloads, subprocess, paths, secrets, Chrome flags); performance/launch audit using Rune guidance (prewarm GPU, defer startup work, idle rest behavior).
- Docs: build-from-source, release process, troubleshooting; update root README/AGENTS.

**Tests:** T9-*; CI dry runs all OS; packaged app headless smoke; manual installer checklist recorded in `docs/qa/release-checklist.md`.

**Acceptance gate:** CI produces launchable unsigned bundles per OS from a tag; packaged app launches, completes onboarding with downloads, creates/renders/exports a video; diagnostics/licenses complete; user can configure signing credentials to publish a GitHub release.

---

### Phase 10 — Marketing website, release API, final docs (tag `phase-10-web`)

**Goal:** Public Framekit site matching the desktop design language, with real download links fed by GitHub releases.

**Scope**
- `apps/web` redesign: layout/shared components using generated tokens + Outfit; routes `/`, `/download`, `/docs`, `/templates`, `/changelog`, `/legal/licenses` (align routes to content; clean sitemap/nav/footer); hero/demo visuals captured from actual Rune app/template renders (no fabricated UI screenshots); docs quickstart (install, connect harnesses + terminal sign-in, engine setup, Kokoro, templates, skills, troubleshooting, privacy); templates showcase with real template preview videos/covers; changelog from API/releases; accessible semantic HTML, metadata/OpenGraph, favicon, responsive 390→1440.
- `apps/api`: release proxy/cache/normalization, download redirect endpoints, target mapping matching Phase 9 asset names, health; optional configurable repo slug/token binding; robust error/stale states; unit tests; `wrangler/cf` config already via `cloudflare.config.ts` (no Wrangler files); `cf deploy --dry-run` verification only.
- Website download flow: platform detection, version/date/size/sha256/notes from API, graceful pre-release state, GitHub release link, requirements; link from Settings/README/AGENTS.
- Final README.md (product overview, screenshots, architecture, dev setup for macOS/Windows/Linux, commands, testing, release) and AGENTS.md (project rules, workspace layout, verification commands, phase discipline, links to ADRs) + apps docs; verify no stale Next/old boilerplate references.
- Visual/UX QA at 1440×900 and 390×844, keyboard focus, contrast, links, no horizontal overflow, Outfit computed; performance sanity (bundle size/Lighthouse if available).

**Tests:** T10-*; `bun run check`, `bun run check-types`, `bun run build`, web/api deploy dry-runs; unit tests release API; mock-fetch download states; visual QA scripts/screenshots.

**Acceptance gate:** site builds and routes render with correct tokens/Outfit; download page resolves the real latest GitHub release assets via API (tested with fixtures and verified against actual release once published); docs accurate; dry-run deploys clean; final docs complete.

---

## 7. Risk register, mitigations, and open decisions

| Risk | Impact | Mitigation / gate |
| --- | --- | --- |
| Rune pre-release API churn / layout traps / missing widgets | UI rework | Pin dev rev; isolate Rune usage in `apps/desktop/src/view`; rely on documented components; headless snapshot tests each phase; budget small fixes; bump Rune deliberately via `rune pins sync`/`rune check` |
| Rune has no webview; live HTML preview hard | Preview delay | Phase 2 ships rendered draft MP4 native player/timeline; live preview optional gated Phase 8b; use HyperFrames CLI JSON outputs; fallback always available |
| HyperFrames CLI/API/flags change; licensing/skills sync | Render pipeline breaks | Pin exact version; wrap CLI not internals; test fixture renders on upgrade; vendor skills via sync script with version metadata/license; automated drift test |
| Harness differences/version drift (local Claude 2.0.32, agy 1.4.10 outdated; auth/model shapes vary) | Connect/model failures | ACP adapter boundary, fake-agent matrix, legacy fallbacks, version gates + update hints, searched-path diagnostics, model probe quiet session + `session/options`, opt-in real smoke per harness; explicit tested versions documented |
| Claude/Codex adapter packaging/native deps | Missing adapter or Node issues | Bundle pinned adapter packages/release binaries in resources; test on each OS; official adapters Apache-2.0; never bundle harness CLIs |
| Kokoro-js offline loading/phonemizer/onnxruntime native packaging fails on a platform | TTS feature blocked | Phase 0 spike gate; fallback to `onnxruntime-node` direct or managed Python `kokoro-onnx` behind same tts-host API; test per OS CI; default q8 with configurable dtype |
| Component downloads/network/proxy/HF rate limits | Onboarding failure | Pinned revision URLs + retries/resume/proxy env; optional local file install; clear error + retry; mirrors only if verified checksums; bundled manifest update path later |
| Installer size / Node+ONNX native modules packaging with `rune bundle` | Release delay | Phase 0 `rune bundle` resource spike; measure sizes; move Node/onnxruntime to managed component if bundled is fragile (ADR); test signed/unsigned packages early in Phase 9; CI matrix |
| Chrome/FFmpeg licensing & distribution | Legal | Use Chrome for Testing downloaded from Google (not redistributed in installer), FFmpeg chosen LGPL build with notices, license screen/notices generation, review before public release |
| Agent edits conflict with app edits / HTML parser fragility | Lost user edits | Watcher reload before writes; minimal-diff patcher + atomic temp/rename; pre-edit snapshots/undo; parse failures non-fatal; lint gate; file source of truth |
| Scope creep (community, live editing, color tools) | Slips core | Non-goals section; phases small; defer 8b/packaging extras until core approved; ask before any large addition per working agreement |
| Secrets/credentials leakage in logs/diagnostics | Privacy/security | Never store harness credentials; redact logs/diagnostics; tests assert redaction; terminal-only auth; no telemetry |
| macOS signing/notarization & Windows signing require user certs | Distribution blocked | Unsigned dry-run builds first; env-driven signing hooks documented; user supplies credentials when publishing; final smoke on physical/VM machines |

**Assumptions to confirm (defaults applied unless changed):**
1. Brand tokens: graphite + ember + mint with Outfit (tokens in one JSON; easy to tweak before Phase 1 visual polish).
2. Desktop platform order: macOS Apple Silicon primary dev (this machine), then macOS Intel/Windows x64/Linux x64 validation; no mobile.
3. App bundle identifier placeholder `app.framekit.desktop` until a domain/org name is chosen; GitHub repo slug supplied as config for release API/links.
4. Bundled Node/runtime JS + one-click downloaded Chrome/FFmpeg/Kokoro (smaller installer, automatic setup) rather than one giant all-in-one installer; switch if user prefers fully offline installer.
5. Four initial templates as listed, original motion graphics without third-party media; TTS default `af_heart`; UI language English initially.
6. Live timeline preview (Phase 8b) is conditional on the performance gate; buffered draft render is the guaranteed path.
7. Deploys/releases remain dry-run/local until credentials are explicitly provided; no paid harness prompts in automated CI.

**Explicit non-questions that will be verified in Phase 0 spikes (not left to chance):** exact ACP SDK API and Claude/Codex system-prompt delivery hooks; HyperFrames CLI flags/env for managed Chrome/FFmpeg, still-frame capture and JSON status; Kokoro offline local loading + Node native packaging + multilingual phonemizer; Rune `rune bundle` resources/signing feasibility and Outfit font bytes; `rune/new` pin/workspace patch layout.

---

## 8. References

- OpenFilm: <https://github.com/openfilm/openfilm> · <https://openfilm.dev/docs/> · <https://openfilm.dev/docs/studio/> · <https://openfilm.dev/docs/cli/> · <https://openfilm.dev/docs/manual/> · plugins README and desktop agent modules (`apps/desktop/src/agents.mjs`, `agent-catalogues.mjs`, `agent-roster.mjs`, `agent-context.mjs`, `skills.mjs`)
- Rune: <https://github.com/anomalyco/rune> · local `/Users/ankur/Web Dev/Projects/rune/README.md`, `examples/README.md`, `examples/hello`, `crates/rune/README.md`, `crates/rune-cli/README.md`, `crates/rune-kit/README.md`, `crates/rune-media-av`, `crates/rune-kit-core/src/timeline`, `examples/video-player`, `ARCHITECTURE.md`, `REACT.md`, `ELECTRON.md`
- HyperFrames: `hyperframes@0.10.63` package (dist/skills, dist/api.d.ts, dist/docs/rendering.md, skills preview-render docs), local `~/.agents/skills/hyperframes*`, repo <https://github.com/heygen-com/hyperframes>
- ACP: <https://agentclientprotocol.com/protocol/overview> · auth · session config options · <https://agentclientprotocol.com/registry> · registry JSON `https://cdn.agentclientprotocol.com/registry/v1/latest/registry.json` · npm `@agentclientprotocol/sdk@2.16.0`, `@agentclientprotocol/claude-agent-acp@0.119.2`, `@agentclientprotocol/codex-acp@2.17.0`
- Kokoro: <https://huggingface.co/onnx-community/Kokoro-82M-v1.0-ONNX> · `kokoro-js@1.2.1` · `onnxruntime-node@1.31.1`
- Existing Framekit web stack: React Router 8, Tailwind v4, shadcn/ui, `@fontsource-variable/outfit`, Cloudflare `cf` CLI, Hono on Cloudflare Workers, Biome.
