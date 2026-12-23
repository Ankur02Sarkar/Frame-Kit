# @framekit/runtime agent notes

- Runtime services run on Node 24, not Bun. Bun is only the workspace package manager.
- TypeScript source uses erasable-only syntax and explicit `.ts` import extensions; Node runs tests directly.
- Sidecar IPC: one JSON-RPC 2.0 object per line over stdio (`src/ipc.ts`). Never log protocol messages to stdout; logs go to stderr or the log file.
- Harness credentials stay with the user's harness. Never read, copy or store them here.
- `services/runtime/test/fixtures` and `spikes/fixtures` are deterministic test inputs; keep them free of secrets and network calls.
- Run from this directory: `node --test test/*.test.ts` and `node -e` checks; typecheck with `bun run --filter @framekit/runtime check-types` from the repo root.
- Pinned versions: `hyperframes@0.10.63`, `kokoro-js@1.2.1`, `@agentclientprotocol/sdk@2.16.0`.

## media-host (Phase 2)

- `src/media-host.ts` is the stdio JSON-RPC sidecar (`initialize`, `project.lint`, `preview.render`, `export.render`, `render.cancel`, `look`, `audio.probe`, `audio.waveform`). Stdout carries protocol frames and `render.progress` notifications only; logs go to stderr (captured by the desktop to `<dataDir>/logs/media-host.log`).
- `initialize` config accepts `components.chromePath`/`ffmpegPath`/`ffprobePath` (mapped to `HYPERFRAMES_BROWSER_PATH`/`HYPERFRAMES_FFMPEG_PATH`/`HYPERFRAMES_FFPROBE_PATH`), `cacheDir` (`HYPERFRAMES_CACHE_DIR`), `extractCacheDir` (`HYPERFRAMES_EXTRACT_CACHE_DIR`), and `hyperframesCli` (test override). Render progress is parsed from HyperFrames `@hf-progress {...}` stdout lines; renders run with `--no-wait` and a managed temp output path. Cancel kills the process group and deletes temp files. Errors carry `stderrTail`/`stdoutTail` data.
- Tests: `node --test --test-concurrency=1 test/*.test.ts` (also via root `bun run runtime:test`). Real renders are serialized because HyperFrames enforces a user-wide render lock and Phase 0 spike tests also render; the real draft-render test skips if no Chrome headless shell/Chrome or ffmpeg/ffprobe is available (`~/.cache/hyperframes/chrome/...` or `/Applications/Google Chrome.app`, `/usr/local/bin/ffmpeg`).
- Fixtures for media-host live in `test-fixtures/media` and `test-fixtures/projects` (excluded from Biome).
