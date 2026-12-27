# 0019 — User-facing copy: Framekit branding, no phase language, Skills coming soon

## Context

Framekit is built on HyperFrames, and earlier phases exposed that name (and phase numbers /
"arrives in Phase 4/8" notes) throughout the desktop UI, generated project briefs, template
details and runtime error messages. Users do not need to know which internal engine writes the
render: to them Framekit is the product that previews and exports their video. The Skills
screen was also live before third-party skills were validated, and the dock showed a `Skills N`
chip and popover.

## Decision

1. **Framekit branding in user-facing copy.** Desktop views, generated project `AGENTS.md` /
   `design.md`, cloned template briefs, template metadata shown in the app and surfaced error
   text say **Framekit**, never the underlying engine name. Internal identifiers, vendored skill
   files, prompts, contributor docs/ADRs, runtime code and the legally required attribution
   (`THIRD_PARTY_NOTICES.md`, bundled `notices.json`, Settings → Licenses, `/legal/licenses`)
   keep real names.
2. **Runtime errors are rebranded at the desktop display boundary.** `desktop_integration::user_facing_error`
   maps engine names to Framekit in preview/export/live/issues/waveform/probe errors and the
   cached diagnostics view. Raw sidecar logs on disk are unchanged. Legal notices never pass
   through this helper.
3. **No development-history copy.** User-facing copy uses step names, never phase numbers or
   "next phases"/"arrives in Phase N" language.
4. **Skills screen is a coming-soon placeholder.** The rail item stays with a `Soon` pill and
   opens a static placeholder (`skills-coming-soon`). The dock `Skills N` chip/popover and all
   install/toggle/remove/detail UI are removed for now. The core skill loader, bundled skills,
   agent context injection and `framekit skill …` CLI keep working underneath; third-party skill
   support is revisited after validation.
5. **Template detail hides internal skill lists.** `requiredSkills` stays in template manifests
   for validation but the template detail panel no longer renders raw skill UIDs.
6. **Copy guard.** `scripts/check-user-copy.mjs` (`bun run copy:check`) scans desktop view string
   literals, template display metadata and template `design.md` for engine names and phase
   language, with tests covering every rendered scene except the legal `licenses-dialog`.
   Website, README and user docs are handled in the next fix pass and added to the guard then.

## Consequences

- A new UI string that mentions the engine or a phase number fails `bun run copy:check` and the
  headless scene copy test.
- The Skills rail item is visibly "Soon" while the backend remains fully functional.
- Helpers/tests that asserted old HyperFrames/phase wording were updated to Framekit wording;
  legal-notice tests still assert the real attribution.
