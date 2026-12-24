# Launch Promo — design brief

- **Format:** 1920×1080, 30 fps, 20 s.
- **Structure:** four timed scenes in one deterministic GSAP timeline: brand intro (0–4.6 s), headline with product screenshot (4.4–9.4 s), three feature cards (9.2–15.2 s) and call-to-action finale (15.0–20 s).
- **Typography:** Outfit Variable for display and UI copy; IBM Plex Mono Medium for eyebrows, indices and the URL/CTA label. Fonts bundled in `assets/fonts/` (OFL).
- **Palette:** deep graphite canvas `#0B0D10`, raised panels `#141A21`, warm ink `#F6F3EC`, muted ink `#9AA4B2`, brand accent `brand_color` (default ember `#F2633A`), secondary `accent_color` (default mint `#5FD4C4`).
- **Media:** `logo` (square, default original SVG mark) and `screenshot` (landscape, default original SVG product mock). Both are variable-bound with local fallback files under `assets/template/`.
- **Motion:** scene fade/slide entrances with staggered content; logo settles with scale; screenshot rises and tilts slightly; feature cards stagger upward; CTA locks up with a scale settle. All tweens are static and seek-safe; timeline paused on `window.__timelines["main"]`.
- **Rules:** keep text inside 120 px side safe margins; preserve the root `data-composition-variables` defaults and `.framekit/template.json`; no remote assets or timers.
