# Website and release API

`apps/web` (worker `framekit-web`) is Framekit's marketing and download site on Cloudflare
Workers (React Router 8 SSR + Tailwind v4 + shadcn/ui + Outfit). `apps/api` (worker
`framekit-api`) is the Hono release API. They are independent Workers: the site calls the
API over HTTP using the `API_ORIGIN` binding (default `http://127.0.0.1:8787` for local
`cf dev`; the QA script overrides it with `FRAMEKIT_API_ORIGIN`). The production deployment is
`https://framekit.ankur.codes` with `API_ORIGIN=https://framekit-api.ankur.codes`.

## Routes

| Route             | Source                         | Data                                                                                                                                                                         |
| ----------------- | ------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `/`               | `app/views/home-view.tsx`      | Hero with real live-preview capture, feature grid, how-it-works, real app captures, templates, local-first CTA                                                               |
| `/download`       | `app/views/download-view.tsx`  | SSR loader → `GET /api/releases/latest`; platform detection in the browser; real release / no release / error states                                                         |
| `/docs`           | `app/views/docs-view.tsx`      | Single anchored user guide (setup, agent, video engine, templates, timeline, music, voiceovers, live preview, export, settings, troubleshooting, privacy, build from source) |
| `/templates`      | `app/views/templates-view.tsx` | Synced template metadata + real `cover.png`/`preview.mp4` from `apps/desktop/resources/templates/`                                                                           |
| `/changelog`      | `app/views/changelog-view.tsx` | SSR loader → `GET /api/releases?limit=10`; safe Markdown notes renderer                                                                                                      |
| `/legal/licenses` | `app/views/licenses-view.tsx`  | Synced `notices.json` from `apps/desktop/resources/licenses/notices.json`                                                                                                    |

The layout (`app/root.tsx`) provides the sticky header, footer, skip link, theme bootstrap
script, metadata helpers and error boundary. Theme tokens are imported in `app/app.css`
from `app/generated/tokens.css` and mapped onto shadcn variables and Tailwind theme
colors; the global font is Outfit (bundled via `@fontsource-variable/outfit`) and code uses
IBM Plex Mono from `public/fonts/`.

## Release API (`apps/api`)

Bindings (`cloudflare.config.ts`):

- `GITHUB_REPO` — `bindings.text("Ankur02Sarkar/Frame-Kit")`
- `GITHUB_TOKEN` — `bindings.secret()` (optional; local value in `.dev.vars` if needed)

`src/index.ts` exports `createApp({ fetch, cache, now, repo, token })` for tests and the
default Hono app for the Worker. Supporting modules: `src/release.ts` (normalization and
Rune filename → canonical target mapping), `src/github.ts` (fetch + typed errors),
`src/cache.ts` (Cache API wrapper, ETag, freshness constants), `src/types.ts`.

Endpoints:

- `GET /api/health` → `{ status: "ok", service: "framekit-api" }`
- `GET /api/releases/latest` → `{ ok: true, schemaVersion: 1, release }`
- `GET /api/releases?limit=N` (1–20, default 10) → `{ ok: true, schemaVersion: 1, releases }`
- `GET /api/download/:target` → 302 to the asset URL

Canonical targets: `macos-arm64`, `macos-x64`, `windows-x64`, `linux-x64`,
`linux-arm64`. A normalized release is
`{ version, tag, name, publishedAt, htmlUrl, notes, assets:[{ name, target, format, size,
sha256, downloadUrl }] }`; drafts, prereleases, sidecars and unsupported assets are
filtered. Checksums come from the release's `release-manifest.json` when present.

Caching serves cached releases fresh for 15 minutes, then stale up to 24 hours with
`X-Framekit-Cache: stale` and `Warning: 110` on upstream failures; otherwise 503 JSON with
`code` (`rate_limited`/`upstream_error`) and `Retry-After` when known. `ETag`/304 works for
conditional requests. `GET /api/download/:target` accepts only the allowlist; it never
redirects except to the GitHub asset URL from the normalized release. See
[ADR 0017](adr/0017-web-release-api.md).

### Release artifact naming

Rune's bundle names use `x86_64`/`aarch64`/`amd64` and `.app.zip`; `scripts/release-manifest.mjs`
classifies them into canonical targets/formats, and the release workflow's publish job
rebuilds the final `release-manifest.json` across artifacts before uploading it with the
checksums. Run `bun run --filter api test` for normalization/cache/redirect coverage.

## Assets and templates

`bun run web:assets:sync` copies real repository artifacts into `apps/web` public/generated
folders; `bun run web:assets:check` fails when they are stale. Sources:

- `apps/desktop/resources/templates/<id>/{template.json,cover.png,preview.mp4}` →
  `public/media/templates/` + `app/data/generated/templates.json`
- curated reviewed headless captures from `docs/snapshots/ui-fixes/` under
  `public/media/app/`
- app icons `apps/desktop/icons/framekit*.{png,ico}`
- fonts and OFL texts from `apps/desktop/resources/fonts/`
- `apps/desktop/resources/licenses/notices.json` → `app/data/generated/notices.json`

## Tests and visual QA

- `bun --filter api test` — release normalization (Rune names, drafts/prereleases,
  sidecars, manifest checksums), list limit, cache freshness/stale/304/503, download
  redirects, methods and unknown paths.
- `bun --filter web test` — platform detection, release API client states, SSR rendering
  of every view (home, download ok/empty/error, docs, templates, changelog notes safety and
  states, licenses, metadata).
- `bun run web:assets:check` — generated assets/metadata are current.
- `bun run web:qa` — starts a fixture API + web dev server + headless Chrome, captures 36
  screenshots (6 routes + 3 empty/error states × dark/light × 1440×900/390×844) and checks
  title/h1/Outfit/overflow/broken images/links/theme/Tab focus/copy into
  `docs/snapshots/web/qa-report.json` (the legal licenses route is skipped by the copy check).
  Set `FRAMEKIT_CHROME_PATH` if Chrome is not in the managed cache.

## Commands

```sh
bun run --filter web dev            # cf dev on http://localhost:5173
bun run --filter api dev            # cf dev on http://localhost:8787
bun run --filter api test
bun run --filter web test
bun run web:assets:check
bun run copy:check
bun run web:qa
bun --filter web check-types && bun --filter web build
bun --filter api check-types && bun --filter api build
bun run --filter web deploy --dry-run   # verify only, no credentials
bun run --filter api deploy --dry-run
```

Cloudflare deploys remain verify-only (`--dry-run`) unless the user explicitly provides
credentials.

## Copy guard

`bun run copy:check` (`scripts/check-user-copy.mjs`) scans desktop views, template display
metadata, website views/components/routes/root, `README.md`, app/runtime READMEs and
`docs/*.md` for internal engine names, phase/development language and a list of hype phrases.
Legal notices (`apps/web/app/data/generated/notices.json`, `/legal/licenses`, `docs/licenses.md`),
`THIRD_PARTY_NOTICES.md` and historical ADRs keep real attribution names and are excluded from
engine-name checks. Website QA also checks rendered page text for the same banned phrases
(except `/legal/licenses`).
