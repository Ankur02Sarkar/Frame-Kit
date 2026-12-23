# ADR 0007 — Rune capabilities verified for Framekit (Phase 0 spike)

- **Status:** Accepted (2026-12-23)

## Scope

Verify the Rune APIs Framekit depends on, with compile/run evidence and documented gaps, before building Phase 1+ UI.

## Verified

| Capability                         | Evidence                                                                                                                                                                                                                                                               |
| ---------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Minimal app + custom Outfit font   | `apps/desktop` builds/runs; `AppSpec.fonts` includes `Outfit-Variable.ttf`; headless tree for all 47 elements reports `"family": "Outfit"`; dark/light 1440×900 PNGs reviewed visually (`target/snaps/foundation-{dark,light}.png`) with polished layout, no clipping. |
| Headless screenshots/tree/video    | `framekit-desktop --snap … --scene dark --tree …` and `--video target/snaps/foundation.mp4 --frames 4 --fps 24` work; video 2880×1800 (2× scale), 4 frames, 0.167 s; tree JSON includes layout rects, colors, text styles, accessibility tree.                         |
| Design tokens                      | Generated Rust constants drive `theme::Palette`; token-check test passes (ADR 0006).                                                                                                                                                                                   |
| `rune-kit` shell / Sidebar / Page  | Feature `spike` module compiles `Page`, `Sidebar`, `SidebarRow` and builds a 1440×720 headless runtime; keyed elements found.                                                                                                                                          |
| `rune-kit` Markdown                | `Markdown::new(...).key(...).build(&k)` renders inside the same headless runtime.                                                                                                                                                                                      |
| `rune-kit` Timeline                | `TimelineState` with 2 tracks/2 clips at 24 fps plus `Timeline::new(\|s\| &mut s.timeline).build(&state, [840, 200], &k)` renders headlessly; state/clip assertions pass.                                                                                              |
| Native `Player` + `Thumbnails`     | Test generates a 1 s 160×90 H.264 MP4 with ffmpeg, embeds `Player::file` via `.video(&clip, SurfaceFit::Fit)`, and `Thumbnails::request(...).times([0.0, 0.5]).start()` settles with 2 ready thumbnails on macOS.                                                      |
| Background subprocess → UI channel | Workspace test spawns a child process, reads stdout on a background thread and receives the line over `std::sync::mpsc` within timeout (the pattern for sidecar supervision).                                                                                          |
| macOS titlebar inset               | `cx.titlebar_inset()` + `Page::titlebar_inset(...)` compile in the spike; native window chrome requires a visible window (not exercised headlessly).                                                                                                                   |
| Bundle metadata/resources          | `rune bundle --dry-run --json` resolves `Framekit.app` with resources mapping (ADR 0005).                                                                                                                                                                              |
| Native dialogs / drag-drop APIs    | Rune docs/examples (`Tx::open_files`, `Tx::save_file`, `El::on_drop_files`, `El::accepts_drag`, `Tx::reveal_path`) confirmed available in pinned rev; not exercised in Phase 0 headless UI (Phase 1/2 tests).                                                          |
| Pins/tooling                       | `rune check`, `rune check --pins-only`, `rune doctor` pass except expected Dioxus `dx` warning; `/usr/local/bin/dx` is Deno's `dx`. Fallback: `rune dev --mode restart`.                                                                                               |

## Gaps / caveats

- No webview/HTML renderer in Rune → HTML preview must come from headless Chrome via media-host (ADR 0002).
- `rune-kit` requires enabling features; default `rune-kit` pulls the studio bundle. We compile it only behind the desktop `spike` feature for now; Phase 1 will enable the exact features it consumes (shell-layout, markdown, timeline, overlays).
- `rune` pre-release APIs are pinned to `080b6271e3f0d3e15b2d7c0a718265217a6a8084`; future bumps must rerun these tests and headless snapshots.
- Actual interactive window launch (`rune dev`/`cargo run` with display) wasn't exercised through automation; headless runtime covers layout/rendering and the Phase 1 build will smoke-launch a real window manually.

## Spike code

`apps/desktop/src/capabilities_spike.rs`, compiled only with `cargo test -p framekit-desktop --features spike` (not shipped in the default binary). Tests:
`rune_kit_shell_sidebar_markdown_timeline_render_headlessly`, `player_and_thumbnails_read_a_local_mp4`, `subprocess_stdout_can_be_read_on_a_background_thread_via_channel`.
