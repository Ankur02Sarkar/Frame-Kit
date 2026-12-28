//! Blank HyperFrames project scaffold: valid offline composition, briefs, and metadata.

use std::fs;
use std::path::Path;

use crate::error::{CoreError, CoreResult};
use crate::project::ProjectMeta;
use crate::tokens::{dark, font_size, layout, light, radius, track, weight};

/// GSAP 3.14.2, bundled from the validated Phase 0 HyperFrames fixture.
pub const GSAP_JS: &[u8] = include_bytes!("../resources/gsap.min.js");

pub const GSAP_NOTICE: &str = "GSAP 3.14.2\n\
Copyright 2025, GreenSock. All rights reserved.\n\
Subject to the terms at https://gsap.com/standard-license.\n\
Bundled locally so Framekit compositions render offline.\n";

pub fn escape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

pub fn format_duration(duration: f64) -> String {
    if (duration - duration.round()).abs() < 0.005 {
        format!("{}", duration.round() as i64)
    } else {
        let text = format!("{duration:.2}");
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

pub fn render_index_html(meta: &ProjectMeta) -> String {
    let (width, height) = meta.resolution();
    let duration = format_duration(meta.duration);
    let fps = meta.fps;
    let title = escape_html(&meta.name);
    let scale = (width.min(height) as f32) * 0.075;
    let font_px = scale.max(44.0).round();
    let padding = ((width.min(height) as f32) * 0.08).round();
    let radius_px = (width.min(height) as f32 * 0.018).round();
    format!(
        r##"<!doctype html>
<html lang="en">
  <head>
    <meta charset="UTF-8" />
    <meta name="viewport" content="width={width}, height={height}" />
    <meta name="framekit-project" content="{title}" />
    <title>{title}</title>
    <script src="./assets/vendor/gsap.min.js"></script>
    <style>
      * {{
        box-sizing: border-box;
      }}
      html,
      body {{
        margin: 0;
        padding: 0;
        background: {stage};
        color: {text};
        font-family: "Outfit", "Helvetica Neue", Arial, sans-serif;
      }}
      #root {{
        position: relative;
        width: {width}px;
        height: {height}px;
        overflow: hidden;
        background:
          radial-gradient(circle at 18% 12%, rgba(242, 99, 58, 0.22), transparent 45%),
          radial-gradient(circle at 84% 88%, rgba(95, 212, 196, 0.14), transparent 42%),
          {bg};
      }}
      #title-card {{
        position: absolute;
        inset: 0;
        display: grid;
        place-items: center;
        padding: {padding}px;
        text-align: center;
        font-size: {font_px}px;
        font-weight: 700;
        line-height: 1.05;
        letter-spacing: -0.02em;
        color: {text};
      }}
      .framekit-accent {{
        width: {accent_w}px;
        height: {accent_h}px;
        border-radius: {radius}px;
        background: {accent};
      }}
    </style>
  </head>
  <body>
    <div
      id="root"
      data-composition-id="main"
      data-width="{width}"
      data-height="{height}"
      data-fps="{fps}"
      data-duration="{duration}"
    >
      <div
        id="title-card"
        class="clip"
        data-start="0"
        data-duration="{duration}"
        data-track-index="1"
      >{title}</div>
    </div>
    <script>
      window.__timelines = window.__timelines || {{}};
      const tl = gsap.timeline({{ paused: true }});
      tl.from("#title-card", {{ y: 34, opacity: 0, duration: 0.7, ease: "power3.out" }}, 0.15);
      window.__timelines["main"] = tl;
    </script>
  </body>
</html>
"##,
        width = width,
        height = height,
        fps = fps,
        duration = duration,
        title = title,
        stage = dark::STAGE,
        text = dark::TEXT,
        bg = dark::BG,
        font_px = font_px,
        padding = padding,
        accent_w = (font_px * 1.4).round(),
        accent_h = (font_px * 0.08).max(4.0).round(),
        radius = radius_px,
        accent = dark::ACCENT,
    )
}

pub fn render_design_md(meta: &ProjectMeta) -> String {
    let (width, height) = meta.resolution();
    format!(
        r#"# {name} — design brief

> Framekit generated this brief when the project was created. Keep it as the shared visual
> reference for you and the video agent; update it deliberately rather than overwriting it.

## Composition

- **Project:** {name}
- **Aspect:** {aspect} ({width}×{height})
- **Frame rate:** {fps} fps
- **Duration:** {duration} s
- **Source of truth:** `index.html`

## Palette (Framekit dark studio)

- Canvas: `{bg}` / surface `{surface}` / raised `{raised}`
- Ink: `{text}` / muted `{muted}`
- Ember accent: `{accent}` (hover `{accent_hover}`, soft `{accent_soft}`)
- Mint accent: `{mint}`
- Status: success `{success}`, warning `{warning}`, danger `{danger}`
- Timeline roles: scene `{scene}`, overlay `{overlay}`, voice `{voice}`, music `{music}`, caption `{caption}`
- Light mode reference: background `{light_bg}`, surface `{light_surface}`, ink `{light_text}`, accent `{light_accent}`

## Typography

- UI / display: **Outfit** (weights {w_regular}, {w_medium}, {w_semibold}, {w_bold})
- Type scale (desktop): caption {s_caption}, label {s_label}, body {s_body}, title {s_title}, heading {s_heading}, display {s_display}
- Timecode / code: **IBM Plex Mono**
- Radii: small {r_sm}, medium {r_md}, large {r_lg}, extra large {r_xl}

## Motion

- Fast {fast} ms, base {base} ms, slow {slow} ms; gentle springs.
- Prefer one clear entrance per scene and deterministic timing; avoid random or time-of-day content.

## Rules

- Offline only: reference local assets under `assets/` (never remote fonts, scripts or media).
- Keep `index.html` deterministic and valid Framekit (`data-composition-id`, `data-width`,
  `data-height`, `data-fps`, `data-duration`, clip timing attributes, paused GSAP timeline in
  `window.__timelines`).
- Put imported references in `references/` and media and fonts in `assets/`. Finished videos are
  saved through Framekit's Export dialog to your chosen export folder.
- Canvas/desktop UI chrome uses {window_w}×{window_h} minimum window metrics; keep text legible at playback size.
"#,
        name = meta.name,
        aspect = meta.aspect,
        width = width,
        height = height,
        fps = meta.fps,
        duration = format_duration(meta.duration),
        bg = dark::BG,
        surface = dark::SURFACE,
        raised = dark::SURFACE_RAISED,
        text = dark::TEXT,
        muted = dark::TEXT_MUTED,
        accent = dark::ACCENT,
        accent_hover = dark::ACCENT_HOVER,
        accent_soft = dark::ACCENT_SOFT,
        mint = dark::ACCENT2,
        success = dark::SUCCESS,
        warning = dark::WARNING,
        danger = dark::DANGER,
        scene = track::SCENE,
        overlay = track::OVERLAY,
        voice = track::VOICE,
        music = track::MUSIC,
        caption = track::CAPTION,
        light_bg = light::BG,
        light_surface = light::SURFACE,
        light_text = light::TEXT,
        light_accent = light::ACCENT,
        w_regular = weight::REGULAR,
        w_medium = weight::MEDIUM,
        w_semibold = weight::SEMIBOLD,
        w_bold = weight::BOLD,
        s_caption = font_size::CAPTION,
        s_label = font_size::LABEL,
        s_body = font_size::BODY,
        s_title = font_size::TITLE,
        s_heading = font_size::HEADING,
        s_display = font_size::DISPLAY,
        r_sm = radius::SM,
        r_md = radius::MD,
        r_lg = radius::LG,
        r_xl = radius::XL,
        fast = crate::tokens::motion::FAST_MS,
        base = crate::tokens::motion::BASE_MS,
        slow = crate::tokens::motion::SLOW_MS,
        window_w = layout::WINDOW_MIN_WIDTH,
        window_h = layout::WINDOW_MIN_HEIGHT,
    )
}

pub fn render_agents_md(meta: &ProjectMeta) -> String {
    let (width, height) = meta.resolution();
    let duration = format_duration(meta.duration);
    format!(
        r#"# {name} — project brief for coding agents

You are working inside a **Framekit** project. Framekit is a native studio for agent-authored
video; every project is a plain Framekit composition folder.

## Must-read before editing

1. Load the bundled Framekit video skills before editing: run `framekit skill list`, then
   read the skills it lists for video, CLI and media guidance.
2. Read `design.md` for the project's palette, typography and motion direction.
3. Read `index.html` before changing anything; it is the source of truth for the timeline.

## Project facts

- Composition root: `index.html`
- Canvas: {width}×{height}, {fps} fps, {duration} s
- Aspect: {aspect}
- Media: `assets/` (source files), `references/` (imported user references)
- Project metadata: `.framekit/project.json` (managed by Framekit; do not hand-edit)
- Framekit version: {app_version}

## Rules

- Every video task must use Framekit HTML compositions: deterministic markup, `data-*`
  timing attributes on clips, and a paused GSAP timeline registered in `window.__timelines`.
- Keep everything offline. Reference only local files under this project; add no remote scripts,
  fonts, images or media URLs.
- Put generated media in `assets/` (music in `assets/music/`, voiceovers in `assets/voice/`).
- Never delete or overwrite `design.md`, `AGENTS.md` or `.framekit/` unless the user asks;
  append project decisions instead.
- Verify changes offline with the bundled CLI before claiming a video is ready:
  `framekit hf lint --json`, `framekit look --at 0,2 --out preview/looks`, and
  `framekit render --quality draft` when a rendered check is needed. Never run `npx` or fetch
  remote assets; Framekit supplies managed Chrome and FFmpeg to `framekit hf`.
- When the user asks for music or a voiceover, store audio under `assets/` and add a root-level
  `<audio>` clip with `data-start`, `data-duration`, `data-track-index` and `data-volume`.
- Keep the composition deterministic: no `Math.random`, real-time clocks, or network fetches.
"#,
        name = meta.name,
        width = width,
        height = height,
        fps = meta.fps,
        duration = duration,
        aspect = meta.aspect,
        app_version = crate::APP_VERSION,
    )
}

/// Creates the blank HyperFrames project files and standard directories.
pub fn write_scaffold(project_dir: &Path, meta: &ProjectMeta) -> CoreResult<()> {
    for folder in [
        "compositions",
        "assets",
        "assets/vendor",
        "references",
        "renders",
        "preview",
        ".framekit/cache",
        ".framekit/sessions",
    ] {
        let path = project_dir.join(folder);
        fs::create_dir_all(&path).map_err(|error| CoreError::io(&path, error))?;
    }

    let files: [(&str, String); 3] = [
        ("index.html", render_index_html(meta)),
        ("design.md", render_design_md(meta)),
        ("AGENTS.md", render_agents_md(meta)),
    ];
    for (relative, content) in files {
        let path = project_dir.join(relative);
        fs::write(&path, content).map_err(|error| CoreError::io(&path, error))?;
    }
    let gsap_path = project_dir.join("assets/vendor/gsap.min.js");
    fs::write(&gsap_path, GSAP_JS).map_err(|error| CoreError::io(&gsap_path, error))?;
    let notice_path = project_dir.join("assets/vendor/GSAP-LICENSE.txt");
    fs::write(&notice_path, GSAP_NOTICE).map_err(|error| CoreError::io(&notice_path, error))?;
    meta.save_in(project_dir)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{Aspect, ProjectMeta};

    fn sample_meta() -> ProjectMeta {
        ProjectMeta::new(
            "12345678-0000-4000-8000-000000000000".into(),
            "Summer <Launch> & \"Cut\"".into(),
            Aspect::Landscape,
            30,
            10.0,
        )
        .expect("meta")
    }

    #[test]
    fn index_html_contains_safe_metadata_and_offline_gsap() {
        let meta = sample_meta();
        let html = render_index_html(&meta);
        assert!(html.contains("data-composition-id=\"main\""));
        assert!(html.contains("data-width=\"1920\""));
        assert!(html.contains("data-height=\"1080\""));
        assert!(html.contains("data-fps=\"30\""));
        assert!(html.contains("data-duration=\"10\""));
        assert!(html.contains("./assets/vendor/gsap.min.js"));
        assert!(html.contains("window.__timelines[\"main\"]"));
        assert!(html.contains("Summer &lt;Launch&gt; &amp; &quot;Cut&quot;"));
        assert!(!html.contains("http://") && !html.contains("https://"));
    }

    #[test]
    fn portrait_scaffold_uses_portrait_dimensions() {
        let meta =
            ProjectMeta::new("id".into(), "Reel".into(), Aspect::Portrait, 24, 7.5).expect("meta");
        let html = render_index_html(&meta);
        assert!(html.contains("width=\"1080\""));
        assert!(html.contains("height=\"1920\""));
        assert!(html.contains("data-fps=\"24\""));
        assert!(html.contains("data-duration=\"7.5\""));
    }

    #[test]
    fn briefs_are_offline_and_carry_project_facts() {
        let meta = sample_meta();
        let design = render_design_md(&meta);
        let agents = render_agents_md(&meta);
        assert!(design.contains("Outfit") && design.contains("IBM Plex Mono"));
        assert!(design.contains("1920×1080"));
        assert!(agents.contains("design.md"));
        assert!(agents.contains("Framekit"));
        assert!(!agents.to_lowercase().contains("hyperframes"));
        assert!(!design.to_lowercase().contains("hyperframes"));
        assert!(!agents.contains("http://") && !agents.contains("https://"));
    }
}
