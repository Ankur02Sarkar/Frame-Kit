# Live scrub preview (Phase 8b)

Live preview shows the composition immediately while you scrub, step or play in the workspace
stage. It drives the project in Framekit's managed headless Chrome over CDP, returning JPEG
frames to `media-host` and displaying them as native Rune images. It is **muted** and is an
enhancement on top of the Phase 2 rendered-draft preview — export and audio playback always use
the rendered MP4.

## Enabling

- **Timeline toolbar → `Live`** chip, or **Settings → About → Live scrub preview**.
- The setting is persisted as `livePreview` in `settings.json` (schema v5). It is off by default
  for existing installs and turns on after a click.
- Requires the video engine (managed Chrome headless shell + FFmpeg). Without it the stage still
  shows the Set up engine card.

## What happens when it is on

1. Opening a project starts a live session (`live.open`) with the project folder, native
   composition size (1920×1080 / 1080×1920 / 1080×1080 / 1080×1350) and a capture size scaled to
   max edge 960 (e.g. 960×540). A loopback-only static server (random token) serves the project
   with HyperFrames' runtime + deterministic text-rendering rule injected; Chrome runs with
   network hosts blocked except loopback and audio muted.
2. The stage shows a loading card for ~0.5–4 s while Chrome starts, then the live frame and a
   top strip: `● Live preview · muted audio` · current frame time · `64 ms/frame`.
3. Scrubbing the playhead, arrow/step keys, `seek`, transport play/pause, speed and loop drive
   live seeks. At most one seek is in flight; newer scrub positions replace the queued target so
   dragging never backs up.
4. Editing project files reloads the live page; the rendered draft preview still updates in the
   background and is used for export and the Project issues flow.
5. Turning `Live` off, leaving the workspace or closing the app stops Chrome and cleans frames.

### Fallback

If Chrome is missing, the page fails to become seekable within 20 s, a seek fails or media-host
exits, Framekit automatically falls back to the rendered-draft preview path:

- a warning banner appears at the top of the stage:
  `Live preview unavailable — using rendered draft preview · <reason>` with **Retry live**;
- the toast “Live preview unavailable” is shown once;
- **Retry live** (or toggling off/on) reopens the session.

Supported compositions: HTML/CSS + paused GSAP timelines registered on
`window.__timelines`, CSS/WAAPI animations managed by the injected HyperFrames runtime, and
nested `data-composition-src` sub-compositions (runtime hydrates them). External URLs are never
fetched; network-driven assets should be localized for deterministic live and offline renders.
Audio is muted in live mode by design; switch Live off or use the rendered preview to hear
audio.

## Benchmark gate

Run on a machine with the managed Chrome and FFmpeg:

```sh
bun run live:bench
# writes docs/live-preview-gate.json
```

Optional: `-- --chrome <path> --ffmpeg <path> --out <file>`. The script measures seek→frame
median/p95 (including capture + JPEG write), SSIM/PSNR against `hyperframes snapshot`
references, Chrome CPU/RSS on `render` (GSAP), `tracks` (nested composition/latency only), and
`launch-promo` (bundled template with local fonts). Current gate result and thresholds are in
[`docs/adr/0015-live-preview-gate.md`](adr/0015-live-preview-gate.md) and
[`docs/live-preview-gate.json`](live-preview-gate.json).

## Implementation map

- `services/runtime/src/live/preview.ts`: loopback static server + path guarding, runtime
  injection, CDP client, Chrome launch/flags, ready/seek/capture/close lifecycle and frame files.
- `services/runtime/src/media-host.ts`: queued `live.open` / `live.seek` / `live.close` RPC
  methods and config (`liveDir`, runtime script resolution).
- `crates/framekit-core/src/settings.rs`: schema v5 `live_preview` (default false).
- `apps/desktop/src/workspace.rs`: `LivePreviewUi`/`LivePhase`, open/seek/fallback/playback
  clock, `poll_live`, `live_request_seek`, `toggle_live_preview`, `retry_live_preview`.
- `apps/desktop/src/views/workspace.rs`: `Live` chip, live stage/loading cards, fallback banner,
  muted-audio badge, transport and keyboard routing when live active.
- `apps/desktop/src/views/settings.rs`: Settings toggle.
- `services/runtime/src/live/bench.ts` + `scripts/bench-live-preview.mjs`: gate benchmark.

## Limits

- Live playback audio is muted; the rendered preview remains the authoritative playback/export.
- Captures are capped at 960 px on the longest edge at JPEG quality 82.
- Live preview does not write to project files or cache; only `<dataDir>/runtime/live-preview`
  holds transient frames (cleaned on session close).
- If a composition cannot expose a seekable timeline (`window.__player` or `__timelines`), it
  falls back to the rendered draft.
