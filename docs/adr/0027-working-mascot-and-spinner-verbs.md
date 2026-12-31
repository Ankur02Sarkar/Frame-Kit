# ADR 0027 — Working mascot and rotating spinner verbs

- **Status:** Accepted (fix pass 8c, 2026-12-31)

## Context

The dock's working indicator was a static accent dot plus “Agent is working…”. Agent turns can
run for minutes, so the product wants Claude-style rotating spinner verbs with an animated Scout
mascot in front of them while the agent works.

## Decisions

1. **Mascot assets are sliced once and embedded.** The two 1080×1080 WebP sheets from
   page-mascot (`design/mascot/scout-directions.webp`, `scout-reactions.webp`) are cut by
   `scripts/slice-mascot.mjs` into 18 aligned 128 px PNG cells under
   `apps/desktop/resources/mascot/`. One shared crop rectangle (computed from the union alpha
   bounds across all cells) is applied to every 360 px cell so the head never jitters between
   frames; downscaling is box-filtered premultiplied alpha, and the script encodes PNGs with
   `node:zlib` (only `sips` decodes the source WebP). The desktop embeds the PNGs with
   `include_bytes!` and preloads all 18 cells once at `AppState::bootstrap` via
   `ImageCache::load` + `wait()` (`MascotImages`). page-mascot is MIT © Kamran Ahmed and is
   recorded in `packaging/licenses.json` (`mascot`) and the generated third-party notices.
2. **Spinner verbs.** `agent_mascot::VERBS` holds all 179 alphabetical verbs from the Claude Code
   spinner list (including accented and hyphenated entries verbatim). The label is
   `<Verb>…` (or `Stopping…` while cancelling); the verb index advances every 2.8 s from the UI
   clock (`floor(clock / interval) % VERBS.len()`), so it is deterministic and never timer-driven.
3. **Clock-driven Scout performance.** `sample_working(clock, stopping, reduce_motion)` is a
   pure function returning a quantized `WorkingSample` (cell index, verb index, tenths of a point
   for dx/dy, percent scale for sx/sy). Normal motion runs a 1.2 s hop cycle: 42% of the cycle is
   airborne (5.5 pt arc with stretch/narrow and a small ±1.2 pt sway), then the grounded window
   squashes and recovers while showing the next compass direction (8 look cells sweep once per
   eight hops). Each hop’s airborne beat shows a reaction face cycling sparkle → star → laugh →
   heart. `Stopping…` freezes on the calm center cell with identity transform. Rendering applies
   `[sx, 0, 0, sy, dx, dy]` to a 46 pt mascot inside a fixed 60 pt clipped viewport in a fixed
   `dock-working` row in front of the verb text (`dock-working-mascot`, `dock-working-verb`).
4. **Polling and visibility.** `state::poll` calls `AppState::poll_working_animation`, which
   samples only the visible active dock (top-level `agent_ui.dock`, `Screen::Project`, dock not
   collapsed, running or stopping). Hidden docks, Home/other screens, and background tabs keep
   their own packed docks and never animate. The poll returns `true` only when the quantized sample
   (or clearing a stale sample) differs, so idle frames do not churn renders; the existing fast
   wake cadence while a dock runs drives the 30 fps updates.
5. **Reduce Motion.** `views::view` forwards `Cx::system_reduced_motion()` into
   `agent_mascot::note_system_reduced_motion`, which both the view and `poll` read. Under Reduce
   Motion the mascot stays on the calm center frame with no transform and verbs swap every 5.6 s
   instead of 2.8 s.
6. **Deterministic scenes.** `AppState::working_clock_override` pins the animation clock for
   headless fixtures (`WORKING_SCENE_CLOCK = 14.65`, showing “Beaming…” mid-hop with the laugh
   reaction). Scenes `dock-working` (360 px dock) and `dock-working-narrow` (300 px dock) are
   snapshotted dark/light at 1440×900 and 1120×720.

## Consequences

- The working indicator is lively without adding timers or background threads: animation state
  is derived from the UI clock and the 18-image atlas is decoded once per app state.
- Reduce Motion keeps the row informative (slower verb text) without motion.
- The asset pipeline is reproducible (`node scripts/slice-mascot.mjs`) and licensed in the
  existing notices manifest.
