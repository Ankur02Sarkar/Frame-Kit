# 0021 — Release verification, version consistency and bundle profiles

## Context

The release workflow and update check had several gaps found while preparing the first pre-release
verification pass:

- The update check defaulted to a non-existent `framekit/framekit` GitHub repository instead of the
  project repository `Ankur02Sarkar/Frame-Kit`.
- `crates/framekit-core/Cargo.toml` still carried version `0.0.1` while `APP_VERSION`, the desktop
  package, runtime package and license manifest were `0.1.0`.
- A manual `workflow_dispatch` release run derived the release tag from `GITHUB_REF_NAME`, which is
  the branch name (`main`) rather than `v<version>`.
- The release workflow built a release-profile bundle and ran `verify-bundle.mjs`, which launches
  the app with `--snap`/`--tree`. Release-profile Rune bundles omit headless tooling; headless
  launch verification requires a debug-profile bundle.

## Decision

1. **Version check in CI and the release checklist.** `scripts/check-release-versions.mjs`
   (`bun run versions:check`) verifies `framekit_core::APP_VERSION`,
   `crates/framekit-core/Cargo.toml`, `apps/desktop/Cargo.toml`,
   `services/runtime/package.json` and `packaging/licenses.json` agree. `--print-tag` emits
   `v<version>` and `--verify-tag <tag>` checks a tag against it.
2. **Deterministic release tags.** Tag pushes use the tag ref; manual `workflow_dispatch` runs
   derive `v<APP_VERSION>` from `check-release-versions.mjs`. Both CI and release workflows verify
   the tag matches the version.
3. **Profile-aware bundle verification.** `scripts/verify-bundle.mjs --skip-headless` checks
   resources, runtime imports and the bundled CLI for release-profile artifacts. The release
   workflow also builds a debug-profile directory bundle (`rune bundle --debug`) and runs the full
   `verify-bundle.mjs` headless launch check on it. Local verification follows the same split.
4. **Update endpoint fixed.** `DEFAULT_UPDATE_URL` and the release-link fallback point at
   `Ankur02Sarkar/Frame-Kit`; `docs/release.md` documents the same URL.
5. **Release checklist updated** with versions/copy/web checks, release vs debug bundle commands,
   manifest verification and a note that the Skills sidebar is a coming-soon placeholder.

## Consequences

- CI fails early on version drift.
- Manual release workflow runs create tags like `v0.1.0` rather than the branch name.
- Release artifacts still omit headless tooling while packaged headless launch remains covered by a
  debug-profile bundle verification step.
