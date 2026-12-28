//! Music/audio library state, bundled samples, import/probe flow, preview playback and timeline
//! audio inspector actions.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use framekit_core::audio::{
    AddAudioClipDraft, AudioEntry, AudioProbeInfo, ImportMusicOptions, add_audio_clip_to_project,
    duplicate_project_audio_clip, import_music_file, load_audio_library, remove_music_file,
    replace_music_clip_source, set_audio_entry_probe, update_project_audio_clip,
};
use framekit_core::audio_clip::{AudioClipChanges, AudioLaneKind, MIN_CLIP_SECONDS};
use framekit_core::components::ComponentStatus;
use framekit_core::error::CoreError;
use framekit_core::timeline::{ClipKind, TimelineClip};
use rune::{Player, PlayerState, Tx};
use serde::Deserialize;
use serde_json::Value;

use crate::state::{ActiveDialog, AppState, ToastKind};
use crate::workspace::{ProjectCheck, WaveformData};

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BundledTrackDef {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    pub file: String,
    #[serde(default)]
    pub duration_seconds: f64,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub source: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MusicManifest {
    #[serde(default)]
    tracks: Vec<BundledTrackDef>,
}

#[derive(Clone, Debug)]
pub struct BundledTrack {
    pub id: String,
    pub title: String,
    pub description: String,
    pub file: String,
    pub path: Option<PathBuf>,
    pub duration_seconds: f64,
    pub license: String,
    pub source: String,
}

pub struct MusicPreview {
    pub file: String,
    pub player: Player,
    pub playing: bool,
    pub time: f64,
    pub duration: f64,
}

pub struct AudioUi {
    pub entries: Vec<AudioEntry>,
    pub bundled: Vec<BundledTrack>,
    pub selected_entry: Option<String>,
    pub preview: Option<MusicPreview>,
    pub probe_pending: HashSet<String>,
    pub probe_errors: HashMap<String, String>,
    pub import_error: Option<String>,
    pub imported_once: bool,
    pub pending_add: Option<String>,
    pub pending_replace: Option<(String, String)>,
    pub waveform_errors: HashMap<String, String>,
}

impl AudioUi {
    pub fn from_resources(app_resources: Option<&Path>) -> Self {
        Self {
            entries: Vec::new(),
            bundled: load_bundled_tracks(app_resources),
            selected_entry: None,
            preview: None,
            probe_pending: HashSet::new(),
            probe_errors: HashMap::new(),
            import_error: None,
            imported_once: false,
            pending_add: None,
            pending_replace: None,
            waveform_errors: HashMap::new(),
        }
    }

    pub fn previewing(&self, file: &str) -> bool {
        self.preview
            .as_ref()
            .is_some_and(|preview| preview.file == file && preview.playing)
    }

    pub fn entry(&self, file: &str) -> Option<&AudioEntry> {
        self.entries.iter().find(|entry| entry.file == file)
    }

    pub fn probing(&self, file: &str) -> bool {
        self.probe_pending.contains(file)
    }
}

pub(crate) fn load_bundled_tracks(app_resources: Option<&Path>) -> Vec<BundledTrack> {
    let Some(resources) = app_resources else {
        return Vec::new();
    };
    let dir = resources.join("music");
    let manifest = std::fs::read_to_string(dir.join("music.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<MusicManifest>(&text).ok())
        .unwrap_or(MusicManifest { tracks: Vec::new() });
    manifest
        .tracks
        .into_iter()
        .map(|track| {
            let path = dir.join(&track.file);
            BundledTrack {
                id: track.id,
                title: track.title,
                description: track.description,
                file: track.file,
                path: path.is_file().then_some(path),
                duration_seconds: track.duration_seconds,
                license: track.license,
                source: track.source,
            }
        })
        .collect()
}

pub fn format_audio_duration(seconds: Option<f64>) -> String {
    match seconds {
        Some(value) if value.is_finite() && value > 0.0 => {
            let minutes = (value / 60.0).floor() as u64;
            let secs = value - minutes as f64 * 60.0;
            if minutes > 0 {
                format!("{minutes}:{secs:04.1}")
            } else {
                format!("{secs:.1} s")
            }
        }
        _ => "—".into(),
    }
}

pub fn format_audio_format(entry: &AudioEntry) -> String {
    let mut parts = vec![
        entry
            .format_name
            .clone()
            .or_else(|| Some(entry.format.clone()))
            .unwrap_or_else(|| entry.format.clone())
            .split(',')
            .next()
            .unwrap_or(&entry.format)
            .to_string(),
    ];
    if let Some(rate) = entry.sample_rate.filter(|rate| *rate > 0) {
        parts.push(format!("{} kHz", rate as f64 / 1000.0));
    }
    if let Some(channels) = entry.channels.filter(|channels| *channels > 0) {
        parts.push(match channels {
            1 => "mono".into(),
            2 => "stereo".into(),
            other => format!("{other} ch"),
        });
    }
    parts.join(" · ")
}

pub fn entry_origin_label(entry: &AudioEntry) -> &'static str {
    match entry.origin.as_str() {
        "bundled" => "Bundled",
        "agent" => "Project file",
        _ => "Imported",
    }
}

impl AppState {
    pub fn refresh_audio_library(&mut self) {
        let Some(ws) = &self.workspace else {
            self.audio.entries.clear();
            return;
        };
        let library = load_audio_library(&ws.project_dir);
        self.audio.entries = library.entries;
        if let Some(selected) = &self.audio.selected_entry
            && !self
                .audio
                .entries
                .iter()
                .any(|entry| &entry.file == selected)
        {
            self.audio.selected_entry = None;
        }
        if self.audio.selected_entry.is_none() {
            self.audio.selected_entry = self.audio.entries.first().map(|entry| entry.file.clone());
        }
    }

    pub fn audio_open_music_dialog(&mut self) {
        if self.workspace.is_none() {
            return;
        }
        if self.audio.bundled.is_empty() {
            self.audio.bundled = load_bundled_tracks(self.app_resources.as_deref());
        }
        self.refresh_audio_library();
        self.audio.import_error = None;
        self.dialog = ActiveDialog::MusicLibrary;
    }

    pub fn audio_close_music_dialog(&mut self) {
        self.audio_stop_preview();
        self.audio.import_error = None;
        self.audio.pending_add = None;
        if matches!(self.dialog, ActiveDialog::MusicLibrary) {
            self.dialog = ActiveDialog::None;
        }
    }

    pub fn audio_toggle_preview(&mut self, file: &str) {
        let Some(ws) = &self.workspace else {
            return;
        };
        let path = ws.project_dir.join(file);
        if let Some(preview) = &mut self.audio.preview
            && preview.file == file
        {
            if preview.playing {
                preview.player.pause();
                preview.playing = false;
            } else {
                let duration = preview
                    .player
                    .duration()
                    .unwrap_or(preview.duration)
                    .max(0.0);
                if duration > 0.0 && preview.player.time() >= duration - 0.05 {
                    preview.player.seek(0.0);
                }
                preview.player.play();
                preview.playing = true;
            }
            return;
        }
        self.audio_stop_preview();
        if !path.is_file() {
            self.audio.import_error = Some(format!("Audio file is missing: {file}"));
            return;
        }
        let player = Player::audio(path.display().to_string());
        player.set_volume(0.95);
        player.play();
        let duration = self
            .audio
            .entry(file)
            .and_then(|entry| entry.duration_seconds)
            .or_else(|| player.duration())
            .unwrap_or_else(|| path_duration(&path).unwrap_or(0.0));
        self.audio.selected_entry = Some(file.to_string());
        self.audio.preview = Some(MusicPreview {
            file: file.to_string(),
            player,
            playing: true,
            time: 0.0,
            duration,
        });
    }

    pub fn audio_stop_preview(&mut self) {
        if let Some(preview) = self.audio.preview.take() {
            preview.player.pause();
        }
    }

    pub fn poll_audio(&mut self) -> bool {
        let Some(preview) = &mut self.audio.preview else {
            return false;
        };
        let mut changed = false;
        let playing = preview.player.is_playing();
        if playing != preview.playing && !matches!(preview.player.state(), PlayerState::Ended) {
            preview.playing = playing;
            changed = true;
        }
        let time = preview.player.time();
        if (time - preview.time).abs() > 0.02 {
            preview.time = time;
            changed = true;
        }
        let duration = preview.player.duration().unwrap_or(preview.duration);
        if (duration - preview.duration).abs() > 0.02 {
            preview.duration = duration;
            changed = true;
        }
        if matches!(preview.player.state(), PlayerState::Ended) && preview.playing {
            preview.playing = false;
            changed = true;
        }
        if preview.playing {
            changed = true;
        }
        changed
    }

    pub fn audio_import_and_add_first(&mut self, paths: Vec<PathBuf>) {
        self.audio_import_paths(paths, true);
    }

    pub fn audio_import_paths(&mut self, paths: Vec<PathBuf>, add_first: bool) {
        let Some(project_dir) = self.workspace.as_ref().map(|ws| ws.project_dir.clone()) else {
            return;
        };
        let engine_ready = self.engine_ready();
        self.audio.import_error = None;
        self.audio.imported_once = true;
        let mut first_file: Option<String> = None;
        let mut errors: Vec<String> = Vec::new();
        let mut imported_files: Vec<(String, bool)> = Vec::new();
        for path in paths {
            let ext = path
                .extension()
                .and_then(|value| value.to_str())
                .map(|value| value.to_ascii_lowercase())
                .unwrap_or_default();
            if !framekit_core::audio::SUPPORTED_AUDIO_EXTENSIONS.contains(&ext.as_str()) {
                match import_music_file(&project_dir, &path, &ImportMusicOptions::default()) {
                    Ok(_) => {}
                    Err(error) => errors.push(error.to_string()),
                }
                continue;
            }
            if ext != "wav" && !engine_ready {
                errors.push(format!(
                    "{}: install the video engine (Chrome + FFmpeg) in Settings → Components to import {ext} audio",
                    path.file_name()
                        .map(|name| name.to_string_lossy().to_string())
                        .unwrap_or_else(|| path.display().to_string())
                ));
                continue;
            }
            let options = ImportMusicOptions::default();
            match import_music_file(&project_dir, &path, &options) {
                Ok(imported) => {
                    let file = imported.entry.file.clone();
                    if first_file.is_none() {
                        first_file = Some(file.clone());
                    }
                    imported_files.push((file.clone(), imported.reused));
                    if engine_ready {
                        self.request_audio_probe(&file);
                    }
                }
                Err(error) => errors.push(error.to_string()),
            }
        }
        self.refresh_audio_library();
        if let Some(first) = &first_file {
            self.audio.selected_entry = Some(first.clone());
            if add_first {
                let has_duration = self
                    .audio
                    .entry(first)
                    .and_then(|entry| entry.media_duration_seconds())
                    .is_some();
                if has_duration {
                    self.audio_add_entry_at_playhead(first);
                } else {
                    self.audio.pending_add = Some(first.clone());
                }
            }
        }
        if !errors.is_empty() {
            self.audio.import_error = Some(errors.join("\n"));
        } else if !imported_files.is_empty() {
            let reused = imported_files.iter().filter(|(_, reused)| *reused).count();
            let fresh = imported_files.len() - reused;
            let summary = match (fresh, reused, add_first) {
                (0, count, _) => format!(
                    "{count} file{} already in the music library",
                    if count == 1 { "" } else { "s" }
                ),
                (count, 0, true) => format!(
                    "Imported {count} audio file{} and added the first at the playhead",
                    if count == 1 { "" } else { "s" }
                ),
                (count, 0, false) => format!(
                    "Imported {count} audio file{}",
                    if count == 1 { "" } else { "s" }
                ),
                (fresh, reused, _) => format!(
                    "Imported {fresh} new file{} ({reused} already in the library)",
                    if fresh == 1 { "" } else { "s" }
                ),
            };
            self.push_toast(ToastKind::Success, "Music imported", Some(summary));
        }
    }

    pub fn request_audio_probe(&mut self, file: &str) {
        let Some((project_dir, project_id)) = self
            .workspace
            .as_ref()
            .map(|ws| (ws.project_dir.clone(), ws.project_id.clone()))
        else {
            return;
        };
        if !self.audio.probe_pending.insert(file.to_string()) {
            return;
        }
        self.audio.probe_errors.remove(file);
        let client = match self.ensure_media() {
            Ok(client) => client,
            Err(error) => {
                self.audio.probe_pending.remove(file);
                self.audio.probe_errors.insert(file.to_string(), error);
                self.audio_probe_finished(file);
                return;
            }
        };
        let path = project_dir.join(file);
        if !client.send(
            crate::workspace::scoped_media_tag(&project_id, format!("audio-probe:{file}")),
            "audio.probe",
            serde_json::json!({ "file": path }),
        ) {
            self.audio.probe_pending.remove(file);
            self.audio.probe_errors.insert(
                file.to_string(),
                "The media engine could not be started.".into(),
            );
        }
    }

    pub fn audio_retry_probe(&mut self, file: &str) {
        self.audio.probe_errors.remove(file);
        self.request_audio_probe(file);
    }

    pub fn audio_retry_waveforms(&mut self) {
        if let Some(ws) = &mut self.workspace {
            ws.waveform_requested.clear();
        }
        self.audio.waveform_errors.clear();
        self.ensure_waveforms();
    }

    pub fn handle_audio_probe_result(&mut self, file: &str, result: Result<Value, String>) -> bool {
        let Some(ws) = &self.workspace else {
            self.audio.probe_pending.remove(file);
            return false;
        };
        let project_dir = ws.project_dir.clone();
        self.audio.probe_pending.remove(file);
        match result {
            Ok(value) => {
                let probe = AudioProbeInfo {
                    duration_seconds: value
                        .get("duration")
                        .and_then(Value::as_f64)
                        .filter(|duration| *duration > 0.0),
                    format_name: value
                        .get("formatName")
                        .and_then(Value::as_str)
                        .filter(|value| !value.is_empty())
                        .map(str::to_string),
                    codec_name: value
                        .get("codecName")
                        .and_then(Value::as_str)
                        .filter(|value| !value.is_empty())
                        .map(str::to_string),
                    sample_rate: value
                        .get("sampleRate")
                        .and_then(Value::as_u64)
                        .filter(|rate| *rate > 0)
                        .map(|rate| rate as u32),
                    channels: value
                        .get("channels")
                        .and_then(Value::as_u64)
                        .filter(|channels| *channels > 0)
                        .map(|channels| channels as u32),
                    bit_rate: value
                        .get("bitRate")
                        .and_then(Value::as_u64)
                        .filter(|rate| *rate > 0),
                };
                match set_audio_entry_probe(&project_dir, file, &probe) {
                    Ok(_) => {
                        self.refresh_audio_library();
                        self.audio.probe_errors.remove(file);
                    }
                    Err(error) => {
                        self.audio
                            .probe_errors
                            .insert(file.to_string(), error.to_string());
                    }
                }
            }
            Err(error) => {
                self.audio.probe_errors.insert(file.to_string(), error);
            }
        }
        self.audio_probe_finished(file);
        true
    }

    fn audio_probe_finished(&mut self, file: &str) {
        let pending_add = self.audio.pending_add.clone();
        if pending_add.as_deref() == Some(file) {
            let has_duration = self
                .audio
                .entry(file)
                .and_then(|entry| entry.media_duration_seconds())
                .is_some();
            if has_duration {
                self.audio.pending_add = None;
                self.audio_add_entry_at_playhead(file);
            }
        }
        let pending_replace = self.audio.pending_replace.clone();
        if let Some((clip_id, replace_file)) = pending_replace
            && replace_file == file
            && !self.audio.probe_pending.contains(file)
        {
            self.audio.pending_replace = None;
            if self.audio.probe_errors.contains_key(file) {
                if let Some(ws) = &mut self.workspace {
                    ws.audio_inspector_error = self.audio.probe_errors.get(file).cloned();
                }
            } else {
                self.finish_replace_clip(&clip_id, file);
            }
        }
    }

    pub fn audio_add_entry_at_playhead(&mut self, file: &str) {
        let Some(entry) = self.audio.entry(file).cloned() else {
            return;
        };
        let Some(ws) = &self.workspace else {
            return;
        };
        let Some(duration) = entry.media_duration_seconds().or_else(|| {
            ws.project_dir
                .join(file)
                .is_file()
                .then(|| path_duration(&ws.project_dir.join(file)))
                .flatten()
        }) else {
            self.audio.import_error = Some(format!(
                "{}: audio length is not known yet — install the video engine or wait for probing to finish",
                entry.title
            ));
            return;
        };
        let fps = ws.project_fps.max(1) as f64;
        let start = ((ws.current_time().max(0.0) * fps).round() / fps).max(0.0);
        let project_dir = ws.project_dir.clone();
        let draft = AddAudioClipDraft {
            src: file.to_string(),
            start,
            duration: Some(duration),
            media_start: 0.0,
            volume: 1.0,
            name: Some(entry.title.clone()),
            lane: AudioLaneKind::Music,
        };
        let capture = self.history_begin();
        match add_audio_clip_to_project(&project_dir, &draft) {
            Ok(result) => {
                self.audio.import_error = None;
                self.audio.selected_entry = Some(file.to_string());
                self.history_commit(
                    capture,
                    "Add music clip",
                    "audio_add",
                    Some(&result.clip.id),
                );
                self.finish_audio_edit(
                    Some(result.clip.id.clone()),
                    result.project_duration,
                    result.extended,
                );
                self.push_toast(
                    ToastKind::Success,
                    "Music added",
                    Some(format!(
                        "{} at {} s on lane {}",
                        entry.title,
                        framekit_core::audio_clip::format_seconds(result.clip.start),
                        result.clip.track_index
                    )),
                );
            }
            Err(error) => {
                self.audio.import_error = Some(error.to_string());
                self.push_toast(
                    ToastKind::Error,
                    "Could not add music",
                    Some(error.to_string()),
                );
            }
        }
    }

    pub fn audio_add_bundled(&mut self, id: &str) {
        let Some(track) = self
            .audio
            .bundled
            .iter()
            .find(|track| track.id == id)
            .cloned()
        else {
            return;
        };
        let Some(path) = track.path else {
            self.audio.import_error = Some(format!(
                "Bundled track {} is missing from app resources.",
                track.title
            ));
            return;
        };
        let Some(project_dir) = self.workspace.as_ref().map(|ws| ws.project_dir.clone()) else {
            return;
        };
        let options = ImportMusicOptions {
            title: Some(track.title.clone()),
            origin: "bundled".into(),
            license: Some(track.license.clone()),
            source: Some(track.source.clone()),
        };
        match import_music_file(&project_dir, &path, &options) {
            Ok(imported) => {
                self.refresh_audio_library();
                self.audio.selected_entry = Some(imported.entry.file.clone());
                if self.engine_ready() {
                    self.request_audio_probe(&imported.entry.file);
                }
                self.audio_add_entry_at_playhead(&imported.entry.file);
            }
            Err(error) => {
                self.audio.import_error = Some(error.to_string());
            }
        }
    }

    pub fn prompt_remove_audio_entry(&mut self, file: &str) {
        self.audio_stop_preview();
        self.dialog = ActiveDialog::ConfirmRemoveAudio(file.to_string());
    }

    pub fn confirm_remove_audio_entry(&mut self, file: &str) {
        self.dialog = ActiveDialog::None;
        let Some(project_dir) = self.workspace.as_ref().map(|ws| ws.project_dir.clone()) else {
            return;
        };
        match remove_music_file(&project_dir, file) {
            Ok(()) => {
                self.audio.import_error = None;
                self.refresh_audio_library();
                self.push_toast(
                    ToastKind::Info,
                    "Music removed",
                    Some(format!("Removed {file} from the project.")),
                );
            }
            Err(error) => {
                self.audio.import_error = Some(error.to_string());
                self.push_toast(
                    ToastKind::Error,
                    "Could not remove music",
                    Some(error.to_string()),
                );
            }
        }
    }

    pub fn audio_close_and_open_settings(&mut self) {
        self.audio_close_music_dialog();
        self.navigate(framekit_core::settings::Screen::Settings);
    }

    pub fn audio_add_voice_asset_at_playhead(&mut self, file: &str, title: &str) {
        let Some(ws) = &self.workspace else {
            return;
        };
        let project_dir = ws.project_dir.clone();
        let Some(duration) = path_duration(&project_dir.join(file)) else {
            self.audio.import_error = Some(format!("{file} is missing or unreadable."));
            return;
        };
        let fps = ws.project_fps.max(1) as f64;
        let start = ((ws.current_time().max(0.0) * fps).round() / fps).max(0.0);
        let draft = AddAudioClipDraft {
            src: file.to_string(),
            start,
            duration: Some(duration),
            media_start: 0.0,
            volume: 1.0,
            name: Some(title.chars().take(80).collect()),
            lane: AudioLaneKind::Voice,
        };
        let capture = self.history_begin();
        match add_audio_clip_to_project(&project_dir, &draft) {
            Ok(result) => {
                self.history_commit(
                    capture,
                    "Add voiceover clip",
                    "audio_add_voice",
                    Some(&result.clip.id),
                );
                self.finish_audio_edit(
                    Some(result.clip.id.clone()),
                    result.project_duration,
                    result.extended,
                );
                self.push_toast(
                    ToastKind::Success,
                    "Voiceover added",
                    Some(format!(
                        "Inserted at {} s on lane {}.",
                        framekit_core::audio_clip::format_seconds(result.clip.start),
                        result.clip.track_index
                    )),
                );
            }
            Err(error) => {
                self.audio.import_error = Some(error.to_string());
            }
        }
    }

    pub fn audio_reveal_entry(&mut self, tx: &mut Tx, file: &str) {
        if !self.audio_reveal_project_file(tx, file) {
            self.audio.import_error =
                Some(format!("Could not reveal {file}: the file is missing."));
        }
    }

    pub fn audio_entry_referenced(&self, file: &str) -> bool {
        self.workspace
            .as_ref()
            .and_then(|ws| ws.timeline.as_ref())
            .is_some_and(|doc| {
                doc.tracks
                    .iter()
                    .flat_map(|track| track.clips.iter())
                    .any(|clip| clip.kind == ClipKind::Audio && clip.src.as_deref() == Some(file))
            })
    }

    pub fn audio_clip_media_duration(&self, src: &str) -> Option<f64> {
        if let Some(entry) = self.audio.entry(src)
            && let Some(duration) = entry.media_duration_seconds()
        {
            return Some(duration);
        }
        let project_dir = self.workspace.as_ref().map(|ws| ws.project_dir.clone())?;
        if src.starts_with("assets/voice/")
            && let Some(record) = framekit_core::voiceover::list_project_voiceovers(&project_dir)
                .into_iter()
                .find(|record| record.file == src)
        {
            return Some(record.duration_seconds);
        }
        path_duration(&project_dir.join(src))
    }

    pub fn selected_audio_clip(&self) -> Option<(TimelineClip, bool, Option<f64>)> {
        let ws = self.workspace.as_ref()?;
        let clip = ws.selected_clip()?.clone();
        if clip.kind != ClipKind::Audio {
            return None;
        }
        let is_voice = clip.src.as_deref().is_some_and(|src| {
            let lower = format!("{} {src}", clip.id).to_ascii_lowercase();
            lower.contains("voice") || lower.contains("narration") || lower.contains("tts")
        });
        let duration = clip
            .src
            .as_deref()
            .and_then(|src| self.audio_clip_media_duration(src));
        Some((clip, is_voice, duration))
    }

    pub fn audio_set_clip_volume_draft(&mut self, volume: f32) {
        if let Some(ws) = &mut self.workspace {
            ws.audio_volume_draft = Some(volume.clamp(0.0, 1.0));
        }
    }

    pub fn audio_commit_clip_volume(&mut self, volume: f32) {
        let volume = (volume.clamp(0.0, 1.0) * 100.0).round() / 100.0;
        if let Some(ws) = &mut self.workspace {
            ws.audio_volume_draft = None;
        }
        self.apply_selected_audio_changes(
            AudioClipChanges {
                volume: Some(volume),
                ..AudioClipChanges::default()
            },
            "Change clip volume",
            "audio_volume",
        );
    }

    pub fn audio_toggle_clip_mute(&mut self) {
        let Some((clip, _, _)) = self.selected_audio_clip() else {
            return;
        };
        self.apply_selected_audio_changes(
            AudioClipChanges {
                muted: Some(!clip.muted),
                ..AudioClipChanges::default()
            },
            if clip.muted {
                "Unmute clip"
            } else {
                "Mute clip"
            },
            "audio_mute",
        );
    }

    pub fn audio_trim_in_step(&mut self, delta: f64) {
        let Some((clip, _, _)) = self.selected_audio_clip() else {
            return;
        };
        let new_start = clip.start + delta;
        let new_source_in = clip.source_in + delta;
        let new_duration = clip.duration - delta;
        if new_start < -1e-9 || new_source_in < -1e-9 {
            self.set_inspector_error(Some("Already at the start of the audio.".into()));
            return;
        }
        if new_duration < MIN_CLIP_SECONDS - 1e-9 {
            self.set_inspector_error(Some("Clips must stay at least 0.1 s long.".into()));
            return;
        }
        self.apply_selected_audio_changes(
            AudioClipChanges {
                start: Some(new_start.max(0.0)),
                media_start: Some(new_source_in.max(0.0)),
                duration: Some(new_duration),
                ..AudioClipChanges::default()
            },
            "Trim clip start",
            "audio_trim",
        );
    }

    pub fn audio_trim_out_step(&mut self, delta: f64) {
        let Some((clip, _, media_duration)) = self.selected_audio_clip() else {
            return;
        };
        let new_duration = clip.duration + delta;
        if new_duration < MIN_CLIP_SECONDS - 1e-9 {
            self.set_inspector_error(Some("Clips must stay at least 0.1 s long.".into()));
            return;
        }
        if let Some(limit) = media_duration
            && clip.source_in + new_duration > limit + 0.005
        {
            self.set_inspector_error(Some(
                "Clip already reaches the end of the audio file.".into(),
            ));
            return;
        }
        self.apply_selected_audio_changes(
            AudioClipChanges {
                duration: Some(new_duration),
                ..AudioClipChanges::default()
            },
            "Trim clip end",
            "audio_trim",
        );
    }

    fn set_inspector_error(&mut self, message: Option<String>) {
        if let Some(ws) = &mut self.workspace {
            ws.audio_inspector_error = message;
        }
    }

    fn apply_selected_audio_changes(
        &mut self,
        changes: AudioClipChanges,
        label: &str,
        operation: &str,
    ) -> bool {
        let Some(ws) = &self.workspace else {
            return false;
        };
        let Some(clip) = ws.selected_clip().cloned() else {
            return false;
        };
        let project_dir = ws.project_dir.clone();
        let clip_id = clip.id.clone();
        let media_duration = clip
            .src
            .as_deref()
            .and_then(|src| self.audio_clip_media_duration(src));
        let capture = self.history_begin();
        match update_project_audio_clip(&project_dir, &clip_id, &changes, media_duration) {
            Ok(info) => {
                self.set_inspector_error(None);
                self.history_commit(capture, label, operation, Some(&info.id));
                self.finish_audio_edit(Some(info.id), 0.0, false);
                true
            }
            Err(CoreError::Conflict(message)) => {
                self.push_toast(ToastKind::Error, "Project changed", Some(message.clone()));
                self.refresh_after_conflict();
                self.set_inspector_error(Some(message));
                false
            }
            Err(error) => {
                self.set_inspector_error(Some(error.to_string()));
                false
            }
        }
    }

    pub fn audio_duplicate_selected_clip(&mut self) {
        let Some(ws) = &self.workspace else {
            return;
        };
        let Some(clip) = ws.selected_clip().cloned() else {
            return;
        };
        let project_dir = ws.project_dir.clone();
        let capture = self.history_begin();
        match duplicate_project_audio_clip(&project_dir, &clip.id) {
            Ok(result) => {
                self.set_inspector_error(None);
                self.history_commit(
                    capture,
                    "Duplicate clip",
                    "audio_duplicate",
                    Some(&result.clip.id),
                );
                self.finish_audio_edit(
                    Some(result.clip.id.clone()),
                    result.project_duration,
                    result.extended,
                );
                self.push_toast(
                    ToastKind::Success,
                    "Clip duplicated",
                    Some(format!(
                        "Copy starts at {} s.",
                        framekit_core::audio_clip::format_seconds(result.clip.start)
                    )),
                );
            }
            Err(error) => {
                self.set_inspector_error(Some(error.to_string()));
            }
        }
    }

    pub fn audio_remove_selected_clip(&mut self) {
        let Some(ws) = &self.workspace else {
            return;
        };
        let Some(clip) = ws.selected_clip().cloned() else {
            return;
        };
        let project_dir = ws.project_dir.clone();
        let capture = self.history_begin();
        match framekit_core::audio::remove_project_audio_clip(&project_dir, &clip.id) {
            Ok(_) => {
                self.set_inspector_error(None);
                self.history_commit(capture, "Delete clip", "audio_remove", Some(&clip.id));
                self.finish_audio_edit(None, 0.0, false);
                self.push_toast(
                    ToastKind::Info,
                    "Clip removed",
                    Some("The audio file stays in the library.".into()),
                );
            }
            Err(CoreError::Conflict(message)) => {
                self.push_toast(ToastKind::Error, "Project changed", Some(message.clone()));
                self.refresh_after_conflict();
            }
            Err(error) => {
                self.set_inspector_error(Some(error.to_string()));
            }
        }
    }

    pub fn audio_replace_clip_with_path(&mut self, source: PathBuf) {
        let Some(ws) = &self.workspace else {
            return;
        };
        let Some(clip) = ws.selected_clip().cloned() else {
            return;
        };
        if clip.kind != ClipKind::Audio {
            return;
        }
        let is_voice = self
            .selected_audio_clip()
            .is_some_and(|(_, voice, _)| voice);
        if is_voice {
            self.set_inspector_error(Some("Replace is only available for music clips.".into()));
            return;
        }
        let project_dir = ws.project_dir.clone();
        let ext = source
            .extension()
            .and_then(|value| value.to_str())
            .map(|value| value.to_ascii_lowercase())
            .unwrap_or_default();
        if ext != "wav" && !self.engine_ready() {
            self.set_inspector_error(Some(
                "Install the video engine in Settings → Components to replace with compressed audio."
                    .into(),
            ));
            return;
        }
        match import_music_file(&project_dir, &source, &ImportMusicOptions::default()) {
            Ok(imported) => {
                let file = imported.entry.file.clone();
                self.refresh_audio_library();
                self.set_inspector_error(None);
                if imported.entry.media_duration_seconds().is_some() {
                    self.finish_replace_clip(&clip.id, &file);
                } else {
                    self.audio.pending_replace = Some((clip.id.clone(), file.clone()));
                    self.request_audio_probe(&file);
                }
            }
            Err(error) => {
                self.set_inspector_error(Some(error.to_string()));
            }
        }
    }

    fn finish_replace_clip(&mut self, clip_id: &str, file: &str) {
        let Some(ws) = &self.workspace else {
            return;
        };
        let project_dir = ws.project_dir.clone();
        let title = self.audio.entry(file).map(|entry| entry.title.clone());
        let _ = self.audio_clip_media_duration(file);
        let capture = self.history_begin();
        match replace_music_clip_source(&project_dir, clip_id, file, title.as_deref()) {
            Ok(_) => {
                self.set_inspector_error(None);
                self.history_commit(
                    capture,
                    "Replace clip music",
                    "audio_replace",
                    Some(clip_id),
                );
                self.audio.selected_entry = Some(file.to_string());
                self.finish_audio_edit(Some(clip_id.to_string()), 0.0, false);
                self.push_toast(
                    ToastKind::Success,
                    "Music replaced",
                    Some(format!("Clip now uses {file}.")),
                );
            }
            Err(error) => {
                self.set_inspector_error(Some(error.to_string()));
            }
        }
    }

    fn refresh_after_conflict(&mut self) {
        let index = self
            .workspace
            .as_ref()
            .map(|ws| ws.project_dir.join("index.html"));
        if let Some(index) = index {
            self.handle_project_changed_paths(vec![index]);
        }
    }

    fn finish_audio_edit(
        &mut self,
        keep_selection: Option<String>,
        project_duration: f64,
        extended: bool,
    ) {
        let Some(mut ws) = self.workspace.take() else {
            return;
        };
        let project_dir = ws.project_dir.clone();
        let meta = framekit_core::project::ProjectMeta::load_from(&project_dir).ok();
        let new_duration = meta
            .as_ref()
            .map(|meta| meta.duration)
            .unwrap_or(ws.project_duration);
        ws.project_duration = new_duration;
        ws.duration = new_duration.max(ws.duration);
        let fps = ws.project_fps as f64;
        match framekit_core::timeline::parse_project_timeline(&project_dir, fps, new_duration) {
            Ok(doc) => {
                ws.timeline = Some(doc);
                ws.timeline_error = None;
            }
            Err(error) => {
                ws.timeline = None;
                ws.timeline_error = Some(error.to_string());
            }
        }
        ws.selected_clip = keep_selection.filter(|id| {
            ws.timeline
                .as_ref()
                .and_then(|doc| doc.find_clip(id))
                .is_some()
        });
        ws.engine_ready = self.engine_ready();
        ws.issues.check = ProjectCheck::default();
        ws.changed_files = vec!["index.html".into()];
        let new_key = self.preview_cache_key_for(&project_dir, ws.project_fps);
        let old_key = ws.cache_key.clone();
        ws.cache_key = new_key.clone();
        ws.audio_volume_draft = None;
        ws.audio_inspector_error = None;
        ws.waveform_requested.clear();
        self.workspace = Some(ws);
        self.reload_projects();
        if let Some(selected_id) = self
            .selected
            .as_ref()
            .map(|summary| summary.id().to_string())
            && let Some(updated) = self.find_project(&selected_id).cloned()
        {
            self.selected = Some(updated);
        }
        if let Some(ws) = &mut self.workspace {
            ws.project_duration = new_duration;
            ws.duration = new_duration;
            if old_key != new_key {
                ws.preview_stale = ws
                    .preview
                    .as_ref()
                    .is_some_and(|preview| preview.cache_key != new_key);
            }
        }
        let _ = (project_duration, extended);
        self.ensure_waveforms();
        self.ensure_media_durations();
        self.refresh_audio_library();
        self.timeline_refresh_history();
        let auto = self.settings.auto_preview;
        let engine_ready = self.engine_ready();
        if auto && engine_ready {
            self.request_preview_render();
        }
        self.request_lint();
    }

    pub fn audio_request_picker(&mut self, tx: &mut Tx, add_first: bool) {
        if !self.engine_ready() {
            // WAV files can still be imported offline; open the picker and let import validate each file.
        }
        let options = rune::FileDialogOptions {
            title: "Import music".into(),
            confirm_label: Some("Import".into()),
            filters: vec![(
                "Audio".into(),
                framekit_core::audio::SUPPORTED_AUDIO_EXTENSIONS
                    .iter()
                    .map(|ext| ext.to_string())
                    .collect(),
            )],
            ..rune::FileDialogOptions::default()
        };
        tx.open_files(
            options,
            move |state: &mut AppState, result, _tx| match result {
                Ok(Some(paths)) => {
                    if add_first {
                        state.audio_import_and_add_first(paths);
                    } else {
                        state.audio_import_paths(paths, false);
                    }
                }
                Ok(None) => {}
                Err(error) => {
                    state.audio.import_error = Some(format!("Could not open file picker: {error}"));
                }
            },
        );
    }

    pub fn audio_replace_request_picker(&mut self, tx: &mut Tx) {
        let options = rune::FileDialogOptions {
            title: "Replace music clip".into(),
            confirm_label: Some("Replace".into()),
            filters: vec![(
                "Audio".into(),
                framekit_core::audio::SUPPORTED_AUDIO_EXTENSIONS
                    .iter()
                    .map(|ext| ext.to_string())
                    .collect(),
            )],
            ..rune::FileDialogOptions::default()
        };
        tx.open_files(
            options,
            move |state: &mut AppState, result, _tx| match result {
                Ok(Some(paths)) => {
                    if let Some(path) = paths.into_iter().next() {
                        state.audio_replace_clip_with_path(path);
                    }
                }
                Ok(None) => {}
                Err(error) => {
                    state.set_inspector_error(Some(format!("Could not open file picker: {error}")));
                }
            },
        );
    }

    pub fn audio_reveal_project_file(&self, tx: &mut Tx, file: &str) -> bool {
        let Some(ws) = &self.workspace else {
            return false;
        };
        let path = ws.project_dir.join(file);
        if path.exists() {
            let _ = crate::desktop_integration::reveal_in_file_manager(tx, &path);
            true
        } else {
            false
        }
    }

    pub fn music_scene_fixture(&mut self, kind: &str) {
        crate::workspace::scene_workspace(self, crate::workspace::WorkspaceScene::Preview);
        self.screen = framekit_core::settings::Screen::Project;
        self.settings.last_screen = framekit_core::settings::Screen::Project;
        self.settings.last_project_id = self
            .selected
            .as_ref()
            .map(|summary| summary.id().to_string());
        self.audio.bundled = load_bundled_tracks(self.app_resources.as_deref());
        self.audio.entries = demo_audio_entries();
        self.audio.selected_entry = self.audio.entries.first().map(|entry| entry.file.clone());
        self.audio.import_error = None;
        self.audio.probe_pending.clear();
        self.audio.probe_errors.clear();
        self.audio.waveform_errors.clear();
        if let Some(ws) = &mut self.workspace {
            let music_wave: Vec<f32> = (0..256)
                .map(|index| {
                    let t = index as f32 / 256.0;
                    (0.14 + 0.55 * (t * 31.0).sin().abs() * (0.55 + 0.45 * (t * 9.0).cos().abs()))
                        .clamp(0.0, 1.0)
                })
                .collect();
            ws.waveforms.insert(
                "assets/music.wav".into(),
                WaveformData {
                    bins: music_wave,
                    duration: 4.0,
                },
            );
        }
        match kind {
            "empty" => {
                self.audio.entries.clear();
                self.audio.selected_entry = None;
                self.audio.imported_once = false;
                self.dialog = ActiveDialog::MusicLibrary;
            }
            "no-engine" => {
                self.chromium_status = ComponentStatus::Missing;
                self.ffmpeg_status = ComponentStatus::Missing;
                self.setup = framekit_core::setup::SetupStatus::from_video_engine(false);
                if let Some(ws) = &mut self.workspace {
                    ws.engine_ready = false;
                }
                self.dialog = ActiveDialog::MusicLibrary;
            }
            "import-error" => {
                self.audio.import_error = Some(
                    "track.flac: file does not look like valid flac audio (unsupported or corrupt)"
                        .into(),
                );
                self.dialog = ActiveDialog::MusicLibrary;
            }
            "remove-confirm" => {
                self.dialog = ActiveDialog::ConfirmRemoveAudio("assets/music/theme.mp3".into());
            }
            "timeline" | "muted" | "trimmed" | "voice-inspector" => {
                self.dialog = ActiveDialog::None;
                if let Some(ws) = &mut self.workspace {
                    if let Some(doc) = &mut ws.timeline {
                        for track in &mut doc.tracks {
                            for clip in &mut track.clips {
                                if clip.id == "music" {
                                    clip.muted = kind == "muted";
                                    if kind == "trimmed" {
                                        clip.start = 0.25;
                                        clip.source_in = 0.5;
                                        clip.duration = 1.25;
                                    }
                                }
                            }
                        }
                    }
                    ws.selected_clip = Some(
                        if kind == "voice-inspector" {
                            "voice"
                        } else {
                            "music"
                        }
                        .to_string(),
                    );
                    if kind == "timeline" || kind == "muted" {
                        ws.time = 0.85;
                    }
                }
            }
            _ => {
                self.dialog = ActiveDialog::MusicLibrary;
            }
        }
    }
}

fn path_duration(path: &Path) -> Option<f64> {
    let bytes = std::fs::read(path).ok()?;
    framekit_core::voiceover::parse_wav(&bytes, false)
        .ok()
        .map(|info| info.duration_seconds())
}

fn demo_audio_entries() -> Vec<AudioEntry> {
    vec![
        AudioEntry {
            id: "demo-music-wav".into(),
            file: "assets/music.wav".into(),
            title: "Launch Theme".into(),
            original_name: "launch-theme.mp3".into(),
            bytes: 3_412_480,
            sha256: "demo".into(),
            format: "mp3".into(),
            duration_seconds: Some(4.0),
            sample_rate: Some(44_100),
            channels: Some(2),
            bit_rate: Some(192_000),
            codec_name: Some("mp3".into()),
            format_name: Some("mp3".into()),
            origin: "imported".into(),
            license: None,
            source: None,
            created_at: "2026-12-24T10:00:00Z".into(),
        },
        AudioEntry {
            id: "demo-ember".into(),
            file: "assets/music/ember-pulse.wav".into(),
            title: "Ember Pulse".into(),
            original_name: "ember-pulse.wav".into(),
            bytes: 384_044,
            sha256: "demo2".into(),
            format: "wav".into(),
            duration_seconds: Some(8.0),
            sample_rate: Some(24_000),
            channels: Some(1),
            bit_rate: Some(384_000),
            codec_name: Some("pcm_s16le".into()),
            format_name: Some("wav".into()),
            origin: "bundled".into(),
            license: Some("CC0-1.0".into()),
            source: Some("Original Framekit synthesized loop".into()),
            created_at: "2026-12-24T10:01:00Z".into(),
        },
        AudioEntry {
            id: "demo-theme".into(),
            file: "assets/music/theme.mp3".into(),
            title: "Theme Sketch".into(),
            original_name: "theme.mp3".into(),
            bytes: 2_204_120,
            sha256: "demo3".into(),
            format: "mp3".into(),
            duration_seconds: Some(91.2),
            sample_rate: Some(44_100),
            channels: Some(2),
            bit_rate: Some(160_000),
            codec_name: Some("mp3".into()),
            format_name: Some("mp3".into()),
            origin: "imported".into(),
            license: None,
            source: None,
            created_at: "2026-12-24T10:02:00Z".into(),
        },
    ]
}
