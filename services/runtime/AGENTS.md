# @framekit/runtime agent notes

- Runtime services run on Node 24, not Bun. Bun is only the workspace package manager.
- TypeScript source uses erasable-only syntax and explicit `.ts` import extensions; Node runs tests directly.
- Sidecar IPC: one JSON-RPC 2.0 object per line over stdio (`src/ipc.ts`). Never log protocol messages to stdout; logs go to stderr or the log file.
- Harness credentials stay with the user's harness. Never read, copy or store them here.
- `services/runtime/test/fixtures` and `spikes/fixtures` are deterministic test inputs; keep them free of secrets and network calls.
- Run from this directory: `node --test test/*.test.ts` and `node -e` checks; typecheck with `bun run --filter @framekit/runtime check-types` from the repo root.
- Pinned versions: `hyperframes@0.10.63`, `kokoro-js@1.2.1`, `@agentclientprotocol/sdk@2.16.0`.
