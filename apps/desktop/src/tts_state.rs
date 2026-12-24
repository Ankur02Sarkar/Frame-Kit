//! Local TTS state: Kokoro component install/repair, voice library, preview playback, script
//! composer, generated voiceover result and insertion into projects.

use std::collections::BTreeMap;
use std::env;
use std::path::{Path, PathBuf};

use framekit_core::components::{
    ComponentStatus, ComponentsManifest, InstallPhase, InstallProgress, InstalledComponent,
    KOKORO_COMPONENT,
};
use framekit_core::project::ProjectSummary;
use framekit_core::tts::{
    KOKORO_COMPONENT_VERSION, KOKORO_SPEED_DEFAULT, KOKORO_SPEED_MAX, KOKORO_SPEED_MIN, TtsState,
    VoiceCatalog, tts_status,
};
use framekit_core::voiceover::{VoiceoverDraft, VoiceoverRecord, save_project_voiceover};
use rune::{Player, PlayerState, TextEdit};
use serde_json::Value;

use crate::state::{ActiveDialog, AppState, ComponentInstallUi, ToastKind};
use crate::tts::{TtsBackgroundEvent, TtsClient, TtsLaunch, spawn_tts_worker, tts_config};

#[derive(Clone, Debug)]
pub struct TtsGeneration {
    pub phase: String,
    pub chunk: u32,
    pub chunk_total: u32,
    pub pct: f32,
}

impl TtsGeneration {
    pub fn label(&self) -> String {
        match self.phase.as_str() {
            "loading" => "Loading Kokoro model…".into(),
            "writing" => "Writing WAV…".into(),
            _ if self.chunk_total > 0 => {
                format!(
                    "Synthesizing chunk {}/{}",
                    self.chunk.max(1),
                    self.chunk_total
                )
            }
            _ => "Synthesizing…".into(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct TtsResult {
    pub path: PathBuf,
    pub voice: String,
    pub voice_name: Option<String>,
    pub speed: f32,
    pub duration_seconds: f64,
    pub bytes: u64,
    pub chunks: u32,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct PreviewPlayback {
    pub voice: String,
    pub path: PathBuf,
    pub duration: f64,
    pub cached: bool,
}

pub struct TtsUi {
    pub catalog: VoiceCatalog,
    pub status: TtsState,
    /// Voice ids whose files exist in the installed component.
    pub available_voices: Vec<String>,
    pub selected_voice: String,
    pub speed: f32,
    pub script: TextEdit,
    pub search: TextEdit,
    pub generating: bool,
    pub job_id: Option<String>,
    pub progress: Option<TtsGeneration>,
    pub result: Option<TtsResult>,
    pub player: Option<Player>,
    pub playing: bool,
    pub playback_time: f64,
    pub playback_duration: f64,
    pub preview_loading: bool,
    pub preview_voice: Option<String>,
    pub preview: Option<PreviewPlayback>,
    pub preview_player: Option<Player>,
    pub preview_playing: bool,
    pub error: Option<String>,
    pub target_project_id: Option<String>,
    pub insert_start: TextEdit,
    pub inserting: bool,
    pub last_inserted: Option<VoiceoverRecord>,
    pub voiceover_dialog_open: bool,
    pub client: Option<TtsClient>,
    pub pending: u32,
    pub host_error: Option<String>,
    pub initialized: bool,
}

impl TtsUi {
    pub fn from_resources(app_resources: Option<&Path>) -> Self {
        let catalog = VoiceCatalog::from_resources(app_resources);
        let selected_voice = catalog.default_voice.clone();
        Self {
            catalog,
            status: TtsState::Missing,
            available_voices: Vec::new(),
            selected_voice,
            speed: KOKORO_SPEED_DEFAULT,
            script: TextEdit::default(),
            search: TextEdit::default(),
            generating: false,
            job_id: None,
            progress: None,
            result: None,
            player: None,
            playing: false,
            playback_time: 0.0,
            playback_duration: 0.0,
            preview_loading: false,
            preview_voice: None,
            preview: None,
            preview_player: None,
            preview_playing: false,
            error: None,
            target_project_id: None,
            insert_start: TextEdit::new("0"),
            inserting: false,
            last_inserted: None,
            voiceover_dialog_open: false,
            client: None,
            pending: 0,
            host_error: None,
            initialized: false,
        }
    }

    pub fn installed(&self) -> bool {
        self.status.is_installed()
    }

    pub fn status_reason(&self) -> Option<String> {
        match &self.status {
            TtsState::RepairNeeded { reason } => Some(reason.clone()),
            _ => None,
        }
    }

    pub fn script_chars(&self) -> usize {
        self.script.text.trim().chars().count()
    }

    /// Estimated duration in seconds at the current speed (~2.7 words/sec at 1×).
    pub fn estimated_seconds(&self) -> f64 {
        let words = self
            .script
            .text
            .split_whitespace()
            .filter(|word| !word.is_empty())
            .count();
        if words == 0 {
            return 0.0;
        }
        let speed = (self.speed as f64).max(0.1);
        (words as f64 / 2.7) / speed
    }

    pub fn set_status(&mut self, status: TtsState, catalog: &VoiceCatalog) {
        let voice_ids: Vec<String> = match &status {
            TtsState::Installed { dir, .. } => catalog
                .voices
                .iter()
                .filter(|voice| dir.join(&voice.file).is_file())
                .map(|voice| voice.id.clone())
                .collect(),
            _ => Vec::new(),
        };
        let changed_dir = installed_dir(&self.status) != installed_dir(&status);
        self.status = status;
        self.available_voices = voice_ids;
        if changed_dir {
            self.client = None;
            self.initialized = false;
            self.host_error = None;
        }
        if !self.available_voices.is_empty()
            && !self.available_voices.contains(&self.selected_voice)
        {
            self.selected_voice = self
                .available_voices
                .first()
                .cloned()
                .unwrap_or_else(|| catalog.default_voice.clone());
        }
    }
}

pub fn installed_dir(status: &TtsState) -> Option<PathBuf> {
    match status {
        TtsState::Installed { dir, .. } => Some(dir.clone()),
        _ => None,
    }
}

fn installed_expected_files() -> Vec<String> {
    ComponentsManifest::bundled()
        .ok()
        .and_then(|manifest| manifest.component(KOKORO_COMPONENT).ok().cloned())
        .map(|def| def.expected_file_paths())
        .unwrap_or_default()
}

impl AppState {
    pub fn tts_ready(&self) -> bool {
        self.kokoro_status.is_installed()
    }

    pub fn tts_installed_dir(&self) -> Option<PathBuf> {
        match &self.kokoro_status {
            ComponentStatus::Installed(installed) => Some(installed.dir.clone()),
            _ => None,
        }
    }

    pub fn sync_tts_status(&mut self) {
        let mut status = tts_status(&self.components);
        // `refresh_component_statuses` has already updated the deep/shallow status; keep them in
        // sync so the Voices screen and setup strip agree.
        if !matches!(self.kokoro_status, ComponentStatus::Installed(_)) {
            status = match &self.kokoro_status {
                ComponentStatus::Missing => TtsState::Missing,
                ComponentStatus::RepairNeeded { reason } => TtsState::RepairNeeded {
                    reason: reason.clone(),
                },
                ComponentStatus::Installed(_) => status,
            };
        }
        let catalog = self.tts.catalog.clone();
        self.tts.set_status(status, &catalog);
    }

    pub fn ensure_tts(&mut self) -> Result<TtsClient, String> {
        if let Some(client) = &self.tts.client {
            return Ok(client.clone());
        }
        let node_bin = env::var("FRAMEKIT_NODE")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| "node".to_string());
        let entry = match env::var("FRAMEKIT_TTS_HOST_ENTRY")
            .ok()
            .filter(|value| !value.trim().is_empty())
        {
            Some(raw) => PathBuf::from(raw),
            None => {
                let candidate = Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../services/runtime/src/tts-host.ts");
                std::fs::canonicalize(&candidate).unwrap_or(candidate)
            }
        };
        let runtime_root = entry
            .parent()
            .and_then(|parent| {
                if parent.file_name().and_then(|name| name.to_str()) == Some("src")
                    || parent.file_name().and_then(|name| name.to_str()) == Some("dist")
                {
                    parent.parent().map(Path::to_path_buf)
                } else {
                    Some(parent.to_path_buf())
                }
            })
            .unwrap_or_else(|| entry.clone());
        let installed_dir = self.tts_installed_dir();
        let expected = installed_expected_files();
        let config = tts_config(
            self.paths.data_dir(),
            installed_dir.as_ref(),
            &expected,
            &self.tts.catalog,
            &self.settings.default_voice,
        );
        let launch = TtsLaunch {
            node_bin,
            entry,
            runtime_root,
            config,
            log_path: self.paths.logs_dir().join("tts-host.log"),
        };
        let client = spawn_tts_worker(launch, self.tts_bg_tx.clone())?;
        self.tts.client = Some(client.clone());
        self.tts.initialized = true;
        self.tts.host_error = None;
        Ok(client)
    }

    pub fn voices_install(&mut self) {
        if self.component_install.is_some() {
            return;
        }
        self.install_component(KOKORO_COMPONENT);
    }

    pub fn voices_cancel_install(&mut self) {
        self.cancel_component_install();
    }

    pub fn voices_verify(&mut self) {
        if self.component_install.is_some() {
            return;
        }
        let status = self.components.status_deep(KOKORO_COMPONENT);
        let ok = status.is_installed();
        let reason = match &status {
            ComponentStatus::RepairNeeded { reason } => Some(reason.clone()),
            _ => None,
        };
        self.kokoro_status = status;
        self.refresh_setup();
        self.sync_tts_status();
        if ok {
            self.push_toast(
                ToastKind::Success,
                "Kokoro verified",
                Some("All model and voice files passed checksum verification.".into()),
            );
        } else {
            self.push_toast(
                ToastKind::Error,
                "Kokoro needs repair",
                Some(reason.unwrap_or_else(|| "Verification failed.".into())),
            );
        }
    }

    pub fn voices_repair(&mut self) {
        if self.component_install.is_some() {
            return;
        }
        let _ = self.components.remove(KOKORO_COMPONENT);
        self.refresh_component_statuses();
        self.voices_install();
    }

    pub fn prompt_remove_kokoro(&mut self) {
        if self.component_install.is_some() {
            return;
        }
        self.dialog = ActiveDialog::ConfirmRemoveKokoro;
    }

    pub fn confirm_remove_kokoro(&mut self) {
        self.dialog = ActiveDialog::None;
        self.tts.client = None;
        self.tts.initialized = false;
        self.remove_component(KOKORO_COMPONENT);
        self.sync_tts_status();
    }

    pub fn voices_select_voice(&mut self, id: &str) {
        if self.tts.catalog.is_valid(id) {
            self.tts.selected_voice = id.to_string();
        }
    }

    pub fn voices_set_speed(&mut self, speed: f32) {
        let speed = if speed.is_finite() {
            speed.clamp(KOKORO_SPEED_MIN, KOKORO_SPEED_MAX)
        } else {
            KOKORO_SPEED_DEFAULT
        };
        self.tts.speed = (speed * 100.0).round() / 100.0;
        self.settings.tts_speed = self.tts.speed;
        self.persist_settings();
    }

    pub fn voices_set_default(&mut self, id: Option<&str>) {
        let id = id
            .map(str::to_string)
            .unwrap_or_else(|| self.tts.selected_voice.clone());
        if !self.tts.catalog.is_valid(&id) {
            return;
        }
        self.settings.default_voice = id.clone();
        self.persist_settings();
        self.push_toast(
            ToastKind::Success,
            "Default voice saved",
            Some(format!(
                "New voiceovers use {} by default.",
                self.tts.catalog.describe(&id).unwrap_or_else(|| id.clone())
            )),
        );
    }

    pub fn voices_stop_audio(&mut self) {
        if let Some(player) = &self.tts.preview_player {
            player.pause();
        }
        if let Some(player) = &self.tts.player {
            player.pause();
        }
        self.tts.preview_playing = false;
        self.tts.playing = false;
    }

    pub fn voices_preview(&mut self, voice: Option<&str>) {
        let Some(voice) = voice
            .map(str::to_string)
            .or_else(|| Some(self.tts.selected_voice.clone()))
        else {
            return;
        };
        if !self.tts.catalog.is_valid(&voice) {
            return;
        }
        if !self.tts_ready() {
            self.tts.error = Some("Install Kokoro in Voices before previewing voices.".into());
            return;
        }
        if self.tts.preview_loading {
            return;
        }
        self.tts.selected_voice = voice.clone();
        self.voices_stop_audio();
        let speed = self.tts.speed;
        let client = match self.ensure_tts() {
            Ok(client) => client,
            Err(error) => {
                self.tts.error = Some(error);
                return;
            }
        };
        let tag = format!("tts-preview:{voice}");
        let sent = client.send(
            tag,
            "tts.preview",
            serde_json::json!({ "voice": voice, "speed": speed }),
        );
        if sent {
            self.tts.preview_loading = true;
            self.tts.preview_voice = Some(voice);
            self.tts.preview = None;
            self.tts.error = None;
        } else {
            self.tts.error = Some("Could not start the local voice engine.".into());
        }
    }

    pub fn voices_toggle_preview(&mut self) {
        if let Some(player) = &self.tts.preview_player {
            if player.is_playing() {
                player.pause();
                self.tts.preview_playing = false;
            } else {
                player.play();
                self.tts.preview_playing = true;
            }
        } else {
            self.voices_preview(None);
        }
    }

    pub fn voices_generate(&mut self) {
        if self.tts.generating {
            return;
        }
        let text = self.tts.script.text.trim().to_string();
        if text.is_empty() {
            self.tts.error = Some("Enter a script to generate a voiceover.".into());
            return;
        }
        if text.chars().count() > framekit_core::tts::MAX_SCRIPT_CHARS {
            self.tts.error = Some(format!(
                "Script is too long (max {} characters).",
                framekit_core::tts::MAX_SCRIPT_CHARS
            ));
            return;
        }
        if !self.tts_ready() {
            self.tts.error = Some("Install Kokoro in Voices before generating a voiceover.".into());
            return;
        }
        let voice = self.tts.selected_voice.clone();
        if !self.tts.catalog.is_valid(&voice) {
            self.tts.error = Some("Pick a valid voice first.".into());
            return;
        }
        let speed = self.tts.speed.clamp(KOKORO_SPEED_MIN, KOKORO_SPEED_MAX);
        let client = match self.ensure_tts() {
            Ok(client) => client,
            Err(error) => {
                self.tts.error = Some(error);
                return;
            }
        };
        let job_id = format!(
            "tts-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        );
        let output = self
            .paths
            .runtime_dir()
            .join("tts-cache")
            .join("jobs")
            .join(format!("{job_id}.wav"));
        let params = serde_json::json!({
            "text": text,
            "voice": voice,
            "speed": speed,
            "outputPath": output,
            "jobId": job_id,
        });
        self.voices_stop_audio();
        self.tts.player = None;
        self.tts.playing = false;
        self.tts.playback_time = 0.0;
        self.tts.result = None;
        self.tts.last_inserted = None;
        self.tts.error = None;
        if client.send("tts-synth", "tts.synthesize", params) {
            self.tts.generating = true;
            self.tts.job_id = Some(job_id.clone());
            self.tts.progress = Some(TtsGeneration {
                phase: "loading".into(),
                chunk: 0,
                chunk_total: 1,
                pct: 0.0,
            });
            self.settings.tts_speed = speed;
            self.persist_settings();
        } else {
            self.tts.error = Some("Could not start the local voice engine.".into());
        }
    }

    pub fn voices_cancel_generation(&mut self) {
        if !self.tts.generating {
            return;
        }
        if let Some(client) = &self.tts.client {
            client.send(
                "tts-cancel",
                "tts.cancel",
                serde_json::json!({ "jobId": self.tts.job_id }),
            );
        }
    }

    pub fn voices_toggle_result_playback(&mut self) {
        let Some(player) = &self.tts.player else {
            return;
        };
        if player.is_playing() {
            player.pause();
            self.tts.playing = false;
            return;
        }
        let duration = player
            .duration()
            .or_else(|| {
                self.tts
                    .result
                    .as_ref()
                    .map(|result| result.duration_seconds)
            })
            .unwrap_or(0.0);
        if duration > 0.0 && player.time() >= duration - 0.05 {
            player.seek(0.0);
        }
        player.play();
        self.tts.playing = true;
    }

    pub fn voices_dismiss_result(&mut self) {
        self.voices_stop_audio();
        self.tts.player = None;
        self.tts.playing = false;
        self.tts.result = None;
        self.tts.last_inserted = None;
        self.tts.error = None;
        self.tts.playback_time = 0.0;
        self.tts.playback_duration = 0.0;
    }

    /// The project currently targeted by the voiceover insertion controls.
    pub fn voiceover_target_project(&self) -> Option<ProjectSummary> {
        if let Some(id) = &self.tts.target_project_id
            && let Some(project) = self.projects.iter().find(|project| project.id() == id)
        {
            return Some(project.clone());
        }
        if let Some(selected) = &self.selected {
            return Some(selected.clone());
        }
        self.projects.first().cloned()
    }

    pub fn voiceover_cycle_target(&mut self, delta: isize) {
        if self.projects.is_empty() {
            self.tts.target_project_id = None;
            return;
        }
        let current = self.voiceover_target_project().map(|p| p.id().to_string());
        let index = current
            .as_deref()
            .and_then(|id| self.projects.iter().position(|project| project.id() == id))
            .unwrap_or(0) as isize;
        let count = self.projects.len() as isize;
        let next = ((index + delta) % count + count) % count;
        self.tts.target_project_id = Some(self.projects[next as usize].id().to_string());
    }

    pub fn open_voiceover_dialog(&mut self) {
        let Some(summary) = self.selected.clone() else {
            return;
        };
        self.tts.voiceover_dialog_open = true;
        self.tts.target_project_id = Some(summary.id().to_string());
        if let Some(ws) = &self.workspace {
            self.tts.insert_start =
                TextEdit::new(framekit_core::voiceover::format_seconds(ws.current_time()));
        } else {
            self.tts.insert_start = TextEdit::new("0");
        }
        // Prefill the script from a template's voiceover_script variable when the composer is
        // empty or still holds the previous template script.
        if self.tts.script.text.trim().is_empty()
            && let Some(template) = framekit_core::templates::load_template_record(&summary.dir)
            && let Some(value) = template
                .variables
                .iter()
                .find(|variable| variable.id == "voiceover_script")
                .and_then(|variable| variable.value.as_str())
        {
            let value = value.trim();
            if !value.is_empty() {
                self.tts.script = TextEdit::new(value);
            }
        }
        if let Err(error) = self.ensure_tts() {
            self.tts.host_error = Some(error);
        }
        self.dialog = ActiveDialog::Voiceover;
    }

    pub fn close_voiceover_dialog(&mut self) {
        self.tts.voiceover_dialog_open = false;
        if matches!(self.dialog, ActiveDialog::Voiceover) {
            self.dialog = ActiveDialog::None;
        }
    }

    pub fn voices_insert(&mut self) {
        if self.tts.inserting {
            return;
        }
        let Some(result) = self.tts.result.clone() else {
            self.tts.error = Some("Generate a voiceover first.".into());
            return;
        };
        let Some(project) = self.voiceover_target_project() else {
            self.tts.error = Some("Create a project before inserting a voiceover.".into());
            return;
        };
        let start_raw = self.tts.insert_start.text.trim();
        let start = match start_raw.parse::<f64>() {
            Ok(value) if value.is_finite() && value >= 0.0 => value,
            _ => {
                self.tts.error = Some("Start must be zero or more seconds (e.g. 0 or 1.5).".into());
                return;
            }
        };
        self.tts.inserting = true;
        let draft = VoiceoverDraft {
            text: result.text.clone(),
            voice: result.voice.clone(),
            speed: result.speed,
            start,
            source: "Framekit Voices".into(),
        };
        let outcome = save_project_voiceover(&project.dir, &result.path, &draft);
        self.tts.inserting = false;
        match outcome {
            Ok(record) => {
                self.tts.error = None;
                self.tts.last_inserted = Some(record.clone());
                self.tts.target_project_id = Some(project.id().to_string());
                let was_selected = self.selected.as_ref().map(|s| s.id().to_string());
                self.reload_projects();
                if let Some(id) = was_selected
                    && let Some(found) = self.projects.iter().find(|item| item.id() == id).cloned()
                {
                    self.selected = Some(found);
                }
                if self
                    .workspace
                    .as_ref()
                    .is_some_and(|ws| ws.project_id == project.id())
                {
                    let changed = vec![
                        project.dir.join("index.html"),
                        project.dir.join(&record.file),
                    ];
                    self.handle_project_changed_paths(changed);
                }
                self.push_toast(
                    ToastKind::Success,
                    "Voiceover added",
                    Some(format!(
                        "{} at {} s in {}.",
                        record.file, record.start_seconds, project.meta.name
                    )),
                );
            }
            Err(error) => {
                self.tts.error = Some(error.to_string());
                self.push_toast(
                    ToastKind::Error,
                    "Could not insert voiceover",
                    Some(error.to_string()),
                );
            }
        }
    }

    /// Polls playback clocks for preview and generated-result audio players.
    pub fn poll_tts(&mut self) -> bool {
        let mut changed = false;
        if let Some(player) = &self.tts.preview_player {
            let playing = player.is_playing();
            if playing != self.tts.preview_playing {
                self.tts.preview_playing = playing;
                changed = true;
            }
            if matches!(player.state(), PlayerState::Ended) && self.tts.preview_playing {
                self.tts.preview_playing = false;
                changed = true;
            }
            if self.tts.preview_playing {
                changed = true;
            }
        }
        if let Some(player) = &self.tts.player {
            let playing = player.is_playing();
            if playing != self.tts.playing {
                self.tts.playing = playing;
                changed = true;
            }
            let time = player.time();
            if (time - self.tts.playback_time).abs() > 0.01 {
                self.tts.playback_time = time;
                changed = true;
            }
            let duration = player
                .duration()
                .or_else(|| self.tts.result.as_ref().map(|r| r.duration_seconds))
                .unwrap_or(self.tts.playback_duration);
            if (duration - self.tts.playback_duration).abs() > 0.01 {
                self.tts.playback_duration = duration;
                changed = true;
            }
            if playing {
                changed = true;
            }
        }
        changed
    }

    pub fn tts_busy(&self) -> bool {
        self.tts.generating
            || self.tts.preview_loading
            || self.tts.playing
            || self.tts.preview_playing
    }

    pub fn handle_tts_background_event(&mut self, event: TtsBackgroundEvent) -> bool {
        match event {
            TtsBackgroundEvent::Progress {
                job_id,
                phase,
                chunk,
                chunk_total,
                pct,
            } => {
                if self.tts.generating && self.tts.job_id.as_deref() == Some(job_id.as_str()) {
                    self.tts.progress = Some(TtsGeneration {
                        phase,
                        chunk,
                        chunk_total,
                        pct,
                    });
                    return true;
                }
                false
            }
            TtsBackgroundEvent::Response { tag, result } => {
                if let Some(voice) = tag.strip_prefix("tts-preview:") {
                    self.tts.preview_loading = false;
                    match result {
                        Ok(value) => {
                            let path = value.get("path").and_then(Value::as_str).map(PathBuf::from);
                            if let Some(path) = path {
                                let duration = value
                                    .get("durationSeconds")
                                    .and_then(Value::as_f64)
                                    .unwrap_or(0.0);
                                let cached = value
                                    .get("cached")
                                    .and_then(Value::as_bool)
                                    .unwrap_or(false);
                                let player = Player::audio(path.display().to_string());
                                player.set_volume(0.95);
                                player.play();
                                self.tts.preview_player = Some(player);
                                self.tts.preview_playing = true;
                                self.tts.preview = Some(PreviewPlayback {
                                    voice: voice.to_string(),
                                    path,
                                    duration,
                                    cached,
                                });
                                self.tts.error = None;
                            } else {
                                self.tts.error =
                                    Some("Voice preview returned no audio file.".into());
                            }
                        }
                        Err(error) => {
                            self.tts.error = Some(format!("Preview failed: {}", error.message));
                        }
                    }
                    return true;
                }
                if tag == "tts-synth" {
                    self.tts.generating = false;
                    self.tts.progress = None;
                    self.tts.job_id = None;
                    match result {
                        Ok(value) => {
                            let path = value.get("path").and_then(Value::as_str).map(PathBuf::from);
                            let Some(path) = path else {
                                self.tts.error = Some("Synthesis returned no audio file.".into());
                                return true;
                            };
                            let voice = value
                                .get("voice")
                                .and_then(Value::as_str)
                                .unwrap_or(&self.tts.selected_voice)
                                .to_string();
                            let result = TtsResult {
                                path: path.clone(),
                                voice: voice.clone(),
                                voice_name: value
                                    .get("voiceName")
                                    .and_then(Value::as_str)
                                    .map(str::to_string),
                                speed: value
                                    .get("speed")
                                    .and_then(Value::as_f64)
                                    .unwrap_or(self.tts.speed as f64)
                                    as f32,
                                duration_seconds: value
                                    .get("durationSeconds")
                                    .and_then(Value::as_f64)
                                    .unwrap_or(0.0),
                                bytes: value.get("bytes").and_then(Value::as_u64).unwrap_or(0),
                                chunks: value.get("chunks").and_then(Value::as_u64).unwrap_or(1)
                                    as u32,
                                text: self.tts.script.text.trim().to_string(),
                            };
                            let player = Player::audio(path.display().to_string());
                            player.set_volume(1.0);
                            self.tts.player = Some(player);
                            self.tts.playback_time = 0.0;
                            self.tts.playback_duration = result.duration_seconds;
                            self.tts.playing = false;
                            self.tts.result = Some(result);
                            self.tts.last_inserted = None;
                            self.tts.error = None;
                        }
                        Err(error) => {
                            let code = error.code;
                            if code == framekit_core::bridge::error_codes::CANCELLED {
                                self.tts.error = None;
                                self.push_toast(ToastKind::Info, "Generation cancelled", None);
                            } else {
                                self.tts.error =
                                    Some(format!("Generation failed: {}", error.message));
                                if code == framekit_core::bridge::error_codes::NOT_INSTALLED {
                                    self.refresh_component_statuses();
                                }
                            }
                        }
                    }
                    return true;
                }
                if tag == "tts-cancel" {
                    return true;
                }
                if tag == "tts-status" || tag == "tts-voices" {
                    self.tts.pending = self.tts.pending.saturating_sub(1);
                    return true;
                }
                false
            }
            TtsBackgroundEvent::Exited { message } => {
                self.tts.client = None;
                self.tts.initialized = false;
                self.tts.host_error = Some(message.clone());
                if self.tts.generating || self.tts.preview_loading {
                    self.tts.generating = false;
                    self.tts.preview_loading = false;
                    self.tts.progress = None;
                    self.tts.error = Some(message);
                }
                true
            }
        }
    }

    /// Called after a component install finishes for Kokoro.
    pub fn tts_after_component_change(&mut self) {
        self.tts.client = None;
        self.tts.initialized = false;
        self.sync_tts_status();
        if self.tts.installed() && !self.tts.catalog.is_valid(&self.tts.selected_voice) {
            self.tts.selected_voice = self.settings.default_voice.clone();
        }
    }

    pub fn open_voices_screen(&mut self) {
        self.refresh_component_statuses();
        self.tts.error = None;
        if self.voiceover_target_project().is_some() && self.tts.target_project_id.is_none() {
            self.tts.target_project_id = self
                .selected
                .as_ref()
                .map(|project| project.id().to_string())
                .or_else(|| {
                    self.projects
                        .first()
                        .map(|project| project.id().to_string())
                });
        }
        if self.tts_ready()
            && let Err(error) = self.ensure_tts()
        {
            self.tts.host_error = Some(error);
        }
    }

    /// Headless demo scenes for the Voices screen, voiceover dialog and setup strip.
    pub fn voice_scene_fixture(&mut self, kind: &str) {
        self.seed_demo_projects();
        self.onboarding = None;
        self.settings.onboarding_complete = true;
        self.dialog = ActiveDialog::None;
        self.screen = framekit_core::settings::Screen::Voices;
        self.settings.last_screen = framekit_core::settings::Screen::Voices;
        self.selected = None;
        self.settings.last_project_id = None;
        self.tts.error = None;
        self.tts.generating = false;
        self.tts.progress = None;
        self.tts.result = None;
        self.tts.player = None;
        self.tts.playing = false;
        self.tts.preview = None;
        self.tts.preview_player = None;
        self.tts.preview_loading = false;
        self.tts.preview_voice = None;
        self.tts.last_inserted = None;
        self.tts.voiceover_dialog_open = false;
        self.tts.script = TextEdit::default();
        self.tts.search = TextEdit::default();
        self.tts.insert_start = TextEdit::new("0");
        self.tts.target_project_id = self
            .projects
            .first()
            .map(|project| project.id().to_string());
        self.component_install = None;
        self.tts.speed = 1.0;
        self.settings.default_voice = framekit_core::tts::KOKORO_DEFAULT_VOICE.to_string();
        self.tts.selected_voice = framekit_core::tts::KOKORO_DEFAULT_VOICE.to_string();
        match kind {
            "missing" => {
                self.kokoro_status = ComponentStatus::Missing;
                self.sync_tts_status();
            }
            "installing" => {
                self.kokoro_status = ComponentStatus::Missing;
                self.sync_tts_status();
                self.component_install = Some(ComponentInstallUi {
                    component: KOKORO_COMPONENT.to_string(),
                    progress: Some(InstallProgress {
                        component: KOKORO_COMPONENT.to_string(),
                        phase: InstallPhase::Downloading,
                        downloaded_bytes: 43_000_000,
                        total_bytes: 106_987_490,
                        percent: 40.2,
                        artifact_index: 2,
                        artifact_count: 32,
                    }),
                    cancelling: false,
                });
            }
            "repair" => {
                self.kokoro_status = ComponentStatus::RepairNeeded {
                    reason: "voices/af_heart.bin is missing".into(),
                };
                self.sync_tts_status();
            }
            "preview" => {
                install_fake_kokoro(self);
                self.tts.selected_voice = "af_heart".into();
                self.tts.preview_voice = Some("af_heart".into());
                self.tts.preview = Some(PreviewPlayback {
                    voice: "af_heart".into(),
                    path: PathBuf::from("/tmp/framekit-demo-af-heart.wav"),
                    duration: 2.7,
                    cached: true,
                });
            }
            "generating" => {
                install_fake_kokoro(self);
                self.tts.script = TextEdit::new(
                    "Hello and welcome to Framekit. This voiceover is generated locally, on your machine.",
                );
                self.tts.generating = true;
                self.tts.job_id = Some("demo-job".into());
                self.tts.progress = Some(TtsGeneration {
                    phase: "synthesizing".into(),
                    chunk: 1,
                    chunk_total: 2,
                    pct: 52.0,
                });
            }
            "result" => {
                install_fake_kokoro(self);
                self.tts.script = TextEdit::new(
                    "Hello and welcome to Framekit. This voiceover is generated locally, on your machine.",
                );
                self.tts.result = Some(TtsResult {
                    path: PathBuf::from("/tmp/framekit-demo-voiceover.wav"),
                    voice: "af_heart".into(),
                    voice_name: Some("Heart".into()),
                    speed: 1.0,
                    duration_seconds: 3.2,
                    bytes: 153_644,
                    chunks: 1,
                    text: self.tts.script.text.trim().to_string(),
                });
                self.tts.playback_duration = 3.2;
                self.tts.playback_time = 0.8;
                self.tts.playing = true;
            }
            "error" => {
                install_fake_kokoro(self);
                self.tts.script =
                    TextEdit::new("This run will show what a failed synthesis looks like.");
                self.tts.error =
                    Some("Generation failed: Kokoro could not read the voice files".into());
            }
            "remove-confirm" => {
                install_fake_kokoro(self);
                self.dialog = ActiveDialog::ConfirmRemoveKokoro;
            }
            "home-setup" => {
                crate::workspace::install_fake_engine(self);
                install_fake_kokoro(self);
                self.screen = framekit_core::settings::Screen::Home;
                self.settings.last_screen = framekit_core::settings::Screen::Home;
            }
            "voiceover-dialog" => {
                crate::workspace::scene_workspace(self, crate::workspace::WorkspaceScene::Preview);
                install_fake_kokoro(self);
                self.tts.script = TextEdit::new(
                    "Meet the new launch film. Built in Framekit with your own agent.",
                );
                self.open_voiceover_dialog();
            }
            "voiceover-result" => {
                crate::workspace::scene_workspace(self, crate::workspace::WorkspaceScene::Preview);
                install_fake_kokoro(self);
                self.tts.script = TextEdit::new(
                    "Meet the new launch film. Built in Framekit with your own agent.",
                );
                self.open_voiceover_dialog();
                self.tts.insert_start = TextEdit::new("1");
                self.tts.result = Some(TtsResult {
                    path: PathBuf::from("/tmp/framekit-demo-voiceover.wav"),
                    voice: "af_heart".into(),
                    voice_name: Some("Heart".into()),
                    speed: 1.0,
                    duration_seconds: 3.2,
                    bytes: 153_644,
                    chunks: 1,
                    text: self.tts.script.text.trim().to_string(),
                });
                self.tts.playback_duration = 3.2;
                self.tts.playback_time = 0.0;
                self.tts.playing = false;
            }
            "voiceover-unavailable" => {
                crate::workspace::scene_workspace(self, crate::workspace::WorkspaceScene::Preview);
                self.kokoro_status = ComponentStatus::Missing;
                self.sync_tts_status();
                self.open_voiceover_dialog();
            }
            _ => {
                install_fake_kokoro(self);
                self.tts.script =
                    TextEdit::new("Type a script, pick a voice, and generate a local voiceover.");
            }
        }
    }
}

/// Test/snapshot helper: pretend the Kokoro component is installed (no files are read).
pub fn install_fake_kokoro(state: &mut AppState) {
    let catalog = state.tts.catalog.clone();
    let dir = PathBuf::from("/Applications/Framekit/kokoro/1.0.0");
    state.kokoro_status = ComponentStatus::Installed(InstalledComponent {
        component: KOKORO_COMPONENT.to_string(),
        version: KOKORO_COMPONENT_VERSION.to_string(),
        dir: dir.clone(),
        executables: BTreeMap::new(),
        files: BTreeMap::new(),
        total_bytes: 122_987_490,
    });
    state.tts.set_status(
        TtsState::Installed {
            version: KOKORO_COMPONENT_VERSION.to_string(),
            dir: dir.clone(),
            model_dir: dir.join("models").join("kokoro"),
            voices_dir: dir.join("voices"),
            voice_count: catalog.voices.len(),
        },
        &catalog,
    );
    state.tts.available_voices = catalog
        .voices
        .iter()
        .map(|voice| voice.id.clone())
        .collect();
    state.refresh_setup();
}
