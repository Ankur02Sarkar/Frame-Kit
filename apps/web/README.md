# web

Framekit's marketing website: React Router 8 SSR + Tailwind v4 + shadcn/ui + Outfit on Cloudflare Workers (`framekit-web`).

```sh
bun run dev      # cf dev on http://localhost:5173
bun run build    # cf build
bun run deploy   # cf deploy (verify-only unless credentials are explicit)
bun test         # platform/API client/SSR view tests
```

Routes live in `app/routes.ts` and `app/routes/` (`/`, `/download`, `/docs`, `/templates`, `/changelog`, `/legal/licenses`). View components are in `app/views/`; shared site chrome and helpers in `app/components/site/` and `app/lib/`. The Worker entry is `workers/app.ts`; bindings (`API_ORIGIN`, default `http://127.0.0.1:8787`, overridable with `FRAMEKIT_API_ORIGIN` for QA) live in `cloudflare.config.ts`.

Real template covers/previews, current desktop captures, icons, fonts and license notices are synced from the repository with `bun run web:assets:sync` (verify with `bun run web:assets:check`). Run `bun run web:qa` for headless visual, accessibility and copy QA; reviewed output goes to `docs/snapshots/web/`. Public copy rules and the guard are documented in `docs/web.md`.
