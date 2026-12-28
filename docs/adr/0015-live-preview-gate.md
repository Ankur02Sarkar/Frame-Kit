# ADR 0015 — Live scrub preview: benchmark gate, CDP engine and opt-in Rune stage

- Status: Accepted; Phase 8b shipped after benchmark gate passed
- Date: 2026-12-24
- Gate artifact: [`docs/live-preview-gate.json`](../live-preview-gate.json) (re-run with `bun run live:bench`)

## Context

Phase 8a shipped selection context, direct timeline edits and undo/redo history with the Phase 2
rendered-draft preview as the only stage path. Rune has no webview, so live scrubbing needs a
managed headless Chrome driven over CDP from `media-host`, with frames displayed as native Rune
images. Before building that path the plan gated it on measured latency, fidelity, CPU/RSS and
offline behavior on deterministic fixtures.

## Gate benchmark

`scripts/bench-live-preview.mjs` → `services/runtime/src/live/bench.ts` launches
`LivePreviewSession` per fixture, seeks a spread of times twice (first two warm-up seeks excluded
from latency stats), captures JPEG frames (quality 82), samples Chrome CPU/RSS via `ps`, and
compares frames against `hyperframes snapshot --no-browser-gpu` references with FFmpeg PSNR/SSIM.

Thresholds (`gate.thresholds` in the artifact):

| Metric             | Threshold                 | Result (macOS x64, Chrome headless shell 158.0.8127.107) |
| ------------------ | ------------------------- | -------------------------------------------------------- |
| Median seek→frame  | < 150 ms                  | **46.6 ms**                                              |
| p95 seek→frame     | < 350 ms                  | **75.7 ms**                                              |
| Average PSNR       | ≥ 25 dB (fixture ≥ 21 dB) | **31.84 dB**                                             |
| Average SSIM       | ≥ 0.93 (fixture ≥ 0.92)   | **0.9787**                                               |
| Average Chrome CPU | ≤ 150%                    | 8.9–15% per fixture                                      |
| Peak Chrome RSS    | ≤ 900 MB                  | ~51 MB per fixture                                       |

Fixtures:

- `render` (640×360, GSAP title/accent; median 42.7 ms, p95 48.7 ms, PSNR 26.77 dB, SSIM 0.9771).
  The lower PSNR is from the fixture's bare `sans-serif` system font; the live frame and reference
  are visually identical (see `docs/snapshots/phase-8b/live-stage-*`).
- `tracks` (1920×1080 captured at 960×540; median 45.5 ms, p95 60.5 ms; no fidelity score because
  the parser fixture is invalid as a render baseline — `hyperframes snapshot` renders it blank —
  but it proves the injected HyperFrames runtime hydrates the nested `data-composition-src`
  composition).
- `launch-promo` (bundled template, local Outfit/Plex fonts, 21 animated elements; median
  57.7 ms, p95 77.8 ms, PSNR 36.9 dB, SSIM 0.9803).

**Gate passed → implementation approved and shipped.** If a future change regresses the gate,
the rendered-draft preview remains the fallback and live preview can be turned off in Settings.

## Decisions

1. **Runtime injection makes live frames match renders.** The sidecar serves the project's
   `index.html` over a loopback-only HTTP server with a random path token and injects
   `hyperframe.runtime.iife.js` from the pinned `hyperframes` package plus
   `html,body,*{text-rendering:geometricPrecision}`. The runtime hydrates nested compositions and
   exposes `window.__player.renderSeek(t)`; seeking awaits it, one animation frame and
   `document.fonts.ready` only while fonts are still loading, then captures (one frame instead of
   two cut median seek→frame from 65 ms to 47 ms with identical PSNR/SSIM). Chrome is launched with the same deterministic flags
   HyperFrames uses for SwiftShader capture (`--disable-gpu`, swiftshader angle,
   `--font-render-hinting=none`, `--disable-lcd-text`, `--force-color-profile=srgb`,
   `--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1`) so external requests cannot leave
   the machine. Audio is muted.
2. **JPEG frames are the default.** PNG at 960×540 on the animated `launch-promo` template took
   188 ms median (PNG encode); JPEG quality 82 gives 43–58 ms with SSIM 0.98 and PSNR ≥26 dB. The
   capture format/quality are options on `LivePreviewSession` and `live.open`.
3. **`media-host` protocol:** `live.open {projectDir,width,height,compositionWidth,
   compositionHeight,fps,duration}` → `{sessionId,width,height,duration,timelineKeys,
   runtimeInjected,playerMode,readyMs,subcompositions}`; `live.seek {time}` →
   `{framePath,time,presentedTime,duration,width,height,bytes,captureMs,seq}` (frames written
   under `<dataDir>/runtime/live-preview/<sessionId>/frame-<seq>.jpg`, keeping 4); `live.close`.
   Live operations are serialized in a queue inside MediaHost; opening a new session closes the
   previous Chrome/server/user-data directory. Errors map missing Chrome to `ComponentMissing`,
   bad folders to `InvalidProject`, and other failures to `RenderFailed`.
4. **Desktop stage integration (opt-in setting, default off).** Schema v5 adds
   `livePreview` (off by default so existing projects keep the Phase 2 path until opted in).
   Timeline toolbar `Live` chip, Settings → About and `Settings → live scrub preview` toggle.
   When on and the engine is installed: workspace entry sends `live.open` with the project
   resolution scaled to max edge 960 (16:9 → 960×540); the stage renders the decoded frame via
   Rune `ImageCache` + `pixels_fit` with a top “Live preview · muted audio” strip showing time and
   estimated live fps against the project fps (`~13/30 fps`), plus an info button
   (`live-stage-info`) toggling a banner (`live-stage-info-banner`) that explains the frame-limited
   capture and that frames hold between updates instead of blinking. Captured frames are staged in
   `LivePreviewUi.pending_frame` (`warm()`ed for background upload) and promoted to `frame` only
   after Rune's off-thread decode reports the image ready; an undecoded image paints nothing, so
   replacing the displayed frame immediately caused black flashes between live frames. A staged
   frame keeps the fast live poll active and is cleared on toggle, fallback, reload and media-host
   exit; repeated decode failures fall back to the rendered preview. Closing/leaving/panels use the
   rendered preview as before.
5. **Playback, scrubbing and coalescing.** While live is active the transport drives `ws.time`
   with its own clock (speed-aware, loop-aware, pauses at end), requests frames on every poll
   tick, and coalesces to at most one in-flight `live.seek` (latest requested time queued). Scrub
   drag (`seek_fast_preview`), exact seek, frame stepping, shortcuts, speed and loop all use the
   same seek path; native `Player` pauses while live is active and stays ready as fallback.
   Drawing is muted in live mode; volume/mute still feed the rendered player.
6. **Fallback and refresh.** Any live open/seek failure, media-host exit, missing engine, or a
   20 s open timeout transitions `LivePreviewUi` to `Fallback`: clears the frame, pauses live
   playback, sends `live.close`, pushes one info toast and shows a warning banner on the rendered
   preview with a **Retry live** button. Project modifications (`handle_project_changed_paths`)
   reopen the live session (deferred if one is already opening) while rendered preview/lint
   behaviour is unchanged.
7. **Security / offline:** page is served only on `127.0.0.1` with a 24-hex path token, host
   header check, path traversal guard and no directory listing; frames are written only under
   the app data live dir and cleaned on close; Chrome user data is a temp dir removed on close;
   runtime script and assets are local; no network is reachable.
8. **Not included:** synced audio during live playback (clear “muted audio” badge; rendered
   preview plays audio), GPU-accelerated capture, cross-composition seek beyond the HyperFrames
   runtime, or replacing the draft render. Live preview is a scrub/play enhancement, not the
   export source.

## Test coverage

- `services/runtime/test/live-preview.test.ts`: typed missing-Chrome/invalid-project errors;
  render fixture open/seek distinct frames/cleanup; nested `tracks` runtime hydration; media-host
  JSON-RPC `live.open`/`live.seek`/`live.close` + error codes (Chrome-dependent cases skip when
  unavailable).
- `apps/desktop/src/phase8b_tests.rs` (`p8b_*`, 8 tests): schema v6 persistence + Settings key;
  live open params, seek coalescing, staged-frame decode state; blank-frame prevention, stale
  pending cleanup and decode-failure fallback; live playback clock/seek/step/loop end and
  toggle-off/on; fps badge + info banner toggle; fallback banner + rendered preview + Retry
  reopen; all five live scenes and docked compact keys.
- Reviewed snapshots `docs/snapshots/phase-8b/` (4 scenes) and `docs/snapshots/ui-fixes/`
  (`live-stage`, `live-info`) × dark/light × 1440×900/1120×720, 0 `--chrome` overlaps.
- Manual gate artifact `docs/live-preview-gate.json` via `bun run live:bench`.
