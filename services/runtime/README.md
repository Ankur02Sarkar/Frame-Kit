# @framekit/runtime

Node 24 runtime services for Framekit. The desktop app starts these processes over newline-delimited JSON-RPC on stdio.

## Services

- `src/media-host.ts` — rendering, preview/export jobs, project checks, audio probing and waveforms, and live preview sessions.
- `src/agent-host.ts` + `src/agent/` — coding agent detection, sign-in, model catalogs, ACP sessions, permissions, transcripts and context injection.
- `src/tts-host.ts` + `src/tts/` — offline local voice synthesis with Kokoro, preview cache and WAV output.
- `src/live/` — live preview server, Chrome DevTools capture and benchmark script.
- `src/cli/` + `bin/framekit.mjs` — the `framekit` CLI and session/project shims used by agents.
- `spikes/` — small standalone feasibility scripts kept for reference (ACP, renderer, Kokoro).

Runtime code executes with Node 24. TypeScript files use Node's native type stripping in development; `bun run build` emits compiled files to `dist/` for packaging. The desktop app and runtime use the same pinned toolchain and design-token checks as the rest of the repository.

## Development

```sh
bun run dev            # start the dev servers (from repo root: bun run dev starts web + api)
node --test --test-concurrency=1 test/*.test.ts
bun run build
```

Run tests serially because rendering and local voice tests share per-user caches. See `docs/cli.md`, `docs/skills.md`, `docs/templates.md`, `docs/tts.md` and `docs/audio.md` for service details.
