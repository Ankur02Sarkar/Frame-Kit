# ADR 0002 — Video compositions are HyperFrames projects rendered by a media-host sidecar

- **Status:** Accepted (Phase 0, 2026-12-23)

## Context

Framekit should let the user's coding agent author real videos and preview them reliably inside a native app. The chosen authoring format is [HyperFrames](https://github.com/heygen-com/hyperframes) (HTML compositions with deterministic `data-*` timing, GSAP timelines, `data-composition-variables`, headless Chrome + FFmpeg rendering). Rune has no webview, so the HTML composition cannot be displayed directly in a Rune element.

## Decision

1. A Framekit project is a HyperFrames project folder (`index.html`, `compositions/`, `assets/`, `references/`, `renders/`, `.framekit/`, `AGENTS.md`, `design.md`), stored privately by the app since ADR 0023.
2. Pin **`hyperframes@0.10.63`** (Apache-2.0) as a runtime dependency and wrap its CLI in the Node `media-host` sidecar (`framekit render`, `framekit hf`, `framekit look`). Do not depend on HyperFrames' internal `./api` module for core rendering; it is documented as unstable between minors. Use the CLI/flags and a pinned version.
3. Phase 2 preview strategy: debounce project edits → draft HyperFrames render (`--quality draft`, `--fps` from project, bounded workers) → atomically swap `preview/preview.mp4` → play it in Rune's native `Player` with full transport controls and a thumbnail timeline. Exports are separate delivery renders with progress/history. Live Chrome-scrub preview is a later, gated enhancement (Phase 8b).
4. Vendor the official HyperFrames skill family at the pinned version (Phase 4) into app resources, not the user's global skills folders. Add a Framekit core skill that overrides `npx hyperframes` with `framekit hf` and TTS with `framekit tts`.
5. Seed each project with a local offline `hyperframes` shim so an agent running `npx hyperframes …` inside the project never fetches from npm.

## Evidence from Phase 0 spike (`services/runtime/spikes/hyperframes-spike.mjs`)

- Fixture: self-contained 640×360, 1 s, 24 fps composition in `spikes/fixtures/hyperframes-minimal/` (local GSAP 3.14.2 copy; no network needed for composition assets).
- `hyperframes lint --json`: `errorCount: 0`, `warningCount: 0`.
- Draft render: **26,410 bytes** H.264 MP4, `ffprobe` duration `1.0 s`, 640×360, 24/1 fps, video stream present. First render took **115.5 s** because HyperFrames downloaded its own `chrome-headless-shell` into `~/.cache/hyperframes/chrome` (cache grew to ~411 MB with two shell versions from the installed 0.10.63/0.9.29 runs); a second render took **5.46 s**.
- `snapshot --at 0.25,0.75 --no-end --json` produced two PNGs (≈20 KB each) plus a contact sheet in **1.7 s** after cache warm-up; this is the basis for the agent `look` tool.
- `hyperframes browser path` reports `/Applications/Google Chrome.app/...` (Chrome 159), but render still installs/uses its own headless shell under the HyperFrames cache. Phase 2 Component Manager must point/pin the HyperFrames cache (e.g. `HYPERFRAMES_CACHE_DIR` under app data) and treat the headless shell as a managed component or verify it uses the system browser.

## Consequences

- Rendering requires Chrome/Chromium + FFmpeg; these are component-managed downloads (ADR 0005). Rendered MP4s play through Rune's `Player`/`Thumbnails` without a browser in the UI process.
- HyperFrames CLI output is parsed (JSON where offered); version bumps run the fixture render/lint/snapshot tests before merging.
- Live preview without a prior render remains optional future work; the buffered draft render is the guaranteed path.
