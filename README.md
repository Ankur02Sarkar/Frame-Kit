# Framekit

Turborepo monorepo with a React Router frontend and a Hono API, both deployed as separate Cloudflare Workers with the `cf` CLI.

## Structure

```text
apps/
  web/   React Router 8, Tailwind CSS v4, shadcn/ui, Outfit font (worker: framekit-web, port 5173)
  api/   Hono 5 API (worker: framekit-api, port 8787)
biome.json   Shared lint, format, and import-sorting config
```

Each app has its own `cloudflare.config.ts` and is built with the Cloudflare Vite plugin. There are no Wrangler configuration files.

## Requirements

- Bun 1.4.5
- Node.js 24+ on `PATH` for the `cf` CLI (do not run `cf` with Bun, for example `bunx cf`)

## Getting started

```sh
bun install
bun run dev
```

- Web: http://localhost:5173
- API: http://localhost:8787 (`GET /api/health`)

## Commands

Run from the repository root:

| Command               | Description                                |
| --------------------- | ------------------------------------------ |
| `bun run dev`         | Start both Cloudflare dev servers          |
| `bun run build`       | Build both Workers with `cf build`         |
| `bun run check-types` | Generate Worker/route types and run `tsc`  |
| `bun run lint`        | Lint all files with Biome                  |
| `bun run check`       | Check formatting, lint, and import sorting |
| `bun run format`      | Format all files with Biome                |

To run a command for one app, use `--filter`:

```sh
bun run --filter web dev
bun run --filter api check-types
```

## Linting and formatting

Biome handles linting, formatting, and import sorting using the shared `biome.json`.

- `bun run check` checks everything without writing (use this in CI).
- `bun run lint` runs only the linter.
- `bun run format` writes formatted files.
- `bunx biome check --write .` applies formatting, import sorting, and safe lint fixes in one pass.

## Cloudflare

Authenticate once with the Cloudflare CLI:

```sh
cf auth login
```

Build locally and validate without deploying:

```sh
bun run --filter web deploy --dry-run
bun run --filter api deploy --dry-run
```

Deploy each Worker:

```sh
bun run --filter web deploy
bun run --filter api deploy
```

Bindings and Worker settings live in each app's `cloudflare.config.ts`. Generated types are written to `.cloudflare/types` and ignored by Git.

## UI

- shadcn/ui components live in `apps/web/app/components/ui`. Add more from the web app:

  ```sh
  cd apps/web
  bunx shadcn@latest add <component>
  ```

- Theme tokens, Tailwind imports, and the global Outfit font setup live in `apps/web/app/app.css`.
- The Outfit variable font is self-hosted through `@fontsource-variable/outfit` and applied globally via `--font-sans`.
