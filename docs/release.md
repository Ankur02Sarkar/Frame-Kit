# Packaging and releases

Framekit ships as a native Rune desktop bundle with a bundled Node 24 runtime and its
production dependencies. Chrome headless shell, FFmpeg/FFprobe and Kokoro remain one-click
components downloaded after install (verified by SHA-256); they are never redistributed inside
the installer.

## Bundle layout

`rune bundle` (from `apps/desktop`) reads `rune.toml`:

- app id `app.framekit.desktop`, display name `Framekit`, executable `framekit-desktop`
- `icon = "icons/framekit.png"` default; CI passes `icons/framekit.icns` on macOS and
  `icons/framekit.png` on Windows (Rune uses the same icon as the MSIX manifest `Logo`, which
  must be PNG/JPEG)
- `min_macos = "13.0"`, category `public.app-category.video`, copyright text
- `resources = ["resources:resources"]` copies `apps/desktop/resources` into the bundle
- the release command adds the staged runtime at destination `resources/runtime`

Resulting resource roots (resolved by `framekit_core::paths::app_resources_dir_for` and
`apps/desktop/src/runtime_paths.rs`):

| Platform                 | Executable                                     | App resources root                      |
| ------------------------ | ---------------------------------------------- | --------------------------------------- |
| macOS `.app`             | `Framekit.app/Contents/MacOS/framekit-desktop` | `Contents/Resources/resources/`         |
| Windows portable dir/zip | `Framekit-windows-x64/framekit-desktop.exe`    | `resources/` beside the exe             |
| Linux tar/deb            | `usr/bin/framekit-desktop`                     | `usr/share/framekit-desktop/resources/` |

`FRAMEKIT_APP_RESOURCES` overrides discovery in development and tests. Bundled resources include
templates, skills, prompts, fonts, the Kokoro voice catalog, bundled music, `licenses/notices.json`
and `runtime/` (`node/`, `dist/`, `node_modules/`, `bin/`, `package.json`).

## Runtime staging

`node scripts/stage-runtime.mjs [--target <target>] [--out <dir>] [--force]` produces the runtime
tree for one target:

1. runs `bun run build` in `services/runtime` (`tsc -p tsconfig.build.json`, which rewrites `.ts`
   import specifiers to `.js` using TypeScript 7's `rewriteRelativeImportExtensions`)
2. downloads Node `24.24.0` from `packaging/node-runtime.json` (per-target URL + SHA-256),
   verifies the archive and copies only the `node` binary to `runtime/node/node` (`.exe` on Windows)
3. installs production dependencies with Bun in an isolated package (`--production
   --linker=hoisted`, with the `kokoro-js` voice-loader patch from `patches/`) and copies a real
   hoisted `node_modules` (no Bun symlink farm)
4. prunes other-OS native binaries (`onnxruntime-node/bin`, optional Claude/Codex SDK platform
   binaries) and browser-only `onnxruntime-web`; harness CLIs are never bundled — adapters use the
   user's installed harness via `CLAUDE_CODE_EXECUTABLE` / `CODEX_PATH`
5. copies `bin/framekit.mjs`, writes a minimal production `package.json`, and smoke-tests
   `node runtime/node/node runtime/bin/framekit.mjs skill list --json` with the bundled Node

Targets: `macos-x64`, `macos-arm64`, `windows-x64`, `linux-x64`, `linux-arm64`.

Sidecar resolution (`apps/desktop/src/runtime_paths.rs`) uses, in order:

1. `FRAMEKIT_NODE` / `FRAMEKIT_<HOST>_HOST_ENTRY` environment overrides (tests/dev)
2. `<app_resources>/runtime/node/node` (or `node.exe`) and `<app_resources>/runtime/dist/<host>.js`
   when present in a packaged bundle
3. development fallback: `node` on `PATH` and `services/runtime/src/<host>.ts` relative to the
   desktop crate

`<host>` is `media-host`, `agent-host`, `tts-host`. The agent session shims use
`process.execPath` and the staged `bin/framekit.mjs`, so harnesses spawned from a packaged app use
the bundled Node 24 CLI.

## Building locally

```sh
bun install
node scripts/stage-runtime.mjs --target macos-x64 --out target/bundle-runtime/macos-x64
(cd apps/desktop && rune bundle --bin framekit-desktop --out-dir ../../target/bundle \
  --format app,dmg,app-zip --icon icons/framekit.icns \
  --resource "$PWD/../../target/bundle-runtime/macos-x64:resources/runtime" --json)
node scripts/verify-bundle.mjs --app target/bundle/Framekit.app --target macos-x64
```

`scripts/verify-bundle.mjs` checks bundled resources and runtime files, imports the three compiled
sidecars with the bundled Node, optionally launches the packaged binary headlessly from a clean
`FRAMEKIT_HOME` (forcing packaged resource discovery, not the dev override), and runs the bundled
`framekit skill list --json`.

Release-profile bundles omit headless `--snap`/`--tree` tooling:

- verify the shipped release bundle with `--skip-headless` (resources, runtime imports and CLI);
- build a debug-profile bundle with `rune bundle --debug` and run `verify-bundle.mjs` without
  `--skip-headless` for the packaged headless launch check. The release workflow does both per
  target.

Release artifacts are collected by `scripts/release-manifest.mjs --dir <dir> --tag <tag> --out
release-manifest.json`, which writes `.sha256` sidecars and a manifest with target/format/bytes/sha256.

## CI and release workflows

- `.github/workflows/ci.yml`: workspace checks (tokens, Biome, skills lock, notices, runtime
  type-check/build/tests, cargo fmt/clippy/tests incl. spike), web/API type-check/build/dry-run
  deploy, Rune check + bundle dry-run on macOS, and a headless snapshot smoke job.
- `.github/workflows/release.yml`: matrix builds for `macos-arm64`, `macos-x64`, `windows-x64`,
  `linux-x64`, `linux-arm64` (Rune CLI installed from the pinned rev). Each job resolves the release
  tag (tag ref or `v$(APP_VERSION)` for manual dispatch, verified by
  `scripts/check-release-versions.mjs --verify-tag`), stages the runtime, bundles `app` +
  `dmg`/`app-zip` (macOS), `win-dir`/`win-zip`/`msix` (Windows), `linux-dir`/`tar-gz`/`deb`
  (Linux), verifies the release directory artifact with `scripts/verify-bundle.mjs
  --skip-headless`, builds a debug-profile directory bundle and verifies its headless launch with
  `scripts/verify-bundle.mjs`, collects files and uploads artifacts + receipts.
- Signing is opt-in through repository secrets only: `APPLE_SIGN_IDENTITY` (plus
  `APPLE_NOTARY_PROFILE` or `APPLE_NOTARY_KEY*`) enables macOS signing/notarization;
  `WINDOWS_SIGN_PFX` + `WINDOWS_SIGN_PFX_PASS` (optional `WINDOWS_PUBLISHER`) enables Windows
  signing. Without secrets the workflow logs an explicit "unsigned" notice and builds unsigned.
- Nothing is auto-published. A `workflow_dispatch` run with `publish: true` creates/updates the
  GitHub Release and uploads artifacts. Tag pushes only build and upload workflow artifacts.

## Update check

`crates/framekit-core/src/update.rs` checks a GitHub latest-release JSON endpoint
(`https://api.github.com/repos/Ankur02Sarkar/Frame-Kit/releases/latest` by default,
`FRAMEKIT_UPDATE_URL` override for tests/mirrors; HTTPS only, loopback HTTP allowed for tests). It
sends only `Accept` and `User-Agent: Framekit` with short timeouts, parses `tag_name`,
`html_url`, `name`, `body`, `published_at`, skips draft/prerelease entries, and compares dotted
numeric versions (`v` prefix and prereleases handled). No telemetry and no auto-updater.

- Settings schema v6 adds `checkForUpdates` (default **off**). When enabled, the desktop runs one
  check shortly after startup and shows a toast + Settings → Updates banner when a newer version is
  available; failures are silent unless the user clicked **Check now**.
- Settings → Updates and Help → Check for Updates always allow a manual check; the banner shows
  the version, release URL, **Copy link** and **Open release page** (`open` / `cmd /C start` /
  `xdg-open`; HTTPS only). Settings → About shows the current version.
- Update failures are shown inline (`Update check failed: …`) without blocking anything.

## Diagnostics and logs

- Sidecar stderr is written through `framekit_core::logging::append_log_line` to
  `<dataDir>/logs/{media-host,agent-host,tts-host}.log`: lines are redacted (emails, `sk-`,
  `ghp_`, `gho_`, `github_pat_`, `xoxb-`, `aiza*`, `token=`, `password=`, bearer/authorization
  headers, URL `user:pass@`), and each file rotates at 1 MiB keeping one `.1` backup.
- `framekit_core::diagnostics::diagnostics_report` covers Framekit version, OS/arch, Rune rev,
  runtime/Node version, bridge protocol, data/projects dirs, project count, component rows
  (name/id/version/status/bytes/path/detail), detected harness rows (state/version/path), and the
  last 40 lines of each log (redacted again).
- Settings → Diagnostics shows the report inline with **Open report** (dialog with scrollable
  report + Copy + Save…), **Save…** (native save dialog to `framekit-diagnostics.txt`) and
  **Copy diagnostics**. Help has Diagnostics Report…, Check for Updates and Third-party Licenses….
- Component status refresh uses deep verification (`status_deep`), so a tampered or missing file
  shows **Repair needed** immediately in Settings (top repair alert + component card Repair/Remove)
  and on Home's setup strip; **Repair** re-downloads and verifies a fresh copy without touching
  projects. Offline/unreachable download errors surface as toasts without leaving partial receipts.

## Third-party notices

`packaging/licenses.json` is the source manifest; `node scripts/build-third-party-notices.mjs`
(also `bun run licenses:generate`) validates runtime dependency versions/licenses against installed
packages, bundled skill LICENSE files and required artifacts, reads Rust crate metadata via
`cargo metadata --locked`, and writes `THIRD_PARTY_NOTICES.md` plus
`apps/desktop/resources/licenses/notices.json`. `bun run licenses:check` fails on drift or missing
entries and is part of the verification sweep. Settings → About → **View notices** opens the
scrollable license dialog (Framekit/bundled artifacts, runtime packages, Rust crates). See
`docs/licenses.md`.
