# @framekit/runtime

Node 24 runtime services for Framekit. The desktop Rune app supervises these processes over newline-delimited JSON-RPC on stdio.

Phase 0 contains the protocol scaffold and feasibility spikes:

- `spikes/acp-spike.mjs` — ACP client/model-catalog/streaming/permission spike against a fake agent and opt-in local OpenCode.
- `spikes/hyperframes-spike.mjs` — HyperFrames lint/render/ffprobe spike against a minimal HTML composition.
- `spikes/kokoro-spike.mjs` — offline `kokoro-js` synthesis spike with a cached q8 model.
- `test/*.test.ts` — runnable tests for the protocol and spikes (`node --test`).

Runtime dependencies are pinned here and executed with Node 24 (`.ts` files use native type stripping; `build` emits `dist/` for packaging).
