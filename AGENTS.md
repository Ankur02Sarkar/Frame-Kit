<!-- BEGIN:turborepo-agent-rules -->

# This is NOT the Turborepo you know

Turborepo configuration, task behavior, and CLI commands can vary between installed versions and may differ from your training data. Resolve the `turbo` package from this file's directory or relevant workspace; in monorepos, it may not be visible from the repository root. For example, run `node -p "require.resolve('turbo/package.json')"` from a workspace that depends on `turbo`.

Read `docs/README.md` inside that installed package first, then read the relevant pages from its `docs/` directory before changing Turborepo configuration or commands. Heed deprecation notices. These bundled docs match the installed package version and are available without network access.

This block is written and re-added by `turbo` before repository-scoped commands when an AI agent is detected. In the Turborepo source repository, its template is defined in `crates/turborepo-cli/src/cli/agent_guidance.rs`. Removing the managed block while updates are enabled means a later qualifying invocation will add it again. Set `"agentGuidance": true` in the root `turbo.json` or `turbo.jsonc` to opt in; this does not remove an existing block. Keep the block committed with your work to avoid an uncommitted change on the next agent invocation.
<!-- END:turborepo-agent-rules -->

# Framekit project guide

## What we are building

Framekit is a native desktop studio (Rust/Rune, `apps/desktop`) for making videos with the user's own coding-agent harness via ACP, authoring **HyperFrames** HTML compositions. `apps/web` (React Router 8 + Tailwind v4 + shadcn/ui + Outfit) and `apps/api` (Hono on Cloudflare Workers) become the marketing site and release API in Phase 10. `PLAN.md` is the approved phased plan; `docs/adr/` records decisions. Read both before changing architecture.

## Workspace map

- `apps/desktop` — Rune app (binary `framekit-desktop`, display name Framekit). Phase 1 shell: `src/main.rs`, `state.rs`, `actions.rs`, `theme.rs`, `icons.rs`, `menu.rs`, `views/`, `tests.rs`. Rune-specific view/theme code lives here; never put Rune types in `crates/framekit-core`. Reference headless snapshots live in `docs/snapshots/phase-1/`.
- `crates/framekit-core` — pure Rust domain (`paths`, `settings`, `project`, `store`, `scaffold`, `setup`, `diagnostics`, `error`) + generated design tokens (`src/tokens.rs` is generated; edit `design/tokens.json` then run `bun run tokens:generate`). `resources/gsap.min.js` is the vendored GSAP 3.14.2 injected into every scaffolded project.
- `services/runtime` — `@framekit/runtime` Node 24 TypeScript package: stdio JSON-RPC scaffold + Phase 0 spikes; later agent-host, media-host, tts-host and the agent-facing `framekit` CLI.
- `design/tokens.json` — single source for Rust + web CSS tokens.
- `apps/web`, `apps/api` — existing Cloudflare apps (Bun workspace, Biome). Don't rewrite them until Phase 10.
- `scripts/` — token generator and future sync/license scripts.

## Rules

- **Phases are sequential vertical slices.** Stop after each phase with tests/verification/commit/tag and wait for approval; do not pull later phase features forward.
- **Rune is pre-release and pinned** to `080b6271e3f0d3e15b2d7c0a718265217a6a8084` in root `Cargo.toml`/`.rune-pin.json`. Never change the rev/patches without updating both and running `rune check` + `rune check --pins-only`. Rune has no webview; HTML video preview must go through headless Chrome in `media-host`, not a Rune element.
- **Runtime executes on Node 24, never Bun** (Bun is only the workspace package manager). Sidecar stdout is reserved for one-line JSON-RPC 2.0 (`services/runtime/src/ipc.ts`); logs go to stderr.
- **Credentials stay with harnesses.** Never store/read/copy harness tokens; sign-in runs the harness's own command in the Terminal. Never bundle harness CLIs.
- **Skills are scalable data:** bundled resources in `apps/desktop/resources/skills`, user skills under app data; don't hardcode skill behavior into UI/prompt code. Phase 4 bundles official HyperFrames skills.
- **Design tokens only:** no hardcoded colors in views; Outfit Variable is the global UI font. Run `bun run tokens:check` after token edits.
- **Formatting/linting:** Biome (`bun run check`) owns JS/TS/JSON/CSS; `cargo fmt` + `cargo clippy --workspace --all-targets -- -D warnings` own Rust. `PLAN.md`, `apps/desktop/resources/**`, `crates/framekit-core/resources/**`, `apps/web/app/generated/**`, and `services/runtime/spikes/fixtures/**` are excluded from Biome in `biome.json`.
- **Verification before commit (Phase 1 baseline):** `bun run tokens:check`, `bun run check`, `bun run runtime:test`, `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo clippy -p framekit-desktop --features spike --all-targets -- -D warnings`, `cargo test --workspace`, `cargo test -p framekit-desktop --features spike`, `rune check`, `(cd apps/desktop && rune bundle --dry-run --json)`, headless snapshots dark/light at 1440×900 and 1120×720 with `--chrome`. For web/api changes also `bun run check-types` + builds + `deploy --dry-run`.
- **Desktop data model (Phase 1):** data dir `FRAMEKIT_HOME` → platform application-support path; settings `<dataDir>/settings.json` (atomic, corrupt quarantined); default projects `<dataDir>/projects/<slug>-<shortid>/`; metadata `.framekit/project.json`; delete moves to `<dataDir>/trash/`; scaffold is a valid offline HyperFrames composition (`index.html`, `design.md`, `AGENTS.md`, vendored GSAP). New projects default to `Untitled video`, 16:9, 30 fps, 10 s (aspects 16:9/9:16/1:1/4:5; fps 24/30/60; 1–600 s).
- **Cloudflare deploys are verify-only** (`cf deploy --dry-run`) unless the user provides credentials explicitly. Never run credentialed deploys/publishes on your own.
- **Toolchain notes:** `rune` CLI installs to `~/.cargo/bin` (ensure on PATH). `/usr/local/bin/dx` is Deno's `dx`, not Dioxus CLI; hot-patch mode needs `cargo install dioxus-cli --version 0.7.10 --locked`, otherwise use `rune dev --mode restart`. Local Phase 0 caches: `services/runtime/.cache/` (Kokoro model, spikes) is git-ignored; HyperFrames uses `~/.cache/hyperframes/chrome` (~400 MB) until Phase 2 owns it. Use `FRAMEKIT_HOME=<temp dir>` for headless snapshots/tests so the real project library is untouched.
- **Subagent/agent conventions:** follow the per-app guides (`apps/desktop/AGENTS.md`, `services/runtime/AGENTS.md`). Before claiming success run the relevant commands above and inspect headless PNG/tree output for UI changes.
