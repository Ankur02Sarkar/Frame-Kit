# Social Reel — design brief

- **Format:** 1080×1920, 30 fps, 14 s.
- **Structure:** hook over b-roll (0–4.5 s), three numbered points (4.3–10.8 s) and a bold call-to-action finale (10.6–14 s), driven by one paused GSAP timeline on `window.__timelines["main"]`.
- **Typography:** Outfit Variable (850/900 display, 700 body) and IBM Plex Mono Medium for labels/numbers. Fonts bundled in `assets/fonts/` (OFL).
- **Palette:** graphite `background_color` (default `#0B0D10`), warm ink `ink_color` (default `#F6F3EC`), ember `brand_color` (default `#F2633A`) with soft cream sticker.
- **Media:** `broll` is a short muted vertical clip (`assets/template/broll-default.mp4`, original gradient motion) behind the hook with a dark gradient overlay for legibility; `sticker` is a square SVG/PNG accent (`assets/template/sticker-default.svg`). Both use `data-var-src` with local fallbacks.
- **Safe area:** keep 84 px side margins and 150 px top/bottom clearance for platform UI; body copy breaks across lines and never touches the sticker.
- **Motion:** hook snaps in with staccato word reveals, sticker rotates in; points slide in one at a time with numbered markers; CTA has a scale settle and pill pop. All timing deterministic; end state lands before 14 s.
- **Rules:** preserve the root `data-composition-variables` defaults and `.framekit/template.json`; keep the video muted; no remote assets or timers.
