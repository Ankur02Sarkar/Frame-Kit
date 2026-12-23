# apps/desktop — Rune app notes

- Package `framekit-desktop` (binary `framekit-desktop`, app display name **Framekit**). `rune.toml` configures dev hot-patch paths and bundle metadata (`Framekit`, `app.framekit.desktop`, `resources/`).
- Dependency pins live in the **root** `Cargo.toml` / `.rune-pin.json` (`rune`, optional `rune-kit`, feature `spike` only). Keep Rune code here; `crates/framekit-core` must stay Rune-free.
- Run from the repo root:
  - `cargo test --workspace`
  - `cargo test -p framekit-desktop --features spike` (Rune capability spikes)
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo fmt --all`
  - Headless visual checks: `cargo run -p framekit-desktop -- --snap target/snaps/foundation-dark.png --scene dark --tree target/snaps/foundation-dark.json` (also `--scene light`; `--video .mp4 --frames N --fps N`; `--size 1120x720` min window).
- **Layout traps** (from Rune docs): every element defaults to flex; items don't shrink (`use .shrink()/.grow()/.truncate()`); text is single-line until `.wrap()`; borders take 0 layout width; `.center_y()` centers horizontally in a `col()`; `.center()` centers both axes. Always verify at 1120×720 and 1440×900.
- **Theme/font:** all colors come from `framekit_core::tokens` via `theme::Palette`; Outfit Variable TTF is embedded from `resources/fonts` and wired with `AppSpec.fonts`/`families`. Do not add hardcoded hex colors.
- **Phase 0 structure:** `src/main.rs` (AppSpec + scenes), `src/view.rs` (foundation screen + headless tests), `src/theme.rs` (palette/font), `src/capabilities_spike.rs` (only compiled with `--features spike`; tests `rune-kit` shell/Sidebar/Markdown/Timeline, Player + Thumbnails, background subprocess→channel).
- **Headless testing:** Rune debug builds include the headless CLI (`--snap`, `--tree`, `--script`, `--video`, `--list-scenes`, `--theme`). Use `Runtime::new(state, view, (w,h), Env { system_dark, scale })` for unit interaction tests. Run `--snap`/`--tree` and inspect PNGs before calling UI work done.
- **Tooling:** `rune check` verifies pins; `rune bundle --dry-run --json` validates bundle plan from this directory. Dioxus CLI `0.7.10` is required for hot-patch mode; `/usr/local/bin/dx` is unrelated (Deno). Use `rune dev --mode restart` / `cargo run` otherwise.
- **Resources:** `resources/fonts/Outfit-Variable.ttf` + `OFL-Outfit.txt`; future prompts/skills/templates live under `resources/` (ignored by Biome).
