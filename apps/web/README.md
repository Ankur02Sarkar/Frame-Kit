# web

React Router v8 app running on Cloudflare Workers with the `cf` CLI and the Cloudflare Vite plugin.

```sh
bun run dev      # cf dev on http://localhost:5173
bun run build    # cf build
bun run deploy   # cf deploy
```

Routes live in `app/routes.ts` and `app/routes/`. The Worker entry is `workers/app.ts`, configured by `cloudflare.config.ts`.
