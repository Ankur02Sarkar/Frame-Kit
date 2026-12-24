//! Project audio library (music imports, metadata, probes) and transactional timeline audio
//! clip edits.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::audio_clip::{
    self, AudioClipChanges, AudioClipInfo, AudioLaneKind, MIN_CLIP_SECONDS,
    choose_audio_track_index, duplicate_audio_clip_element, find_audio_clip, find_composition_root,
    format_seconds, insert_audio_clip, list_root_audio_clips, remove_audio_clip_element,
    set_root_duration, update_audio_clip_element,
};
use crate::components::hex_encode;
use crate::error::{CoreError, CoreResult};
use crate::project::{ProjectMeta, now_iso, short_id};
use crate::settings::write_atomic;
use crate::timeline::{ClipKind, parse_timeline_html};
use crate::voiceover::parse_wav;

pub const AUDIO_LIBRARY_SCHEMA_VERSION: u32 = 1;
pub const AUDIO_LIBRARY_DIR: &str = ".framekit";
pub const AUDIO_LIBRARY_FILE: &str = ".framekit/audio.json";
pub const MUSIC_DIR: &str = "assets/music";
pub const MAX_MUSIC_BYTES: u64 = 50 * 1024 * 1024;
pub const SUPPORTED_AUDIO_EXTENSIONS: [&str; 6] = ["mp3", "m4a", "aac", "wav", "flac", "ogg"];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AudioEntry {
    pub id: String,
    pub file: String,
    pub title: String,
    pub original_name: String,
    pub bytes: u64,
    pub sha256: String,
    pub format: String,
    #[serde(default)]
    pub duration_seconds: Option<f64>,
    #[serde(default)]
    pub sample_rate: Option<u32>,
    #[serde(default)]
    pub channels: Option<u32>,
    #[serde(default)]
    pub bit_rate: Option<u64>,
    #[serde(default)]
    pub codec_name: Option<String>,
    #[serde(default)]
    pub format_name: Option<String>,
    pub origin: String,
    #[serde(default)]
    pub license: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    pub created_at: String,
}

impl AudioEntry {
    pub fn media_duration_seconds(&self) -> Option<f64> {
        self.duration_seconds.filter(|value| *value > 0.0)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AudioLibrary {
    #[serde(default = "default_schema")]
    pub schema_version: u32,
    #[serde(default)]
    pub entries: Vec<AudioEntry>,
}

fn default_schema() -> u32 {
    AUDIO_LIBRARY_SCHEMA_VERSION
}

impl Default for AudioLibrary {
    fn default() -> Self {
        Self {
            schema_version: AUDIO_LIBRARY_SCHEMA_VERSION,
            entries: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AudioProbeInfo {
    #[serde(default)]
    pub duration_seconds: Option<f64>,
    #[serde(default)]
    pub format_name: Option<String>,
    #[serde(default)]
    pub codec_name: Option<String>,
    #[serde(default)]
    pub sample_rate: Option<u32>,
    #[serde(default)]
    pub channels: Option<u32>,
    #[serde(default)]
    pub bit_rate: Option<u64>,
}

#[derive(Clone, Debug)]
pub struct ImportMusicOptions {
    pub title: Option<String>,
    pub origin: String,
    pub license: Option<String>,
    pub source: Option<String>,
}

impl Default for ImportMusicOptions {
    fn default() -> Self {
        Self {
            title: None,
            origin: "imported".into(),
            license: None,
            source: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ImportedAudio {
    pub entry: AudioEntry,
    pub reused: bool,
}

#[derive(Clone, Debug)]
pub struct AddAudioClipDraft {
    pub src: String,
    pub start: f64,
    pub duration: Option<f64>,
    pub media_start: f64,
    pub volume: f32,
    pub name: Option<String>,
    pub lane: AudioLaneKind,
}

#[derive(Clone, Debug)]
pub struct AddAudioClipResult {
    pub clip: AudioClipInfo,
    pub project_duration: f64,
    pub extended: bool,
}

#[derive(Clone, Debug)]
pub struct DuplicateAudioClipResult {
    pub clip: AudioClipInfo,
    pub project_duration: f64,
    pub extended: bool,
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex_encode(&hasher.finalize())
}

pub fn sha256_file_bytes(path: &Path) -> CoreResult<String> {
    let bytes = fs::read(path).map_err(|error| CoreError::io(path, error))?;
    Ok(sha256_hex(&bytes))
}

pub fn audio_library_path(project_dir: &Path) -> PathBuf {
    project_dir.join(AUDIO_LIBRARY_FILE)
}

/// Loads `.framekit/audio.json` and merges any audio files found under `assets/music` that were
/// created outside the app (for example by an agent).
pub fn load_audio_library(project_dir: &Path) -> AudioLibrary {
    let path = audio_library_path(project_dir);
    let mut library = fs::read_to_string(&path)
        .ok()
        .and_then(|text| serde_json::from_str::<AudioLibrary>(&text).ok())
        .unwrap_or_default();
    library.schema_version = AUDIO_LIBRARY_SCHEMA_VERSION;
    let dir = project_dir.join(MUSIC_DIR);
    let mut known: BTreeSet<String> = library
        .entries
        .iter()
        .map(|entry| entry.file.clone())
        .collect();
    if let Ok(read_dir) = fs::read_dir(&dir) {
        let mut discovered = Vec::new();
        for entry in read_dir.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(ext) = path
                .extension()
                .and_then(|value| value.to_str())
                .map(|value| value.to_ascii_lowercase())
            else {
                continue;
            };
            if !SUPPORTED_AUDIO_EXTENSIONS.contains(&ext.as_str()) {
                continue;
            }
            let Some(name) = path.file_name().and_then(|value| value.to_str()) else {
                continue;
            };
            let relative = format!("{MUSIC_DIR}/{name}");
            if known.contains(&relative) {
                continue;
            }
            let bytes = fs::read(&path).unwrap_or_default();
            let sha = sha256_hex(&bytes);
            let wav = if ext == "wav" {
                parse_wav(&bytes, false).ok()
            } else {
                None
            };
            let _modified = entry.metadata().and_then(|meta| meta.modified()).ok();
            let created_at = now_iso();
            known.insert(relative.clone());
            discovered.push(AudioEntry {
                id: short_id(&Uuid::new_v4().to_string()),
                file: relative,
                title: stem_title(name),
                original_name: name.to_string(),
                bytes: bytes.len() as u64,
                sha256: sha,
                format: ext.clone(),
                duration_seconds: wav.as_ref().map(|info| info.duration_seconds()),
                sample_rate: wav.as_ref().map(|info| info.sample_rate),
                channels: wav.as_ref().map(|info| info.channels as u32),
                bit_rate: wav.as_ref().map(|info| {
                    info.sample_rate as u64 * info.channels as u64 * info.bits_per_sample as u64
                }),
                codec_name: wav.as_ref().map(|_| "pcm_s16le".to_string()),
                format_name: wav.as_ref().map(|_| "wav".to_string()),
                origin: "agent".into(),
                license: None,
                source: None,
                created_at,
            });
        }
        discovered.sort_by(|left, right| left.file.cmp(&right.file));
        library.entries.extend(discovered);
    }
    library.entries.sort_by(|left, right| {
        left.created_at
            .cmp(&right.created_at)
            .then_with(|| left.file.cmp(&right.file))
    });
    library
}

pub fn save_audio_library(project_dir: &Path, library: &AudioLibrary) -> CoreResult<()> {
    let path = audio_library_path(project_dir);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| CoreError::io(parent, error))?;
    }
    let bytes =
        serde_json::to_vec_pretty(library).map_err(|error| CoreError::json(&path, error))?;
    write_atomic(&path, &bytes)
}

pub fn audio_entry<'a>(library: &'a AudioLibrary, file: &str) -> Option<&'a AudioEntry> {
    library.entries.iter().find(|entry| entry.file == file)
}

pub fn set_audio_entry_probe(
    project_dir: &Path,
    file: &str,
    probe: &AudioProbeInfo,
) -> CoreResult<AudioEntry> {
    let mut library = load_audio_library(project_dir);
    let entry = library
        .entries
        .iter_mut()
        .find(|entry| entry.file == file)
        .ok_or_else(|| {
            CoreError::Audio(format!("audio file '{file}' is not in the project library"))
        })?;
    if let Some(duration) = probe
        .duration_seconds
        .filter(|value| value.is_finite() && *value > 0.0)
    {
        entry.duration_seconds = Some(duration);
    }
    if let Some(format_name) = &probe.format_name {
        entry.format_name = Some(format_name.clone());
    }
    if let Some(codec) = &probe.codec_name {
        entry.codec_name = Some(codec.clone());
    }
    if let Some(rate) = probe.sample_rate {
        entry.sample_rate = Some(rate);
    }
    if let Some(channels) = probe.channels {
        entry.channels = Some(channels);
    }
    if let Some(bit_rate) = probe.bit_rate {
        entry.bit_rate = Some(bit_rate);
    }
    let updated = entry.clone();
    save_audio_library(project_dir, &library)?;
    Ok(updated)
}

fn stem_title(file_name: &str) -> String {
    let stem = file_name
        .rsplit_once('.')
        .map(|(stem, _)| stem)
        .unwrap_or(file_name)
        .trim();
    let title: String = stem.chars().take(80).collect();
    if title.is_empty() {
        "Music".into()
    } else {
        title
    }
}

fn sanitize_music_stem(file_name: &str) -> String {
    let stem = file_name
        .rsplit_once('.')
        .map(|(stem, _)| stem)
        .unwrap_or(file_name);
    let mut out = String::new();
    let mut last_dash = false;
    for ch in stem.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
        if out.len() >= 40 {
            break;
        }
    }
    let out = out.trim_matches('-').to_string();
    if out.is_empty() { "music".into() } else { out }
}

fn validate_audio_extension(path: &Path) -> CoreResult<String> {
    let ext = path
        .extension()
        .and_then(|value| value.to_str())
        .map(|value| value.to_ascii_lowercase())
        .unwrap_or_default();
    if !SUPPORTED_AUDIO_EXTENSIONS.contains(&ext.as_str()) {
        return Err(CoreError::Audio(format!(
            "unsupported audio format '.{ext}'. Supported formats: {}",
            SUPPORTED_AUDIO_EXTENSIONS.join(", ")
        )));
    }
    Ok(ext)
}

fn sniff_audio_format(ext: &str, bytes: &[u8]) -> CoreResult<Option<crate::voiceover::WavInfo>> {
    let ok = match ext {
        "wav" => {
            if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
                return Err(CoreError::Audio("file is not a valid WAV container".into()));
            }
            let info = parse_wav(bytes, false)
                .map_err(|error| CoreError::Audio(format!("invalid WAV file: {error}")))?;
            return Ok(Some(info));
        }
        "mp3" => {
            bytes.len() >= 3
                && (&bytes[0..3] == b"ID3" || (bytes[0] == 0xFF && (bytes[1] & 0xE0) == 0xE0))
        }
        "m4a" => bytes.len() >= 8 && &bytes[4..8] == b"ftyp",
        "aac" => {
            (bytes.len() >= 2 && bytes[0] == 0xFF && (bytes[1] & 0xF0) == 0xF0)
                || (bytes.len() >= 8 && &bytes[4..8] == b"ftyp")
        }
        "flac" => bytes.len() >= 4 && &bytes[0..4] == b"fLaC",
        "ogg" => bytes.len() >= 4 && &bytes[0..4] == b"OggS",
        _ => false,
    };
    if !ok {
        return Err(CoreError::Audio(format!(
            "file does not look like valid {ext} audio (unsupported or corrupt)"
        )));
    }
    Ok(None)
}

/// Imports an audio file into `<project>/assets/music/`, deduping names and reusing identical
/// content that is already in the library.
pub fn import_music_file(
    project_dir: &Path,
    source: &Path,
    options: &ImportMusicOptions,
) -> CoreResult<ImportedAudio> {
    let ext = validate_audio_extension(source)?;
    let metadata = fs::metadata(source).map_err(|error| CoreError::io(source, error))?;
    if !metadata.is_file() {
        return Err(CoreError::Audio(format!(
            "{} is not a file",
            source.display()
        )));
    }
    if metadata.len() == 0 {
        return Err(CoreError::Audio("audio file is empty".into()));
    }
    if metadata.len() > MAX_MUSIC_BYTES {
        return Err(CoreError::Audio(format!(
            "audio file is too large ({}; maximum {})",
            crate::components::format_bytes(metadata.len()),
            crate::components::format_bytes(MAX_MUSIC_BYTES)
        )));
    }
    let bytes = fs::read(source).map_err(|error| CoreError::io(source, error))?;
    let wav = sniff_audio_format(&ext, &bytes)?;
    let sha = sha256_hex(&bytes);
    let mut library = load_audio_library(project_dir);
    if let Some(existing) = library
        .entries
        .iter()
        .find(|entry| entry.sha256 == sha && project_dir.join(&entry.file).is_file())
    {
        return Ok(ImportedAudio {
            entry: existing.clone(),
            reused: true,
        });
    }
    let original_name = source
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("music")
        .to_string();
    let stem = sanitize_music_stem(&original_name);
    let dir = project_dir.join(MUSIC_DIR);
    fs::create_dir_all(&dir).map_err(|error| CoreError::io(&dir, error))?;
    let mut file_name = format!("{stem}.{ext}");
    let mut suffix = 2u32;
    while dir.join(&file_name).exists() {
        file_name = format!("{stem}-{suffix}.{ext}");
        suffix += 1;
        if suffix > 999 {
            return Err(CoreError::Audio(
                "could not find a free music file name".into(),
            ));
        }
    }
    let dest = dir.join(&file_name);
    write_atomic(&dest, &bytes)?;
    let relative = format!("{MUSIC_DIR}/{file_name}");
    let title = options
        .title
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| value.chars().take(80).collect::<String>())
        .unwrap_or_else(|| stem_title(&original_name));
    let entry = AudioEntry {
        id: short_id(&Uuid::new_v4().to_string()),
        file: relative,
        title,
        original_name,
        bytes: bytes.len() as u64,
        sha256: sha,
        format: ext.clone(),
        duration_seconds: wav.as_ref().map(|info| info.duration_seconds()),
        sample_rate: wav.as_ref().map(|info| info.sample_rate),
        channels: wav.as_ref().map(|info| info.channels as u32),
        bit_rate: wav.as_ref().map(|info| {
            info.sample_rate as u64 * info.channels as u64 * info.bits_per_sample as u64
        }),
        codec_name: wav.as_ref().map(|_| "pcm_s16le".to_string()),
        format_name: wav.as_ref().map(|_| "wav".to_string()),
        origin: options.origin.clone(),
        license: options.license.clone(),
        source: options.source.clone(),
        created_at: now_iso(),
    };
    library.entries.push(entry.clone());
    if let Err(error) = save_audio_library(project_dir, &library) {
        let _ = fs::remove_file(&dest);
        return Err(error);
    }
    Ok(ImportedAudio {
        entry,
        reused: false,
    })
}

pub fn music_clip_for_file<'a>(
    clips: &'a [AudioClipInfo],
    file: &str,
) -> Option<&'a AudioClipInfo> {
    clips.iter().find(|clip| clip.src == file)
}

/// Removes an unreferenced music file from the library and disk.
pub fn remove_music_file(project_dir: &Path, file: &str) -> CoreResult<()> {
    if !file.starts_with(&format!("{MUSIC_DIR}/")) || file.contains("..") {
        return Err(CoreError::Audio(
            "only files under assets/music can be removed from the music library".into(),
        ));
    }
    let html = fs::read_to_string(project_dir.join("index.html")).unwrap_or_default();
    if let Ok(clips) = list_root_audio_clips(&html)
        && let Some(clip) = clips.iter().find(|clip| clip.src == file)
    {
        return Err(CoreError::Audio(format!(
            "music file is still used by timeline clip '{}' — remove the clip first",
            clip.id
        )));
    }
    let mut library = load_audio_library(project_dir);
    let before = library.entries.len();
    library.entries.retain(|entry| entry.file != file);
    let path = project_dir.join(file);
    if path.exists() {
        fs::remove_file(&path).map_err(|error| CoreError::io(&path, error))?;
    }
    if library.entries.len() != before {
        save_audio_library(project_dir, &library)?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Transactional clip operations
// ---------------------------------------------------------------------------

pub struct ProjectHtmlSnapshot {
    pub meta: ProjectMeta,
    pub index_path: PathBuf,
    pub html: String,
    pub sha256: String,
    pub bookmarks: ProjectBookmarks,
}

pub struct ProjectBookmarks {
    pub duration: f64,
}

fn read_project_html(project_dir: &Path) -> CoreResult<ProjectHtmlSnapshot> {
    let meta = ProjectMeta::load_from(project_dir).map_err(CoreError::Audio)?;
    let index_path = project_dir.join("index.html");
    let html =
        fs::read_to_string(&index_path).map_err(|error| CoreError::io(&index_path, error))?;
    let sha256 = sha256_hex(html.as_bytes());
    let duration = audio_clip::root_duration(&html).unwrap_or(meta.duration);
    Ok(ProjectHtmlSnapshot {
        meta,
        index_path,
        html,
        sha256,
        bookmarks: ProjectBookmarks { duration },
    })
}

/// Atomically writes `bytes` only if the file's current SHA-256 equals `expected_sha256`.
pub fn commit_if_unchanged(path: &Path, expected_sha256: &str, bytes: &[u8]) -> CoreResult<()> {
    let current = if path.exists() {
        sha256_file_bytes(path)?
    } else {
        String::new()
    };
    if current != expected_sha256 {
        return Err(CoreError::Conflict(
            "index.html changed while you were editing — the timeline was reloaded; try again."
                .into(),
        ));
    }
    write_atomic(path, bytes)
}

fn commit_project_html(
    snapshot: &ProjectHtmlSnapshot,
    new_html: &str,
    meta: &ProjectMeta,
) -> CoreResult<()> {
    commit_if_unchanged(&snapshot.index_path, &snapshot.sha256, new_html.as_bytes())?;
    if meta != &snapshot.meta {
        meta.save_in(
            snapshot
                .index_path
                .parent()
                .ok_or_else(|| CoreError::Audio("project path has no parent".into()))?,
        )?;
    }
    Ok(())
}

fn media_duration_for(project_dir: &Path, src: &str, library: &AudioLibrary) -> Option<f64> {
    if let Some(entry) = audio_entry(library, src)
        && let Some(duration) = entry.media_duration_seconds()
    {
        return Some(duration);
    }
    let path = project_dir.join(src);
    let bytes = fs::read(path).ok()?;
    parse_wav(&bytes, false)
        .ok()
        .map(|info| info.duration_seconds())
}

fn validate_clip_media_bounds(info: &AudioClipInfo, media_duration: Option<f64>) -> CoreResult<()> {
    if let Some(media_duration) = media_duration
        && media_duration > 0.0
        && info.media_start + info.duration > media_duration + 0.005
    {
        return Err(CoreError::Audio(format!(
            "trim ends at {} s but the audio is only {} s long",
            format_seconds(info.media_start + info.duration),
            format_seconds(media_duration)
        )));
    }
    if info.duration < MIN_CLIP_SECONDS {
        return Err(CoreError::Audio(format!(
            "clip must be at least {MIN_CLIP_SECONDS} s long"
        )));
    }
    Ok(())
}

pub fn add_audio_clip_to_project(
    project_dir: &Path,
    draft: &AddAudioClipDraft,
) -> CoreResult<AddAudioClipResult> {
    if !draft.start.is_finite() || draft.start < 0.0 {
        return Err(CoreError::Audio(
            "start time must be zero or greater".into(),
        ));
    }
    if draft.src.contains("..") || draft.src.starts_with('/') || draft.src.starts_with('\\') {
        return Err(CoreError::Audio(
            "audio src must be a project-relative path".into(),
        ));
    }
    if !project_dir.join(&draft.src).is_file() {
        return Err(CoreError::Audio(format!(
            "audio file '{}' does not exist in the project",
            draft.src
        )));
    }
    let library = load_audio_library(project_dir);
    let media_duration = media_duration_for(project_dir, &draft.src, &library);
    let duration = match draft.duration {
        Some(value) => value,
        None => {
            media_duration.ok_or_else(|| {
                CoreError::Audio(
                "audio length is unknown — probe the file with the video engine or pass a duration"
                    .into(),
            )
            })? - draft.media_start
        }
    };
    if !duration.is_finite() || duration < MIN_CLIP_SECONDS {
        return Err(CoreError::Audio(format!(
            "clip duration must be at least {MIN_CLIP_SECONDS} s"
        )));
    }
    if let Some(limit) = media_duration.filter(|limit| *limit > 0.0)
        && draft.media_start + duration > limit + 0.005
    {
        return Err(CoreError::Audio(format!(
            "trim ends at {} s but the audio is only {} s long",
            format_seconds(draft.media_start + duration),
            format_seconds(limit)
        )));
    }
    let snapshot = read_project_html(project_dir)?;
    let fps = snapshot.meta.fps.max(1) as f64;
    let doc = parse_timeline_html(&snapshot.html, project_dir, fps, snapshot.meta.duration)
        .map_err(|error| CoreError::Audio(error.to_string()))?;
    let track_index =
        choose_audio_track_index(&doc, draft.lane, draft.start, draft.start + duration);
    let prefix = match draft.lane {
        AudioLaneKind::Music => "music",
        AudioLaneKind::Voice => "voice",
    };
    let mut clip_id = String::new();
    for _ in 0..8 {
        let candidate = format!("{prefix}-{}", short_id(&Uuid::new_v4().to_string()));
        if find_audio_clip(&snapshot.html, &candidate).is_err() {
            clip_id = candidate;
            break;
        }
    }
    if clip_id.is_empty() {
        return Err(CoreError::Audio(
            "could not allocate a unique clip id".into(),
        ));
    }
    let spec = audio_clip::AudioClipSpec {
        id: clip_id.clone(),
        src: draft.src.clone(),
        start: draft.start,
        duration,
        media_start: draft.media_start.max(0.0),
        track_index,
        volume: draft.volume,
        name: draft.name.clone(),
        muted: false,
    };
    let mut patched = insert_audio_clip(&snapshot.html, &spec)?;
    let end = draft.start + duration;
    let mut meta = snapshot.meta.clone();
    let extended = end > snapshot.bookmarks.duration + 0.0005;
    let new_duration = if extended {
        ((end * 100.0).ceil() / 100.0).min(crate::project::MAX_DURATION_SECS)
    } else {
        meta.duration
    };
    if extended {
        patched = set_root_duration(&patched, new_duration);
        meta.duration = new_duration;
    }
    meta.updated_at = now_iso();
    commit_project_html(&snapshot, &patched, &meta)?;
    let clip = find_audio_clip(&patched, &clip_id)?;
    Ok(AddAudioClipResult {
        clip,
        project_duration: meta.duration,
        extended,
    })
}

pub fn update_project_audio_clip(
    project_dir: &Path,
    clip_id: &str,
    changes: &AudioClipChanges,
    media_duration: Option<f64>,
) -> CoreResult<AudioClipInfo> {
    let snapshot = read_project_html(project_dir)?;
    let current = find_audio_clip(&snapshot.html, clip_id)?;
    let (mut patched, mut updated) = update_audio_clip_element(&snapshot.html, clip_id, changes)?;
    let mut meta = snapshot.meta.clone();
    if updated.start + updated.duration > snapshot.bookmarks.duration + 0.0005 {
        let new_duration = (((updated.start + updated.duration) * 100.0).ceil() / 100.0)
            .min(crate::project::MAX_DURATION_SECS);
        patched = set_root_duration(&patched, new_duration);
        meta.duration = new_duration;
    }
    let limit = media_duration.or_else(|| {
        let library = load_audio_library(project_dir);
        media_duration_for(project_dir, &updated.src, &library)
    });
    validate_clip_media_bounds(&updated, limit)?;
    let _ = current;
    meta.updated_at = now_iso();
    commit_project_html(&snapshot, &patched, &meta)?;
    // Re-read for exact info after formatting.
    updated = find_audio_clip(&patched, clip_id)?;
    Ok(updated)
}

pub fn remove_project_audio_clip(project_dir: &Path, clip_id: &str) -> CoreResult<AudioClipInfo> {
    let snapshot = read_project_html(project_dir)?;
    let current = find_audio_clip(&snapshot.html, clip_id)?;
    let patched = remove_audio_clip_element(&snapshot.html, clip_id)?;
    let mut meta = snapshot.meta.clone();
    meta.updated_at = now_iso();
    commit_project_html(&snapshot, &patched, &meta)?;
    Ok(current)
}

pub fn duplicate_project_audio_clip(
    project_dir: &Path,
    clip_id: &str,
) -> CoreResult<DuplicateAudioClipResult> {
    let snapshot = read_project_html(project_dir)?;
    let current = find_audio_clip(&snapshot.html, clip_id)?;
    let fps = snapshot.meta.fps.max(1) as f64;
    let doc = parse_timeline_html(&snapshot.html, project_dir, fps, snapshot.meta.duration)
        .map_err(|error| CoreError::Audio(error.to_string()))?;
    let lane_kind = if current.src.to_ascii_lowercase().contains("voice")
        || clip_id.to_ascii_lowercase().contains("voice")
    {
        AudioLaneKind::Voice
    } else {
        AudioLaneKind::Music
    };
    let new_start = current.end();
    let new_end = new_start + current.duration;
    let lane = choose_audio_track_index(&doc, lane_kind, new_start, new_end);
    if new_end > crate::project::MAX_DURATION_SECS {
        return Err(CoreError::Audio(format!(
            "duplicate would end at {} s, past the {:.0} s maximum",
            format_seconds(new_end),
            crate::project::MAX_DURATION_SECS
        )));
    }
    let prefix = match lane_kind {
        AudioLaneKind::Music => "music",
        AudioLaneKind::Voice => "voice",
    };
    let mut new_id = String::new();
    for _ in 0..8 {
        let candidate = format!("{prefix}-{}", short_id(&Uuid::new_v4().to_string()));
        if find_audio_clip(&snapshot.html, &candidate).is_err() {
            new_id = candidate;
            break;
        }
    }
    if new_id.is_empty() {
        return Err(CoreError::Audio(
            "could not allocate a unique clip id".into(),
        ));
    }
    let (mut patched, _) =
        duplicate_audio_clip_element(&snapshot.html, clip_id, &new_id, new_start, lane)?;
    let mut meta = snapshot.meta.clone();
    let extended = new_end > snapshot.bookmarks.duration + 0.0005;
    if extended {
        let new_duration =
            ((new_end * 100.0).ceil() / 100.0).min(crate::project::MAX_DURATION_SECS);
        patched = set_root_duration(&patched, new_duration);
        meta.duration = new_duration;
    }
    meta.updated_at = now_iso();
    commit_project_html(&snapshot, &patched, &meta)?;
    let clip = find_audio_clip(&patched, &new_id)?;
    Ok(DuplicateAudioClipResult {
        clip,
        project_duration: meta.duration,
        extended,
    })
}

pub fn replace_music_clip_source(
    project_dir: &Path,
    clip_id: &str,
    new_src: &str,
    new_title: Option<&str>,
) -> CoreResult<AudioClipInfo> {
    if !new_src.starts_with(&format!("{MUSIC_DIR}/")) || new_src.contains("..") {
        return Err(CoreError::Audio(
            "replacement must be a file in assets/music".into(),
        ));
    }
    let library = load_audio_library(project_dir);
    let media_duration = media_duration_for(project_dir, new_src, &library);
    let snapshot = read_project_html(project_dir)?;
    let current = find_audio_clip(&snapshot.html, clip_id)?;
    let mut changes = AudioClipChanges {
        src: Some(new_src.to_string()),
        ..AudioClipChanges::default()
    };
    if let Some(title) = new_title.map(str::trim).filter(|value| !value.is_empty()) {
        changes.name = Some(Some(title.to_string()));
    }
    let mut media_start = current.media_start;
    let mut duration = current.duration;
    if let Some(limit) = media_duration.filter(|value| *value > 0.0) {
        if duration > limit {
            duration = limit;
        }
        if media_start + duration > limit {
            media_start = 0.0;
        }
        if media_start + duration > limit {
            duration = (limit - media_start).max(MIN_CLIP_SECONDS);
        }
        if media_start + duration > limit + 0.005 {
            return Err(CoreError::Audio(format!(
                "replacement audio is too short ({} s)",
                format_seconds(limit)
            )));
        }
        changes.media_start = Some(media_start);
        changes.duration = Some(duration);
    }
    let (mut patched, _) = update_audio_clip_element(&snapshot.html, clip_id, &changes)?;
    let mut meta = snapshot.meta.clone();
    let end = current.start + duration;
    if end > snapshot.bookmarks.duration + 0.0005 {
        let new_duration = ((end * 100.0).ceil() / 100.0).min(crate::project::MAX_DURATION_SECS);
        patched = set_root_duration(&patched, new_duration);
        meta.duration = new_duration;
    }
    meta.updated_at = now_iso();
    commit_project_html(&snapshot, &patched, &meta)?;
    find_audio_clip(&patched, clip_id)
}

/// Lists project audio files for the agent context: music entries and voiceover records.
pub fn audio_context_entries(project_dir: &Path) -> Vec<(String, String, Option<f64>, String)> {
    let mut out = Vec::new();
    let library = load_audio_library(project_dir);
    for entry in &library.entries {
        out.push((
            entry.file.clone(),
            "music".to_string(),
            entry.duration_seconds,
            entry.origin.clone(),
        ));
    }
    for record in crate::voiceover::list_project_voiceovers(project_dir) {
        out.push((
            record.file.clone(),
            "voice".to_string(),
            Some(record.duration_seconds),
            "voiceover".into(),
        ));
    }
    out.sort_by(|left, right| left.0.cmp(&right.0));
    out
}

/// Parses root audio clips for context listings; ignores empty/invalid HTML.
pub fn project_audio_clips(project_dir: &Path) -> Vec<AudioClipInfo> {
    let html = fs::read_to_string(project_dir.join("index.html")).unwrap_or_default();
    list_root_audio_clips(&html).unwrap_or_default()
}

pub fn audio_clip_kind(clip: &AudioClipInfo) -> &'static str {
    let src = clip.src.to_ascii_lowercase();
    let id = clip.id.to_ascii_lowercase();
    if src.contains("voice") || id.contains("voice") || src.contains("narration") {
        "voice"
    } else {
        "music"
    }
}

pub fn is_audio_clip_kind(clip_kind: ClipKind) -> bool {
    clip_kind == ClipKind::Audio
}

pub fn find_composition_root_checked(html: &str) -> CoreResult<()> {
    find_composition_root(html).map(|_| ())
}
