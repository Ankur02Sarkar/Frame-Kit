# Release checklist

Run before publishing a tagged release. Credentials are never committed; signing and publishing
remain manual and explicit.

## Automated (CI / local)

- [ ] `bun run tokens:check`
- [ ] `bun run check`
- [ ] `bun run skills:check`
- [ ] `bun run licenses:check` (re-run `bun run licenses:generate` after dependency changes)
- [ ] `bun --filter @framekit/runtime check-types` and `bun run runtime:build`
- [ ] `bun run runtime:test`
- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo clippy -p framekit-desktop --features spike --all-targets -- -D warnings`
- [ ] `cargo test --workspace` and `cargo test -p framekit-desktop --features spike`
- [ ] `rune check`, `rune check --pins-only`, `(cd apps/desktop && rune bundle --dry-run --json)`
- [ ] `bun run check-types`, `bun run build`, `bun run --filter web deploy --dry-run`,
      `bun run --filter api deploy --dry-run`
- [ ] Review the four `docs/snapshots/phase-9/` themes/sizes if Settings/release UI changed
- [ ] `node scripts/stage-runtime.mjs --target <host-target> --force`
- [ ] Real local bundle built and `node scripts/verify-bundle.mjs --app <dir> --target <target>`
      passes

## Manual clean-VM smoke (repeat per OS/arch artifact)

Use a machine or VM with no Node, Rune, Chrome, FFmpeg or Framekit data folder installed.

1. Install/open the artifact (`.dmg`/`.app`, `.zip`, `.msix`, `.deb` or `.tar.gz`). Confirm the
   app icon and name appear, and macOS Gatekeeper/Windows SmartScreen behavior matches whether the
   build was signed (unsigned builds require the documented OS bypass; note it in release notes).
2. Launch with an empty data folder (`~/Library/Application Support/Framekit`,
   `%APPDATA%\Framekit`, or `$XDG_DATA_HOME/framekit`). Confirm onboarding appears and Home loads
   without a "resources not found" warning.
3. Templates, Skills, bundled music and prompts are present from the bundle (no repo checkout
   needed). Open a template → Use template → project opens in the workspace.
4. Settings → Video engine → Set up video engine downloads Chrome `158.0.8127.107` and FFmpeg
   `6.1.1`, verifies checksums, and renders a draft preview. Tamper with one installed component
   file → Settings shows **Repair needed** + the top repair alert; Repair restores it.
5. Voices → install Kokoro → generate a short voiceover and preview it.
6. Agents → connect a harness you have installed/signed in on the VM; confirm detection, model
   list and a short prompt (no credentials are read or copied by Framekit).
7. Settings → Diagnostics → Open report shows versions (Runtime: bundled Node `v24.24.0`), data
   paths, component/harness rows and logs with emails/tokens redacted. Save… writes a file; Copy
   diagnostics works.
8. Settings → About → View notices opens the license dialog with bundled artifacts, runtime
   packages and Rust crates. About shows the version; Check for Updates succeeds or reports an
   offline error cleanly.
9. Export a short video, reveal it in Finder/Explorer/file manager, and quit/relaunch to confirm
   settings/projects persist.
10. Uninstall/remove the app and its data folder; confirm no stray process (`media-host`,
    `agent-host`, `tts-host`, headless Chrome) remains.

## Publishing (manual)

- [ ] Confirm the release tag (`vX.Y.Z`) matches `framekit_core::APP_VERSION`, `Cargo.toml`,
      `services/runtime/package.json` and `packaging/licenses.json`.
- [ ] Run the Release workflow via `workflow_dispatch` with `publish: false`; download artifacts;
      verify `release-manifest.json` and `.sha256` files; run the clean-VM smoke.
- [ ] If signing secrets are configured, confirm signatures/notarization
      (`codesign --verify --deep --strict`, `spctl -a -vv`, `xcrun stapler validate`; Windows
      `signtool verify`). Otherwise label the release **unsigned** in its notes.
- [ ] Run the Release workflow with `publish: true` (or create the GitHub release manually and
      upload the artifacts + checksums + manifest).
- [ ] Record known limitations in the release notes (unsigned builds, one-click component
      downloads, no auto-updater).
