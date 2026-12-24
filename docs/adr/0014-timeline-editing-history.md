# ADR 0014 — Direct timeline editing with snapshot history and structured selection context

- Status: Accepted (Phase 8a; 8b live preview remains gated)
- Date: 2026-12-24

## Context

Phase 8 of the plan splits into **8a** (selection context, safe direct timeline edits, undo/redo)
and **8b** (conditional live scrub preview behind a performance gate). Phase 7 left the timeline
as a read-only renderer with a minimal-diff audio-only patcher and SHA-256 conflict checks. The
agent context accepted only a plain selection string (never wired), and the composer had no
selection chip or Ask-agent flow. Rune has pointer drag primitives but no HTML5 drag/drop API.

## Decisions

1. **Generic minimal-diff clip editor (`timeline_edit.rs`).** The quote-aware scanner/tokenizer
   and attribute helpers from `audio_clip.rs` were shared (`pub(crate)`), and a new editor locates
   clips by DOM `id`/`data-composition-id`, rewrites individual timing/flag/track attributes in
   place (order/quotes/comments preserved), converts `data-end` clips, extends root + project
   duration when needed, and validates by re-parsing and checking constraints (min 0.1 s,
   non-overlap on a lane with touching allowed, 600 s cap, non-negative start/source trim, media
   length bounds when known, locked clip/track flags, unresolved-expression invariants).
   Expression-backed timing attributes are rewritten to numeric values with a visible detachment
   notice; edits that would create unresolved expressions are rejected. Deleting an id referenced
   by another clip's timing expression is blocked. Track reorder swaps adjacent numeric lane
   indices in clips and section wrappers.
2. **Transactions + SHA-256 conflict detection cover all edits.** Every timeline and audio edit
   captures the HTML SHA-256, reads `index.html` fresh, applies a minimal patch, validates, and
   commits atomically only when bytes still match (`commit_if_unchanged`). Conflicts discard the
   draft, reload timeline/meta, and surface a toast + inline error. Drags hold a draft in memory
   and write only on a valid release; drag start also compares the origin hash so an agent edit
   during a drag is never clobbered. Post-commit reload requests lint/issues and auto-preview via
   the existing pipeline rather than a blocking pre-write lint round-trip.
3. **Snapshot history under `.framekit/history`.** Before/after snapshots of `index.html` and
   `.framekit/project.json` are stored in `index.json` + `files/` entries (max 50, redo branch
   discarded on new edits). Undo/redo verify current hashes against the expected side before
   writing and ignore `updatedAt`/`lastOpenedAt` when hashing project metadata so reopening a
   project does not false-conflict; a real external change blocks undo without overwriting.
   History is excluded from duplicate/watcher/preview keys and persists across reopen. Audio
   operations from Phase 7 record history through the same commit path.
4. **Structured selection context + composer chip.** `ContextSelection` (`clip` | `timecode`)
   carries clip id/label/kind/track/range/source trim/file/selector/optional `data-hf-id` plus
   playhead seconds/frame/timecode. Rust builds it from the workspace selection and the TS
   context parser accepts the object (and legacy string payloads), renders the block, and emits
   change-note lines. The dock composer shows a `TIMELINE` chip with a clear button; clicking the
   transport timecode pins a timecode selection; Escape/deselect/send clears it. The prompt
   captures the selection into `PendingPrompt` at send acceptance so context matches what the
   user sent even after clearing. **Ask agent** expands the dock and pre-fills an editable draft
   prompt (never auto-sends). Core skill v0.4.0 documents the selection and direct-edit rules.
5. **Timeline UI drag/flags/reorder with compact layout.** Clip bars get pointer drag (move,
   vertical lane change, edge trim handles, snapping to playhead/clip edges/start/end within 8 px
   plus frame grid, Alt bypass, snap guide) drawn as a live draft bar (danger red invalid). The
   toolbar gains undo/redo icon buttons; the Edit menu adds Undo/Redo (`mod+z`/`mod+shift+z`).
   A non-audio `clip-inspector` exposes mute/hide/lock, adjacent track up/down, delete with
   confirmation, and Ask agent. Below 760 px main width (dock open at 1120×720), summaries, zoom
   slider, Fit, source hints and text buttons collapse to icon-only/omit mode so nothing overlaps
   or clips. Hidden/muted/locked states render as dimmed bars with badge icons; trim handles are
   hidden for locked clips.
6. **Media length probe reuse.** `media-host`'s existing `audio.probe` is reused lazily for
   video/audio clip sources (`media-probe:<src>`); audio/voiceover sources already have durations.
   Unknown durations skip the source-length bound instead of blocking edits when the engine is
   missing.

## Consequences

- No full NLE features: drag/trim/flag/delete/reorder/audio controls are supported, not
  keyframe/property editors, split, transitions or live scrub (8b). Locked clips/tracks may need
  the clip's own lock toggled off before drag/delete; section-level locks block unlock with a
  clear message.
- Two snapshot formats exist (HTML minimal edits and full-file history snapshots); redundant
  history files are pruned at 50 entries, and duplicate excludes them.
- `data-locked`/`hidden`/`muted` are accepted by HyperFrames lint 0/0 on the fixture; if a future
  renderer ignores `data-locked`, it stays a UI guard only.
- The live preview gate (8b) is untouched: no Chrome/CDP frame bridge or UI was added; the
  `phase-8b-live-preview` tag remains reserved pending a benchmark pass and explicit approval.
