# ADR 0001 — Framekit desktop is a native Rust/Rune application

- **Status:** Accepted (Phase 0, 2026-12-23)
- **Deciders:** Framekit

## Context

Framekit needs a polished desktop shell for macOS, Windows and Linux: project library, timeline, native video player, chat/dock UI, menus, file dialogs, drag-and-drop, and a path to signed installers. The requirement is to build on the [Rune](https://github.com/anomalyco/rune) framework rather than Electron or Tauri.

Rune is pre-release: it pins to a `dev` git revision, ships its own GPU renderer, text/layout engine, headless CLI, and first-class agent tooling (`--snap`, `--tree`, `--script`, `--video`, `runtime` tests). It has **no embedded webview**.

## Decision

1. Build the desktop app in **Rust + Rune** at `apps/desktop` (package `framekit-desktop`, display name **Framekit**). The agent-facing CLI shim is named `framekit` so it never collides with the desktop binary.
2. Pin Rune to the upstream `dev` revision `080b6271e3f0d3e15b2d7c0a718265217a6a8084` in the root Cargo workspace (`Cargo.toml` + `.rune-pin.json`). Update pins deliberately with `rune pins` / `rune check`.
3. Use a root Cargo workspace with `apps/desktop` and `crates/framekit-core` (pure domain logic + generated design tokens). Keep Rune-specific view code contained under `apps/desktop/src` so Rune API churn does not leak into domain crates.
4. Keep the existing Bun/Turborepo JS workspace for `apps/web`, `apps/api` and the new `services/*` runtime package. Biome owns JS/TS/CSS/JSON; `cargo fmt` + `clippy` own Rust.
5. Use Rune's headless CLI and `Runtime` tests as the primary visual/behaviour verification loop. Do not assume a webview; native HTML preview is a separate media concern (ADR 0002).

## Evidence from Phase 0

- `rune-cli` installed from the pinned checkout; `rune doctor` reports Rust 1.99.1, project pin/patch agreement, and warns that `/usr/local/bin/dx` is the unrelated Deno `dx`, not Dioxus CLI 0.7.10. Hot reload needs `cargo install dioxus-cli --version 0.7.10 --locked`; until then use `rune dev --mode restart` / `cargo run`.
- `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check`, and `rune check` all pass.
- `rune bundle --dry-run --json` resolves a macOS bundle receipt (`Framekit.app`, `app.framekit.desktop`, resources mapping) without signing credentials.
- The Phase 0 foundation window renders with Outfit Variable in headless PNG/tree/video output (see ADR 0007).

## Consequences

- Rune pre-release APIs may change; upgrades are explicit phases with headless snapshot review. Rune crates are compiled from the pinned git rev (`Cargo.lock` committed).
- Machine setup requires Cargo/Rust 1.99.1 and the `rune` CLI on `PATH` (`~/.cargo/bin`). Documented in README.
- The desktop app cannot render arbitrary HTML itself; media-host + headless Chrome handles HyperFrames video, and Rune renders the player/timeline UI.

## Open items for later phases

- Install/validate Dioxus CLI 0.7.10 for live hot-patch mode; fallback remains supported.
- Signing/notarization credentials (macOS/Windows) are supplied only at release time.
