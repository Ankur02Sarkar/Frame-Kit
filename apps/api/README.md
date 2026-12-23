# api

Hono API running on Cloudflare Workers with the `cf` CLI and the Cloudflare Vite plugin.

```sh
bun run dev      # cf dev on http://localhost:8787
bun run build    # cf build
bun run deploy   # cf deploy
```

Routes live in `src/index.ts`. Bindings are declared in `cloudflare.config.ts`; `bun run check-types` regenerates the `Env` type from it before type checking.
