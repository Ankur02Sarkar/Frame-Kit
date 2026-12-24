//! Safe minimal-diff editing of HyperFrames timeline clips (move, trim, flags, delete and track
//! reordering), with validation against the parsed timeline model.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::audio_clip::{
    attr_escape, find_composition_root, find_matching_close, find_tag_end, format_seconds,
    parse_seconds, root_duration, scan_attrs, set_attr, set_boolean, set_root_duration,
    skip_raw_content,
};
use crate::error::{CoreError, CoreResult};
use crate::project::MAX_DURATION_SECS;
use crate::timeline::{ClipKind, TimelineClip, TimelineDoc, parse_timeline_html};

pub const MIN_EDIT_CLIP_SECONDS: f64 = 0.1;

#[derive(Clone, Debug, Default)]
pub struct EditContext {
    pub base_dir: PathBuf,
    pub fps: f64,
    pub project_duration: f64,
    pub media_durations: BTreeMap<String, f64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ClipChanges {
    pub start: Option<f64>,
    pub duration: Option<f64>,
    pub source_in: Option<f64>,
    pub track_index: Option<i32>,
    pub muted: Option<bool>,
    pub hidden: Option<bool>,
    pub locked: Option<bool>,
}

impl ClipChanges {
    pub fn has_geometry(&self) -> bool {
        self.start.is_some()
            || self.duration.is_some()
            || self.source_in.is_some()
            || self.track_index.is_some()
    }

    pub fn is_empty(&self) -> bool {
        !self.has_geometry()
            && self.muted.is_none()
            && self.hidden.is_none()
            && self.locked.is_none()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct EditOutcome {
    pub html: String,
    pub clip: TimelineClip,
    pub project_duration: f64,
    pub extended: bool,
    pub detached_expressions: Vec<String>,
    pub summary: String,
}

#[derive(Clone, Debug)]
struct ElementSpan {
    open_start: usize,
    open_end: usize,
    close_end: usize,
}

fn tag_name(tag: &str) -> String {
    tag[1..]
        .trim_start_matches('/')
        .trim_start()
        .chars()
        .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '-')
        .collect::<String>()
        .to_ascii_lowercase()
}

fn is_void_tag(name: &str) -> bool {
    matches!(
        name,
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    )
}

fn tag_attr(tag: &str, name: &str) -> Option<String> {
    scan_attrs(tag).into_iter().find_map(|token| {
        if token.name.eq_ignore_ascii_case(name) {
            token
                .value_span
                .map(|(start, end)| tag[start..end].to_string())
        } else {
            None
        }
    })
}

fn tag_has_attr(tag: &str, name: &str) -> bool {
    scan_attrs(tag)
        .iter()
        .any(|token| token.name.eq_ignore_ascii_case(name))
}

/// Finds a clip element anywhere inside the composition root by its parser id (DOM `id`, or
/// `data-composition-id` when no `id` is present).
fn find_clip_element(html: &str, clip_id: &str) -> CoreResult<ElementSpan> {
    let (_, root_open_end, root_close_start, _, _) = find_composition_root(html)?;
    let mut cursor = root_open_end;
    while cursor < root_close_start {
        let Some(relative) = html[cursor..root_close_start].find('<') else {
            break;
        };
        let tag_start = cursor + relative;
        if html[tag_start..].starts_with("<!--") {
            if let Some(end) = html[tag_start..root_close_start].find("-->") {
                cursor = tag_start + end + 3;
                continue;
            }
            break;
        }
        if html[tag_start..].starts_with("<!") || html[tag_start..].starts_with("<?") {
            cursor = find_tag_end(html, tag_start).unwrap_or(root_close_start);
            continue;
        }
        if html[tag_start..].starts_with("</") {
            cursor = find_tag_end(html, tag_start).unwrap_or(root_close_start);
            continue;
        }
        let Some(tag_end) = find_tag_end(html, tag_start) else {
            break;
        };
        let tag = &html[tag_start..tag_end];
        let name = tag_name(tag);
        if let Some(skip_to) = skip_raw_content(html, &name, tag_end) {
            cursor = skip_to;
            continue;
        }
        let id_attr = tag_attr(tag, "id");
        let comp_attr = tag_attr(tag, "data-composition-id");
        let matches = id_attr.as_deref() == Some(clip_id)
            || (id_attr.is_none() && comp_attr.as_deref() == Some(clip_id));
        let self_closing = tag.trim_end().ends_with("/>") || is_void_tag(&name);
        if matches {
            if self_closing {
                return Ok(ElementSpan {
                    open_start: tag_start,
                    open_end: tag_end,
                    close_end: tag_end,
                });
            }
            let close_start = find_matching_close(html, &name, tag_end).ok_or_else(|| {
                CoreError::Timeline(format!(
                    "clip '{clip_id}' has no closing </{name}> tag in index.html"
                ))
            })?;
            let close_end = find_tag_end(html, close_start).unwrap_or(html.len());
            return Ok(ElementSpan {
                open_start: tag_start,
                open_end: tag_end,
                close_end,
            });
        }
        cursor = tag_end;
    }
    Err(CoreError::Timeline(format!(
        "timeline clip '{clip_id}' was not found in index.html"
    )))
}

fn set_flag(tag: &str, canonical: &str, aliases: &[&str], present: bool) -> String {
    let mut out = tag.to_string();
    if present {
        out = set_boolean(&out, canonical, true);
        for alias in aliases {
            out = set_attr(&out, alias, None);
        }
    } else {
        out = set_attr(&out, canonical, None);
        for alias in aliases {
            out = set_attr(&out, alias, None);
        }
    }
    out
}

fn is_expression_attr(tag: &str, name: &str) -> Option<String> {
    let raw = tag_attr(tag, name)?;
    let trimmed = raw.trim();
    if parse_seconds(trimmed).is_some() || trimmed.is_empty() {
        None
    } else {
        Some(format!("{name}=\"{trimmed}\""))
    }
}

fn parse_doc(html: &str, ctx: &EditContext, project_duration: f64) -> CoreResult<TimelineDoc> {
    parse_timeline_html(html, &ctx.base_dir, ctx.fps, project_duration)
        .map_err(|error| CoreError::Timeline(error.to_string()))
}

fn close_enough(left: f64, right: f64) -> bool {
    (left - right).abs() <= 0.0015
}

fn validate_no_overlap(doc: &TimelineDoc) -> CoreResult<()> {
    for track in &doc.tracks {
        let mut clips: Vec<&TimelineClip> = track.clips.iter().collect();
        clips.sort_by(|left, right| {
            left.start
                .partial_cmp(&right.start)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| left.id.cmp(&right.id))
        });
        for pair in clips.windows(2) {
            let previous = pair[0];
            let next = pair[1];
            if next.start < previous.end() - 0.0005 {
                return Err(CoreError::Timeline(format!(
                    "clips '{}' and '{}' would overlap on track {} ({} s ends at {}, next starts at {})",
                    previous.id,
                    next.id,
                    track.index + 1,
                    previous.id,
                    format_seconds(previous.end()),
                    format_seconds(next.start)
                )));
            }
        }
    }
    Ok(())
}

fn validate_no_new_warnings(before: &TimelineDoc, after: &TimelineDoc) -> CoreResult<()> {
    let existing: Vec<(String, String, String)> = before
        .warnings
        .iter()
        .map(|warning| {
            (
                warning.clip_id.clone(),
                warning.field.clone(),
                warning.expression.clone(),
            )
        })
        .collect();
    for warning in &after.warnings {
        let key = (
            warning.clip_id.clone(),
            warning.field.clone(),
            warning.expression.clone(),
        );
        if !existing.contains(&key) {
            return Err(CoreError::Timeline(format!(
                "edit would leave a timing expression unresolved: {}",
                warning.message
            )));
        }
    }
    Ok(())
}

fn clip_selector(doc: &TimelineDoc, clip_id: &str) -> Option<String> {
    doc.find_clip(clip_id)
        .and_then(|clip| clip.selector.clone())
}

pub fn apply_clip_changes(
    html: &str,
    clip_id: &str,
    changes: &ClipChanges,
    ctx: &EditContext,
) -> CoreResult<EditOutcome> {
    if changes.is_empty() {
        return Err(CoreError::Timeline("no changes were requested".into()));
    }
    let before = parse_doc(html, ctx, ctx.project_duration)?;
    let source = before.find_clip(clip_id).cloned().ok_or_else(|| {
        CoreError::Timeline(format!(
            "clip '{clip_id}' is not an editable resolved timeline clip"
        ))
    })?;
    let selector = clip_selector(&before, clip_id).ok_or_else(|| {
        CoreError::Timeline(format!(
            "clip '{clip_id}' has no DOM id or data-composition-id, so it cannot be edited"
        ))
    })?;
    let _ = selector;
    let span = find_clip_element(html, clip_id)?;
    let tag = &html[span.open_start..span.open_end];
    if source.locked {
        let only_unlock = changes.locked == Some(false)
            && !changes.has_geometry()
            && changes.muted.is_none()
            && changes.hidden.is_none();
        if !only_unlock {
            return Err(CoreError::Timeline(format!(
                "clip '{clip_id}' is locked — unlock it before editing"
            )));
        }
    }

    let start = changes.start.unwrap_or(source.start);
    let duration = changes.duration.unwrap_or(source.duration);
    let source_in = changes.source_in.unwrap_or(source.source_in);
    let track_index = changes.track_index.unwrap_or(source.track_index);

    if !start.is_finite() || start < 0.0 {
        return Err(CoreError::Timeline(
            "clip start must be zero or greater".into(),
        ));
    }
    if !duration.is_finite() || duration < MIN_EDIT_CLIP_SECONDS {
        return Err(CoreError::Timeline(format!(
            "clip duration must be at least {MIN_EDIT_CLIP_SECONDS} s"
        )));
    }
    if !source_in.is_finite() || source_in < 0.0 {
        return Err(CoreError::Timeline(
            "trim-in offset must be zero or greater".into(),
        ));
    }
    if start + duration > MAX_DURATION_SECS {
        return Err(CoreError::Timeline(format!(
            "clip would end at {} s, past the {MAX_DURATION_SECS:.0} s maximum",
            format_seconds(start + duration)
        )));
    }
    if changes.source_in.is_some() && !matches!(source.kind, ClipKind::Audio | ClipKind::Video) {
        return Err(CoreError::Timeline(
            "only audio and video clips have a source trim offset".into(),
        ));
    }
    if track_index < 0 {
        return Err(CoreError::Timeline(
            "track index must be zero or greater".into(),
        ));
    }
    if let Some(src) = source.src.as_deref()
        && matches!(source.kind, ClipKind::Audio | ClipKind::Video)
        && let Some(limit) = ctx.media_durations.get(src).copied()
        && limit > 0.0
        && source_in + duration > limit + 0.005
    {
        return Err(CoreError::Timeline(format!(
            "trim ends at {} s but the source media is only {} s long",
            format_seconds(source_in + duration),
            format_seconds(limit)
        )));
    }
    if changes.track_index.is_some()
        && track_index != source.track_index
        && let Some(target) = before
            .tracks
            .iter()
            .find(|track| track.index == track_index)
        && (target.locked || target.hidden)
    {
        return Err(CoreError::Timeline(format!(
            "target track {} is locked or hidden",
            track_index + 1
        )));
    }

    let mut detached = Vec::new();
    let mut new_tag = tag.to_string();
    if let Some(value) = changes.start {
        if is_expression_attr(&new_tag, "data-start").is_some() {
            detached.push(is_expression_attr(&new_tag, "data-start").unwrap_or_default());
        }
        if tag_has_attr(&new_tag, "data-end") && changes.duration.is_none() {
            new_tag = set_attr(
                &new_tag,
                "data-duration",
                Some(&format_seconds(source.duration)),
            );
            new_tag = set_attr(&new_tag, "data-end", None);
        }
        new_tag = set_attr(&new_tag, "data-start", Some(&format_seconds(value)));
    }
    if let Some(value) = changes.duration {
        if is_expression_attr(&new_tag, "data-duration").is_some() {
            detached.push(is_expression_attr(&new_tag, "data-duration").unwrap_or_default());
        }
        if let Some(expr) = is_expression_attr(&new_tag, "data-end") {
            detached.push(expr);
        }
        new_tag = set_attr(&new_tag, "data-duration", Some(&format_seconds(value)));
        new_tag = set_attr(&new_tag, "data-end", None);
    }
    if let Some(value) = changes.source_in {
        if is_expression_attr(&new_tag, "data-media-start").is_some() {
            detached.push(is_expression_attr(&new_tag, "data-media-start").unwrap_or_default());
        }
        if value > 0.0005 {
            new_tag = set_attr(&new_tag, "data-media-start", Some(&format_seconds(value)));
        } else {
            new_tag = set_attr(&new_tag, "data-media-start", None);
        }
    }
    if let Some(value) = changes.track_index {
        new_tag = set_attr(&new_tag, "data-track-index", Some(&value.to_string()));
    }
    if let Some(value) = changes.muted {
        new_tag = set_flag(&new_tag, "muted", &["data-muted"], value);
    }
    if let Some(value) = changes.hidden {
        new_tag = set_flag(&new_tag, "hidden", &["data-hidden"], value);
    }
    if let Some(value) = changes.locked {
        new_tag = set_flag(&new_tag, "data-locked", &["locked"], value);
    }

    let mut candidate = String::with_capacity(html.len() + 32);
    candidate.push_str(&html[..span.open_start]);
    candidate.push_str(&new_tag);
    candidate.push_str(&html[span.open_end..]);

    let old_root_duration = root_duration(&candidate).unwrap_or(ctx.project_duration);
    let end = start + duration;
    let mut project_duration = ctx.project_duration.max(old_root_duration);
    let extended = end > old_root_duration + 0.0005;
    if extended {
        project_duration = ((end * 100.0).ceil() / 100.0).min(MAX_DURATION_SECS);
        candidate = set_root_duration(&candidate, project_duration);
    }

    let after = parse_doc(&candidate, ctx, project_duration)?;
    validate_no_new_warnings(&before, &after)?;
    let updated = after.find_clip(clip_id).cloned().ok_or_else(|| {
        CoreError::Timeline(format!(
            "edit would make clip '{clip_id}' unresolved or unparsable"
        ))
    })?;
    if !close_enough(updated.start, start)
        || !close_enough(updated.duration, duration)
        || !close_enough(updated.source_in, source_in)
        || updated.track_index != track_index
    {
        return Err(CoreError::Timeline(
            "clip timing attributes did not round-trip through the timeline parser".into(),
        ));
    }
    if let Some(locked) = changes.locked
        && updated.locked != locked
    {
        return Err(CoreError::Timeline(format!(
            "clip '{clip_id}' lock is controlled by its track section — unlock the track first"
        )));
    }
    if let Some(muted) = changes.muted
        && !muted
        && source.muted
        && updated.muted
    {
        return Err(CoreError::Timeline(format!(
            "clip '{clip_id}' mute is controlled by its track section"
        )));
    }
    if let Some(hidden) = changes.hidden
        && !hidden
        && source.hidden
        && updated.hidden
    {
        return Err(CoreError::Timeline(format!(
            "clip '{clip_id}' visibility is controlled by its track section"
        )));
    }
    validate_no_overlap(&after)?;

    let mut summary_parts = Vec::new();
    if !close_enough(start, source.start) || !close_enough(duration, source.duration) {
        summary_parts.push(format!(
            "{}–{} s",
            format_seconds(start),
            format_seconds(end)
        ));
    }
    if track_index != source.track_index {
        summary_parts.push(format!(
            "track {} → {}",
            source.track_index + 1,
            track_index + 1
        ));
    }
    if changes.muted.is_some() {
        summary_parts.push(if updated.muted {
            "muted".into()
        } else {
            "unmuted".into()
        });
    }
    if changes.hidden.is_some() {
        summary_parts.push(if updated.hidden {
            "hidden".into()
        } else {
            "shown".into()
        });
    }
    if changes.locked.is_some() {
        summary_parts.push(if source.locked {
            "unlocked".into()
        } else {
            "locked".into()
        });
    }
    if summary_parts.is_empty() {
        summary_parts.push("updated".into());
    }
    Ok(EditOutcome {
        html: candidate,
        clip: updated,
        project_duration,
        extended,
        detached_expressions: detached,
        summary: summary_parts.join(", "),
    })
}

fn references_identifier(expr: &str, id: &str) -> bool {
    let mut token = String::new();
    let flush = |token: &mut String| -> bool {
        let matched = token == id;
        token.clear();
        matched
    };
    for ch in expr.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            token.push(ch);
        } else if flush(&mut token) {
            return true;
        }
    }
    !token.is_empty() && token == id
}

fn clip_element_expression_references(html: &str, deleted_id: &str) -> CoreResult<Option<String>> {
    let (_, root_open_end, root_close_start, _, _) = find_composition_root(html)?;
    let mut cursor = root_open_end;
    while cursor < root_close_start {
        let Some(relative) = html[cursor..root_close_start].find('<') else {
            break;
        };
        let tag_start = cursor + relative;
        if html[tag_start..].starts_with("<!--") {
            if let Some(end) = html[tag_start..root_close_start].find("-->") {
                cursor = tag_start + end + 3;
                continue;
            }
            break;
        }
        let Some(tag_end) = find_tag_end(html, tag_start) else {
            break;
        };
        let tag = &html[tag_start..tag_end];
        if !tag.starts_with("</") {
            let id = tag_attr(tag, "id")
                .or_else(|| tag_attr(tag, "data-composition-id"))
                .unwrap_or_default();
            if id != deleted_id {
                for attr in [
                    "data-start",
                    "data-duration",
                    "data-end",
                    "data-media-start",
                ] {
                    if let Some(value) = tag_attr(tag, attr)
                        && references_identifier(&value, deleted_id)
                    {
                        return Ok(Some(format!("{} ({attr}=\"{value}\")", id)));
                    }
                }
            }
        }
        cursor = tag_end;
    }
    Ok(None)
}

pub fn delete_clip(html: &str, clip_id: &str, ctx: &EditContext) -> CoreResult<EditOutcome> {
    let before = parse_doc(html, ctx, ctx.project_duration)?;
    let source = before.find_clip(clip_id).cloned().ok_or_else(|| {
        CoreError::Timeline(format!(
            "clip '{clip_id}' is not an editable resolved timeline clip"
        ))
    })?;
    if source.locked {
        return Err(CoreError::Timeline(format!(
            "clip '{clip_id}' is locked — unlock it before deleting"
        )));
    }
    if let Some(referencing) = clip_element_expression_references(html, clip_id)? {
        return Err(CoreError::Timeline(format!(
            "clip '{clip_id}' is referenced by {referencing}; update that expression before deleting it"
        )));
    }
    let span = find_clip_element(html, clip_id)?;
    let start = span.open_start;
    let end = span.close_end;
    let line_start = html[..start].rfind('\n').map_or(0, |index| index + 1);
    let line_prefix = &html[line_start..start];
    let bytes = html.as_bytes();
    let mut tail = end;
    while tail < html.len() && (bytes[tail] == b' ' || bytes[tail] == b'\t') {
        tail += 1;
    }
    let line_only = line_prefix.chars().all(char::is_whitespace)
        && (tail == html.len() || bytes[tail] == b'\n' || bytes[tail] == b'\r');
    let (remove_start, remove_end) = if line_only {
        let mut remove_end = tail;
        while remove_end < html.len() && (bytes[remove_end] == b'\r' || bytes[remove_end] == b'\n')
        {
            remove_end += 1;
        }
        (line_start, remove_end)
    } else {
        (start, end)
    };
    let removed_clip = source;
    let mut candidate = String::with_capacity(html.len());
    candidate.push_str(&html[..remove_start]);
    candidate.push_str(&html[remove_end..]);
    let after = parse_doc(&candidate, ctx, ctx.project_duration)?;
    if after.find_clip(clip_id).is_some() {
        return Err(CoreError::Timeline(format!(
            "clip '{clip_id}' could not be removed"
        )));
    }
    validate_no_new_warnings(&before, &after)?;
    validate_no_overlap(&after)?;
    let summary = format!("deleted '{}'", removed_clip.label);
    Ok(EditOutcome {
        html: candidate,
        clip: removed_clip,
        project_duration: ctx.project_duration,
        extended: false,
        detached_expressions: Vec::new(),
        summary,
    })
}

/// Swaps `track_index` with its adjacent track in the sorted lane order (`direction` -1 or +1).
pub fn reorder_track(
    html: &str,
    track_index: i32,
    direction: i32,
    ctx: &EditContext,
) -> CoreResult<EditOutcome> {
    if direction != -1 && direction != 1 {
        return Err(CoreError::Timeline(
            "track direction must be -1 (up) or 1 (down)".into(),
        ));
    }
    let before = parse_doc(html, ctx, ctx.project_duration)?;
    let mut indexes: Vec<i32> = before.tracks.iter().map(|track| track.index).collect();
    indexes.sort_unstable();
    let Some(position) = indexes.iter().position(|value| *value == track_index) else {
        return Err(CoreError::Timeline(format!(
            "track {track_index} does not exist"
        )));
    };
    let target_position = position as i32 + direction;
    if target_position < 0 || target_position as usize >= indexes.len() {
        return Err(CoreError::Timeline(
            "track is already at the edge of the timeline".into(),
        ));
    }
    let other = indexes[target_position as usize];
    let source_track = before
        .tracks
        .iter()
        .find(|track| track.index == track_index)
        .cloned()
        .ok_or_else(|| CoreError::Timeline("track not found".into()))?;
    let target_track = before
        .tracks
        .iter()
        .find(|track| track.index == other)
        .cloned()
        .ok_or_else(|| CoreError::Timeline("target track not found".into()))?;
    if source_track.locked || target_track.locked {
        return Err(CoreError::Timeline(
            "locked tracks cannot be reordered".into(),
        ));
    }
    let (_, root_open_end, root_close_start, _, _) = find_composition_root(html)?;
    let mut replacements: Vec<(usize, usize, String)> = Vec::new();
    let mut cursor = 0usize;
    while cursor < html.len() {
        let Some(relative) = html[cursor..].find('<') else {
            break;
        };
        let tag_start = cursor + relative;
        if html[tag_start..].starts_with("<!--") {
            if let Some(end) = html[tag_start..].find("-->") {
                cursor = tag_start + end + 3;
                continue;
            }
            break;
        }
        let Some(tag_end) = find_tag_end(html, tag_start) else {
            break;
        };
        let inside = tag_start >= root_open_end && tag_end <= root_close_start;
        let tag = &html[tag_start..tag_end];
        if inside
            && !tag.starts_with("</")
            && let Some(raw) = tag_attr(tag, "data-track-index")
            && let Ok(value) = raw.trim().parse::<i32>()
            && (value == track_index || value == other)
        {
            let next = if value == track_index {
                other
            } else {
                track_index
            };
            let rewritten = set_attr(tag, "data-track-index", Some(&next.to_string()));
            replacements.push((tag_start, tag_end, rewritten));
        }
        cursor = tag_end;
    }
    let mut candidate = String::with_capacity(html.len() + 32);
    let mut position = 0usize;
    for (start, end, replacement) in replacements {
        candidate.push_str(&html[position..start]);
        candidate.push_str(&replacement);
        position = end;
    }
    candidate.push_str(&html[position..]);
    let after = parse_doc(&candidate, ctx, ctx.project_duration)?;
    validate_no_new_warnings(&before, &after)?;
    validate_no_overlap(&after)?;
    let after_tracks: Vec<i32> = after.tracks.iter().map(|track| track.index).collect();
    if !after_tracks.contains(&track_index) || !after_tracks.contains(&other) {
        return Err(CoreError::Timeline(
            "track reorder did not preserve both lanes".into(),
        ));
    }
    let clip = source_track
        .clips
        .first()
        .and_then(|first| after.find_clip(&first.id))
        .cloned()
        .or_else(|| {
            after
                .tracks
                .first()
                .and_then(|track| track.clips.first())
                .cloned()
        })
        .ok_or_else(|| CoreError::Timeline("no clips remain after track reorder".into()))?;
    Ok(EditOutcome {
        html: candidate,
        clip,
        project_duration: ctx.project_duration,
        extended: false,
        detached_expressions: Vec::new(),
        summary: format!(
            "moved track {} {}",
            track_index + 1,
            if direction < 0 { "up" } else { "down" }
        ),
    })
}

/// Rewrites a single attribute value safely (used by tests/tools for escaping checks).
pub fn escape_selector_attr(value: &str) -> String {
    attr_escape(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timeline::parse_timeline_html;

    fn ctx(root: &std::path::Path) -> EditContext {
        EditContext {
            base_dir: root.to_path_buf(),
            fps: 30.0,
            project_duration: 10.0,
            media_durations: BTreeMap::new(),
        }
    }

    fn html() -> String {
        "<div id=\"root\" data-composition-id=\"main\" data-duration=\"10\">\n  <div id=\"a\" class=\"clip\" data-start=\"0\" data-duration=\"2\" data-track-index=\"0\">A</div>\n  <!-- keep -->\n  <div id=\"b\" class=\"clip\" data-start=\"3\" data-duration=\"2\" data-track-index=\"1\">B</div>\n</div>\n".into()
    }

    #[test]
    fn move_trim_and_flags_preserve_markup() {
        let dir = std::env::temp_dir();
        let c = ctx(&dir);
        let moved = apply_clip_changes(
            &html(),
            "a",
            &ClipChanges {
                start: Some(1.0),
                duration: Some(1.5),
                track_index: Some(1),
                ..ClipChanges::default()
            },
            &c,
        )
        .unwrap();
        assert!(moved.html.contains("<!-- keep -->"));
        let doc = parse_timeline_html(&moved.html, &dir, 30.0, 10.0).unwrap();
        let a = doc.find_clip("a").unwrap();
        assert!((a.start - 1.0).abs() < 1e-6);
        assert!((a.duration - 1.5).abs() < 1e-6);
        assert_eq!(a.track_index, 1);
        assert_eq!(a.selector.as_deref(), Some("#a"));

        let flagged = apply_clip_changes(
            &moved.html,
            "a",
            &ClipChanges {
                muted: Some(true),
                hidden: Some(true),
                locked: Some(true),
                ..ClipChanges::default()
            },
            &c,
        )
        .unwrap();
        assert!(flagged.html.contains(" muted"));
        assert!(flagged.html.contains(" hidden"));
        assert!(flagged.html.contains("data-locked"));
        let doc = parse_timeline_html(&flagged.html, &dir, 30.0, 10.0).unwrap();
        let a = doc.find_clip("a").unwrap();
        assert!(a.muted && a.hidden && a.locked);
        assert!(
            apply_clip_changes(
                &flagged.html,
                "a",
                &ClipChanges {
                    start: Some(0.0),
                    ..ClipChanges::default()
                },
                &c
            )
            .is_err()
        );
        let unlocked = apply_clip_changes(
            &flagged.html,
            "a",
            &ClipChanges {
                locked: Some(false),
                ..ClipChanges::default()
            },
            &c,
        )
        .unwrap();
        assert!(
            !parse_timeline_html(&unlocked.html, &dir, 30.0, 10.0)
                .unwrap()
                .find_clip("a")
                .unwrap()
                .locked
        );
    }

    #[test]
    fn invalid_overlap_out_of_range_and_expression_reference_are_rejected() {
        let dir = std::env::temp_dir();
        let c = ctx(&dir);
        // Overlap on the same lane.
        let err = apply_clip_changes(
            &html(),
            "b",
            &ClipChanges {
                start: Some(1.0),
                track_index: Some(0),
                ..ClipChanges::default()
            },
            &c,
        )
        .unwrap_err();
        assert!(err.to_string().contains("overlap"));
        // Duration too short / negative start.
        assert!(
            apply_clip_changes(
                &html(),
                "a",
                &ClipChanges {
                    duration: Some(0.01),
                    ..ClipChanges::default()
                },
                &c
            )
            .is_err()
        );
        assert!(
            apply_clip_changes(
                &html(),
                "a",
                &ClipChanges {
                    start: Some(-1.0),
                    ..ClipChanges::default()
                },
                &c
            )
            .is_err()
        );
        // Touching clips on one track are allowed.
        let touching = apply_clip_changes(
            &html(),
            "b",
            &ClipChanges {
                start: Some(2.0),
                track_index: Some(0),
                ..ClipChanges::default()
            },
            &c,
        )
        .unwrap();
        assert!(touching.html.contains("data-start=\"2\""));

        // Expression reference blocks deletion.
        let expr = "<div data-composition-id=\"main\" data-duration=\"10\">\n  <div id=\"intro\" class=\"clip\" data-start=\"0\" data-duration=\"2\" data-track-index=\"0\"></div>\n  <div id=\"later\" class=\"clip\" data-start=\"intro + 1\" data-duration=\"2\" data-track-index=\"1\"></div>\n</div>";
        let err = delete_clip(expr, "intro", &c).unwrap_err();
        assert!(err.to_string().contains("referenced by later"));
        let del = delete_clip(&html(), "a", &c).unwrap();
        assert!(!del.html.contains("id=\"a\""));
        assert!(del.html.contains("<!-- keep -->"));
    }

    #[test]
    fn delete_blocks_expression_reference_and_reorder_swaps_lanes() {
        let dir = std::env::temp_dir();
        let c = ctx(&dir);
        let reordered = reorder_track(&html(), 0, 1, &c).unwrap();
        let doc = parse_timeline_html(&reordered.html, &dir, 30.0, 10.0).unwrap();
        assert_eq!(doc.find_clip("a").unwrap().track_index, 1);
        assert_eq!(doc.find_clip("b").unwrap().track_index, 0);
        assert!(reorder_track(&html(), 0, -1, &c).is_err());
    }
}
