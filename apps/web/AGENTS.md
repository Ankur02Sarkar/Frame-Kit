# AGENTS.md

Framekit's marketing and download website (worker `framekit-web`): React Router 8 SSR + Tailwind v4 + shadcn/ui + Outfit Variable + IBM Plex Mono. See `docs/web.md` and ADR 0017.

## Run / verify

From the repository root:

- `bun run --filter web dev` — `cf dev` on port 5173 (needs `apps/api` on 8787 or `FRAMEKIT_API_ORIGIN`).
- `bun run --filter web check-types` — `cf workers types && react-router typegen && tsc --noEmit`.
- `bun --filter web test` — Bun tests (`test/web.test.tsx`) for platform detection, release API client, SSR views and safe release notes.
- `bun run web:assets:check` / `bun run web:assets:sync` — verify/regenerate synced template covers/previews, real app screenshots, icons, fonts and notices.
- `bun run web:qa` — starts a fixture release API + web dev server + headless Chrome; checks all routes and download/changelog empty/error states at 1440×900 and 390×844 in dark/light and writes screenshots + `qa-report.json` to `docs/snapshots/phase-10/`. Run after UI changes and inspect the PNGs.
- `bun run --filter web build` and `bun run --filter web deploy --dry-run` (never deploy with credentials on your own).

## Rules

- Design tokens come from `app/generated/tokens.css` (generated from `design/tokens.json`; run `bun run tokens:generate` after token edits). `app/app.css` maps shadcn semantic variables and Tailwind aliases onto `--fk-*`; use `bg-surface`, `text-ink`, `text-ink-muted`, `border-line`, `bg-ember`, `text-mint`, etc. Do not hardcode colors.
- Outfit Variable is the global font; use `font-mono` (IBM Plex Mono from `public/fonts/`) for code/timecode/chips.
- Never hardcode release asset URLs or invent release data. SSR loaders call the API through `app/lib/api.ts` using `apiOrigin()` (`API_ORIGIN` binding, default `http://127.0.0.1:8787`, `FRAMEKIT_API_ORIGIN` override for QA). Download buttons target `/api/download/:target`.
- Routes: `/` (`home`), `/download`, `/docs`, `/templates`, `/changelog`, `/legal/licenses`; metadata via `metaFor()` (canonical + OpenGraph + Twitter). Release notes render with the safe plain-text/Markdown renderer — never `dangerouslySetInnerHTML`.
- Real visuals only: `scripts/sync-web-assets.mjs` copies reviewed Rune captures, template `cover.png`/`preview.mp4`, generated `templates.json`, icons, fonts and `notices.json`; do not add fabricated screenshots or fake downloads. `app/generated/**`, `app/data/generated/**`, `public/media/**` and `public/fonts/**` are synced/generated.
- Theme is dark by default via the inline pre-paint script (`framework-theme` localStorage key + `data-theme` on `<html>`), toggleable from the header; preserve both themes and `prefers-reduced-motion`.
- Keep the site accessible: one `h1` per route, keyboard focus, skip link, alt text, no horizontal overflow at 390 px, real link text. Run `bun run web:qa` and inspect `docs/snapshots/phase-10/` before reporting success.
