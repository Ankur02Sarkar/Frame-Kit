# Framekit

Framekit is a native desktop studio for agent-made video, built with [Rune](https://github.com/anomalyco/rune) (Rust). Connect your own coding-agent harness (OpenCode, Claude Code, Google Antigravity, Codex), pick one of its models, and prompt it to build [HyperFrames](https://github.com/heygen-com/hyperframes) videos with your references, templates, music and local Kokoro voiceovers — then review and export without leaving the app.

The marketing site and release API are the existing Cloudflare Workers in `apps/web` and `apps/api`; they will be redesigned in Phase 10.

**Status:** Phase 0 complete (foundation + feasibility spikes). See [PLAN.md](PLAN.md) for the phased delivery plan and [docs/adr](docs/adr) for Phase 0 decisions.

## Structure

```text
apps/
  desktop/   Rune desktop app (framekit-desktop): Phase 0 foundation window, tokens + Outfit, spike tests
  web/       React Router 8 + Tailwind v4 + shadcn/ui + Outfit site (worker framekit-web)
  api/       Hono 5 API (worker framekit-api)
crates/
  framekit-core/  Pure Rust domain crate + generated design tokens
services/
  runtime/   @framekit/runtime (Node 24): IPC scaffold + Phase 0 ACP / HyperFrames / Kokoro spikes
design/      tokens.json — single source for Rust and CSS design tokens
scripts/     design token generator, future sync/license helpers
docs/adr/    Architecture decision records
```

The repository uses Bun/Turborepo for the JS/TS workspace (`apps/*`, `services/*`) and a root Cargo workspace for Rust (`apps/desktop`, `crates/framekit-core`).

## Requirements

- **Rust** 1.99.1 + Cargo
- **Rune CLI** (from the pinned Rune checkout): `cargo install --path "/Users/ankur/Web Dev/Projects/rune/crates/rune-cli"` (or pinned `cargo install --git https://github.com/anomalyco/rune --rev 080b6271e3f0d3e15b2d7c0a718265217a6a8084 rune-cli`); ensure `~/.cargo/bin` is on `PATH`
- Optional: Dioxus CLI `0.7.10` for `rune dev` hot patching (`cargo install dioxus-cli --version 0.7.10 --locked`). Without it, use `rune dev --mode restart` / `cargo run`. Note `/usr/local/bin/dx` on this machine is Deno's `dx`, not Dioxus.
- **Node.js 24+** (runtime sidecars, tests) and **Bun 1.4.5** (workspace installs)
- **macOS/Windows/Linux** Rust toolchain; **FFmpeg/FFprobe** and a Chromium browser for HyperFrames spikes (system tools for Phase 0; managed components in Phase 2)

## Setup

```sh
bun install
```

For Rust in this environment, `cargo` fetches the pinned Rune crate from GitHub (or uses a local mirror/offline cache). `rune check` validates the pin.

## Commands

Run from the repository root unless noted:

| Command                                                                                                                          | Description                                                                                                   |
| -------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------- |
| `bun run tokens:generate`                                                                                                        | Regenerate Rust + CSS tokens from `design/tokens.json`                                                        |
| `bun run tokens:check`                                                                                                           | Fail if generated tokens are stale                                                                            |
| `bun run runtime:test`                                                                                                           | Run runtime IPC + Phase 0 spike tests (ACP, HyperFrames render, Kokoro offline)                               |
| `cargo run -p framekit-desktop`                                                                                                  | Launch the Rune desktop window                                                                                |
| `cargo test --workspace`                                                                                                         | Rust domain + headless Rune foundation tests                                                                  |
| `cargo test -p framekit-desktop --features spike`                                                                                | Extra Rune capability spike tests (`rune-kit` shell/markdown/timeline, Player/Thumbnails, subprocess channel) |
| `cargo clippy --workspace --all-targets -- -D warnings`                                                                          | Rust lint (clean)                                                                                             |
| `cargo fmt --all -- --check`                                                                                                     | Rust formatting check                                                                                         |
| `rune check`                                                                                                                     | Verify Rune pin/patches and `cargo check`                                                                     |
| `(cd apps/desktop && rune bundle --dry-run --json)`                                                                              | Validate bundle plan/resources without building or signing                                                    |
| `cargo run -p framekit-desktop -- --snap target/snaps/foundation-dark.png --scene dark --tree target/snaps/foundation-dark.json` | Headless PNG + element tree (also `--scene light`, `--video out.mp4`)                                         |
| `bun run check` / `bun run lint` / `bun run format`                                                                              | Biome lint/format/import sorting (JS/TS/JSON/CSS)                                                             |
| `bun run dev`                                                                                                                    | Start both existing Cloudflare dev servers (web 5173, api 8787)                                               |
| `bun run build`, `bun run check-types`                                                                                           | Build / typecheck workspace apps                                                                              |

### Phase 0 spikes

Spikes live under `services/runtime/spikes/` and are documented in `docs/adr/`:

```sh
cd services/runtime
node spikes/acp-spike.mjs                 # fake ACP agent end-to-end
node spikes/acp-spike.mjs --real opencode # opt-in read-only OpenCode 2.6.7 probe
node spikes/hyperframes-spike.mjs         # lint + draft render + snapshot + ffprobe (0.10.63)
node spikes/kokoro-spike.mjs --download   # fetch pinned q8 model once, then offline synthesis
```

- Kokoro model files are cached in `services/runtime/.cache/kokoro` (git-ignored). The spike test skips if the model is absent; run with `--download` first.
- HyperFrames render on first run downloads its own `chrome-headless-shell` under `~/.cache/hyperframes/chrome` (~400 MB); later renders are fast. Phase 2's component manager will own this cache.
- Runtime services execute with Node 24. `.ts` files use Node's native type stripping; `services/runtime/build` emits `dist/` for packaging.

### Design tokens and font

- `design/tokens.json` → `cargo` constants in `crates/framekit-core/src/tokens.rs` and CSS variables in `apps/web/app/generated/tokens.css`.
- Outfit Variable is bundled at `apps/desktop/resources/fonts/Outfit-Variable.ttf` (SIL OFL 1.1, license beside it) and applied globally via `AppSpec::fonts` / `families`.
- Dark/light palette and layout metrics are defined in `design/tokens.json` and mapped through `apps/desktop/src/theme.rs`.

## Cloudflare apps

Each app has its own `cloudflare.config.ts` and is built with the Cloudflare Vite plugin (no Wrangler files). Authenticate once with `cf auth login`. Verify builds without deploying:

```sh
bun run --filter web deploy --dry-run
bun run --filter api deploy --dry-run
```

Bindings and Worker settings live in each app's `cloudflare.config.ts`; generated types go to `.cloudflare/types` and are ignored by Git.

## Links

- [PLAN.md](PLAN.md) — product, architecture, phases and test catalogue
- [docs/adr/0001-desktop-rune.md](docs/adr/0001-desktop-rune.md)
- [docs/adr/0002-video-hyperframes.md](docs/adr/0002-video-hyperframes.md)
- [docs/adr/0003-agent-acp-node-host.md](docs/adr/0003-agent-acp-node-host.md)
- [docs/adr/0004-tts-kokoro.md](docs/adr/0004-tts-kokoro.md)
- [docs/adr/0005-components-and-packaging.md](docs/adr/0005-components-and-packaging.md)
- [docs/adr/0006-design-tokens.md](docs/adr/0006-design-tokens.md)
- [docs/adr/0007-rune-capabilities.md](docs/adr/0007-rune-capabilities.md)
