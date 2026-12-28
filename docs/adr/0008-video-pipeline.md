# ADR 0008 — Video pipeline: managed components, media-host, native player and timeline

- **Status:** Accepted (Phase 2, 2026-12-23)

## Context

Phase 2 turns the Rune shell into a usable video workspace without any agent involved: install
the rendering engine, preview a HyperFrames project, play it natively with full transport
controls, browse a frame-strip timeline and export MP4s. ADR 0002 chose a Node `media-host`
sidecar wrapping the pinned `hyperframes@0.10.63` CLI because Rune has no webview; ADR 0007
verified `rune::Player` and `Thumbnails` work headlessly on macOS.

## Decisions

1. **Managed components have one pinned manifest.** `crates/framekit-core/resources/components.json`
   declares `chromium` (`chrome-headless-shell` `158.0.8127.107`, the build HyperFrames 0.10.63
   pins) and `ffmpeg` (`6.1.1` static `ffmpeg` + `ffprobe` binaries from
   `eugeneware/ffmpeg-static` release `b6.1.1`) with per-target URL, size and SHA-256. The
   downloader allows HTTPS only, restricts redirects to manifest hosts, supports Range resume,
   checks free disk space, verifies SHA-256 before extraction, rejects zip-slip/symlink entries,
   stages into a temp folder, writes `.framekit-component.json` with executable hashes and swaps
   atomically. Components install under `<dataDir>/runtime/components/<id>/<version>/` and are
   installed, verified, repaired or removed from Settings, onboarding or the workspace CTA.
2. **One global render queue in `framekit-core::render_queue`.** Previews coalesce per project;
   a newer edit cancels an in-flight preview and becomes the single pending preview; exports
   preempt previews, queue behind each other and never overwrite files. The desktop supervisor
   (`apps/desktop/src/media.rs`) owns the Node process and maps queue tags to render jobs.
3. **`media-host` is a single stdio JSON-RPC sidecar** (`services/runtime/src/media-host.ts`)
   with `initialize`, `project.lint`, `preview.render`, `export.render`, `render.cancel`,
   `look`, `audio.probe` and `audio.waveform`. Rust passes managed component paths, a private
   HyperFrames cache dir (`<dataDir>/runtime/hyperframes-cache`) and an extract cache
   (`<dataDir>/runtime/frames-cache`) via `HYPERFRAMES_BROWSER_PATH`, `HYPERFRAMES_FFMPEG_PATH`,
   `HYPERFRAMES_FFPROBE_PATH`, `HYPERFRAMES_CACHE_DIR` and `HYPERFRAMES_EXTRACT_CACHE_DIR`.
   Renders run to temp paths; stdout progress markers (`@hf-progress {code,pct,done,total}`)
   become `render.progress` notifications. Cancellation kills the process group and removes
   temp files. Exports are renamed into their final path only after the CLI succeeds; the
   desktop passes an absolute path inside the user's export folder (ADR 0022).
4. **Previews are draft renders with content-addressed cache keys.** `framekit-core::preview`
   hashes `index.html`, all project inputs (path/size/mtime, excluding `preview/`, `renders/`,
   `.framekit/`, `.hyperframes/`, `node_modules/`, `.git/`, `.turbo/`), fps/quality and tool
   versions. Success installs an immutable `preview/cache/<key>.mp4` copy, atomically swaps
   `preview/preview.mp4`, and records `.framekit/cache/preview.json`. The player loads the
   versioned file so an in-flight decode never reads a partially replaced file. A project
   watcher (`notify`, debounced by `previewDebounceMs`, default 800 ms, ignoring generated
   folders) invalidates the key, marks the old preview stale, and auto-renders when
   `autoPreview` is on.
5. **Timeline parsing lives in Rust** (`framekit-core::timeline`) using `scraper`: root
   `data-composition-id`/`data-width`/`data-height`/`data-fps`/`data-duration`; timed clip
   elements (`data-start`/`data-at`/`at`, `data-duration`, `data-end`,
   `data-track-index`, `data-media-start`, `data-volume`, `data-composition-src`) including
   legacy `<section>` wrappers with `hidden`/`muted`/`locked`. Numeric and simple reference
   expressions (`el-1`, `intro + 2`) resolve iteratively; unresolved expressions become
   warnings and the preview path stays available. Structural errors return typed errors and
   the workspace shows a non-blocking warning.
6. **Native player + custom read-only timeline dock.** `WorkspaceState` owns a
   `rune::Player::file` loaded from the versioned preview, retained across refreshes with
   previous time and play/pause state restored. Transport: play/pause, jump start/end, step
   ±1 frame, speed (1×/1.5×/2×/0.5×), volume slider + mute, loop, fit (Fit/Fill/Stretch),
   fullscreen, mono timecode/fps; shortcuts Space/K, ←/→ (Shift = 1 s), Home/End, M, L via
   `AppSpec::on_key`. The timeline dock (240 px default, 180–340 resizable, collapsible) is a
   custom renderer rather than `rune_kit::timeline::Timeline`, which is built around
   clip move/trim transactions that Phase 2 does not expose; zoom/scroll/time mapping is
   simple window math in `WorkspaceState` and will be reconsidered for Phase 8 editing.
   Scrubbing uses `seek_fast` while dragging and exact `seek` on release. The frame strip uses
   `rune::Thumbnails` (`Exact`, visible-window timestamps, density from zoom, cached per
   preview key + window signature). Audio clips get waveforms from `media-host`
   `audio.waveform` (ffmpeg s16le mono decode → peak bins, cached at
   `.framekit/cache/waveforms/<sha256>-<bins>.json`). Clip selection shows a details readout
   (no editing in Phase 2).
7. **Exports** write timestamped unique files to the user's chosen export folder (schema-v7
   `exportDir`, platform default `~/Movies/Framekit` or `~/Videos/Framekit`), append a
   schema-v2 record (`filename`, absolute `outputDir`/`outputPath`, `createdAt`, `sizeBytes`,
   `durationSeconds`, `width`, `height`, `fps`, `quality`, `sha256`) to
   `.framekit/renders.json` atomically, and surface progress/cancel/reveal/history in the
   export dialog (ADR 0022). Default quality is `looks`, default fps the project fps;
   `lastExportQuality` persists.
8. **Settings schema v2** adds `previewDebounceMs` (default 800), `lastExportQuality`,
   `timelineHeight` and `timelineCollapsed`; v1 files load with defaults. `autoPreview` is now
   functional.

## Verification

- `crates/framekit-core`: timeline parser fixture (4 tracks, flags, expression warning,
  typed errors), component downloader against a local fixture HTTP server (progress, SHA-256
  mismatch cleanup, cancel, Range/Range-less resume, disk space, zip-slip, redirect host,
  repair/remove), bundled manifest validation, watcher debounce/ignore, render queue
  coalesce/cancel/priority, preview cache keys and atomic install, export history and unique
  targets, bridge framing. Opt-in ignored real-install test downloaded and ran both bundled
  components (`chromium` 219,947,764 bytes installed; `ffmpeg` 157,642,584 bytes installed) and
  removed them cleanly.
- `services/runtime`: media-host JSON-RPC/lint/audio probe/waveform cache, real draft render +
  `look` snapshot + export against `test-fixtures/projects/render` with ffprobe assertions,
  fake-CLI progress/cancel/structured error tests. Runtime tests run with
  `--test-concurrency=1` because HyperFrames enforces a user-wide render lock and both the
  Phase 0 spike and media-host tests perform real renders.
- `apps/desktop`: `T2-*` headless tests cover player controls (play/pause, ±1 frame, jump,
  speed, mute/volume, loop, fit, end behavior, timecode), keyboard shortcuts, timeline scrub
  (`seek_fast` while dragging → exact `seek` + playhead/clip readout/zoom), missing-engine UX
  and onboarding controls, settings component/auto-preview controls, export dialog states,
  workspace state scenes at 1440×900 and 1120×720, and an opt-in real roundtrip that runs the
  desktop media supervisor + media-host against the fixture project and verifies the installed
  preview and export/history record. Reference snapshots are in `docs/snapshots/phase-2/`
  (`--chrome`: 0 overlapping elements).

## Consequences

- Chrome's pinned build must be bumped in `components.json` whenever `hyperframes` is
  upgraded (it pins `chrome-headless-shell@158.0.8127.107`). FFmpeg 6.1.1 static binaries are
  used rather than HyperFrames' "tested" 8.0.1; HyperFrames accepts them (as it does system
  9.x) — Phase 9 must ship the matching GPL notices/sources for FFmpeg.
- Preview latency is bounded by a draft render (~3 s warm for the 1-second fixture, longer for
  real compositions); live Chrome scrubbing remains the gated Phase 8b enhancement.
- The media-host is spawned on demand from `services/runtime/src/media-host.ts` in
  development (`FRAMEKIT_NODE` overrides the Node binary, `FRAMEKIT_MEDIA_HOST_ENTRY` the
  entry); Phase 9 packages the built runtime and Node per platform.
