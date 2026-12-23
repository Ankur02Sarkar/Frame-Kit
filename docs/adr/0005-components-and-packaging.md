# ADR 0005 — Bundle the runtime, download large media components with verification

- **Status:** Accepted (Phase 0, 2026-12-23)

## Decision

1. **Bundled in the app package (Phase 9):** Rune desktop binary, Outfit font + OFL, Framekit core prompt/skills, bundled templates, runtime JS bundle (`services/runtime/dist`), production Node dependencies (ACP SDK, HyperFrames, kokoro-js/transformers, `onnxruntime-node` platform binaries), Node 24 runtime per target, and official ACP adapter packages/binaries.
2. **Downloaded on demand by a Rust Component Manager with user-visible progress, cancel, resume and repair:**
   - Chromium / `chrome-headless-shell` for HyperFrames rendering (Phase 2).
   - FFmpeg + FFprobe static build per OS/arch (Phase 2).
   - Kokoro model + voice files (Phase 6).
3. Every component comes from a manifest with pinned version, platform/arch, URL, size and SHA-256. Downloads are HTTPS-only to allowlisted hosts, resume where supported, verify before atomic install, reject unsafe archive paths, and never execute unverified files. Components live under `<dataDir>/runtime/<component>/<version>`.
4. Harness CLIs (OpenCode, Claude Code, Antigravity, Codex) are **never** bundled or auto-installed silently; Framekit detects them, offers manual locate, and shows official install/update commands.
5. `rune bundle` produces macOS `.app/.zip/.dmg`, Windows dir/zip/setup/msix and Linux FHS/tar.gz/deb/AppImage; signing/notarization credentials come from environment variables at release time. Local verification uses `rune bundle --dry-run`; no credentialed deploy/publish without explicit user action.
6. HyperFrames manages its own `chrome-headless-shell` cache. Phase 2 must isolate/redirect that cache to app data or manage its installed shell as a component so users do not get unmanaged copies in `~/.cache/hyperframes`.

## Evidence from Phase 0

- `rune bundle --dry-run --json` (run in `apps/desktop`) succeeded with `[bundle] name = "Framekit"`, `id = "app.framekit.desktop"`, `category = "public.app-category.video"`, `resources = ["resources:resources"]`; receipt listed `Framekit.app` and `framekit-desktop-macos-x86_64.app.zip` under `target/bundle` (version 0.1.0).
- Host machine: macOS 15.7 x86_64, Rust/cargo 1.99.1, Node 24.15.0, Bun 1.4.5, system FFmpeg 9.0.2 present, Google Chrome 159 present.
- HyperFrames 0.10.63 render downloaded/installed `chrome-headless-shell` under `~/.cache/hyperframes/chrome/...` (two versions present on this machine totaling ~411 MB with the 0.9.29 cache): first render 115 s, subsequent render 5.5 s. This is exactly the kind of unmanaged component the manager must own.
- `onnxruntime-node@1.21.0` contains native binaries for darwin x64/arm64, win32 x64, linux x64/arm64; Node runtime + native modules must be staged per platform during CI packaging.
- `bun install` created a large workspace `node_modules` (~1.6 GB total); production packaging must prune to runtime production dependencies only.

## Consequences / open items

- Phase 9 measures installer size and verifies per-OS bundling; if bundling Node/native deps proves fragile, those become components behind the same downloader (decision gate in Phase 0/9).
- Component manifest will be expanded in Phase 2 (Chromium/FFmpeg) and Phase 6 (Kokoro) with exact pinned URLs and hashes.
- Signing identities, notarization, Windows/MSIX and AppImage runtime files remain release-time configuration.
