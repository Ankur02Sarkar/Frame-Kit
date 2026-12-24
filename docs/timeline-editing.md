# Timeline editing, selection context and history

Phase 8a adds direct timeline editing with undo/redo and structured selection context for the
agent. Phase 8b adds the opt-in live scrub preview; see [docs/live-preview.md](live-preview.md).
The Phase 2 rendered-draft preview remains the export and audio-playback path.

## Selecting things

- Click a timeline clip to select it. The dock composer shows a `TIMELINE` context chip
  summarising the clip and the current playhead; the timeline footer shows the readout.
- Click the transport timecode (`workspace-timecode`) to pin a **timecode selection** at the
  current playhead when no clip is selected. Clicking again clears it.
- The chip ×, clicking empty timeline/keyboard `Escape` (with no dialog/menu open), or sending a
  prompt clears the selection. `Escape` also cancels an in-progress clip drag first.
- **Ask agent** (`clip-ask-agent` in the timeline footer or clip inspector) expands the agent
  dock if needed and pre-fills the composer with an editable draft mentioning the selected clip
  and its selection summary. It never auto-sends; connect a harness in **Agents** first.

## Edit controls

### Clip drag (pointer, no disk writes until release)

- Drag a clip body horizontally to move it; drag vertically past half a track row to change lane.
  Only existing lanes are targets.
- Drag the left/right edge handles (`clip-trim-start-…`, `clip-trim-end-…`, 7 px zones) to trim.
  Trim-in shifts `data-start` and `data-media-start` together for audio/video; non-media clips
  shift only `data-start`/`data-duration`. Trim-out changes `data-duration`.
- **Snap** (toolbar chip) snaps to the playhead, timeline start/end, and other clips' edges
  within 8 px, then quantises to a frame grid. Hold `Alt/Option` during a drag to bypass
  snapping. A 1 px snap guide (`timeline-snap-guide-<row>`) appears at the snapped time.
- Draft preview is drawn live as the moved/resized bar (accent while valid, danger red when
  invalid). Releasing with an invalid draft only reports the error and writes nothing.
- Minimum clip duration is 0.1 s; same-lane clips may touch at endpoints but may not overlap;
  start ≥ 0; clip end ≤ 600 s; for audio/video with known media length the trimmed source end may
  not exceed the probed media duration. Moving/trimming past the current root/project duration
  extends both (rounded up to 0.01 s, capped at 600 s); deletion never shrinks duration.
- Locked clips or clips on locked tracks cannot be dragged/trimmed; hidden clips stay selectable
  from the timeline.

### Clip inspector, flags, reorder and delete

Selecting a non-audio clip shows `clip-inspector`: kind badge, label, range, flag controls and
track controls.

- **Mute** (`clip-flag-mute`) toggles `muted`; **Hide** (`clip-flag-hide`) toggles `hidden`;
  **Lock** (`clip-flag-lock`) toggles `data-locked` (the canonical attribute; the parser also
  reads `locked`/`data-hidden`/`data-muted` for existing compositions). Inherited section flags
  are displayed and block/flag edits accordingly; unlock the track section first.
- **Track ↑/↓** (`clip-track-up`, `clip-track-down`) swaps the selected clip's track index with
  the adjacent lane (clips and `<section data-track-index>` wrappers are remapped together).
  Locked tracks cannot reorder.
- **Delete** (`clip-delete`) opens `confirm-delete-clip-dialog`; confirming removes the clip
  element (line-aware whitespace cleanup) while leaving media files in the project. Deleting a
  clip whose id is referenced by another clip's timing expression is blocked with a message.
- Audio clips show the Phase 7 `audio-inspector` (volume slider, clip mute, trim in/out ±0.1 s,
  duplicate, music-only replace, remove); every one of those actions now records history too.

### Timeline toolbar and shortcuts

- Toolbar `timeline-undo` / `timeline-redo` buttons (disabled when unavailable) and timeline
  summary are compact when the main column is narrow (below 760 px, e.g. agent dock open at
  1120×720): summary text, zoom slider, Fit and inspector range/text buttons collapse to fit
  without overflowing.
- **Edit menu** gains Undo (`mod+z`) and Redo (`mod+shift+z`). The same shortcuts work in the
  workspace when no dialog/onboarding is open. Existing Space/K, arrows, Shift+arrows, Home/End,
  M, L, J and Escape behaviour is unchanged.

## Edit safety and expression policy

`crates/framekit-core/src/timeline_edit.rs` locates clips by DOM `id` (or
`data-composition-id` when no id exists; clips with neither are read-only) and applies minimal
attribute rewrites (`set_attr`, `set_boolean`), preserving surrounding markup, comments,
attribute order and quote style. Values are normalized with `format_seconds`. `data-end`-only
clips are converted to explicit `data-start`/`data-duration` when rewritten.

- **Expression-backed timing** (`data-start="intro + 1"`, etc.) is resolved for display; editing
  a timing attribute rewrites it to a numeric value and detaches that clip/attribute from the
  expression. The edit result reports the detached expressions and the timeline shows a
  `timeline-edit-notice` banner. Edits that would leave a new unresolved expression/warning,
  fail to round-trip through the parser, or violate constraints are rejected.
- Structural validation happens against the freshly parsed timeline before writing; every
  write then re-reads `index.html`, compares the SHA-256 captured at edit/drag start
  (`commit_if_unchanged`), and writes atomically only if bytes are unchanged. A mismatch returns
  `CoreError::Conflict`: the desktop reloads timeline/meta, discards the draft, and shows a
  `Project changed` toast plus the inline/banner message. External agent edits made before the
  edit are preserved.
- After a successful commit the workspace reloads the timeline/meta/audio library, updates
  preview cache staleness, requests lint/issues and schedules auto-preview exactly like other
  project changes. If immediate lint/check fails, the existing Project issues flow reports it.
- Media lengths for audio/video clips come from `.framekit/audio.json`/voiceover WAV headers or a
  lazy `audio.probe` request (`media-probe:<src>`) when the managed engine is installed; when
  unknown, the media-length bound is skipped (not an error).

## History and undo/redo

`crates/framekit-core/src/history.rs` stores lightweight snapshots under
`<project>/.framekit/history/`:

- `index.json` (`schemaVersion: 1`, `cursor`, newest-last entries with `id`, `label`,
  `operation`, optional `clipId`, `createdAt`, `before`/`after` maps of tracked files) and
  `files/<entry>-<side>-<n>` snapshots for `index.html` and `.framekit/project.json`.
- One entry is recorded per completed operation (drag move/lane move, trim, mute/hide/lock,
  delete clip, track reorder, audio volume/mute/trim/duplicate/replace/remove/add, add music and
  voiceover clip). Failed/conflicting edits record nothing; a new edit after undo discards the
  redo branch; the stack keeps the latest 50 entries and prunes files of discarded entries.
- `undo`/`redo` verify the current files still match the expected side of the entry before
  writing (`commit_if_unchanged` semantics) and skip the volatile `updatedAt`/`lastOpenedAt`
  fields of `.framekit/project.json` when comparing, so merely reopening a project never blocks
  undo. A conflict leaves both files untouched and reports it. Undo/redo restores the edited
  clip as the selection and refreshes lint/preview.
- History is excluded from project duplication (`.framekit/history`), watcher/render cache keys,
  and is not part of the agent's context. It persists across workspace close/reopen.

## Structured agent selection context

`agent_context::ContextSelection` (`kind: "clip" | "timecode"`, optional clip id/label/kind/
track/start/duration/end/sourceIn/src/selector/hfId, plus `playheadSeconds`, `playheadFrame`,
`timecode`) replaces the plain string selection. `ContextSnapshot.selection` is this object or
null; the TypeScript `agent/context.ts` parser accepts old string payloads too. The context
block renders:

```
Timeline selection: clip title "Title" (element, track 1, 0–2 s, file assets/title.png, selector #title, data-hf-id hero-title); playhead 00:00.50 (0.5 s, frame 12)
```

or `timecode playhead 00:01.25 (1.25 s, frame 30)` / `none`. Selection changes produce
`Timeline selection: … → …` change-note lines; fingerprints update so notes are sent only on
changes. The prompt captures the selection when send is accepted (`PendingPrompt.selection`), uses
it to build that prompt's context, and clears the UI selection after the prompt is sent
successfully so it does not leak into later turns. Shifted/unresolved clips that the parser
skips are not selectable.

## Tests and snapshots

- Core `tests/timeline_edit_test.rs` (`T8-direct-edit-html`, `T8-invalid-edit-guard`, history
  undo/redo/conflict/persistence/duplicate exclusion, selection context block/diff/cleanup) plus
  unit tests in `timeline_edit.rs`/`history.rs`; edited markup is lint-checked with HyperFrames.
- Runtime `test/timeline-context.test.ts` (structured clip/timecode/legacy selection parsing,
  block rendering, change lines).
- Desktop `src/phase8_tests.rs` (`p8_*`): selection chip/Ask agent/timecode/Escape/prompt
  context-and-clear, pointer drag move/trim/snap/undo/redo buttons and shortcut keys, invalid
  drag/overlap/conflict/expression detach, flags/lock/delete/track reorder/history persistence
  across reopen, and scene fit at 1440×900 and 1120×720.
- Reviewed snapshots in `docs/snapshots/phase-8/` (7 scenes × dark/light × two sizes, 0
  `--chrome` overlaps).

Out of scope for 8a/8b: synced live audio, keyframe/property editors, transitions,
video/audio split, generic duplicate, drag-reordering track headers, file drag-drop, packaging.
