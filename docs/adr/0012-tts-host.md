# ADR 0012 — Local Kokoro TTS through a Node `tts-host`, component files and baked root clips

- Status: Accepted (Phase 6)
- Date: 2026-12-24

## Context

Phase 6 delivers one-click local TTS, a 28-voice library, a default voice, `framekit tts`, agent
TTS awareness and voiceovers inserted into projects. Constraints discovered while building:

- `kokoro-js@1.2.1` loads Node voices from `../voices/<id>.bin` relative to its own package and
  validates only 28 English voices. Voices installed under Framekit's data dir would never be
  read without a patch.
- Kokoro returns float32 samples at 24 kHz; `kokoro-js` `.save()` writes IEEE float32 WAV. Audio
  should be canonical PCM16 WAV without making TTS depend on the video engine/FFmpeg.
- The component manager previously handled only per-target zip/tar/binary artifacts with
  executables. Kokoro is a cross-platform set of 32 standalone files pinned to a Hugging Face
  revision, downloaded through redirects to a CDN.
- HyperFrames recognizes `<audio class="clip">` clips only as direct children of the composition
  root; agents already edit `index.html`, and Framekit's renderer resolves composition variables
  from the file. Voiceover insertion must merge with whatever the agent/user has on disk.
- The upstream HyperFrames skills demonstrate `hyperframes tts`/Python `kokoro-onnx` and
  HeyGen/sign-in flows, which conflict with Framekit's offline local-only TTS.

## Decisions

1. **Multi-file component entries.** `ComponentDef` gains `files: [ComponentFileDef { id, url,
   path, sizeBytes, sha256 }]`, and `ComponentReceipt` gains `files: [FileReceipt]`.
   `ComponentManager` downloads each file with Range/resume, verifies SHA-256, stages it under a
   validated relative path (`safe_entry_path` rejects `..`, absolute and drive paths), reports
   byte progress, records the receipt, and verifies existence/size (and SHA-256 in deep verify).
   Kokoro's 32 files live in `components.json` with the pinned revision; `allowedHosts` adds
   `huggingface.co` and the suffix rule `.hf.co` for xet CDN redirects. `InstalledComponent.files`
   maps relative paths to installed files for `tts-host` and CLI preflight.
2. **Kokoro voices directory patch.** `patches/kokoro-js@1.2.1.patch` (Bun
   `patchedDependencies`) makes the Node voice loader read `FRAMEKIT_KOKORO_VOICES_DIR` before
   falling back to the package folder; runtime tests assert the patch is active and offline
   synthesis reads component-installed voices with `fetch` disabled.
3. **Node-side canonical WAV, no FFmpeg.** `tts/wav.ts` converts float32 samples to clipped
   PCM16, writes a 44-byte RIFF/WAVE header (24 kHz, mono, 16-bit) and joins chunks with 180 ms
   silence. `parse_wav` / `parseWavInfo` validate the layout on both sides. TTS therefore works
   even when Chrome/FFmpeg are not installed.
4. **Chunking before the context cap.** `chunkScript` splits paragraphs/sentences/words and packs
   under 600 characters and 120 words per chunk (below Kokoro's 510-token cap), hard-splitting
   long tokens; scripts are capped at 20,000 chars. Cancel is cooperative between chunks and
   removes temp/output files.
5. **Catalog is bundled data.** `apps/desktop/resources/kokoro-voices.json` lists the 28 voices
   (metadata, recommended flag, sample text, file size/hash/URL); Rust `tts.rs` embeds it as a
   fallback and the CLI/desktop pass it to `tts-host`. `defaultVoice` resolves explicit → project
   `defaultVoice` → app setting → `af_heart`.
6. **Settings v4 + setup/settings surfaces.** `AppSettings` adds `defaultVoice` and `ttsSpeed`
   (old settings load with defaults; invalid values normalize). `ProjectMeta` gains optional
   `defaultVoice`. `SetupStatus.voice` and the Home/onboarding/Settings surfaces reflect real
   component state; a voice card in Settings links to Voices.
7. **Voices screen is the control surface; workspace gets a dialog.** Voices owns install,
   progress/cancel, repair/verify/remove, searchable voice library with per-voice preview, default
   voice, speed, script composer and result playback. The workspace exposes a **Voiceover…**
   dialog reusing the composer at the playhead, with project/start controls, a blocked state
   linking to Voices, and template `voiceover_script` prefill.
8. **Voiceover insertion is a pure core function with atomic save.** `voiceover.rs` validates
   the draft and canonical WAV, chooses a lane (voice-only lane if free, else lowest unused lane,
   else max+1), inserts a root `<audio id="voice-…" class="clip" …>` element with preserved
   formatting, extends root/project duration when the clip overruns, and writes
   `assets/voice/<slug>-<shortid>.wav` + `.json` sidecar atomically. Failures roll back partial
   files and never touch `index.html`.
9. **`framekit tts` synthesizes; agents insert by documented rule.** The CLI validates and
   resolves voices/speed, spawns `tts-host`, writes unique `assets/voice/*.wav` (or `--output`),
   emits sidecar metadata for voice outputs, and supports `--list-voices`. `framekit hf tts` is
   blocked with a hint. The core skill documents `framekit tts` and the root `<audio>` snippet.
10. **Agent context reflects real TTS state.** `TtsContext` now reports engine, default voice
    name and voice count, with diff lines for install/default/status changes. Vendored
    HyperFrames `media-use` markdown is patched (`framekit-tts-override-v1`) to replace
    HyperFrames/Python TTS instructions with `framekit tts` and local-only notes; the lock file
    records hashes and drift checks warn on regressions.

## Consequences

- Kokoro downloads touch `huggingface.co` and `.hf.co`; automated tests use fixture servers and
  the cached local model, while real downloads are opt-in/manual.
- The component receipt schema grew additively (`files` defaults to empty), so Chromium/FFmpeg
  receipts remain valid.
- `kokoro-js` upgrades must regenerate `patches/kokoro-js@…patch`; the runtime test fails
  loudly if the patch is missing or inactive.
- Multilingual voices remain unavailable until `kokoro-js`'s validation map changes or a
  wrapper/Python fallback is adopted.
- Audio playback correctness is verified through WAV structure/player state headlessly; final
  audible check is on device.
- Out of scope: music import/editing, captions/transcription, cloud TTS, vector/timeline audio
  editing, packaging/installers (Phase 9), website/API (Phase 10).
