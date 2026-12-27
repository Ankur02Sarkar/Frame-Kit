# 0017 — Marketing website and release API

- Status: Accepted (Phase 10)
- Date: 2026-12-24

## Context

Phases 1–9 built the Rune desktop studio. `apps/web` was still the React Router starter
screen with shadcn's default neutral `oklch` theme (it did not even import
`app/generated/tokens.css`), and `apps/api` exposed only `/` and `/api/health`. Phase 9
also introduced real Rune bundle artifact names (`framekit-desktop-macos-x86_64.dmg`,
`framekit-desktop-macos-aarch64.app.zip`, `framekit-desktop-windows-x86_64.msix`,
`framekit-desktop_0.1.0_amd64.deb`, `framekit-desktop-linux-x86_64.tar.gz`) while
`scripts/release-manifest.mjs` still expected `macos-x64`/`linux-x64` and `.app-zip`.
The marketing site must never invent download URLs or release data, and must render with
no backend for a no-release state.

## Decisions

### Release API (`apps/api`, worker `framekit-api`)

- Hono 5 on Cloudflare Workers with `createApp({ fetch, cache, now, repo, token })`; the
  default export binds the generated `Env` and `caches.default`. Tests inject a fake
  `fetch`, an in-memory `CacheLike`, a deterministic clock and an explicit repo.
- Bindings in `cloudflare.config.ts`: `GITHUB_REPO: bindings.text("Ankur02Sarkar/Frame-Kit")`
  and `GITHUB_TOKEN: bindings.secret()` (optional; only raises GitHub limits, never
  exposed or included in errors/logs).
- Endpoints:
  - `GET /api/health` — unchanged `{ status: "ok", service: "framekit-api" }`.
  - `GET /api/releases/latest` — `{ ok: true, schemaVersion: 1, release }`; 404
    `no_release` when no public release exists.
  - `GET /api/releases?limit=1..20` (default 10) — `{ ok: true, schemaVersion: 1, releases }`;
    invalid limit → 400 `invalid_limit`.
  - `GET /api/download/:target` — 302 to the matching asset's `browser_download_url`;
    unknown target → 404 `unsupported_target` (with `supported` list); release exists but
    target missing → 404 `asset_not_found`.
  - Non-GET on known paths → 405 `method_not_allowed`; unknown paths → JSON 404 `not_found`.
- Normalized release contract (`schemaVersion: 1`):
  `{ version, tag, name, publishedAt, htmlUrl, notes, assets:[{ name, target, format, size, sha256, downloadUrl }] }`.
  Drafts, prereleases, `.sha256` sidecars, `release-manifest.json` and unsupported
  assets are filtered. Assets are sorted by canonical target then preferred format
  (`dmg`, `app-zip`, `msix`, `zip`, `tar-gz`, `deb`, `appimage`, `setup`).
- Canonical targets shared with the release manifest:
  `macos-arm64`, `macos-x64`, `windows-x64`, `linux-x64`, `linux-arm64`. Rune filenames
  are normalized into these; `scripts/release-manifest.mjs` was updated to classify
  `x86_64`/`aarch64`/`amd64` and `.app.zip` correctly.
- Checksums: if a release carries `release-manifest.json`, the API fetches it and fills
  `sha256` from its `artifacts[]` entries; missing entries stay `null` (the site links to
  the sidecar/manifest instead of inventing a hash).
- Caching: cached release lists are fresh for 15 minutes; on upstream 404/403/5xx/network
  failure a cached entry up to 24 hours old is served with `X-Framekit-Cache: stale` and
  `Warning: 110`; with no stale copy the API returns 503 (`rate_limited` for GitHub
  rate limits, `upstream_error` otherwise) with `Retry-After` when known. Responses carry
  `ETag`/304 (`If-None-Match`), `Cache-Control: public, max-age=300,
  stale-while-revalidate=600` and `X-Framekit-Cache: hit|miss|stale`. Upstream bodies,
  tokens and raw errors never reach clients.
- The release workflow's publish job now checks out the repository, rebuilds the final
  cross-target `release-manifest.json` from collected artifacts (removing partial
  per-target manifests and old sidecars), regenerates `.sha256` sidecars and uploads both
  the artifacts and the final manifest.

### Website (`apps/web`, worker `framekit-web`)

- React Router 8 + Tailwind v4 + shadcn/ui + Outfit Variable, using the shared tokens by
  importing `app/generated/tokens.css` into `app/app.css` and mapping shadcn semantic
  variables and `@theme` aliases (`bg-surface`, `text-ink`, `border-line`, `bg-ember`,
  `text-mint`, …) onto `--fk-*`. IBM Plex Mono is served from `public/fonts/`. Theme is
  system-derived via a pre-paint inline script, persisted in `localStorage`
  (`framekit-theme`), toggled from the header; dark is the primary design and both themes
  are verified.
- Routes (`app/routes.ts`): `/` landing, `/download`, `/docs`, `/templates`,
  `/changelog`, `/legal/licenses`, plus the root error boundary. No analytics, accounts,
  fake download links or fabricated screenshots.
- `API_ORIGIN` is a `bindings.text` variable (default `http://127.0.0.1:8787`, with a
  `FRAMEKIT_API_ORIGIN` env override for the QA script). SSR loaders for `/download` and
  `/changelog` call the release API via `app/lib/api.ts`; no service binding or dev proxy
  is added. Download buttons resolve through `/api/download/:target` on the download
  page; changelog history links point at each historical GitHub asset.
- `/download` detects the visitor's platform from `navigator.userAgentData`/`platform`/
  `userAgent` (macOS defaults to Apple Silicon with an Intel option; Windows x64; Linux
  x64/arm64), shows the recommended build, size, SHA-256 (short + copy full), requirements,
  alternate platform picker, other formats for the platform, release notes preview, all
  downloads, and explicit `no_release` (build from source / watch releases) and error
  (retry / GitHub releases) states.
- `/changelog` renders release notes through a safe, dependency-free Markdown renderer
  (no `dangerouslySetInnerHTML`), with asset chips and a release index; `/legal/licenses`
  renders the bundled `notices.json` (sections, entries, licenses, sources); `/docs` is a
  single anchored quickstart covering the actual Phase 1–9 features plus a build-from-source
  section; `/templates` showcases the four bundled templates from generated metadata.
- Real visuals are synced from the repository by `scripts/sync-web-assets.mjs`
  (`bun run web:assets:sync` / `web:assets:check`): template `cover.png`/`preview.mp4`
  and generated `templates.json`, curated Phase 2–9 Rune captures under
  `public/media/app/`, app icon/favicons, fonts/OFL texts, and `notices.json`.
- `scripts/web-qa.mjs` (`bun run web:qa`) starts a deterministic fixture release API
  (ok/empty/error modes) and the web dev server, drives the managed Chrome headless shell
  over CDP at 1440×900 and 390×844 in dark/light across all routes and download/changelog
  empty/error states, checks title, single `h1`, Outfit body/heading font, horizontal
  overflow, broken/lazy images, required text/selectors, empty links, theme application
  and Tab focus, then writes PNGs + `qa-report.json` to `docs/snapshots/phase-10/`.

## Consequences

- Downloads follow the latest GitHub release without a website redeploy, through one
  allowlisted redirect endpoint; the website never hardcodes asset URLs.
- Website visuals and template metadata cannot drift silently: both `web:assets:check`
  and the release manifest classification are verified in tests/CI.
- The QA script needs the managed Chrome headless shell (or `FRAMEKIT_CHROME_PATH`) and
  spawns `cf dev`; it is not part of the unit test suites and is run when the website
  changes.
- `apps/web/app/generated/**` and `apps/web/app/data/generated/**` are generated and
  excluded from Biome; `docs/snapshots/**` is excluded from Biome as before.
