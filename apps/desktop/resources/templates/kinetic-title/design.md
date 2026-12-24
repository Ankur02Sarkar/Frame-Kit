# Kinetic Title — design brief

- **Format:** 1080×1080, 30 fps, 7 s.
- **Mood:** confident, editorial, high-contrast title card. No photography, only type and one accent gesture.
- **Typography:** Outfit Variable (800/900 display, tight tracking) for the headline; IBM Plex Mono Medium for the eyebrow, subtitle and corner indices. Fonts are bundled under `assets/fonts/` with OFL licenses.
- **Palette:** graphite background (`background_color`, default `#0B0D10`), warm off-white ink (`ink_color`, default `#F6F3EC`), ember brand accent (`brand_color`, default `#F2633A`). Subtle mint (`#5FD4C4`) grid ticks at low opacity.
- **Layout:** 96 px safe margin; headline vertically centered; accent underline under the headline; eyebrow top-left; corner indices top-right/bottom-right; subtitle under the bar.
- **Motion:** deterministic GSAP timeline, paused and registered on `window.__timelines["main"]`. `motion_variant` selects rise (staggered y+opacity), sweep (accent bar sweeps, title slides in with clip reveal) or zoom (scale settle + ring pulse). Entrances in the first 2.2 s, hold, exit fade in the last 0.8 s; end state lands before 7 s.
- **Rules:** preserve `data-composition-variables` defaults and `.framekit/template.json`; no network assets or timers; keep text inside the 90% safe area.
