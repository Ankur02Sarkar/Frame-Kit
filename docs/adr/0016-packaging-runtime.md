# ADR 0016: Packaging and bundled runtime

## Status

Accepted (Phase 9).

## Context

Framekit's desktop app is a Rune binary (`framekit-desktop`), but its capabilities live in three
Node 24 TypeScript sidecars (`media-host`, `agent-host`, `tts-host`) plus the agent-facing
`framekit` CLI. Development launches `node services/runtime/src/<host>.ts` relative to the desktop
crate via `FRAMEKIT_NODE` / `FRAMEKIT_*_HOST_ENTRY` overrides. A packaged app cannot rely on a
system Node, a repo checkout, or Bun's symlinked `node_modules`.

Rune's `rune bundle` copies `rune.toml` resources to platform-specific locations; on macOS
`resources = ["resources:resources"]` lands under `Contents/Resources/resources`, one level below
the `Contents/Resources` directory Rune's own app-resource lookup returned. Windows and Linux use
different roots (`<exe dir>/resources`, `/usr/share/<package>/resources`). Rune also supports
`--resource <src>:<dst>` for extra assets, deterministic receipts, and signing hooks through
environment variables only.

## Decision

- **Resource layout:** keep `resources = ["resources:resources"]` and add the runtime via
  `--resource <staged>:resources/runtime`. `framekit_core::paths::app_resources_dir_for(exe)`
  checks platform candidates in order: macOS `Contents/Resources/resources` then
  `Contents/Resources`; Windows `<exe dir>/resources`; Linux `../share/framekit-desktop/resources`
  (and framekit/ lib fallbacks). `FRAMEKIT_APP_RESOURCES` stays the dev/test override.
- **Runtime staging:** `scripts/stage-runtime.mjs` compiles the TypeScript runtime with `tsc`
  (`tsconfig.build.json` enables `allowImportingTsExtensions` + `rewriteRelativeImportExtensions`
  so emitted `.js` imports are runnable by Node 24), downloads a pinned Node 24.24.0 binary per
  target from `packaging/node-runtime.json` with SHA-256 verification, installs production
  dependencies in an isolated package with `bun install --production --linker=hoisted` (applying
  the `kokoro-js` patch), copies a hoisted `node_modules`, and prunes other-OS native binaries.
  Harness SDK platform binaries (optional Claude/Codex SDK packages) are removed: adapters always
  use the user's installed harness via `CLAUDE_CODE_EXECUTABLE`/`CODEX_PATH`, honoring the
  "never bundle harness CLIs" rule.
- **Launch resolution:** `apps/desktop/src/runtime_paths.rs` resolves node/entry/runtime root:
  explicit environment overrides → bundled `<resources>/runtime/{node,dist}` → dev
  `node` + `services/runtime/src/<host>.ts`. `media`, `agent_state`, and `tts_state` all use this
  resolver. The bundled CLI (`bin/framekit.mjs`) prefers `dist/cli/main.js`; session shims use
  `process.execPath` (the bundled Node in a packaged app) and the staged bin path.
- **Components stay on demand:** Chrome headless shell, FFmpeg/FFprobe and Kokoro are not placed
  in the installer; they remain checksum-verified one-click downloads under
  `<dataDir>/runtime/components/`. This keeps the bundle smaller and keeps Chrome for Testing
  distribution terms / FFmpeg licensing explicit. Bundle size is dominated by Node, ONNX runtime
  and the ACP adapters.
- **Verification:** `scripts/verify-bundle.mjs` checks resources/runtime files, imports the three
  compiled sidecars with the bundled Node, launches the packaged app headlessly from a clean
  `FRAMEKIT_HOME` with discovery env cleared, and runs the bundled CLI. CI and release workflows
  invoke it on every matrix artifact; a manual clean-VM checklist covers installers.
- **CI/release:** `.github/workflows/ci.yml` runs checks, web/API checks, Rune check + bundle
  dry-run, and a snapshot smoke. `.github/workflows/release.yml` builds `macos-arm64`,
  `macos-x64`, `windows-x64`, `linux-x64`, `linux-arm64` with per-target staging, signs only when
  documented secrets exist, and publishes only via explicit `workflow_dispatch` with
  `publish: true`. Checksums/manifest come from `scripts/release-manifest.mjs`.
- **Update check:** opt-in (`checkForUpdates`, default off) + manual check against a GitHub
  latest-release JSON endpoint with HTTPS enforcement, short timeouts and no telemetry; version
  compare handles `v` prefixes/prereleases; no auto-updater in v1.
- **Diagnostics/logs:** sidecar stderr goes through bounded, redacted log rotation (1 MiB + one
  backup) and diagnostics reports include component/harness rows and redacted log tails, with
  Copy/Save/Open-report UI.
- **Notices:** `packaging/licenses.json` + `scripts/build-third-party-notices.mjs` generate
  `THIRD_PARTY_NOTICES.md` and bundled `licenses/notices.json`, validated in `licenses:check`.

## Consequences

- Packaged apps behave like dev builds from an empty data folder and never need `CARGO_MANIFEST_DIR`
  or a system Node.
- The runtime bundle is large (~440 MB on macOS x64 before the app binary); future work can move
  optional dependencies (e.g. ONNX) into components or prune unused adapter code.
- TypeScript must be built with `rewriteRelativeImportExtensions`; `tsconfig.build.json` is the
  source of truth and `bun run runtime:build` is part of staging.
- Release publishing and signing remain manual/explicit; no credentials live in the repo.
