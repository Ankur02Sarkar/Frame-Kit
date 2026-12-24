//! Voiceover WAV validation, sidecar metadata and safe insertion of a root-level HyperFrames
//! `<audio>` clip into a project's `index.html`.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::audio_clip::AudioClipSpec as SharedClipSpec;
pub use crate::audio_clip::{
    AudioClipChanges, AudioClipInfo, AudioClipSpec, AudioLaneKind, choose_audio_track_index,
    choose_music_track_index, choose_voice_track_index, find_audio_clip, find_composition_root,
    format_seconds, insert_audio_clip, list_root_audio_clips, root_duration, set_root_duration,
    update_audio_clip_element,
};
use crate::error::{CoreError, CoreResult};
use crate::project::{ProjectMeta, now_iso, short_id};
use crate::settings::write_atomic;
use crate::timeline::parse_timeline_html;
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
    let spec = SharedClipSpec {
        id: clip_id.clone(),
        src: relative_file.clone(),
        start: draft.start,
        duration,
        media_start: 0.0,
        track_index,
        volume: 1.0,
        name: None,
        muted: false,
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
                media_start: 0.0,
                track_index: 1,
                volume: 1.0,
                name: None,
                muted: false,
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
                    media_start: 0.0,
                    track_index: 2,
                    volume: 1.0,
                    name: None,
                    muted: false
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
