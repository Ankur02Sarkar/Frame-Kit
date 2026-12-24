//! HyperFrames timeline parser.
//!
//! Reads the root composition in a project's `index.html` and turns elements carrying
//! `data-start` / `data-duration` / `data-track-index` attributes into display tracks and
//! clips. Expression references (`el-1`, `intro + 2`) are resolved against clip starts;
//! expressions that cannot be resolved become warnings instead of failing the parse so the
//! preview and player stay available.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::fs;
use std::path::Path;

use scraper::{ElementRef, Html, Selector};
use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreResult};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TimelineErrorKind {
    Io,
    NoRootComposition,
    MissingTrackIndex,
    InvalidTrackIndex,
    InvalidHtml,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimelineError {
    pub kind: TimelineErrorKind,
    pub message: String,
}

impl fmt::Display for TimelineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for TimelineError {}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompositionInfo {
    pub id: String,
    pub width: u32,
    pub height: u32,
    pub start: f64,
    pub duration: f64,
    pub fps: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TrackKind {
    Scene,
    Overlay,
    Voice,
    Music,
    Caption,
    Other,
}

impl TrackKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Scene => "Scene",
            Self::Overlay => "Overlay",
            Self::Voice => "Voice",
            Self::Music => "Music",
            Self::Caption => "Caption",
            Self::Other => "Track",
        }
    }

    pub fn token_color(self) -> &'static str {
        match self {
            Self::Scene => crate::tokens::track::SCENE,
            Self::Overlay => crate::tokens::track::OVERLAY,
            Self::Voice => crate::tokens::track::VOICE,
            Self::Music => crate::tokens::track::MUSIC,
            Self::Caption => crate::tokens::track::CAPTION,
            Self::Other => crate::tokens::dark::TEXT_MUTED,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClipKind {
    Composition,
    Video,
    Image,
    Audio,
    Element,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineClip {
    pub id: String,
    pub label: String,
    pub kind: ClipKind,
    pub start: f64,
    pub duration: f64,
    pub source_in: f64,
    pub volume: f64,
    pub track_index: i32,
    pub src: Option<String>,
    pub composition_src: Option<String>,
    pub hidden: bool,
    pub muted: bool,
    pub locked: bool,
    pub unresolved: bool,
    #[serde(default)]
    pub hf_id: Option<String>,
    #[serde(default)]
    pub selector: Option<String>,
    #[serde(default)]
    pub expression_timing: bool,
}

impl TimelineClip {
    pub fn end(&self) -> f64 {
        self.start + self.duration
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineTrack {
    pub id: String,
    pub name: String,
    pub index: i32,
    pub kind: TrackKind,
    pub hidden: bool,
    pub muted: bool,
    pub locked: bool,
    pub clips: Vec<TimelineClip>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineWarning {
    pub clip_id: String,
    pub field: String,
    pub expression: String,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineDoc {
    pub composition: CompositionInfo,
    pub tracks: Vec<TimelineTrack>,
    pub duration: f64,
    pub warnings: Vec<TimelineWarning>,
}

impl TimelineDoc {
    pub fn clip_count(&self) -> usize {
        self.tracks.iter().map(|track| track.clips.len()).sum()
    }

    pub fn find_clip(&self, id: &str) -> Option<&TimelineClip> {
        self.tracks
            .iter()
            .flat_map(|track| track.clips.iter())
            .find(|clip| clip.id == id)
    }

    pub fn end_time(&self) -> f64 {
        self.tracks
            .iter()
            .flat_map(|track| track.clips.iter())
            .map(TimelineClip::end)
            .fold(self.duration, f64::max)
    }
}

/// Parses `index.html` from `project_dir`.
pub fn parse_project_timeline(
    project_dir: &Path,
    fallback_fps: f64,
    fallback_duration: f64,
) -> Result<TimelineDoc, TimelineError> {
    let path = project_dir.join("index.html");
    let html = fs::read_to_string(&path).map_err(|error| TimelineError {
        kind: TimelineErrorKind::Io,
        message: format!("could not read {}: {error}", path.display()),
    })?;
    parse_timeline_html(&html, project_dir, fallback_fps, fallback_duration)
}

#[derive(Clone, Debug)]
struct RawClip {
    id: String,
    label: String,
    kind: ClipKind,
    track_index: i32,
    start_expr: Option<String>,
    duration_expr: Option<String>,
    end_expr: Option<String>,
    source_in_expr: Option<String>,
    volume_expr: Option<String>,
    src: Option<String>,
    composition_src: Option<String>,
    hidden: bool,
    muted: bool,
    locked: bool,
    hf_id: Option<String>,
    id_attr: Option<String>,
    composition_id_attr: Option<String>,
    expression_timing: bool,
    section_hidden: bool,
    section_muted: bool,
    section_locked: bool,
}

/// Parses a HyperFrames HTML document. `base_dir` is used to read sub-composition durations.
pub fn parse_timeline_html(
    html: &str,
    base_dir: &Path,
    fallback_fps: f64,
    fallback_duration: f64,
) -> Result<TimelineDoc, TimelineError> {
    let document = Html::parse_document(html);
    let root_selector = Selector::parse("[data-composition-id]").map_err(|_| TimelineError {
        kind: TimelineErrorKind::InvalidHtml,
        message: "invalid selector".into(),
    })?;
    let root = document
        .select(&root_selector)
        .next()
        .ok_or_else(|| TimelineError {
            kind: TimelineErrorKind::NoRootComposition,
            message: "index.html has no element with data-composition-id".into(),
        })?;
    let comp_id = root
        .value()
        .attr("data-composition-id")
        .unwrap_or("main")
        .to_string();
    let width = parse_u32(root.value().attr("data-width")).unwrap_or(1920);
    let height = parse_u32(root.value().attr("data-height")).unwrap_or(1080);
    let fps = root
        .value()
        .attr("data-fps")
        .and_then(parse_number)
        .filter(|value| *value > 0.0)
        .or(Some(fallback_fps).filter(|value| *value > 0.0));
    let root_duration = root.value().attr("data-duration").and_then(parse_number);
    let root_start = root
        .value()
        .attr("data-start")
        .and_then(parse_number)
        .unwrap_or(0.0);

    let mut raw_clips = Vec::new();
    collect_clips(root, None, &mut raw_clips)?;

    // Resolve start expressions iteratively (references can point at later clips).
    let mut starts: HashMap<String, f64> = raw_clips
        .iter()
        .filter_map(|clip| {
            clip.start_expr
                .as_deref()
                .and_then(parse_number)
                .map(|value| (clip.id.clone(), value))
        })
        .collect();
    for clip in &raw_clips {
        if let Some(expr) = &clip.start_expr
            && parse_number(expr).is_none()
            && !expressions_contain_reference(expr)
            && let Some(value) = parse_number(expr.trim_end_matches('s'))
        {
            starts.insert(clip.id.clone(), value);
        }
    }
    let mut warnings = Vec::new();
    for _ in 0..raw_clips.len().max(1) + 1 {
        let mut progressed = false;
        for clip in &raw_clips {
            if starts.contains_key(&clip.id) {
                continue;
            }
            let Some(expr) = clip.start_expr.as_deref() else {
                continue;
            };
            if let Some(value) = eval_expression(expr, &starts) {
                starts.insert(clip.id.clone(), value);
                progressed = true;
            }
        }
        if !progressed {
            break;
        }
    }

    let mut resolved = Vec::new();
    for clip in raw_clips {
        let mut unresolved = false;
        let start = match clip.start_expr.as_deref() {
            Some(expr) => match starts
                .get(&clip.id)
                .copied()
                .or_else(|| eval_expression(expr, &starts))
            {
                Some(value) => value.max(0.0),
                None => {
                    warnings.push(TimelineWarning {
                        clip_id: clip.id.clone(),
                        field: "data-start".into(),
                        expression: expr.to_string(),
                        message: format!("Could not resolve data-start=\"{expr}\" for {}", clip.id),
                    });
                    unresolved = true;
                    0.0
                }
            },
            None => 0.0,
        };

        let mut duration = match clip.duration_expr.as_deref() {
            Some(expr) => match eval_expression(expr, &starts) {
                Some(value) if value > 0.0 => value,
                _ => {
                    warnings.push(TimelineWarning {
                        clip_id: clip.id.clone(),
                        field: "data-duration".into(),
                        expression: expr.to_string(),
                        message: format!(
                            "Could not resolve data-duration=\"{expr}\" for {}",
                            clip.id
                        ),
                    });
                    unresolved = true;
                    0.0
                }
            },
            None => {
                if let Some(end_expr) = clip.end_expr.as_deref() {
                    match eval_expression(end_expr, &starts) {
                        Some(end) if end > start => end - start,
                        _ => {
                            warnings.push(TimelineWarning {
                                clip_id: clip.id.clone(),
                                field: "data-end".into(),
                                expression: end_expr.to_string(),
                                message: format!(
                                    "Could not resolve data-end=\"{end_expr}\" for {}",
                                    clip.id
                                ),
                            });
                            unresolved = true;
                            0.0
                        }
                    }
                } else if let Some(src) = clip.composition_src.as_deref() {
                    let sub = read_composition_duration(base_dir, src);
                    match sub {
                        Some(value) => value,
                        None => {
                            if let Some(root_dur) = root_duration {
                                (root_dur - start).max(0.0)
                            } else {
                                unresolved = true;
                                0.0
                            }
                        }
                    }
                } else if let Some(root_dur) = root_duration {
                    (root_dur - start).max(0.0)
                } else {
                    1.0
                }
            }
        };
        if duration.is_nan() || duration < 0.0 {
            duration = 0.0;
        }
        if unresolved {
            continue;
        }
        let source_in = clip
            .source_in_expr
            .as_deref()
            .and_then(|expr| eval_expression(expr, &starts))
            .unwrap_or(0.0)
            .max(0.0);
        let volume = clip
            .volume_expr
            .as_deref()
            .and_then(|expr| eval_expression(expr, &starts))
            .unwrap_or(1.0)
            .clamp(0.0, 1.0);
        let selector = clip
            .id_attr
            .as_deref()
            .map(|id| format!("#{}", css_escape_id(id)))
            .or_else(|| {
                clip.composition_id_attr.as_deref().map(|comp_id| {
                    format!("[data-composition-id=\"{}\"]", comp_id.replace('"', "\\\""))
                })
            });
        resolved.push(TimelineClip {
            id: clip.id,
            label: clip.label,
            kind: clip.kind,
            start,
            duration,
            source_in,
            volume,
            track_index: clip.track_index,
            src: clip.src,
            composition_src: clip.composition_src,
            hidden: clip.hidden || clip.section_hidden,
            muted: clip.muted || clip.section_muted,
            locked: clip.locked || clip.section_locked,
            unresolved: false,
            hf_id: clip.hf_id.clone(),
            selector,
            expression_timing: clip.expression_timing,
        });
    }

    let computed_duration = resolved
        .iter()
        .map(TimelineClip::end)
        .fold(0.0_f64, f64::max);
    let duration = root_duration
        .filter(|value| *value > 0.0)
        .or(Some(fallback_duration).filter(|value| *value > 0.0))
        .unwrap_or(computed_duration)
        .max(computed_duration)
        .max(0.001);

    // Group into tracks by index.
    let mut by_track: BTreeMap<i32, Vec<TimelineClip>> = BTreeMap::new();
    for clip in resolved {
        by_track.entry(clip.track_index).or_default().push(clip);
    }
    let mut tracks = Vec::new();
    for (index, mut clips) in by_track {
        clips.sort_by(|left, right| {
            left.start
                .partial_cmp(&right.start)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| left.id.cmp(&right.id))
        });
        let kind = infer_track_kind(index, &clips);
        let hidden = clips.iter().all(|clip| clip.hidden) && !clips.is_empty();
        let muted = clips
            .iter()
            .filter(|clip| clip.kind == ClipKind::Audio)
            .all(|clip| clip.muted)
            && clips.iter().any(|clip| clip.kind == ClipKind::Audio);
        let locked = clips.iter().all(|clip| clip.locked);
        let name = format!("{} {}", kind.label(), index + 1);
        tracks.push(TimelineTrack {
            id: format!("track-{index}"),
            name,
            index,
            kind,
            hidden,
            muted,
            locked,
            clips,
        });
    }

    Ok(TimelineDoc {
        composition: CompositionInfo {
            id: comp_id,
            width,
            height,
            start: root_start,
            duration,
            fps,
        },
        tracks,
        duration,
        warnings,
    })
}

fn collect_clips(
    element: ElementRef<'_>,
    section: Option<SectionCtx>,
    out: &mut Vec<RawClip>,
) -> Result<(), TimelineError> {
    for child in element.children() {
        let Some(child_el) = ElementRef::wrap(child) else {
            continue;
        };
        let tag = child_el.value().name().to_ascii_lowercase();
        let attrs = child_el.value();
        let is_section = tag == "section";
        let section_ctx = if is_section {
            let idx = attrs
                .attr("data-track-index")
                .and_then(|value| value.trim().parse::<i32>().ok());
            Some(SectionCtx {
                track_index: idx,
                hidden: bool_attr(attrs.attr("hidden")) || bool_attr(attrs.attr("data-hidden")),
                muted: bool_attr(attrs.attr("muted")) || bool_attr(attrs.attr("data-muted")),
                locked: bool_attr(attrs.attr("locked")) || bool_attr(attrs.attr("data-locked")),
            })
        } else {
            section.clone()
        };

        let track_attr = attrs.attr("data-track-index");
        let start_attr = attrs
            .attr("data-start")
            .or_else(|| attrs.attr("data-at"))
            .or_else(|| attrs.attr("at"));
        let duration_attr = attrs
            .attr("data-duration")
            .or_else(|| attrs.attr("duration"));
        let composition_src = attrs.attr("data-composition-src").map(str::to_string);
        let is_media = matches!(tag.as_str(), "audio" | "video" | "img" | "iframe");
        let has_clip_duration = attrs.attr("data-duration").is_some()
            || attrs.attr("data-end").is_some()
            || attrs.attr("data-composition-src").is_some();
        let looks_like_clip = track_attr.is_some() && (start_attr.is_some() || has_clip_duration)
            || (start_attr.is_some() && (has_clip_duration || is_media))
            || composition_src.is_some();

        if looks_like_clip && !is_section {
            let track_index = match track_attr {
                Some(raw) => raw.trim().parse::<i32>().map_err(|_| TimelineError {
                    kind: TimelineErrorKind::InvalidTrackIndex,
                    message: format!(
                        "Element {} has an invalid data-track-index=\"{raw}\"",
                        display_id(child_el)
                    ),
                })?,
                None => section_ctx
                    .as_ref()
                    .and_then(|ctx| ctx.track_index)
                    .ok_or_else(|| TimelineError {
                        kind: TimelineErrorKind::MissingTrackIndex,
                        message: format!(
                            "Clip element {} is missing data-track-index",
                            display_id(child_el)
                        ),
                    })?,
            };
            let id_attr = attrs.attr("id").map(str::to_string);
            let composition_id_attr = attrs.attr("data-composition-id").map(str::to_string);
            let hf_id = attrs
                .attr("data-hf-id")
                .filter(|value| !value.trim().is_empty())
                .map(str::to_string);
            let expression_timing = [start_attr, duration_attr, attrs.attr("data-end")]
                .into_iter()
                .flatten()
                .any(|expr| parse_number(expr).is_none() || expressions_contain_reference(expr));
            let id = id_attr
                .clone()
                .or_else(|| composition_id_attr.clone())
                .unwrap_or_else(|| format!("clip-{}", out.len() + 1));
            let kind = if composition_src.is_some() {
                ClipKind::Composition
            } else {
                match tag.as_str() {
                    "audio" => ClipKind::Audio,
                    "video" => ClipKind::Video,
                    "img" => ClipKind::Image,
                    _ => ClipKind::Element,
                }
            };
            let label = clip_label(
                attrs.attr("data-name"),
                attrs.attr("id"),
                composition_src.as_deref(),
                attrs.attr("src"),
                kind,
                &id,
            );
            let src = attrs.attr("src").map(str::to_string);
            let hidden = bool_attr(attrs.attr("hidden")) || bool_attr(attrs.attr("data-hidden"));
            let muted = bool_attr(attrs.attr("muted")) || bool_attr(attrs.attr("data-muted"));
            let locked = bool_attr(attrs.attr("locked")) || bool_attr(attrs.attr("data-locked"));
            out.push(RawClip {
                id: id.clone(),
                label,
                kind,
                track_index,
                start_expr: start_attr.map(str::to_string),
                duration_expr: duration_attr.map(str::to_string),
                end_expr: attrs.attr("data-end").map(str::to_string),
                source_in_expr: attrs
                    .attr("data-media-start")
                    .or_else(|| attrs.attr("media-start"))
                    .map(str::to_string),
                volume_expr: attrs
                    .attr("data-volume")
                    .or_else(|| attrs.attr("volume"))
                    .map(str::to_string),
                src: src.clone(),
                composition_src: composition_src.clone(),
                hidden,
                muted,
                locked,
                hf_id,
                id_attr,
                composition_id_attr,
                expression_timing,
                section_hidden: section_ctx.as_ref().is_some_and(|ctx| ctx.hidden),
                section_muted: section_ctx.as_ref().is_some_and(|ctx| ctx.muted),
                section_locked: section_ctx.as_ref().is_some_and(|ctx| ctx.locked),
            });
        }

        collect_clips(child_el, section_ctx, out)?;
    }
    Ok(())
}

#[derive(Clone, Debug)]
struct SectionCtx {
    track_index: Option<i32>,
    hidden: bool,
    muted: bool,
    locked: bool,
}

fn display_id(element: ElementRef<'_>) -> String {
    element
        .value()
        .attr("id")
        .map(|id| format!("#{id}"))
        .unwrap_or_else(|| format!("<{}>", element.value().name()))
}

fn clip_label(
    data_name: Option<&str>,
    id: Option<&str>,
    composition_src: Option<&str>,
    src: Option<&str>,
    kind: ClipKind,
    fallback: &str,
) -> String {
    if let Some(name) = data_name.filter(|value| !value.trim().is_empty()) {
        return name.to_string();
    }
    if let Some(id) = id.filter(|value| !value.trim().is_empty()) {
        return id.to_string();
    }
    if let Some(src) = composition_src.or(src)
        && let Some(file) = src.rsplit('/').next()
    {
        return file.to_string();
    }
    match kind {
        ClipKind::Audio => "Audio".into(),
        ClipKind::Video => "Video".into(),
        ClipKind::Image => "Image".into(),
        ClipKind::Composition => "Composition".into(),
        ClipKind::Element => fallback.to_string(),
    }
}

fn infer_track_kind(index: i32, clips: &[TimelineClip]) -> TrackKind {
    let joined_ids = clips
        .iter()
        .map(|clip| {
            format!(
                "{} {} {}",
                clip.id,
                clip.label,
                clip.src.as_deref().unwrap_or("")
            )
            .to_ascii_lowercase()
        })
        .collect::<Vec<_>>()
        .join(" ");
    if joined_ids.contains("caption") || joined_ids.contains("subtitle") {
        return TrackKind::Caption;
    }
    let has_audio = clips.iter().any(|clip| clip.kind == ClipKind::Audio);
    if has_audio {
        if joined_ids.contains("voice")
            || joined_ids.contains("narration")
            || joined_ids.contains("tts")
            || joined_ids.contains("vo-")
        {
            return TrackKind::Voice;
        }
        return TrackKind::Music;
    }
    let has_composition = clips.iter().any(|clip| clip.kind == ClipKind::Composition);
    if index == 0 {
        TrackKind::Scene
    } else if has_composition
        || clips.iter().any(|clip| {
            matches!(
                clip.kind,
                ClipKind::Video | ClipKind::Image | ClipKind::Element
            )
        })
    {
        TrackKind::Overlay
    } else {
        TrackKind::Other
    }
}

fn read_composition_duration(base_dir: &Path, src: &str) -> Option<f64> {
    let path = base_dir.join(src);
    let html = fs::read_to_string(path).ok()?;
    let document = Html::parse_document(&html);
    let selector = Selector::parse("[data-composition-id]").ok()?;
    let root = document.select(&selector).next()?;
    root.value()
        .attr("data-duration")
        .and_then(parse_number)
        .filter(|value| *value > 0.0)
}

fn parse_number(raw: &str) -> Option<f64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(value) = trimmed.parse::<f64>() {
        return value.is_finite().then_some(value);
    }
    let (number, multiplier) = if let Some(rest) = trimmed.strip_suffix("ms") {
        (rest.trim(), 0.001)
    } else {
        let rest = trimmed.strip_suffix('s')?;
        (rest.trim(), 1.0)
    };
    number
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
        .map(|value| value * multiplier)
}

fn parse_u32(raw: Option<&str>) -> Option<u32> {
    raw.and_then(|value| value.trim().parse::<u32>().ok())
}

fn css_escape_id(id: &str) -> String {
    let mut out = String::new();
    for (index, ch) in id.chars().enumerate() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            if index == 0 && ch.is_ascii_digit() {
                out.push('\\');
            }
            out.push(ch);
        } else {
            out.push('\\');
            out.push(ch);
        }
    }
    out
}

fn bool_attr(raw: Option<&str>) -> bool {
    match raw {
        None => false,
        Some(value) => {
            let trimmed = value.trim().to_ascii_lowercase();
            trimmed.is_empty() || !matches!(trimmed.as_str(), "false" | "0" | "no")
        }
    }
}

fn expressions_contain_reference(expr: &str) -> bool {
    expr.chars().any(|ch| ch.is_alphabetic() || ch == '_')
}

/// Evaluates `number`, `id`, `id + n`, `id - n`, `n + id` against known clip starts.
pub fn eval_expression(expr: &str, known: &HashMap<String, f64>) -> Option<f64> {
    let trimmed = expr.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(value) = parse_number(trimmed) {
        return Some(value);
    }
    if let Some(value) = known.get(trimmed) {
        return Some(*value);
    }
    // Split on spaced operators so identifiers with hyphens (el-1) stay intact.
    let mut parts: Vec<(char, &str)> = Vec::new();
    let mut rest = trimmed;
    let mut operator = '+';
    loop {
        let plus = rest.find(" + ");
        let minus = rest.find(" - ");
        let next = match (plus, minus) {
            (Some(p), Some(m)) => Some((p, m, '+')),
            (Some(p), None) => Some((p, usize::MAX, '+')),
            (None, Some(m)) => Some((usize::MAX, m, '-')),
            (None, None) => None,
        };
        let Some((p, m, op)) = next else {
            parts.push((operator, rest));
            break;
        };
        let (at, found_op) = if p < m { (p, '+') } else { (m, '-') };
        let _ = op;
        parts.push((operator, &rest[..at]));
        operator = found_op;
        rest = &rest[at + 3..];
    }
    let mut total = 0.0;
    for (index, (op, token)) in parts.into_iter().enumerate() {
        let token = token.trim();
        let value = if let Some(value) = parse_number(token) {
            value
        } else {
            let value = known.get(token)?;
            *value
        };
        if index == 0 {
            total = if op == '-' { -value } else { value };
        } else if op == '-' {
            total -= value;
        } else {
            total += value;
        }
    }
    Some(total)
}

/// Convenience wrapper for callers that only have a project path.
pub fn timeline_for_project(path: &Path, fps: f64, duration: f64) -> CoreResult<TimelineDoc> {
    parse_project_timeline(path, fps, duration).map_err(|error| match error.kind {
        TimelineErrorKind::Io => CoreError::io(
            path.join("index.html"),
            std::io::Error::other(error.message),
        ),
        _ => CoreError::InvalidName(error.message),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fixture_project() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test-fixtures/projects/tracks")
    }

    #[test]
    fn parses_tracks_fixture_with_ranges_flags_and_warnings() {
        let project = fixture_project();
        let doc = parse_project_timeline(&project, 30.0, 10.0).expect("fixture parses");
        assert_eq!(doc.composition.id, "tracks-fixture");
        assert_eq!(doc.composition.width, 1920);
        assert_eq!(doc.composition.height, 1080);
        assert_eq!(doc.composition.fps, Some(30.0));
        assert_eq!(doc.tracks.len(), 4);
        let ids: Vec<&str> = doc.tracks.iter().map(|track| track.id.as_str()).collect();
        assert_eq!(ids, ["track-0", "track-1", "track-2", "track-3"]);

        let scene = &doc.tracks[0];
        assert_eq!(scene.kind, TrackKind::Scene);
        assert_eq!(scene.clips.len(), 1);
        assert_eq!(scene.clips[0].id, "intro");
        assert_eq!(scene.clips[0].kind, ClipKind::Composition);
        assert_eq!(scene.clips[0].start, 0.0);
        assert_eq!(scene.clips[0].duration, 2.5);

        let overlay = &doc.tracks[1];
        assert_eq!(overlay.kind, TrackKind::Overlay);
        assert!(overlay.hidden);
        assert_eq!(overlay.clips.len(), 1);
        assert_eq!(overlay.clips[0].id, "overlay");
        assert!((overlay.clips[0].start - 1.0).abs() < 1e-9);
        assert_eq!(overlay.clips[0].duration, 1.5);

        let voice = &doc.tracks[2];
        assert_eq!(voice.kind, TrackKind::Voice);
        assert_eq!(voice.clips.len(), 1);
        assert_eq!(voice.clips[0].kind, ClipKind::Audio);
        assert!((voice.clips[0].start - 0.25).abs() < 1e-9);
        assert!((voice.clips[0].volume - 0.9).abs() < 1e-9);

        let music = &doc.tracks[3];
        assert_eq!(music.kind, TrackKind::Music);
        assert!(music.locked);
        assert!(music.muted);
        assert!(music.clips[0].muted);
        assert!(music.clips[0].locked);

        assert_eq!(doc.warnings.len(), 1);
        assert_eq!(doc.warnings[0].clip_id, "broken-expr");
        assert_eq!(doc.warnings[0].field, "data-start");
        assert_eq!(doc.warnings[0].expression, "missing + 1");
        assert!(doc.find_clip("broken-expr").is_none());
        assert_eq!(doc.clip_count(), 4);
        assert!((doc.duration - 4.0).abs() < 1e-9);
    }

    #[test]
    fn missing_root_and_track_index_return_typed_errors() {
        let err = parse_timeline_html(
            "<html><body><div id='x'></div></body></html>",
            Path::new("."),
            30.0,
            10.0,
        )
        .expect_err("no root");
        assert_eq!(err.kind, TimelineErrorKind::NoRootComposition);

        let html = r#"<div data-composition-id="x" data-duration="5"><div id="clip" data-start="0" data-duration="2">x</div></div>"#;
        let err = parse_timeline_html(html, Path::new("."), 30.0, 10.0).expect_err("missing index");
        assert_eq!(err.kind, TimelineErrorKind::MissingTrackIndex);
        assert!(err.message.contains("#clip"));

        let html = r#"<div data-composition-id="x" data-duration="5"><div id="clip" data-start="0" data-duration="2" data-track-index="oops">x</div></div>"#;
        let err = parse_timeline_html(html, Path::new("."), 30.0, 10.0).expect_err("invalid index");
        assert_eq!(err.kind, TimelineErrorKind::InvalidTrackIndex);
    }

    #[test]
    fn resolves_plain_references_and_arithmetic() {
        let mut known = HashMap::new();
        known.insert("intro".to_string(), 2.0);
        assert_eq!(eval_expression("intro", &known), Some(2.0));
        assert_eq!(eval_expression("intro + 2", &known), Some(4.0));
        assert_eq!(eval_expression("intro - 0.5", &known), Some(1.5));
        assert_eq!(eval_expression("3", &known), Some(3.0));
        assert_eq!(eval_expression("missing + 1", &known), None);
        known.insert("el-1".to_string(), 1.25);
        assert_eq!(eval_expression("el-1", &known), Some(1.25));
        assert_eq!(eval_expression("el-1 + 0.5", &known), Some(1.75));
    }
}
