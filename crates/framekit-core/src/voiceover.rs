//! Voiceover WAV validation, sidecar metadata and safe insertion of a root-level HyperFrames
//! `<audio>` clip into a project's `index.html`.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::{CoreError, CoreResult};
use crate::project::{ProjectMeta, now_iso, short_id};
use crate::settings::write_atomic;
use crate::timeline::{ClipKind, TimelineDoc, parse_timeline_html};
use crate::tts::{KOKORO_SAMPLE_RATE, MAX_SCRIPT_CHARS, VoiceCatalog};

pub const VOICEOVER_SCHEMA_VERSION: u32 = 1;
pub const VOICEOVER_DIR: &str = "assets/voice";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WavInfo {
    pub sample_rate: u32,
    pub channels: u16,
    pub bits_per_sample: u16,
    pub data_bytes: u32,
    pub bytes: u64,
    pub duration_ms: u64,
}

impl WavInfo {
    pub fn duration_seconds(&self) -> f64 {
        self.duration_ms as f64 / 1000.0
    }
}

/// Parses a canonical RIFF/WAVE PCM header and validates the layout Framekit voiceovers use
/// (24 kHz mono 16-bit). `require_canonical` rejects other layouts.
pub fn parse_wav(bytes: &[u8], require_canonical: bool) -> CoreResult<WavInfo> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(CoreError::Voice("file is not a RIFF/WAVE file".into()));
    }
    let mut offset = 12usize;
    let mut format: Option<(u16, u16, u32, u16)> = None; // (audioFormat, channels, sampleRate, bits)
    let mut data_bytes: Option<u32> = None;
    while offset + 8 <= bytes.len() {
        let id = &bytes[offset..offset + 4];
        let size = u32::from_le_bytes([
            bytes[offset + 4],
            bytes[offset + 5],
            bytes[offset + 6],
            bytes[offset + 7],
        ]);
        let body = offset + 8;
        if id == b"fmt " {
            if size < 16 || body + 16 > bytes.len() {
                return Err(CoreError::Voice("WAV fmt chunk is truncated".into()));
            }
            let audio_format = u16::from_le_bytes([bytes[body], bytes[body + 1]]);
            let channels = u16::from_le_bytes([bytes[body + 2], bytes[body + 3]]);
            let sample_rate = u32::from_le_bytes([
                bytes[body + 4],
                bytes[body + 5],
                bytes[body + 6],
                bytes[body + 7],
            ]);
            let bits = u16::from_le_bytes([bytes[body + 14], bytes[body + 15]]);
            format = Some((audio_format, channels, sample_rate, bits));
        } else if id == b"data" {
            let available = bytes.len().saturating_sub(body);
            let declared = size as usize;
            data_bytes = Some(if declared == 0 || declared == u32::MAX as usize {
                available.min(u32::MAX as usize) as u32
            } else {
                declared.min(available) as u32
            });
            break;
        }
        let advance = 8usize
            .saturating_add(size as usize)
            .saturating_add((size as usize) % 2);
        if advance == 0 {
            break;
        }
        offset = offset.saturating_add(advance);
    }
    let (audio_format, channels, sample_rate, bits) =
        format.ok_or_else(|| CoreError::Voice("WAV file has no fmt chunk".into()))?;
    let data_bytes =
        data_bytes.ok_or_else(|| CoreError::Voice("WAV file has no data chunk".into()))?;
    if audio_format != 1 {
        return Err(CoreError::Voice(format!(
            "WAV file is not PCM (format {audio_format}); expected 16-bit PCM"
        )));
    }
    if channels == 0 || bits != 16 {
        return Err(CoreError::Voice(format!(
            "unsupported WAV layout ({channels} channels, {bits}-bit); expected mono 16-bit PCM"
        )));
    }
    if data_bytes == 0 {
        return Err(CoreError::Voice(
            "WAV file contains no audio samples".into(),
        ));
    }
    if require_canonical && (sample_rate != KOKORO_SAMPLE_RATE || channels != 1) {
        return Err(CoreError::Voice(format!(
            "voiceover must be 24 kHz mono PCM16 (got {sample_rate} Hz, {channels} channels)"
        )));
    }
    let duration_ms =
        (data_bytes as u64 * 1000) / (sample_rate as u64 * channels as u64 * (bits as u64 / 8));
    Ok(WavInfo {
        sample_rate,
        channels,
        bits_per_sample: bits,
        data_bytes,
        bytes: bytes.len() as u64,
        duration_ms,
    })
}

pub fn read_wav_file(path: &Path, require_canonical: bool) -> CoreResult<WavInfo> {
    let bytes = fs::read(path).map_err(|error| CoreError::io(path, error))?;
    parse_wav(&bytes, require_canonical)
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VoiceoverRecord {
    pub schema_version: u32,
    pub id: String,
    #[serde(default)]
    pub clip_id: Option<String>,
    /// Project-relative path, e.g. `assets/voice/launch-your-product-a1b2c3d4.wav`.
    pub file: String,
    pub text: String,
    pub voice: String,
    pub speed: f32,
    pub duration_seconds: f64,
    #[serde(default)]
    pub start_seconds: f64,
    pub sample_rate: u32,
    pub channels: u32,
    pub bits_per_sample: u32,
    pub bytes: u64,
    pub created_at: String,
    #[serde(default)]
    pub source: String,
}

#[derive(Clone, Debug)]
pub struct VoiceoverDraft {
    pub text: String,
    pub voice: String,
    pub speed: f32,
    pub start: f64,
    pub source: String,
}

#[derive(Clone, Debug)]
pub struct AudioClipSpec {
    pub id: String,
    pub src: String,
    pub start: f64,
    pub duration: f64,
    pub track_index: i32,
    pub volume: f32,
}

// ---------------------------------------------------------------------------
// HTML tag scanning
// ---------------------------------------------------------------------------

fn find_tag_end(html: &str, start: usize) -> Option<usize> {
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

fn skip_raw_content(html: &str, tag: &str, tag_end: usize) -> Option<usize> {
    let lower = tag.to_ascii_lowercase();
    if lower != "script" && lower != "style" && lower != "template" {
        return None;
    }
    let close = format!("</{lower}");
    html[tag_end..]
        .find(&close)
        .map(|offset| tag_end + offset + close.len())
}

/// Returns the byte span `(open_start, open_end, close_start, close_end, tag_name)` of the element
/// whose opening tag contains `data-composition-id`.
fn find_composition_root(html: &str) -> Result<(usize, usize, usize, usize, String), CoreError> {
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
        let name: String = tag[1..]
            .trim_start()
            .chars()
            .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '-')
            .collect::<String>()
            .to_ascii_lowercase();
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
    Err(CoreError::Voice(
        "index.html has no element with data-composition-id".into(),
    ))
}

fn find_matching_close(html: &str, name: &str, mut cursor: usize) -> Option<usize> {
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
        if html[tag_start..].starts_with("</") {
            let lower: String = html[tag_start..]
                .chars()
                .take(close_prefix.len() + 8)
                .collect::<String>()
                .to_ascii_lowercase();
            let tag_end = find_tag_end(html, tag_start)?;
            if lower.starts_with(&close_prefix) {
                // Ensure the closing tag name matches exactly (e.g. `</div>` vs `</divx>`).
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
        let tag_end = find_tag_end(html, tag_start)?;
        let lower: String = html[tag_start..tag_end].to_ascii_lowercase();
        if lower.starts_with(&open_prefix) {
            let next_char = html[tag_start + open_prefix.len()..].chars().next();
            if !next_char.is_some_and(|ch| ch.is_ascii_alphanumeric() || ch == '-') {
                let self_closing = lower.trim_end().ends_with("/>");
                if !self_closing {
                    depth += 1;
                }
            }
        }
        cursor = tag_end;
    }
    None
}

fn attr_value_span(tag: &str, name: &str) -> Option<(usize, usize)> {
    let lower = tag.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let needle = name.to_ascii_lowercase();
    let mut index = 0usize;
    while let Some(found) = lower[index..].find(&needle) {
        let start = index + found;
        index = start + needle.len();
        let before_ok =
            start == 0 || bytes[start - 1].is_ascii_whitespace() || bytes[start - 1] == b'<';
        if !before_ok {
            continue;
        }
        let mut cursor = index;
        while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        if cursor >= bytes.len() || bytes[cursor] != b'=' {
            continue;
        }
        cursor += 1;
        while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        if cursor >= bytes.len() {
            return None;
        }
        let quote = bytes[cursor];
        if quote == b'"' || quote == b'\'' {
            let value_start = cursor + 1;
            let value_end = tag[value_start..].find(quote as char)? + value_start;
            return Some((value_start, value_end));
        }
        let value_start = cursor;
        let mut value_end = value_start;
        while value_end < bytes.len()
            && !bytes[value_end].is_ascii_whitespace()
            && bytes[value_end] != b'>'
        {
            value_end += 1;
        }
        return Some((value_start, value_end));
    }
    None
}

fn set_root_duration(html: &str, duration: f64) -> String {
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

fn attr_escape(value: &str) -> String {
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

/// Inserts a root-level `<audio class="clip">` element before the composition root's closing tag.
/// Existing bytes outside the inserted element are preserved.
pub fn insert_audio_clip(html: &str, spec: &AudioClipSpec) -> CoreResult<String> {
    if spec.id.trim().is_empty() {
        return Err(CoreError::Voice("audio clip id is empty".into()));
    }
    let (_, _, close_start, _, _) = find_composition_root(html)?;
    // Unique id check against existing id="<spec.id>" attributes.
    let needle = format!("id=\"{}\"", spec.id);
    let needle_single = format!("id='{}'", spec.id);
    if html.contains(&needle) || html.contains(&needle_single) {
        return Err(CoreError::Voice(format!(
            "a clip with id '{}' already exists in index.html",
            spec.id
        )));
    }
    let element = format!(
        "<audio id=\"{}\" class=\"clip\" src=\"{}\" data-start=\"{}\" data-duration=\"{}\" data-track-index=\"{}\" data-volume=\"{}\"></audio>",
        attr_escape(&spec.id),
        attr_escape(&spec.src),
        format_seconds(spec.start),
        format_seconds(spec.duration.max(0.001)),
        spec.track_index,
        format_seconds(spec.volume.clamp(0.0, 1.0) as f64)
    );
    // Determine indentation from the line containing the closing tag.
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

fn is_voice_clip(id: &str, src: Option<&str>) -> bool {
    id.to_ascii_lowercase().contains("voice")
        || src
            .map(|value| value.to_ascii_lowercase().contains("voice"))
            .unwrap_or(false)
}

/// Picks a voice lane: an existing voice-only lane that has no overlap, else the lowest lane not
/// used by any clip, else one past the highest used index.
pub fn choose_voice_track_index(doc: &TimelineDoc, start: f64, end: f64) -> i32 {
    let mut voice_lanes: Vec<i32> = Vec::new();
    let mut used_lanes: Vec<i32> = Vec::new();
    let overlaps =
        |clip_start: f64, clip_end: f64| start < clip_end - 0.0005 && end > clip_start + 0.0005;
    let mut blocked_voice_lanes: Vec<i32> = Vec::new();
    for track in &doc.tracks {
        let mut only_audio = true;
        let mut has_voice = false;
        let mut lane_overlap = false;
        for clip in &track.clips {
            used_lanes.push(track.index);
            if clip.kind != ClipKind::Audio {
                only_audio = false;
            } else if is_voice_clip(&clip.id, clip.src.as_deref()) {
                has_voice = true;
            }
            if overlaps(clip.start, clip.end()) {
                lane_overlap = true;
            }
        }
        if only_audio && has_voice && !track.clips.is_empty() {
            voice_lanes.push(track.index);
            if lane_overlap {
                blocked_voice_lanes.push(track.index);
            }
        }
    }
    voice_lanes.sort_unstable();
    for lane in &voice_lanes {
        if !blocked_voice_lanes.contains(lane) {
            return *lane;
        }
    }
    used_lanes.sort_unstable();
    used_lanes.dedup();
    let mut candidate = 0i32;
    while used_lanes.contains(&candidate) {
        candidate += 1;
    }
    candidate
}

fn slug_from_text(text: &str) -> String {
    let mut words = Vec::new();
    for word in text
        .split(|ch: char| !ch.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
    {
        words.push(word.to_ascii_lowercase());
        if words.len() >= 4 {
            break;
        }
    }
    let mut slug = String::new();
    for word in words {
        if !slug.is_empty() {
            slug.push('-');
        }
        slug.push_str(&word);
        if slug.len() >= 24 {
            break;
        }
    }
    let slug: String = slug.chars().take(24).collect();
    let slug = slug.trim_matches('-').to_string();
    if slug.is_empty() {
        "voiceover".into()
    } else {
        slug
    }
}

pub fn next_voiceover_stem(project_dir: &Path, text: &str) -> (String, String) {
    let slug = slug_from_text(text);
    for _ in 0..8 {
        let short = short_id(&Uuid::new_v4().to_string());
        let stem = format!("{slug}-{short}");
        let path = project_dir.join(VOICEOVER_DIR).join(format!("{stem}.wav"));
        let sidecar = project_dir.join(VOICEOVER_DIR).join(format!("{stem}.json"));
        if !path.exists() && !sidecar.exists() {
            return (stem, short);
        }
    }
    let short = short_id(&Uuid::new_v4().to_string());
    (format!("voiceover-{short}"), short)
}

/// Copies a validated WAV into `assets/voice/`, patches `index.html` with a root-level audio
/// clip, writes a sibling `.json` metadata file and extends project/root duration when needed.
/// On failure nothing is left half-written.
pub fn save_project_voiceover(
    project_dir: &Path,
    source_wav: &Path,
    draft: &VoiceoverDraft,
) -> CoreResult<VoiceoverRecord> {
    let text = draft.text.trim();
    if text.is_empty() {
        return Err(CoreError::Voice("voiceover script is empty".into()));
    }
    if text.chars().count() > MAX_SCRIPT_CHARS {
        return Err(CoreError::Voice(format!(
            "voiceover script is too long (max {MAX_SCRIPT_CHARS} characters)"
        )));
    }
    let catalog = VoiceCatalog::bundled();
    if !catalog.is_valid(&draft.voice) {
        return Err(CoreError::Voice(format!(
            "unknown voice '{}'. {}",
            draft.voice,
            catalog.valid_ids_message()
        )));
    }
    if !draft.speed.is_finite() || !(0.5..=2.0).contains(&draft.speed) {
        return Err(CoreError::Voice(format!(
            "speed must be between 0.5 and 2.0 (got {})",
            draft.speed
        )));
    }
    if !draft.start.is_finite() || draft.start < 0.0 {
        return Err(CoreError::Voice(
            "start time must be zero or greater".into(),
        ));
    }
    let wav_bytes = fs::read(source_wav).map_err(|error| CoreError::io(source_wav, error))?;
    let info = parse_wav(&wav_bytes, true)?;
    let duration = info.duration_seconds();
    let end = draft.start + duration;
    if end > crate::project::MAX_DURATION_SECS {
        return Err(CoreError::Voice(format!(
            "voiceover would end at {} s, past the {:.0} s maximum",
            format_seconds(end),
            crate::project::MAX_DURATION_SECS
        )));
    }

    let mut meta = ProjectMeta::load_from(project_dir).map_err(CoreError::Voice)?;
    let index_path = project_dir.join("index.html");
    let html =
        fs::read_to_string(&index_path).map_err(|error| CoreError::io(&index_path, error))?;
    let (_, _, _, _, _) = find_composition_root(&html)?;
    let fps = meta.fps as f64;
    let doc = parse_timeline_html(&html, project_dir, fps, meta.duration)
        .map_err(|error| CoreError::Voice(error.to_string()))?;
    let track_index = choose_voice_track_index(&doc, draft.start, end);

    let voice_dir = project_dir.join(VOICEOVER_DIR);
    fs::create_dir_all(&voice_dir).map_err(|error| CoreError::io(&voice_dir, error))?;
    let (stem, short) = next_voiceover_stem(project_dir, text);
    let clip_id = format!("voice-{short}");
    let file_name = format!("{stem}.wav");
    let relative_file = format!("{VOICEOVER_DIR}/{file_name}");
    let wav_path = voice_dir.join(&file_name);
    let sidecar_path = voice_dir.join(format!("{stem}.json"));

    let new_duration = if end > meta.duration {
        ((end * 100.0).ceil() / 100.0).min(crate::project::MAX_DURATION_SECS)
    } else {
        meta.duration
    };
    let spec = AudioClipSpec {
        id: clip_id.clone(),
        src: relative_file.clone(),
        start: draft.start,
        duration,
        track_index,
        volume: 1.0,
    };
    let mut patched = insert_audio_clip(&html, &spec)?;
    if new_duration > meta.duration {
        patched = set_root_duration(&patched, new_duration);
    }
    let created_at = now_iso();
    let record = VoiceoverRecord {
        schema_version: VOICEOVER_SCHEMA_VERSION,
        id: stem.clone(),
        clip_id: Some(clip_id),
        file: relative_file,
        text: text.to_string(),
        voice: draft.voice.clone(),
        speed: draft.speed,
        duration_seconds: duration,
        start_seconds: draft.start,
        sample_rate: info.sample_rate,
        channels: info.channels as u32,
        bits_per_sample: info.bits_per_sample as u32,
        bytes: info.bytes,
        created_at,
        source: draft.source.clone(),
    };
    let sidecar_bytes = serde_json::to_vec_pretty(&record)
        .map_err(|error| CoreError::json(&sidecar_path, error))?;

    let mut wrote_wav = false;
    let outcome = (|| -> CoreResult<()> {
        write_atomic(&wav_path, &wav_bytes)?;
        wrote_wav = true;
        write_atomic(&sidecar_path, &sidecar_bytes)?;
        write_atomic(&index_path, patched.as_bytes())?;
        if new_duration != meta.duration {
            meta.duration = new_duration;
        }
        meta.updated_at = now_iso();
        meta.save_in(project_dir)?;
        Ok(())
    })();
    if let Err(error) = outcome {
        if wrote_wav {
            let _ = fs::remove_file(&wav_path);
        }
        let _ = fs::remove_file(&sidecar_path);
        return Err(error);
    }
    Ok(record)
}

pub fn list_project_voiceovers(project_dir: &Path) -> Vec<VoiceoverRecord> {
    let dir = project_dir.join(VOICEOVER_DIR);
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|value| value.to_str()) != Some("json") {
            continue;
        }
        if let Ok(text) = fs::read_to_string(&path)
            && let Ok(record) = serde_json::from_str::<VoiceoverRecord>(&text)
        {
            out.push(record);
        }
    }
    out.sort_by(|left, right| left.created_at.cmp(&right.created_at));
    out
}

pub fn project_voiceover_path(project_dir: &Path, record: &VoiceoverRecord) -> PathBuf {
    project_dir.join(&record.file)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_wav(samples: u32) -> Vec<u8> {
        let data_bytes = samples * 2;
        let mut out = Vec::with_capacity(44 + data_bytes as usize);
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&24000u32.to_le_bytes());
        out.extend_from_slice(&48000u32.to_le_bytes());
        out.extend_from_slice(&2u16.to_le_bytes());
        out.extend_from_slice(&16u16.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&data_bytes.to_le_bytes());
        out.resize(44 + data_bytes as usize, 0);
        out
    }

    #[test]
    fn parses_canonical_wav_and_rejects_float_or_stereo() {
        let info = parse_wav(&test_wav(24000), true).expect("valid");
        assert_eq!(info.sample_rate, 24000);
        assert_eq!(info.channels, 1);
        assert_eq!(info.bits_per_sample, 16);
        assert_eq!(info.duration_seconds(), 1.0);
        let mut stereo = test_wav(2400);
        stereo[22] = 2;
        assert!(parse_wav(&stereo, true).is_err());
        let mut f32_wav = test_wav(2400);
        f32_wav[20] = 3;
        f32_wav[34] = 32;
        assert!(parse_wav(&f32_wav, true).is_err());
        assert!(parse_wav(b"not a wav", true).is_err());
    }

    #[test]
    fn inserts_audio_clip_before_root_close_preserving_indentation() {
        let html = "<html>\n<body>\n  <div id=\"root\" data-composition-id=\"main\" data-duration=\"5\">\n    <div id=\"a\" class=\"clip\" data-start=\"0\" data-duration=\"5\" data-track-index=\"0\"></div>\n  </div>\n</body>\n</html>\n";
        let out = insert_audio_clip(
            html,
            &AudioClipSpec {
                id: "voice-abc".into(),
                src: "assets/voice/test-abc.wav".into(),
                start: 1.5,
                duration: 2.25,
                track_index: 1,
                volume: 1.0,
            },
        )
        .expect("insert");
        assert!(out.contains(
            "    <audio id=\"voice-abc\" class=\"clip\" src=\"assets/voice/test-abc.wav\" data-start=\"1.5\" data-duration=\"2.25\" data-track-index=\"1\" data-volume=\"1\"></audio>\n  </div>"
        ));
        assert!(out.contains("<div id=\"a\""));
        assert!(!out.contains("&amp;"));
        assert!(
            insert_audio_clip(
                &out,
                &AudioClipSpec {
                    id: "voice-abc".into(),
                    src: "x.wav".into(),
                    start: 0.0,
                    duration: 1.0,
                    track_index: 2,
                    volume: 1.0
                }
            )
            .is_err()
        );
    }

    #[test]
    fn updates_root_duration() {
        let html = "<div id=\"root\" data-composition-id=\"main\" data-duration=\"5\"></div>";
        let updated = set_root_duration(html, 7.456);
        assert!(updated.contains("data-duration=\"7.456\""));
    }
}
