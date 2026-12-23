# ADR 0004 — Local TTS uses Kokoro-82M ONNX through `kokoro-js` in a Node `tts-host`

- **Status:** Accepted (Phase 0, 2026-12-23), with scope correction from the spike

## Context

Framekit should offer high-quality local text-to-speech with a one-click install (model download), selectable default voices and agent-generated voiceovers, with no Python prerequisite for most users. HyperFrames' own `hyperframes tts` local provider currently shells to Python `kokoro-onnx` + `soundfile`.

## Decision

1. Bundle a Node 24 **`tts-host`** sidecar using `kokoro-js@1.2.1` + `@huggingface/transformers@3.8.1` + `onnxruntime-node@1.21.0`, loading a pinned local Kokoro-82M ONNX model (`onnx-community/Kokoro-82M-v1.0-ONNX`, Apache-2.0, revision `1939ad2a8e416c0acfeecc08a694d14ef25f2231`, dtype `q8`, device `cpu`).
2. The installable component contains `config.json`, `tokenizer.json`, `tokenizer_config.json`, `onnx/model_quantized.onnx` (92,361,116 bytes) and voice `.bin` files under app data; installed only after the user clicks Install in Voices (or onboarding).
3. Model loading must be offline: set `env.allowRemoteModels = false`, `env.localModelPath`, `env.useFSCache = false`; voices are read from local files. Never hit Hugging Face during synthesis.
4. Expose `framekit tts` to agents and update agent context when TTS becomes installed/default voice changes. Framekit's core skill overrides the generic HyperFrames-media instruction to use `npx hyperframes tts` with `framekit tts`.
5. Convert/standardize output to a broadly compatible WAV in Phase 6 (see format note) and generate in chunks below Kokoro's 510-token context limit.

## Evidence from Phase 0 spike (`services/runtime/spikes/kokoro-spike.mjs`)

- Files downloaded from pinned revision: config sha256 `df34b4f9…`, tokenizer `77a02c8e…`, tokenizer_config `be1cb066…`, `onnx/model_quantized.onnx` sha256 `fbae9257e1e05ffc727e951ef9b9c98418e6d79f1c9b6b13bd59f5c9028a1478` (92,361,116 bytes on disk).
- With `globalThis.fetch` replaced by a throwing stub and remote models disabled, the model loaded in **1.18 s** and synthesized _"Hello from Framekit. This voice runs locally, with no cloud service."_ in **5.44 s** on this Intel macOS machine: 120,600 samples at 24 kHz = **5.025 s** audio, saved as a 482,444-byte WAV.
- **Format caveat:** `kokoro-js`/`RawAudio.save` writes an IEEE float32 WAV (`audioFormat: 3`, 32-bit, mono, 24 kHz), not PCM16. Phase 6 should normalize via FFmpeg to PCM s16le (or verify Chrome/HyperFrames playback) before inserting into projects.
- **Voice-count correction:** `kokoro-js@1.2.1` exposes and validates **28 English voices** (American/British: `af_heart` default, `am_*`, `bf_*`, `bm_*`) even though 54 `.bin` files are bundled in the package (multilingual voices such as `ef_dora`, `jf_alpha`, `zf_xiaobei` are not in the validation map). Phase 6 UI must show the 28 supported voices; multilingual support is deferred unless we patch/wrap voice loading or use the Python `kokoro-onnx` fallback.
- `onnxruntime-node@1.21.0` bundles native binaries for darwin x64/arm64, win32 x64, linux x64/arm64 (`bin/napi-v3/...`), suitable for per-platform packaging; verify Windows/Linux in Phase 6 CI.
- `@huggingface/transformers` must be a direct dependency of `services/runtime` to configure `env`; it is not resolvable transitively with Bun's isolated linker.

## Consequences / fallback

- Phase 6 ships 28 English voices, default `af_heart`; the plan's earlier "54 voices" claim is corrected.
- If `kokoro-js` proves unreliable on Windows/Linux packaging, fallback is a managed Python `kokoro-onnx` component behind the same `tts-host` JSON-RPC/`framekit tts` interface.
- Model/voice downloads use the Component Manager with per-file SHA-256 verification (ADR 0005); the spike did not yet download voices (kokoro-js package ships its local `.bin` files) — Phase 6 pins voice files in the component manifest.
