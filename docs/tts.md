# Local TTS (Kokoro) and voiceovers

Framekit generates voiceovers locally with **Kokoro-82M** (`onnx-community/Kokoro-82M-v1.0-ONNX`,
q8 ONNX, CPU) through `kokoro-js` in a Node 24 `tts-host` sidecar. Nothing leaves the machine at
synthesis time and no Python installation is needed.

## Component and install

- Component id `kokoro`, version `1.0.0`, installed to
  `<dataDir>/runtime/components/kokoro/1.0.0/` with receipt `.framekit-component.json`.
- Pinned to Hugging Face revision `1939ad2a8e416c0acfeecc08a694d14ef25f2231`; manifest
  (`crates/framekit-core/resources/components.json`) lists 32 files: four model/tokenizer files
  under `models/kokoro/` plus 28 voice `.bin` files under `voices/` — each with URL, byte size
  and SHA-256. Download is ~107 MB (~122 MB on disk). Hosts `huggingface.co` and `.hf.co`
  redirects are allowlisted; downloads go to `.part` files, verify SHA-256, stage atomically and
  support cancel.
- Install from **Voices** (one click), cancel while downloading, verify files (deep checksum),
  repair (remove + reinstall) and remove (confirm dialog). `ComponentStatus` reports
  `Missing | Installed | RepairNeeded`; missing or corrupted files show the repair card.

## Voice catalog (`apps/desktop/resources/kokoro-voices.json`)

- 28 English voices validated by `kokoro-js@1.2.1`: 20 American English (`af_*`, `am_*`) and 8
  British English (`bf_*`, `bm_*`). Each entry has `id`, `name`, `language`, `languageLabel`,
  `gender`, grading, `recommended`, a short `sampleText`, the voice file path/size/SHA-256 and
  URL. `af_heart` is the default.
- Other `.bin` files in the upstream repo are not in `kokoro-js`'s validation map and are not
  offered. Multilingual support is deferred.
- Default voice resolution: explicit request (ignoring `default`/empty) → project
  `defaultVoice` (`.framekit/project.json`) → app setting `defaultVoice`
  (`<dataDir>/settings.json`, schema v4) → `af_heart`.

## `kokoro-js` patch (`patches/kokoro-js@1.2.1.patch`)

Upstream's Node voice loader hardcodes `../voices/<id>.bin` relative to its own package, so a
component-managed voices folder would never be read. The Bun `patchedDependencies` patch makes
`dist/kokoro.js` and `dist/kokoro.cjs` resolve the voices folder from
`FRAMEKIT_KOKORO_VOICES_DIR` first and fall back to the package folder. The runtime test
`real Kokoro offline synthesis works from component voices dir with network blocked` verifies
the patch and offline load; `bun install` reapplies it.

## `tts-host` sidecar (`services/runtime/src/tts-host.ts`)

Stdout is reserved for JSON-RPC 2.0 lines; logs use stderr (desktop captures them in
`<dataDir>/logs/tts-host.log`). `initialize` receives `{ dataDir, dir, expectedFiles, catalog,
defaultVoice, cacheDir }`.

| Method                                                      | Behaviour                                                                                                                                                                                            |
| ----------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `initialize`                                                | Stores config, resets the loaded engine, reports readiness/voices count                                                                                                                              |
| `tts.status`                                                | `{installed, reason, modelLoaded, engine, voicesCount, availableVoices, defaultVoice, modelDir, voicesDir, sampleRate}`                                                                              |
| `tts.voices`                                                | Full catalog with `installed`/`isDefault`/`description` per voice                                                                                                                                    |
| `tts.synthesize {text, voice?, speed?, outputPath, jobId?}` | Validates script/voice/speed, chunks text, synthesizes sequentially, writes canonical WAV atomically, emits `tts.progress` (`phase: loading / synthesizing / writing`, `chunk`, `chunkTotal`, `pct`) |
| `tts.preview {voice, speed?}`                               | Synthesizes `sampleText` (default 1.0×) or returns the cached preview; cache path `<cacheDir>/previews/v1-<voice>-<speed2dp>.wav`                                                                    |
| `tts.cancel {jobId?}`                                       | Cooperative cancel at chunk boundaries; partial temp files are removed and the request fails with code `-32012`                                                                                      |

Engine loading is offline: `@huggingface/transformers` `env.allowRemoteModels = false`,
`env.allowLocalModels = true`, `env.useFSCache = false`, `env.localModelPath` set so
`from_pretrained("kokoro", { dtype: "q8", device: "cpu" })` reads `models/kokoro/`. Errors:
`-32602` validation (messages list valid voice ids), `-32011` not installed/repair failed/model
load failure, `-32012` cancelled.

### WAV format and chunking

- Output is **24 kHz mono PCM16** written directly by `services/runtime/src/tts/wav.ts` (no
  FFmpeg dependency for TTS). Kokoro yields float32 samples; they are clamped/rounded to
  `i16`, joined with 180 ms silence between chunks and wrapped in a standard RIFF header.
- `chunkScript` splits paragraphs → sentences → words, packs greedily up to **600 characters
  and 120 words** per chunk (conservative under the 510-token context limit), hard-splits long
  tokens and rejects empty/whitespace or >20,000-character scripts. `speed` is 0.5–2.0.
- Cancellation is checked before and after each chunk; ONNX inference itself is not
  interruptible mid-chunk, so cancelling takes effect after the current chunk.

## `framekit tts` CLI

```sh
framekit tts "Hello from Framekit" --json
framekit tts --text-file script.txt --voice bf_emma --speed 1.25 --output narration.wav
framekit tts --list-voices --json
```

- Spawns a fresh `tts-host`; component must be installed and intact (exit `2` with a Voices
  install hint otherwise). Validation errors exit `1`; `framekit hf tts` is blocked with a
  `framekit tts` hint.
- Inside a project (or with `--project <dir>`) and no `--output`, the file lands in
  `assets/voice/<slug>-<timestamp>.wav`. A sibling `.json` sidecar is written automatically when
  the output is under `<project>/assets/voice/`, or via `--metadata <file>`; JSON output includes
  `path`, `voice`, `voiceName`, `speed`, `durationSeconds`, `bytes`, `chunks`, `elapsedMs`,
  `metadataPath`.
- `--voice default` (or omitted voice) resolves project → app → `af_heart`; `--speed` defaults to
  the saved `ttsSpeed` setting.
- The CLI synthesizes only; it never edits `index.html`. Agents insert a root-level clip using
  the snippet in `framekit/core` (or ask users to use the workspace dialog).

## Voices screen and workspace dialog

- **Voices** (`apps/desktop/src/views/voices.rs`): install hero with size/facts, installing
  progress + cancel, repair card (reason, Repair, Remove, Verify), installed status card (Verify
  files, Remove…), searchable voice library grouped by language (recommended first, badges for
  Recommended/Default, ▶ preview per voice), and the composer (selected voice + Set as default,
  speed presets 0.75–1.5× and 0.5–2.0× slider, multiline script with live character/estimated
  duration count, Generate/Cancel with per-chunk progress, result card with play/pause,
  elapsed/duration, voice/speed/size/chunks, Dismiss, project picker, start seconds and
  **Insert into project**).
- **Workspace voiceover dialog** (`workspace-voiceover`, or `ActiveDialog::Voiceover`): uses the
  same composer targeting the open project at the current playhead. If Kokoro is not installed it
  explains the install and offers **Open Voices**. A template's `voiceover_script` prefills an
  empty composer.
- Preview and generated-result audio play through Rune's native `Player::audio`; playback state
  is polled with the UI.

## Insertion (`crates/framekit-core/src/voiceover.rs`)

`voices_insert` validates the start time (finite, ≥ 0), calls
`save_project_voiceover(project_dir, wav, draft)` and refreshes projects/workspace:

1. Validates text, voice, speed 0.5–2.0, start and canonical WAV (24 kHz mono PCM16 via
   `parse_wav`), plus end ≤ 600 s.
2. Copies the WAV atomically to `assets/voice/<slug>-<shortid>.wav` and writes a sibling
   `.json` (`VoiceoverRecord`: id, clipId, file, text, voice, speed, durationSeconds,
   startSeconds, sampleRate, channels, bitsPerSample, bytes, createdAt, source).
3. Patches `index.html` before the closing tag of the `data-composition-id` root with

   ```html
   <audio id="voice-<shortid>" class="clip" src="assets/voice/…wav" data-start="1.5" data-duration="2" data-track-index="3" data-volume="1"></audio>
   ```

   using `insert_audio_clip` (quote-aware scanner, preserved indentation and surrounding bytes,
   unique id check, escaped attributes). The clip is a direct child of the root element.
4. Track lane: an existing voice-only audio lane if the new clip does not overlap its clips;
   otherwise the lowest lane not used by any clip; otherwise one past the highest index.
5. If the clip ends after the current duration, root `data-duration` and project metadata
   duration (rounded up to 0.01 s) are extended — audio is never cut.
6. Any failure leaves `index.html`, metadata and `assets/voice/` as they were.

The project watcher reload/markers refresh the workspace timeline; audio clips immediately get
waveform requests through `media-host`.

## Agent integration

`framekit_core::agent_context` detects the component on every context build:

- Not installed: `TTS: Not installed (not installed). Do not promise voiceovers; tell the user to
  install Kokoro in Voices.` (repair state includes the reason)
- Installed: `TTS: installed · Kokoro-82M q8 (ONNX, CPU) · default voice af_heart (Heart) · 28
  English voices` plus the `framekit tts` command and root `<audio>` instructions, and never
  `npx hyperframes tts`/`framekit hf tts`.
- Change notes: `TTS: not installed → af_heart`, `TTS default voice: … → …` (also sent when the
  app or project default voice changes).
- `apps/desktop/resources/skills/framekit/core/SKILL.md` documents `framekit tts`, the voices
  command and the root `<audio>` insertion snippet. The vendored HyperFrames `media-use` skill is
  patched (`framekit-tts-override-v1` in `scripts/hyperframes-skills.lock.json`) so TTS references
  point to `framekit tts`, Python `kokoro-onnx` install instructions are removed, and the
  media-use + TTS reference docs carry the Framekit local-TTS note.

## Settings and setup

- `AppSettings` schema v4 adds `defaultVoice` (`af_heart`) and `ttsSpeed` (1.0, 0.5–2.0).
  Invalid persisted values normalize to defaults.
- `SetupStatus.voice` reflects installed/repair state; Home's setup strip and onboarding's
  checklist show real state and an **Open Voices** action.
- Settings shows a **Voice** card (status, default voice, Manage voices) alongside the engine,
  Agents and Components cards.

## Tests

- `crates/framekit-core/src/tts.rs`, `tests/tts_test.rs` — catalog/manifest parity (28 voices +
  4 model files), multi-file component install/verify/repair/remove/guards, settings v3→v4,
  project default voice, WAV/HTML insertion, voiceover save/lanes/rollback, context before/after
  install and default voice changes, setup states.
- `services/runtime/test/tts-host.test.ts` — chunking/WAV units, status/repair/error validation,
  fake-engine synthesis/progress/cancel/lane, preview cache, real offline Kokoro synthesis with
  network blocked.
- `services/runtime/test/tts-cli.test.ts` — `--list-voices`, validation, missing component exit
  2, fake-host synthesis/metadata (`assets/voice`), settings/project voice resolution, cancel,
  `framekit hf tts` block, real cached-model CLI synthesis.
- `apps/desktop/src/phase6_tests.rs` — Voices screen states/actions, voiceover insert into a
  workspace project, dialog prefill/Escape/unavailable, and a real `tts-host` roundtrip
  (generate → preview cache → insert) when the cached model is available.

## Voiceover clip editing (Phase 7)

Existing voiceover clips can be selected on the timeline and adjusted with the shared audio clip
inspector: mute toggle, volume, trim in/out (+/-0.1 s, backed by `data-media-start` and
`data-duration`), duplicate and remove. Replace is offered only for music clips; voice clips
show the Voice badge. Voiceover assets remain listed in the Music & audio dialog
(`music-voices`) with preview, reveal and add-at-playhead actions, and `.framekit/audio.json`
only tracks music files while `.wav`/`.json` sidecars under `assets/voice/` remain authoritative.
