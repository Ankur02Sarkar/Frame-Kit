# Templates

Bundled templates are complete HyperFrames video projects that users start from, fill in with
variables, and hand to an agent for customization. They live in
`apps/desktop/resources/templates/<id>/` and are loaded read-only.

## Bundled templates

| Id               | Name           | Aspect           | Length | Highlights                                                                                                                                                                                             |
| ---------------- | -------------- | ---------------- | ------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `launch-promo`   | Launch Promo   | 16:9 · 1920×1080 | 20 s   | Brand intro, headline, three feature cards over a screenshot slot, CTA finale. Variables: product name, logo (image), brand/accent colors, headline, subhead, three features, CTA, screenshot (image). |
| `social-reel`    | Social Reel    | 9:16 · 1080×1920 | 14 s   | Hook over a muted b-roll slot, three numbered points, CTA finale. Variables: hook, three points, CTA, brand/background/ink colors, b-roll (video), sticker (image).                                    |
| `kinetic-title`  | Kinetic Title  | 1:1 · 1080×1080  | 7 s    | Bold kinetic typography with `rise`, `sweep` or `zoom` motion variant, subtitle, brand/background/ink colors.                                                                                          |
| `list-explainer` | List Explainer | 16:9 · 1920×1080 | 30 s   | Titled intro, four numbered points shown one at a time with progress dots, outro, optional `voiceover_script` slot (stored for an agent/future TTS; not rendered).                                     |

Every template ships:

- `template.json` — manifest (metadata, prompt, required skills, optional capabilities, variables).
- `index.html` — a self-contained composition (local `@font-face` Outfit + IBM Plex Mono, vendored
  `assets/vendor/gsap.min.js`, deterministic paused GSAP timeline on `window.__timelines["main"]`).
- `design.md` — copied into cloned projects as the visual brief.
- `assets/templates/*` — original SVG/PNG placeholders and one tiny original MP4 b-roll.
- `cover.png` — 640 px cover captured from the real render at a representative beat.
- `preview.mp4` — short full-length, muted H.264 preview at ≤ 640 px edge (rendered at 15 fps draft).

Covers and previews are regenerated from the real compositions with:

```sh
node scripts/render-template-previews.mjs            # all templates
node scripts/render-template-previews.mjs --only social-reel
```

The script requires headless Chrome (`FRAMEKIT_CHROME_PATH` or the local HyperFrames cache) and
FFmpeg/FFprobe; it runs `hyperframes lint` first and fails on errors.

## Manifest and variable schema

`template.json` (`schemaVersion: 1`):

```json
{
  "schemaVersion": 1,
  "id": "launch-promo",
  "name": "Launch Promo",
  "tagline": "…",
  "description": "…",
  "version": "1.0.0",
  "aspect": "16:9",
  "fps": 30,
  "duration": 20,
  "tags": ["promo", "launch"],
  "cover": "cover.png",
  "preview": "preview.mp4",
  "prompt": "Customize this Launch Promo template …",
  "requiredSkills": ["framekit/core", "framekit/hyperframes", "framekit/hyperframes-cli"],
  "capabilities": [],
  "variables": [ … ]
}
```

`id` must match the folder name and be a lowercase slug. `aspect` is one of the Framekit aspects
(`16:9`, `9:16`, `1:1`, `4:5`); `fps` must be 24, 30 or 60; duration 1–600 s.

Variable fields: `id` (lowercase letters, digits, `_`, `-`, starting with a letter), `type`,
`label`, `description`, `required`, `default`, optional `placeholder`, `maxLength`, `min`, `max`,
`step`, `unit`, `group`, and for media `mediaKind`, `accept`, `maxBytes`.

| Framekit type     | HTML `data-composition-variables` type | Validation                                                                   |
| ----------------- | -------------------------------------- | ---------------------------------------------------------------------------- |
| `text`            | `string`                               | trimmed, single line, required non-empty, max 500 chars (or `maxLength`)     |
| `longtext`        | `string`                               | trimmed, newlines allowed, max 2000 chars (or `maxLength`)                   |
| `color`           | `color`                                | `#RRGGBB`, normalized to uppercase                                           |
| `number`          | `number`                               | finite, `min`/`max`/`step`                                                   |
| `boolean`         | `boolean`                              | true/false                                                                   |
| `enum`            | `enum`                                 | one of `options: [{value, label}]`                                           |
| `url`             | `string`                               | empty or `http://`/`https://` with host (reference text only, never fetched) |
| `media` (`image`) | `image`                                | extension allowlist (default png/jpg/jpeg/webp/gif/svg), ≤ 15 MB by default  |
| `media` (`video`) | `string`                               | extension allowlist (default mp4/webm/mov), ≤ 100 MB by default              |

Every variable must have a `default`; the loader strictly cross-checks the manifest against the
root `<html data-composition-variables='[…]'>`: same ids, mapped HTML type, matching default and
(for enums) matching options. Variables are declarative in the composition:

- `data-var-text="id"` on text elements (simple text fallback is rewritten on clone).
- `data-var-src="id"` with a real fallback `src` on images/video (fallback path is rewritten when
  media is replaced).
- CSS custom properties via `var(--id, fallback)` and `window.__hyperframes.getVariables()` for
  logic (see `motion_variant` in Kinetic Title).

Cloning bakes values into the root `data-composition-variables` defaults and fallbacks — Framekit's
preview/export renders do not pass `--variables`, so every render, the agent and the CLI see the
same values.

## Authoring rules

- **Single-file `index.html`** (no sub-compositions in Phase 5) avoids per-mount variable
  precedence ambiguity.
- **Offline:** local fonts under `assets/fonts/` with OFL licenses, vendored GSAP, no remote
  URLs, no timers, no `Math.random`/`Date.now`, no audio other than local media.
- **Lint-clean:** every bundled template must pass `framekit hf lint --json` with 0 errors and 0
  warnings. Use direct root children and CSS initial states with `.to()` timeline steps (a small
  plan array is expanded to `tl.to(...)`); future tweens must not render before their time.
- **Seek-safe:** timeline paused and registered on `window.__timelines["main"]`; all values
  deterministic; scenes fade in/out via opacity `to` tweens, never `display`/`visibility` on clips.
- **Variables optional where possible:** optional media slots keep a default placeholder so the
  template always renders without user input.
- **Remove build artifacts:** do not commit `.hyperframes/` (render state) inside templates.

## Installing / using a template

**Templates screen:** gallery with live search, aspect/line-length filters, character-card list
with covers, and a detail panel (looping muted `Player` preview with cover fallback, description,
meta, required skills, optional TTS note, variable summary, **Use template**).

**Use-template dialog:** video name + typed dynamic fields (text/URL/color with swatch presets/
number inputs, multiline text areas, switches, option chips, media pickers). Invalid submits
highlight each field and create nothing. Large forms scroll inside the dialog (max 450 px).
Escape cancels; Enter creates. Media pickers filter by the variable's allowlist.

**Clone semantics (`ProjectStore::create_from_template`):**

1. Validate all values; any error aborts before writing.
2. Create `<projectsDir>/<slug>-<shortid>/`; project metadata (`aspect/fps/duration` from the
   template, optional `template: {id, name, version}` in `.framekit/project.json`).
3. Copy template files except `template.json`, `cover.png`, `preview.mp4`, `.framekit/`,
   `.hyperframes/`, `node_modules/`. Ensure standard scaffold folders, vendored GSAP + notice.
4. Copy chosen media into `assets/template/<variable>-<safe-stem>-<sha8>.<ext>` (default media
   stays as the template's bundled placeholder path); reject wrong extension/size/unreadable.
5. Rewrite `index.html`: declarations JSON (single-quoted attribute, escaped), fallback `src`
   for `data-var-src`, and plain `data-var-text` fallback text. Values are HTML-escaped; raw
   markup interpolation never happens.
6. Write `.framekit/template.json` (`schemaVersion`, `templateId`, `templateName`,
   `templateVersion`, `prompt`, typed `variables`, `appliedAt`), copy `design.md`, write
   `AGENTS.md` from the base brief plus a **Template values** table and “preserve these values
   unless the user asks to change them; update `index.html` + `.framekit/template.json`
   together”.
7. Source template files are never modified; failures remove the partial project.

On success the workspace opens with the agent dock expanded and the composer pre-filled with the
template prompt (not sent). The agent context includes `Template: <name> (<id> v<version>)` and
every value on the first prompt; template value changes appear in `<framekit_context_note>` change
notes. `framekit template info [--json]` reads the record for agents.

## Tests

- `crates/framekit-core/tests/templates_test.rs` — manifest/HTML/skills contract, variable-type
  validation + escaping, clone/media/source immutability, context/diff, failure reporting.
- `services/runtime/test/templates.test.ts` — offline lint of all four bundled templates,
  preview/cover media probes, optional real snapshot + draft render smoke, CLI `template info`.
- `apps/desktop/src/phase5_tests.rs` — gallery/filter/detail/empty/error, form validation, media
  copy, clone → workspace → pre-filled agent prompt, Escape/Enter, large-form scroll, scene fit.
- Reference snapshots live in `docs/snapshots/phase-5/` (dark and light at 1440×900 and 1120×720).
