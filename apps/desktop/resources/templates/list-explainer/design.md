# List Explainer — design brief

- **Format:** 1920×1080, 30 fps, 30 s.
- **Structure:** titled intro (0–5.0 s), four numbered points shown one at a time (4.8–25.0 s; 5.2 s each) and a closing outro (24.8–30 s), driven by one paused GSAP timeline on `window.__timelines["main"]`.
- **Typography:** Outfit Variable for the title, point titles and outro; IBM Plex Mono Medium for numbers, eyebrows and the progress label. Fonts bundled in `assets/fonts/` (OFL).
- **Palette:** graphite `background_color` (#0B0D10), warm ink `ink_color` (#F6F3EC), muted `#9AA4B2`, ember `brand_color` (#F2633A) for numbers, dots and the outro gradient.
- **Layout:** 120 px safe margins. Intro: eyebrow, large title, intro paragraph and a brand rule. Points: huge mono number on the left (01–04), title and body on the right, four progress dots at the bottom; the small template title stays top-left. Outro: brand gradient with the closing line and a simple underline.
- **Motion:** intro slides up with a staggered rule; each point enters from the right, settles, and exits upward before the next; progress dots fill with the active point; outro scales in gently. All timings deterministic and end before 30 s.
- **Optional voiceover:** `voiceover_script` is stored for the agent or the voiceover dialog (Kokoro local TTS in Framekit → Voices) and is intentionally not rendered as text in the video. Captions are not burned in.
- **Rules:** preserve root `data-composition-variables` defaults and `.framekit/template.json`; no remote assets, timers or audio in this template.
