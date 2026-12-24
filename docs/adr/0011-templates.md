# ADR 0011 — Bundled templates, baked variable values and playable previews

- Status: Accepted (Phase 5)
- Date: 2026-12-24

## Context

Phase 5 had to let users start from finished HyperFrames videos and customize them with their
agent. HyperFrames supports composition variables (`data-composition-variables`, `data-var-text`,
`data-var-src`, `var(--id)`, `window.__hyperframes.getVariables()`) plus render-time
`--variables`. Framekit's preview/export RPC does not pass render-time variables, and agents edit
project files directly, so the agent and renders must agree on values from the project files
alone. The templates also have to work fully offline (local fonts, vendored GSAP, no network
fetches) and show real covers/previews in the native UI without a webview.

## Decisions

1. **Templates are complete single-file HyperFrames projects** under
   `apps/desktop/resources/templates/<id>/` (`template.json`, `index.html`, `design.md`,
   `assets/`, `cover.png`, `preview.mp4`). Single-file avoids per-mount variable precedence; the
   four bundled templates pass `hyperframes lint` with 0 errors and 0 warnings.
2. **Manifest variables are the form schema; HTML declarations mirror them.** The loader
   validates every manifest variable against the root `data-composition-variables` declaration
   (ids, mapped type, default, enum options) and file existence; invalid templates are reported
   as `TemplateFailure` entries while valid ones still load.
3. **Framekit types extend HyperFrames’ declarative types.** `text`, `longtext`, `url`, `media`
   (image/video) join `color`, `number`, `boolean`, `enum`; they map to HyperFrames types
   (`string`, `image`, `color`, `number`, `boolean`, `enum`). Media defaults are real local
   placeholder files so every template always renders. Validation covers required fields,
   lengths, colors, URL scheme, numeric bounds/step, option membership, media extension and size.
4. **Values are baked at clone time.** Cloning rewrites the root declarations JSON and safe
   fallbacks (`data-var-src` `src`, simple `data-var-text` inner text) with HTML/JSON escaping,
   copies chosen media to `assets/template/<var>-<stem>-<hash>.<ext>`, and writes the typed
   values to `.framekit/template.json` plus an AGENTS.md **Template values** section. Preview,
   export, lint and the agent therefore all read the same values without render flags.
5. **Sources are read-only.** Cloning skips `template.json`, `cover.png`, `preview.mp4`,
   `.framekit/`, `.hyperframes/`, `node_modules/`; template folders are never written by the
   app. Validation errors abort before any directory is created; failed clones remove the
   partial project.
6. **Covers and previews come from real renders.** Each template commits a 640 px cover PNG and a
   muted full-length H.264 `preview.mp4` (15 fps draft, no audio, ≤ 640 px edge) produced by
   `scripts/render-template-previews.mjs`. The Templates screen shows covers via
   `ImageCache` and a muted looping `rune-media-av` `Player` in the detail panel (cover fallback
   while loading or if playback fails).
7. **Seek-safe, lint-clean timelines.** Templates use direct root children with CSS initial
   states and `.to()` timeline steps expanded from a plan array, scenes toggled by opacity only;
   variant logic (Kinetic Title `motion_variant`, Explainer brand-color dots) reads
   `window.__hyperframes.getVariables()` once at init. This avoids future `fromTo` tweens
   rendering early when HyperFrames seeks to arbitrary times and keeps lint warning-free.
8. **Agent context and CLI surface template values.** `agent_context` snapshots carry
   `template: {id, name, version, values[]}`; `<framekit_context>` lists them, change notes
   report template value changes, and `framekit template info [--json]` reads
   `.framekit/template.json`. After cloning, the workspace expands the agent dock and pre-fills
   the composer with the template prompt without sending it.
9. **Explainer voiceover is a capability, not Phase 6.** `list-explainer` carries an optional
   `voiceover_script` variable and a non-required `tts` capability; the detail panel shows an
   “arrives in Phase 6” note and the script text is stored unused until TTS lands.

## Consequences

- Adding a template is adding a validated folder under `apps/desktop/resources/templates/`;
  gallery, form, clone, context and CLI pick it up with no code changes. Previews need the dev
  render script.
- Replacing a template’s `index.html`/`template.json` variables requires updating both in
  lockstep; `cargo test -p framekit-core --test templates_test` enforces it.
- First render of a cloned template works offline with the same managed Chrome/FFmpeg as any
  other project; the bundled fonts are declared with `@font-face` so HyperFrames never fetches
  Google Fonts.
- The `Projects` duplicate action preserves `template` project metadata and `.framekit/template.json`.
- Out of scope for Phase 5 and still later phases: TTS/Kokoro, music, timeline editing/selection,
  user-saved/community templates, marketing site templates page.
