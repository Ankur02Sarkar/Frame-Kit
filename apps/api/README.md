# api

Framekit's release API: Hono 5 on Cloudflare Workers (`framekit-api`).

```sh
bun run dev      # cf dev on http://localhost:8787
bun run build    # cf build
bun run deploy   # cf deploy (verify-only unless credentials are explicit)
bun test         # release normalization/cache/redirect tests
```

Routes: `GET /api/health`, `GET /api/releases/latest`, `GET /api/releases?limit=1..20`, `GET /api/download/:target`. `src/index.ts` exports `createApp({ fetch, cache, now, repo, token })` for tests plus the default Worker app; supporting modules are `src/release.ts`, `src/github.ts`, `src/cache.ts`, `src/types.ts`. Bindings in `cloudflare.config.ts`: `GITHUB_REPO` (`Ankur02Sarkar/Frame-Kit`) and optional `GITHUB_TOKEN` secret; `bun run check-types` regenerates the `Env` type before type checking.

Responses use `schemaVersion: 1` normalized releases, cache 15 minutes fresh with up to 24 hours stale-if-error, support ETag/304, and never expose GitHub tokens or raw upstream bodies. See `docs/web.md` for the route contract, caching details and deploy steps.
