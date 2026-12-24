//! Quote-aware HTML scanning and minimal-diff editing of root-level HyperFrames `<audio>`
//! clips. Shared by voiceover insertion and music/audio timeline edits.

use crate::error::{CoreError, CoreResult};
use crate::timeline::{ClipKind, TimelineDoc};

pub const MIN_CLIP_SECONDS: f64 = 0.1;

#[derive(Clone, Debug, PartialEq)]
pub struct AudioClipSpec {
    pub id: String,
    pub src: String,
    pub start: f64,
    pub duration: f64,
    pub media_start: f64,
    pub track_index: i32,
    pub volume: f32,
    pub name: Option<String>,
    pub muted: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AudioClipChanges {
    pub start: Option<f64>,
    pub duration: Option<f64>,
    pub media_start: Option<f64>,
    pub volume: Option<f32>,
    pub muted: Option<bool>,
    pub src: Option<String>,
    pub name: Option<Option<String>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AudioClipInfo {
    pub id: String,
    pub src: String,
    pub start: f64,
    pub duration: f64,
    pub media_start: f64,
    pub track_index: i32,
    pub volume: f32,
    pub muted: bool,
    pub name: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioLaneKind {
    Music,
    Voice,
}

impl AudioClipInfo {
    pub fn end(&self) -> f64 {
        self.start + self.duration
    }
}

#[derive(Clone, Debug)]
pub struct AudioElementSpan {
    pub open_start: usize,
    pub open_end: usize,
    pub close_start: usize,
    pub close_end: usize,
    pub id: Option<String>,
}

// ---------------------------------------------------------------------------
// Tag / markup scanning
// ---------------------------------------------------------------------------

pub fn find_tag_end(html: &str, start: usize) -> Option<usize> {
    let bytes = html.as_bytes();
    let mut index = start;
    let mut quote: Option<u8> = None;
    while index < bytes.len() {
        let byte = bytes[index];
        if let Some(active) = quote {
            if byte == active {
                quote = None;
            }
        } else if byte == b'"' || byte == b'\'' {
            quote = Some(byte);
        } else if byte == b'>' {
            return Some(index + 1);
        }
        index += 1;
    }
    None
}

pub(crate) fn skip_raw_content(html: &str, tag: &str, tag_end: usize) -> Option<usize> {
    let lower = tag.to_ascii_lowercase();
    if lower != "script" && lower != "style" && lower != "template" {
        return None;
    }
    let close = format!("</{lower}");
    html[tag_end..]
        .find(&close)
        .map(|offset| tag_end + offset + close.len())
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

/// Returns the byte span `(open_start, open_end, close_start, close_end, tag_name)` of the element
/// whose opening tag contains `data-composition-id`.
pub fn find_composition_root(html: &str) -> CoreResult<(usize, usize, usize, usize, String)> {
    let mut cursor = 0usize;
    while let Some(relative) = html[cursor..].find('<') {
        let tag_start = cursor + relative;
        if html[tag_start..].starts_with("<!--") {
            if let Some(end) = html[tag_start..].find("-->") {
                cursor = tag_start + end + 3;
                continue;
            }
            break;
        }
        if html[tag_start..].starts_with("<!") || html[tag_start..].starts_with("<?") {
            cursor = find_tag_end(html, tag_start).unwrap_or(html.len());
            continue;
        }
        if html[tag_start..].starts_with("</") {
            cursor = find_tag_end(html, tag_start).unwrap_or(html.len());
            continue;
        }
        let Some(tag_end) = find_tag_end(html, tag_start) else {
            break;
        };
        let tag = &html[tag_start..tag_end];
        let name = tag_name(tag);
        if name.is_empty() {
            cursor = tag_end;
            continue;
        }
        if let Some(skip_to) = skip_raw_content(html, &name, tag_end) {
            cursor = skip_to;
            continue;
        }
        let lower_tag = tag.to_ascii_lowercase();
        if lower_tag.contains("data-composition-id")
            && let Some(close_start) = find_matching_close(html, &name, tag_end)
        {
            let close_end = find_tag_end(html, close_start).unwrap_or(html.len());
            return Ok((tag_start, tag_end, close_start, close_end, name));
        }
        cursor = tag_end;
    }
    Err(CoreError::Audio(
        "index.html has no element with data-composition-id".into(),
    ))
}

pub fn find_matching_close(html: &str, name: &str, mut cursor: usize) -> Option<usize> {
    let mut depth = 1usize;
    let open_prefix = format!("<{name}");
    let close_prefix = format!("</{name}");
    while cursor < html.len() {
        let next = html[cursor..].find('<')?;
        let tag_start = cursor + next;
        if html[tag_start..].starts_with("<!--") {
            cursor = tag_start + html[tag_start..].find("-->")? + 3;
            continue;
        }
        if html[tag_start..].starts_with("<!") || html[tag_start..].starts_with("<?") {
            cursor = find_tag_end(html, tag_start)?;
            continue;
        }
        let tag_end = find_tag_end(html, tag_start)?;
        if html[tag_start..].starts_with("</") {
            let lower: String = html[tag_start..]
                .chars()
                .take(close_prefix.len() + 8)
                .collect::<String>()
                .to_ascii_lowercase();
            if lower.starts_with(&close_prefix) {
                let after = html[tag_start + close_prefix.len()..].chars().next();
                if after.is_some_and(|ch| ch.is_ascii_alphanumeric() || ch == '-') {
                    cursor = tag_end;
                    continue;
                }
                depth -= 1;
                if depth == 0 {
                    return Some(tag_start);
                }
            }
            cursor = tag_end;
            continue;
        }
        let name = tag_name(&html[tag_start..tag_end]);
        if let Some(skip_to) = skip_raw_content(html, &name, tag_end) {
            cursor = skip_to;
            continue;
        }
        let lower: String = html[tag_start..tag_end].to_ascii_lowercase();
        if lower.starts_with(&open_prefix) {
            let next_char = html[tag_start + open_prefix.len()..].chars().next();
            if !next_char.is_some_and(|ch| ch.is_ascii_alphanumeric() || ch == '-') {
                let self_closing = lower.trim_end().ends_with("/>") || is_void_tag(&name);
                if !self_closing {
                    depth += 1;
                }
            }
        }
        cursor = tag_end;
    }
    None
}

// ---------------------------------------------------------------------------
// Attribute tokenizer over an opening tag
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct AttrToken {
    pub name: String,
    pub full_start: usize,
    pub full_end: usize,
    pub value_span: Option<(usize, usize)>,
    pub quote: Option<u8>,
}

/// Scans attributes inside an opening tag (e.g. `<audio id="x" muted>`).
pub fn scan_attrs(tag: &str) -> Vec<AttrToken> {
    let bytes = tag.as_bytes();
    let mut out = Vec::new();
    let mut index = 1usize;
    while index < bytes.len() && !bytes[index].is_ascii_whitespace() && bytes[index] != b'>' {
        index += 1;
    }
    let tag_end = tag
        .rfind('>')
        .unwrap_or(tag.len())
        .saturating_sub(usize::from(tag.trim_end().ends_with("/>")));
    while index < tag_end {
        while index < tag_end && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index >= tag_end || bytes[index] == b'/' {
            break;
        }
        let full_start = index;
        let name_start = index;
        while index < tag_end
            && !bytes[index].is_ascii_whitespace()
            && bytes[index] != b'='
            && bytes[index] != b'>'
            && bytes[index] != b'/'
        {
            index += 1;
        }
        if index == name_start {
            index += 1;
            continue;
        }
        let name = tag[name_start..index].to_string();
        let mut cursor = index;
        while cursor < tag_end && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        if cursor < tag_end && bytes[cursor] == b'=' {
            cursor += 1;
            while cursor < tag_end && bytes[cursor].is_ascii_whitespace() {
                cursor += 1;
            }
            if cursor < tag_end && (bytes[cursor] == b'"' || bytes[cursor] == b'\'') {
                let quote = bytes[cursor];
                let value_start = cursor + 1;
                let mut value_end = value_start;
                while value_end < tag.len() && bytes[value_end] != quote {
                    value_end += 1;
                }
                let full_end = (value_end + 1).min(tag.len());
                out.push(AttrToken {
                    name,
                    full_start,
                    full_end,
                    value_span: Some((value_start, value_end)),
                    quote: Some(quote),
                });
                index = full_end;
            } else {
                let value_start = cursor;
                let mut value_end = cursor;
                while value_end < tag_end
                    && !bytes[value_end].is_ascii_whitespace()
                    && bytes[value_end] != b'>'
                {
                    value_end += 1;
                }
                out.push(AttrToken {
                    name,
                    full_start,
                    full_end: value_end,
                    value_span: Some((value_start, value_end)),
                    quote: None,
                });
                index = value_end;
            }
        } else {
            out.push(AttrToken {
                name,
                full_start,
                full_end: index,
                value_span: None,
                quote: None,
            });
        }
    }
    out
}

pub fn attr_value_span(tag: &str, name: &str) -> Option<(usize, usize)> {
    scan_attrs(tag)
        .into_iter()
        .find(|token| token.name.eq_ignore_ascii_case(name))
        .and_then(|token| token.value_span)
}

pub fn attr_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Formats a positive seconds value with up to millisecond precision and no trailing zeros.
pub fn format_seconds(value: f64) -> String {
    let rounded = (value.max(0.0) * 1000.0).round() / 1000.0;
    if (rounded - rounded.round()).abs() < 1e-9 {
        format!("{}", rounded.round() as i64)
    } else {
        let text = format!("{rounded:.3}");
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

pub fn parse_seconds(value: &str) -> Option<f64> {
    value
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
}

fn attr_string(tag: &str, name: &str) -> Option<String> {
    let (start, end) = attr_value_span(tag, name)?;
    Some(tag[start..end].to_string())
}

pub(crate) fn set_attr(tag: &str, name: &str, value: Option<&str>) -> String {
    let tokens = scan_attrs(tag);
    let existing = tokens
        .iter()
        .find(|token| token.name.eq_ignore_ascii_case(name));
    match (existing, value) {
        (Some(token), Some(value)) => {
            let escaped = attr_escape(value);
            match (token.value_span, token.quote) {
                (Some((start, end)), Some(_)) => {
                    let mut out = String::with_capacity(tag.len() + escaped.len());
                    out.push_str(&tag[..start]);
                    out.push_str(&escaped);
                    out.push_str(&tag[end..]);
                    out
                }
                (Some((start, end)), None) => {
                    let mut out = String::with_capacity(tag.len() + escaped.len());
                    out.push_str(&tag[..start]);
                    out.push('"');
                    out.push_str(&escaped);
                    out.push('"');
                    out.push_str(&tag[end..]);
                    out
                }
                (None, _) => {
                    let replacement =
                        format!("{}=\"{}\"", &tag[token.full_start..token.full_end], escaped);
                    let mut out = String::with_capacity(tag.len() + replacement.len());
                    out.push_str(&tag[..token.full_start]);
                    out.push_str(&replacement);
                    out.push_str(&tag[token.full_end..]);
                    out
                }
            }
        }
        (Some(token), None) => {
            let mut start = token.full_start;
            let bytes = tag.as_bytes();
            let mut end = token.full_end;
            while start > 0 && bytes[start - 1].is_ascii_whitespace() && bytes[start - 1] != b'\n' {
                start -= 1;
            }
            if start == token.full_start && start > 0 && bytes[start - 1] == b'\n' {
                while end < bytes.len() && (bytes[end] == b' ' || bytes[end] == b'\t') {
                    end += 1;
                }
                if end < bytes.len() && bytes[end] == b'\n' {
                    end += 1;
                }
                start -= 1;
            }
            let mut out = String::with_capacity(tag.len());
            out.push_str(&tag[..start]);
            out.push_str(&tag[end..]);
            out
        }
        (None, Some(value)) => {
            let escaped = attr_escape(value);
            let insert = format!(" {name}=\"{escaped}\"");
            let mut at = tag.rfind('>').unwrap_or(tag.len());
            if at > 0 && tag.as_bytes()[at - 1] == b'/' {
                at -= 1;
            }
            while at > 0 && tag.as_bytes()[at - 1].is_ascii_whitespace() {
                at -= 1;
            }
            let mut out = String::with_capacity(tag.len() + insert.len());
            out.push_str(&tag[..at]);
            out.push_str(&insert);
            out.push_str(&tag[at..]);
            out
        }
        (None, None) => tag.to_string(),
    }
}

pub(crate) fn set_boolean(tag: &str, name: &str, present: bool) -> String {
    let exists = scan_attrs(tag)
        .iter()
        .any(|token| token.name.eq_ignore_ascii_case(name));
    if present {
        if exists {
            tag.to_string()
        } else {
            let mut at = tag.rfind('>').unwrap_or(tag.len());
            if at > 0 && tag.as_bytes()[at - 1] == b'/' {
                at -= 1;
            }
            while at > 0 && tag.as_bytes()[at - 1].is_ascii_whitespace() {
                at -= 1;
            }
            let insert = format!(" {name}");
            let mut out = String::with_capacity(tag.len() + insert.len());
            out.push_str(&tag[..at]);
            out.push_str(&insert);
            out.push_str(&tag[at..]);
            out
        }
    } else if exists {
        set_attr(tag, name, None)
    } else {
        tag.to_string()
    }
}

fn set_attr_checked(tag: &str, name: &str, value: Option<&str>) -> String {
    set_attr(tag, name, value)
}

pub fn set_root_duration(html: &str, duration: f64) -> String {
    let Ok((open_start, open_end, _, _, _)) = find_composition_root(html) else {
        return html.to_string();
    };
    let tag = &html[open_start..open_end];
    let Some((start, end)) = attr_value_span(tag, "data-duration") else {
        return html.to_string();
    };
    let mut out = String::with_capacity(html.len() + 8);
    out.push_str(&html[..open_start + start]);
    out.push_str(&format_seconds(duration));
    out.push_str(&html[open_start + end..]);
    out
}

pub fn root_duration(html: &str) -> Option<f64> {
    let (open_start, open_end, _, _, _) = find_composition_root(html).ok()?;
    let tag = &html[open_start..open_end];
    let (start, end) = attr_value_span(tag, "data-duration")?;
    parse_seconds(&html[open_start + start..open_start + end])
}

// ---------------------------------------------------------------------------
// Root audio clip discovery / editing
// ---------------------------------------------------------------------------

/// Lists `<audio>` elements that are direct children of the composition root.
pub fn list_root_audio_elements(html: &str) -> CoreResult<Vec<AudioElementSpan>> {
    let (_, root_open_end, root_close_start, _, _) = find_composition_root(html)?;
    let mut out = Vec::new();
    let bytes = html.as_bytes();
    let mut cursor = root_open_end;
    let mut depth = 0usize;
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
        let Some(tag_end) = find_tag_end(html, tag_start) else {
            break;
        };
        let tag = &html[tag_start..tag_end];
        if tag.starts_with("</") {
            depth = depth.saturating_sub(1);
            cursor = tag_end;
            continue;
        }
        let name = tag_name(tag);
        if let Some(skip_to) = skip_raw_content(html, &name, tag_end) {
            cursor = skip_to;
            continue;
        }
        let self_closing = tag.trim_end().ends_with("/>") || is_void_tag(&name);
        if name == "audio" && depth == 0 {
            let close_start = find_matching_close(html, "audio", tag_end).ok_or_else(|| {
                CoreError::Audio(format!(
                    "audio element at byte {tag_start} has no closing </audio> tag"
                ))
            })?;
            let close_end = find_tag_end(html, close_start).unwrap_or(html.len());
            out.push(AudioElementSpan {
                open_start: tag_start,
                open_end: tag_end,
                close_start,
                close_end,
                id: attr_string(tag, "id"),
            });
            cursor = close_end;
            continue;
        }
        if !self_closing {
            depth += 1;
        }
        cursor = tag_end;
    }
    let _ = bytes;
    Ok(out)
}

fn find_root_audio_span(html: &str, id: &str) -> CoreResult<AudioElementSpan> {
    let elements = list_root_audio_elements(html)?;
    if let Some(found) = elements
        .iter()
        .find(|element| element.id.as_deref() == Some(id))
    {
        return Ok(found.clone());
    }
    // Give a more useful error when the audio exists but is nested.
    let needle = format!("id=\"{}\"", id);
    let needle_single = format!("id='{}'", id);
    if html.contains(&needle) || html.contains(&needle_single) {
        return Err(CoreError::Audio(format!(
            "audio clip '{id}' is not a direct child of the composition root"
        )));
    }
    Err(CoreError::Audio(format!(
        "audio clip '{id}' was not found in index.html"
    )))
}

pub fn read_audio_clip(html: &str, span: &AudioElementSpan) -> CoreResult<AudioClipInfo> {
    let tag = &html[span.open_start..span.open_end];
    let id = span
        .id
        .clone()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| CoreError::Audio("audio clip is missing an id attribute".into()))?;
    let src = attr_string(tag, "src")
        .ok_or_else(|| CoreError::Audio(format!("audio clip '{id}' is missing src")))?;
    let start = attr_string(tag, "data-start")
        .as_deref()
        .and_then(parse_seconds)
        .unwrap_or(0.0);
    let duration = attr_string(tag, "data-duration")
        .as_deref()
        .and_then(parse_seconds)
        .unwrap_or(0.0);
    let media_start = attr_string(tag, "data-media-start")
        .or_else(|| attr_string(tag, "media-start"))
        .as_deref()
        .and_then(parse_seconds)
        .unwrap_or(0.0);
    let track_index = attr_string(tag, "data-track-index")
        .as_deref()
        .and_then(|value| value.trim().parse::<i32>().ok())
        .unwrap_or(0);
    let volume = attr_string(tag, "data-volume")
        .or_else(|| attr_string(tag, "volume"))
        .as_deref()
        .and_then(|value| value.trim().parse::<f32>().ok())
        .unwrap_or(1.0);
    let muted = scan_attrs(tag).iter().any(|token| {
        (token.name.eq_ignore_ascii_case("muted") || token.name.eq_ignore_ascii_case("data-muted"))
            && token
                .value_span
                .map(|(start, end)| {
                    let value = tag[start..end].to_ascii_lowercase();
                    value.is_empty() || value == "true" || value == "1" || value == "muted"
                })
                .unwrap_or(true)
    });
    let name = attr_string(tag, "data-name").filter(|value| !value.trim().is_empty());
    Ok(AudioClipInfo {
        id,
        src,
        start,
        duration,
        media_start,
        track_index,
        volume,
        muted,
        name,
    })
}

pub fn find_audio_clip(html: &str, id: &str) -> CoreResult<AudioClipInfo> {
    let span = find_root_audio_span(html, id)?;
    read_audio_clip(html, &span)
}

pub fn list_root_audio_clips(html: &str) -> CoreResult<Vec<AudioClipInfo>> {
    let elements = list_root_audio_elements(html)?;
    let mut out = Vec::new();
    for span in &elements {
        if let Ok(info) = read_audio_clip(html, span) {
            out.push(info);
        }
    }
    Ok(out)
}

fn validate_audio_values(
    start: f64,
    duration: f64,
    media_start: f64,
    volume: f32,
) -> CoreResult<()> {
    if !start.is_finite() || start < 0.0 {
        return Err(CoreError::Audio(
            "audio clip start must be zero or greater".into(),
        ));
    }
    if !duration.is_finite() || duration < MIN_CLIP_SECONDS {
        return Err(CoreError::Audio(format!(
            "audio clip duration must be at least {MIN_CLIP_SECONDS} s"
        )));
    }
    if !media_start.is_finite() || media_start < 0.0 {
        return Err(CoreError::Audio(
            "audio trim offset must be zero or greater".into(),
        ));
    }
    if !volume.is_finite() || !(0.0..=1.0).contains(&volume) {
        return Err(CoreError::Audio(format!(
            "audio clip volume must be between 0% and 100% (got {volume})"
        )));
    }
    if start + duration > crate::project::MAX_DURATION_SECS {
        return Err(CoreError::Audio(format!(
            "audio clip would end at {} s, past the {:.0} s maximum",
            format_seconds(start + duration),
            crate::project::MAX_DURATION_SECS
        )));
    }
    Ok(())
}

fn validate_audio_info(info: &AudioClipInfo) -> CoreResult<()> {
    if info.id.trim().is_empty() {
        return Err(CoreError::Audio("audio clip id is empty".into()));
    }
    if info.src.trim().is_empty() {
        return Err(CoreError::Audio("audio clip src is empty".into()));
    }
    validate_audio_values(info.start, info.duration, info.media_start, info.volume)
}

/// Inserts a root-level `<audio class="clip">` element before the composition root's closing tag.
/// Existing bytes outside the inserted element are preserved.
pub fn insert_audio_clip(html: &str, spec: &AudioClipSpec) -> CoreResult<String> {
    if spec.id.trim().is_empty() {
        return Err(CoreError::Audio("audio clip id is empty".into()));
    }
    if spec.src.trim().is_empty() {
        return Err(CoreError::Audio("audio clip src is empty".into()));
    }
    validate_audio_values(
        spec.start,
        spec.duration,
        spec.media_start.max(0.0),
        spec.volume,
    )?;
    let (_, _, close_start, _, _) = find_composition_root(html)?;
    let needle = format!("id=\"{}\"", spec.id);
    let needle_single = format!("id='{}'", spec.id);
    if html.contains(&needle) || html.contains(&needle_single) {
        return Err(CoreError::Audio(format!(
            "a clip with id '{}' already exists in index.html",
            spec.id
        )));
    }
    let mut element = format!("<audio id=\"{}\" class=\"clip\"", attr_escape(&spec.id));
    if let Some(name) = spec
        .name
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        element.push_str(&format!(" data-name=\"{}\"", attr_escape(name)));
    }
    element.push_str(&format!(
        " src=\"{}\" data-start=\"{}\" data-duration=\"{}\"",
        attr_escape(&spec.src),
        format_seconds(spec.start),
        format_seconds(spec.duration.max(MIN_CLIP_SECONDS))
    ));
    if spec.media_start > 0.0005 {
        element.push_str(&format!(
            " data-media-start=\"{}\"",
            format_seconds(spec.media_start)
        ));
    }
    element.push_str(&format!(
        " data-track-index=\"{}\" data-volume=\"{}\"{}></audio>",
        spec.track_index,
        format_seconds(spec.volume.clamp(0.0, 1.0) as f64),
        if spec.muted { " muted" } else { "" }
    ));
    let line_start = html[..close_start].rfind('\n').map_or(0, |index| index + 1);
    let prefix = &html[line_start..close_start];
    let (insert_at, insert_text) = if prefix.chars().all(char::is_whitespace) {
        let close_indent = prefix.to_string();
        let child_indent = format!("{close_indent}  ");
        (line_start, format!("{child_indent}{element}\n"))
    } else {
        (close_start, format!("\n{element}\n"))
    };
    let mut out = String::with_capacity(html.len() + insert_text.len());
    out.push_str(&html[..insert_at]);
    out.push_str(&insert_text);
    out.push_str(&html[insert_at..]);
    Ok(out)
}

/// Applies minimal attribute edits to an existing root-level `<audio>` clip.
pub fn update_audio_clip_element(
    html: &str,
    id: &str,
    changes: &AudioClipChanges,
) -> CoreResult<(String, AudioClipInfo)> {
    let span = find_root_audio_span(html, id)?;
    let before = read_audio_clip(html, &span)?;
    let mut next = before.clone();
    if let Some(start) = changes.start {
        next.start = start;
    }
    if let Some(duration) = changes.duration {
        next.duration = duration;
    }
    if let Some(media_start) = changes.media_start {
        next.media_start = media_start;
    }
    if let Some(volume) = changes.volume {
        next.volume = volume;
    }
    if let Some(muted) = changes.muted {
        next.muted = muted;
    }
    if let Some(src) = &changes.src {
        next.src = src.clone();
    }
    if let Some(name) = &changes.name {
        next.name = name
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string);
    }
    validate_audio_info(&next)?;
    let mut tag = html[span.open_start..span.open_end].to_string();
    if changes.start.is_some() {
        tag = set_attr_checked(&tag, "data-start", Some(&format_seconds(next.start)));
    }
    if changes.duration.is_some() {
        tag = set_attr_checked(&tag, "data-duration", Some(&format_seconds(next.duration)));
    }
    if changes.media_start.is_some() {
        if next.media_start > 0.0005 {
            tag = set_attr_checked(
                &tag,
                "data-media-start",
                Some(&format_seconds(next.media_start)),
            );
        } else {
            tag = set_attr_checked(&tag, "data-media-start", None);
        }
    }
    if changes.volume.is_some() {
        tag = set_attr_checked(
            &tag,
            "data-volume",
            Some(&format_seconds(next.volume as f64)),
        );
    }
    if changes.muted.is_some() {
        tag = set_boolean(&tag, "muted", next.muted);
    }
    if changes.src.is_some() {
        tag = set_attr_checked(&tag, "src", Some(&next.src));
    }
    if changes.name.is_some() {
        tag = set_attr_checked(&tag, "data-name", next.name.as_deref());
    }
    let mut out = String::with_capacity(html.len() + tag.len());
    out.push_str(&html[..span.open_start]);
    out.push_str(&tag);
    out.push_str(&html[span.open_end..]);
    Ok((out, next))
}

pub fn remove_audio_clip_element(html: &str, id: &str) -> CoreResult<String> {
    let span = find_root_audio_span(html, id)?;
    let bytes = html.as_bytes();
    let line_start = html[..span.open_start]
        .rfind('\n')
        .map_or(0, |index| index + 1);
    let leading = &html[line_start..span.open_start];
    let mut line_end = span.close_end;
    let mut tail_index = span.close_end;
    while tail_index < html.len() && (bytes[tail_index] == b' ' || bytes[tail_index] == b'\t') {
        tail_index += 1;
    }
    let line_only = leading.chars().all(char::is_whitespace)
        && (tail_index == html.len() || bytes[tail_index] == b'\n' || bytes[tail_index] == b'\r');
    let remove_end = span.close_end;
    if line_only {
        while tail_index < html.len() && (bytes[tail_index] == b'\r' || bytes[tail_index] == b'\n')
        {
            tail_index += 1;
        }
        line_end = tail_index;
    }
    let (start, end) = if line_only {
        (line_start, line_end)
    } else {
        (span.open_start, remove_end)
    };
    let mut out = String::with_capacity(html.len());
    out.push_str(&html[..start]);
    out.push_str(&html[end..]);
    Ok(out)
}

/// Clones an existing root-level audio clip with a new id/start/lane and inserts it after the
/// original element.
pub fn duplicate_audio_clip_element(
    html: &str,
    source_id: &str,
    new_id: &str,
    start: f64,
    track_index: i32,
) -> CoreResult<(String, AudioClipInfo)> {
    if new_id.trim().is_empty() {
        return Err(CoreError::Audio("audio clip id is empty".into()));
    }
    if html.contains(&format!("id=\"{new_id}\"")) || html.contains(&format!("id='{new_id}'")) {
        return Err(CoreError::Audio(format!(
            "a clip with id '{new_id}' already exists in index.html"
        )));
    }
    let span = find_root_audio_span(html, source_id)?;
    let original = read_audio_clip(html, &span)?;
    let mut copy_tag = set_attr_checked(&html[span.open_start..span.open_end], "id", Some(new_id));
    copy_tag = set_attr_checked(&copy_tag, "data-start", Some(&format_seconds(start)));
    copy_tag = set_attr_checked(
        &copy_tag,
        "data-track-index",
        Some(&track_index.to_string()),
    );
    let copy = format!(
        "{}{}{}",
        copy_tag,
        &html[span.open_end..span.close_start],
        &html[span.close_start..span.close_end]
    );
    let line_start = html[..span.open_start]
        .rfind('\n')
        .map_or(0, |index| index + 1);
    let indent: String = html[line_start..span.open_start]
        .chars()
        .take_while(|ch| *ch == ' ' || *ch == '\t')
        .collect();
    let insert_at = span.close_end;
    let insert = format!("\n{indent}{copy}");
    let mut out = String::with_capacity(html.len() + insert.len());
    out.push_str(&html[..insert_at]);
    out.push_str(&insert);
    out.push_str(&html[insert_at..]);
    let mut new_clip = original;
    new_clip.id = new_id.to_string();
    new_clip.start = start;
    new_clip.track_index = track_index;
    validate_audio_info(&new_clip)?;
    Ok((out, new_clip))
}

// ---------------------------------------------------------------------------
// Lane selection
// ---------------------------------------------------------------------------

fn is_voice_clip(id: &str, src: Option<&str>) -> bool {
    let lower = format!("{} {}", id, src.unwrap_or("")).to_ascii_lowercase();
    lower.contains("voice")
        || lower.contains("narration")
        || lower.contains("tts")
        || lower.contains(" vo-")
}

fn overlaps(start: f64, end: f64, clip_start: f64, clip_end: f64) -> bool {
    start < clip_end - 0.0005 && end > clip_start + 0.0005
}

/// Picks an audio lane following HyperFrames lane guidance: reuse a same-kind lane that has no
/// overlap, else the lowest lane not used by any clip, else one past the highest used index.
pub fn choose_audio_track_index(
    doc: &TimelineDoc,
    kind: AudioLaneKind,
    start: f64,
    end: f64,
) -> i32 {
    let mut preferred: Vec<i32> = Vec::new();
    let mut used_lanes: Vec<i32> = Vec::new();
    for track in &doc.tracks {
        let mut all_audio = !track.clips.is_empty();
        let mut has_kind = false;
        let mut lane_overlap = false;
        for clip in &track.clips {
            used_lanes.push(track.index);
            if clip.kind != ClipKind::Audio {
                all_audio = false;
            } else {
                let voice = is_voice_clip(&clip.id, clip.src.as_deref());
                match kind {
                    AudioLaneKind::Voice => {
                        if voice {
                            has_kind = true;
                        }
                    }
                    AudioLaneKind::Music => {
                        if !voice {
                            has_kind = true;
                        }
                    }
                }
            }
            if overlaps(start, end, clip.start, clip.end()) {
                lane_overlap = true;
            }
        }
        if all_audio && has_kind && !lane_overlap {
            preferred.push(track.index);
        }
    }
    preferred.sort_unstable();
    if let Some(lane) = preferred.first() {
        return *lane;
    }
    used_lanes.sort_unstable();
    used_lanes.dedup();
    let mut candidate = 0i32;
    while used_lanes.contains(&candidate) {
        candidate += 1;
    }
    candidate
}

/// Backwards-compatible Voice lane chooser.
pub fn choose_voice_track_index(doc: &TimelineDoc, start: f64, end: f64) -> i32 {
    choose_audio_track_index(doc, AudioLaneKind::Voice, start, end)
}

pub fn choose_music_track_index(doc: &TimelineDoc, start: f64, end: f64) -> i32 {
    choose_audio_track_index(doc, AudioLaneKind::Music, start, end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_attr_preserves_other_bytes_and_quotes() {
        let tag = "<audio id=\"a\" class='clip' data-volume=\"1\"></audio>";
        let open_end = find_tag_end(tag, 0).unwrap();
        assert_eq!(
            set_attr_checked(&tag[..open_end], "data-volume", Some("0.5")),
            "<audio id=\"a\" class='clip' data-volume=\"0.5\">"
        );
        assert_eq!(
            set_attr_checked(&tag[..open_end], "muted", Some("")),
            "<audio id=\"a\" class='clip' data-volume=\"1\" muted=\"\">"
        );
        let muted = "<audio id=\"a\" class=\"clip\" muted data-volume=\"1\">";
        assert_eq!(
            set_attr_checked(muted, "muted", None),
            "<audio id=\"a\" class=\"clip\" data-volume=\"1\">"
        );
    }
}
