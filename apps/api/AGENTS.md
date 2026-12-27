# AGENTS.md

A [Hono](https://hono.dev) app on Cloudflare Workers. The Hono app is `src/index.ts` (default export); `cloudflare.config.ts` declares it as the Worker's entrypoint, and Vite (`@cloudflare/vite-plugin`) builds it.

## Run

This workspace uses Bun. Run shared commands from the repository root (`bun run dev`, `bun run build`, `bun run check-types`, `bun run lint`, `bun run check`, `bun run format`) or run app scripts from `apps/api` directly:

- `bun run dev` starts `cf dev` on port 8787. Do not start it just to check your work.
- `bun run build` builds; `bun run deploy` deploys with the `cf` CLI.
- `bun run check-types` regenerates `.cloudflare/types` and runs `tsc`.
- `bun test` (or `bun --filter api test` from the root) runs `test/api.test.ts` (normalization, cache/stale/ETag, redirects, methods).
- `bun run lint` and `bun run check` run Biome from the repository root (Biome also handles formatting and import sorting via `biome.json`).

Cloudflare:

- This project uses the `cf` CLI, not Wrangler. Do not add a Wrangler config.
- Always invoke `cf` through the project dependency (never `bunx cf`; Bun is unsupported for loading `cloudflare.config.ts`).
- Bindings (KV, D1, R2, vars) are declared in `cloudflare.config.ts` with the `bindings` helpers from `cf/config`. After changing it, run `bun run check-types` (it regenerates `.cloudflare/types`) and use the generated `Env` type: `new Hono<{ Bindings: Env }>()`. Never write the bindings type by hand.
- `bindings` is imported from `cf/config`: `bindings.kv()`, `bindings.d1()`, `bindings.r2()`, `bindings.text("value")`. Local bindings need no IDs or options. Do not create Cloudflare resources (KV, D1, R2) or set IDs unless the user asks.
- A secret (a password, a signing key) is `bindings.secret()`. Put its local value in `.dev.vars` as `NAME=value`; the file is gitignored.
- Bindings: `GITHUB_REPO` (default `Ankur02Sarkar/Frame-Kit`) and optional `GITHUB_TOKEN` (secret, only for GitHub rate limits; never leaked in responses/errors). `createApp({ fetch, cache, now, repo, token })` in `src/index.ts` exists for tests; the default export binds `Env` + `caches.default`.
- Endpoints: `GET /api/health`, `GET /api/releases/latest`, `GET /api/releases?limit=1..20`, `GET /api/download/:target` (302 allowlisted). JSON errors are `{ ok: false, error: { code, message, hint?, retryAfter?, supported? } }`; known paths reject non-GET with 405. See `docs/web.md` and ADR 0017.

## Hono CLI

Run `bun run --filter api exec hono --help` (or `bunx` from inside this package) and prefer the Hono CLI instead of a dev server when checking routes.

## Docs

Fetch https://hono.dev/llms.txt to find the page, then fetch it with the `Accept: text/markdown` header, for example `curl -H "Accept: text/markdown" https://hono.dev/docs/guides/best-practices`.

For Cloudflare (bindings, the `cf` CLI, Workers APIs), start from https://developers.cloudflare.com/llms.txt; its pages also serve markdown with `Accept: text/markdown`.
