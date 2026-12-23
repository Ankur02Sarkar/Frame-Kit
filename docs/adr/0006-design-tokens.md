# ADR 0006 — One design-token source drives Rune and web CSS

- **Status:** Accepted (Phase 0, 2026-12-23)

## Decision

1. `design/tokens.json` is the single source of truth for semantic color themes (dark/light), typography (Outfit sans, IBM Plex Mono fallback for code/timecode), weights/sizes, radii, motion timings/spring, layout metrics and timeline track colors.
2. `scripts/design-tokens.mjs` deterministically generates:
   - `crates/framekit-core/src/tokens.rs` (Rust constants used by Rune views; `AppSpec::fonts`/`families` use `FONT_SANS`/`FONT_MONO`),
   - `apps/web/app/generated/tokens.css` (`--fk-*` custom properties; `:root[data-theme="light"]` overrides).
3. Both generated files carry a generated-file header. `bun run tokens:generate` rewrites them; `bun run tokens:check` fails if they drift (also covered by runtime test `design tokens are in sync`).
4. The desktop app bundles **Outfit Variable** (`Outfit-Variable.ttf`, 108 KB) from Google Fonts under SIL OFL 1.1 (`apps/desktop/resources/fonts/OFL-Outfit.txt`). Tokens map semantic colors into the `Palette` struct in `apps/desktop/src/theme.rs`; views never hardcode color hex values.
5. Phase 10 imports the generated CSS into the marketing site; a parity test will assert the generated CSS matches tokens at build time. Until then the existing web app's shadcn theme remains untouched.

## Initial palette (dark / light)

- Dark: `bg #0B0D10`, `surface #14171C`, `surfaceRaised #1C2128`, `text #F4F1EA`, `textMuted #9AA3AE`, `border #2A3038`, `accent #F2633A` (ember), `accent2 #5FD4C4` (mint), `success #6FD08C`, `warning #F3B664`, `danger #F06A6A`.
- Light: `bg #F6F3EC`, `surface #FFFFFF`, `surfaceRaised #FBF9F4`, `text #17191D`, `textMuted #5E6671`, `border #DED8CC`, `accent #D94B26`, `accent2 #24897C`.
- Typography: Outfit sans; display 34 (used 42 in the Phase 0 hero via `TextStyle::new`), heading 24, title 18, body 14, label 12, caption 11. Radii 6/10/14/20/pill. Layout: 1120×720 min, 1440×900 default, rail 64/208, agent dock 360, transport 52.

## Evidence from Phase 0

- Generated `tokens.rs` + `tokens.css`; `bun run tokens:check` and runtime test pass.
- Headless tree (`--tree target/snaps/foundation-dark.json`) reports all 47 elements use `font family: "Outfit"`; dark and light PNG renders at 1440×900 show consistent tokens and no layout overflow (3 feature cards fit at min width per Rust test).
- `biome.json` excludes generated CSS/PLAN/resources/spike fixtures; `bun run check` passes.

## Consequences

- Changing a color or metric is a one-line edit + `bun run tokens:generate`; Rust constants are compile-time.
- `Palette` currently exposes semantic roles used by later screens; unused-role warnings are suppressed deliberately until Phase 1 consumes them.
- Accent/token choices are defaults from the plan and can be tuned before the Phase 1 visual polish; no component hardcodes them.
