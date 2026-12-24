# Music and audio

Phase 7 adds a project music library, bundled CC0 loops, voiceover asset reuse, root `<audio>`
clip editing and a timeline audio inspector. Everything is local and offline.

## Supported files and library

- Import formats: `mp3`, `m4a`, `aac`, `wav`, `flac`, `ogg`; max **50 MB** per file. Files are
  copied into `<project>/assets/music/<sanitized-stem>.<ext>` (`-2`, `-3`… on name collisions;
  identical SHA-256 content reuses the existing entry).
- WAV imports are validated and measured by the core crate (`voiceover::parse_wav`) and work
  offline without the video engine. Compressed formats need FFmpeg/FFprobe installed in
  **Settings → Components** to validate, probe duration/format and draw waveforms; importing a
  compressed file without the engine reports an actionable error.
- Library metadata is stored atomically at `<project>/.framekit/audio.json` (schema v1):
  `id, file, title, originalName, bytes, sha256, format, durationSeconds, sampleRate, channels,
  bitRate, codecName, formatName, origin (imported|bundled|agent), license, source, createdAt`.
  Files placed directly in `assets/music/` by an agent are discovered on load with origin
  `agent` and probed when the engine is available.
- Two original CC0 loops ship in `apps/desktop/resources/music/` (`music.json` manifest):
  **Ember Pulse** (8 s, 120 bpm pulse) and **Paper Horizon** (10 s, plucked arpeggio), synthesized
  deterministically by `node scripts/generate-audio-samples.mjs`. Bundled tracks are copied into
  `assets/music/` when added, retaining license/source metadata.
- Music files referenced by a root timeline clip cannot be removed (remove the clip first).
  Unreferenced files are deleted from disk and the library after confirmation.

## Root `<audio>` clip rules

All clips are direct children of the element with `data-composition-id` (no nesting inside
sub-compositions or animated wrappers). Example:

```html
<audio id="music-1a2b3c4d" class="clip" data-name="Launch Theme" src="assets/music/launch-theme.mp3" data-start="1.5" data-duration="2.25" data-media-start="0.5" data-track-index="2" data-volume="0.6"></audio>
```

- `id` unique (`music-…`, `voice-…`); `src` project-relative; `data-name` optional label.
- `data-start` timeline position, `data-duration` clip length (≥ 0.1 s), `data-media-start`
  source trim offset (trim-in advances both `data-start` and `data-media-start`; trim-out changes
  `data-duration`), `data-volume` 0–1, `muted` boolean attribute for mute without losing volume.
- Lanes (`data-track-index`): music clips reuse a non-overlapping music-only lane, otherwise take
  the lowest unused lane, else one past the highest; voice clips never share a music lane when a
  free lane exists. Clips that do not overlap may share a lane.
- Adding a clip that ends after the root `data-duration` extends root duration and project
  metadata duration (rounded up to 0.01 s, max 600 s). Removing an audio clip does not shrink
  project duration.
- All edits are minimal attribute rewrites on the existing opening tag, preserving surrounding
  bytes, attribute order, quote style, comments and unrelated markup.

## Editing transactions and conflicts

`crates/framekit-core/src/audio_clip.rs` owns quote-aware HTML scanning, the root `<audio>`
locator, attribute tokenizer, `insert_audio_clip`, `update_audio_clip_element`,
`remove_audio_clip_element`, `duplicate_audio_clip_element`, `choose_audio_track_index` and shared
seconds formatting. `crates/framekit-core/src/audio.rs` owns the library and project-level
operations (`add_audio_clip_to_project`, `update_project_audio_clip`,
`remove_project_audio_clip`, `duplicate_project_audio_clip`, `replace_music_clip_source`,
`commit_if_unchanged`).

Every project edit re-reads `index.html` and `.framekit/project.json` fresh, patches the parsed
clip, validates values (finite/bounds/duration/media length/lane), checks the current file
SHA-256 against the version read, and commits atomically only if unchanged. If another process
changed `index.html` first the edit returns `CoreError::Conflict` and writes nothing; the desktop
shows a toast, reloads the timeline from disk, and surfaces the message inline. External agent
edits made before an edit are preserved because edits are applied over freshly read HTML.

Validation rejects: volume outside 0–1 or non-finite, duration < 0.1 s, negative start or trim
offset, clips past 600 s or past the known media duration (when probed/known), missing/nested
clips, duplicate ids and invalid `src`. Writes validate structurally before atomic commit; the
workspace then refreshes lint/Project issues, stale preview and auto-preview as with any project
change (HyperFrames lint is not a blocking pre-write round-trip to avoid racing concurrent agent
edits; shared golden outputs are linted 0/0).

## Desktop UI

- Timeline toolbar: **+ Music** opens the multi-file picker (`wav, mp3, m4a, aac, flac, ogg`),
  imports every file and adds the first at the playhead; the volume icon opens **Music & audio**.
- **Music & audio** dialog (key `music-dialog`): project music list with origin badge, format ·
  duration · size · codec, preview play/pause (native Rune audio `Player`), **Add at playhead**,
  reveal and remove (protected when in the timeline); bundled CC0 loops; voiceover asset section
  (`assets/voice` sidecars) with preview, reveal and add as Voice clip; engine banner + **Open
  Settings** when the video engine is missing; import/probe errors inline with retry.
- Audio clip inspector (key `audio-inspector`, shown in the timeline dock when an audio clip is
  selected): Music/Voice badge, label, clip mute toggle, volume slider (drag updates a draft
  visual; release commits one write; keyboard steps commit), volume percent, trim-in/out values
  with ±0.1 s steppers, source-duration hint, **Duplicate**, **Replace…** (music only) and
  **Remove**, plus inline validation errors and waveform retry.
- Waveforms come from `media-host` `audio.waveform` (256 bins, cached under
  `.framekit/cache/waveforms/`). The clip bar slices the bins to the clip's trimmed source range
  using the waveform's returned duration; muted clips dim and show a mute glyph; waveform errors
  offer Retry.
- Drag-and-drop file import is not available because the pinned Rune version exposes no
  file-drop API; import uses the native multi-file dialog.

## `framekit audio add`

```
framekit audio add --file <path> [--name <label>] [--start <s>] [--duration <s>]
                   [--volume 0-1] [--json] [--project <dir>]
```

Imports the file (reusing identical existing library content), probes it with the managed
FFprobe, inserts a root `<audio class="clip">` clip at `--start` (default 0) with full media
duration unless `--duration` is given, `--volume` (default 1), `data-name` from `--name` or the
library title, chooses a music lane, extends root/project duration if needed, and prints JSON
`{ ok, clipId, file, title, start, duration, trackIndex, volume, metadataPath, extendedDuration,
projectDir }`. Exit codes: 0 ok, 1 validation/conflict, 2 missing FFprobe/video engine with an
install hint. It never modifies existing clips.

## Agent context and skill

`agent_context` adds an `audio` snapshot section (music/voiceover files with kind, origin,
duration and root clip summaries: id, start, duration, sourceIn/trim, volume, muted, lane) and
renders an `Audio files` block only when audio exists:

> do not remove, overwrite, retime, mute or re-volume the user's music or voiceovers unless
> asked; add local music only from the project or `framekit audio add`

Change notes report `Audio added/removed/file updated` and `Audio clip added/removed/updated`
(start, duration, trim in, volume, mute, lane). `framekit/core` documents `framekit audio add`,
root `<audio>` rules, trim/mute attributes and the no-touch policy.

## Tests

- Core `tests/audio_test.rs`: shared HTML goldens, import/dedupe/sanitize/limits/errors, library
  scan/probe/remove protection, add/update/mute/trim/duplicate/replace/remove roundtrips with
  HyperFrames lint, lane selection, duration extension, conflict/stale-hash refusal, formatting
  preservation, context block/diff lines.
- Runtime `test/audio.test.ts` + `media-host.test.ts`: TS/Rust golden parity, music lane choice,
  normalized ffprobe metadata and missing-binary errors, waveform cache + corrupt cache recompute,
  `framekit audio add` end-to-end with lint and validation/missing-engine exits, real preview
  render containing an audio stream (`audio.probe` `hasAudio: true`), and agent-context audio
  parsing/change lines.
- Desktop `phase7_tests.rs` (`p7_*`): library dialog states/engine action, import/add/protected
  removal/remove/preview/bundled loop, inspector volume/mute/trim/duplicate/replace/remove with
  external-edit preservation, project duration extension, probe error/retry and voice section,
  agent context + core skill policy, and 1120×720 scene fit.
- Reviewed snapshots in `docs/snapshots/phase-7/`.
