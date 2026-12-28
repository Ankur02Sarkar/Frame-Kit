//! Video workspace state: preview render lifecycle, native player, timeline, thumbnails,
//! waveforms, export dialog/history and project watching.

use std::collections::{HashMap, HashSet};
use std::env;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use framekit_core::bridge::RpcError;
use framekit_core::components::{
    CHROMIUM_COMPONENT, ComponentError, ComponentStatus, FFMPEG_COMPONENT, InstallOptions,
    InstallProgress, InstalledComponent, KOKORO_COMPONENT, sha256_file,
};
use framekit_core::exports::{
    ExportHistory, ExportQuality, ExportRecord, append_export_record, load_export_history,
    next_export_target_now_in,
};
use framekit_core::preview::{
    RenderedPreview, compute_cache_key, current_preview, install_preview, load_any_preview,
};
use framekit_core::render_queue::{QueueAction, QueueJob, RenderJobSpec, RenderKind};
use framekit_core::timeline::{TimelineDoc, TimelineTrack, parse_project_timeline};
use framekit_core::watcher::ProjectWatcher;
use rune::{ImageCache, Player, SurfaceFit, ThumbnailPrecision, Thumbnails};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::media::{BackgroundEvent, MediaClient, MediaLaunch, media_config, spawn_media_worker};
use crate::state::{AppState, ToastKind};

pub const HYPERFRAMES_VERSION: &str = "0.10.63";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FitMode {
    Fit,
    Fill,
    Stretch,
}

impl FitMode {
    pub fn to_surface(self) -> SurfaceFit {
        match self {
            Self::Fit => SurfaceFit::Fit,
            Self::Fill => SurfaceFit::Fill,
            Self::Stretch => SurfaceFit::Stretch,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Fit => "Fit",
            Self::Fill => "Fill",
            Self::Stretch => "Stretch",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Fit => Self::Fill,
            Self::Fill => Self::Stretch,
            Self::Stretch => Self::Fit,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeekKind {
    Fast,
    Exact,
}

pub struct ThumbnailStrip {
    pub signature: String,
    pub strip: Thumbnails,
    pub last_completed: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExportRequest {
    pub project_id: String,
    pub output_path: PathBuf,
    pub filename: String,
    pub quality: ExportQuality,
    pub fps: u32,
}

pub struct ActivePreviewJob {
    pub queue_job_id: u64,
    pub host_job_id: String,
    pub cache_key: String,
    pub fps: u32,
    pub output_path: PathBuf,
}

pub struct ActiveExportJob {
    pub queue_job_id: u64,
    pub host_job_id: String,
    pub request: ExportRequest,
}

pub struct ExportUi {
    pub dialog_open: bool,
    pub quality: ExportQuality,
    pub fps: u32,
    pub running: bool,
    pub phase: String,
    pub pct: f32,
    pub error: Option<String>,
    pub last_output: Option<PathBuf>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IssueStatus {
    #[default]
    Idle,
    Checking,
    Ready,
    Unavailable,
    Error,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IssueFinding {
    pub code: String,
    pub severity: String,
    pub message: String,
    pub fix_hint: Option<String>,
    pub file: Option<String>,
    pub line: Option<u32>,
    pub column: Option<u32>,
    pub snippet: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct ProjectCheck {
    pub running: bool,
    pub ok: Option<bool>,
    pub summary: Option<String>,
    pub findings: Vec<IssueFinding>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct ProjectIssues {
    pub status: IssueStatus,
    pub findings: Vec<IssueFinding>,
    pub error: Option<String>,
    pub check: ProjectCheck,
}

impl ProjectIssues {
    pub fn error_count(&self) -> usize {
        self.findings
            .iter()
            .filter(|finding| finding.severity == "error")
            .count()
    }

    pub fn warning_count(&self) -> usize {
        self.findings
            .iter()
            .filter(|finding| finding.severity == "warning")
            .count()
    }
}

#[derive(Clone, Debug, Default)]
pub struct WaveformData {
    pub bins: Vec<f32>,
    pub duration: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LivePhase {
    Off,
    Opening,
    Ready,
    Fallback,
}

pub struct PendingLiveFrame {
    pub image: rune::Image,
    pub time: f64,
    pub width: u32,
    pub height: u32,
    pub bytes: u64,
    pub capture_ms: f64,
}

/// Estimated live preview frame rate from the last capture duration (floor, minimum 1 fps).
pub fn live_fps_estimate(last_capture_ms: f64) -> Option<u32> {
    if last_capture_ms > 0.0 {
        Some((1000.0 / last_capture_ms).floor().max(1.0) as u32)
    } else {
        None
    }
}

pub struct LivePreviewUi {
    pub enabled: bool,
    pub phase: LivePhase,
    pub fallback_reason: Option<String>,
    pub session_id: Option<String>,
    pub frame: Option<rune::Image>,
    /// Latest captured frame waiting for Rune's background image decode to finish.
    /// Keeping it separate from `frame` stops the stage from painting an undecoded
    /// image (which renders blank until decoded).
    pub pending_frame: Option<PendingLiveFrame>,
    pub frame_time: Option<f64>,
    pub frame_width: u32,
    pub frame_height: u32,
    pub frame_bytes: u64,
    pub frame_seq: u64,
    pub inflight: Option<u64>,
    pub next_seq: u64,
    /// Incremented on every live.open so stale open/seek responses from an earlier
    /// session (e.g. after a tab switch) are ignored.
    pub open_nonce: u64,
    pub queued_time: Option<f64>,
    pub last_applied_time: Option<f64>,
    pub last_capture_ms: f64,
    pub opening_since: f64,
    pub playing: bool,
    pub play_anchor_time: f64,
    pub play_anchor_clock: f64,
    pub composition_width: u32,
    pub composition_height: u32,
    pub output_width: u32,
    pub output_height: u32,
    pub reload_pending: bool,
    pub failures: u32,
    pub info_open: bool,
}

impl LivePreviewUi {
    pub fn new(enabled: bool, resolution: (u32, u32), clock: f64) -> Self {
        let (cw, ch) = resolution;
        let (ow, oh) = live_output_size(cw, ch);
        Self {
            enabled,
            phase: if enabled {
                LivePhase::Opening
            } else {
                LivePhase::Off
            },
            fallback_reason: None,
            session_id: None,
            frame: None,
            pending_frame: None,
            frame_time: None,
            frame_width: 0,
            frame_height: 0,
            frame_bytes: 0,
            frame_seq: 0,
            inflight: None,
            next_seq: 1,
            open_nonce: 0,
            queued_time: None,
            last_applied_time: None,
            last_capture_ms: 0.0,
            opening_since: clock,
            playing: false,
            play_anchor_time: 0.0,
            play_anchor_clock: clock,
            composition_width: cw,
            composition_height: ch,
            output_width: ow,
            output_height: oh,
            reload_pending: false,
            failures: 0,
            info_open: false,
        }
    }

    pub fn active(&self) -> bool {
        self.enabled && self.phase != LivePhase::Fallback && self.phase != LivePhase::Off
    }

    pub fn ready(&self) -> bool {
        self.active() && self.phase == LivePhase::Ready
    }

    /// Atomically swaps in a staged live frame once Rune has decoded it.
    /// Returns `Some(true)` when a frame was promoted, `Some(false)` when decoding failed,
    /// and `None` while no staged frame is decoded yet.
    pub fn promote_pending_frame(&mut self) -> Option<bool> {
        if !self.pending_frame.as_ref()?.image.is_ready() {
            return None;
        }
        let pending = self.pending_frame.take()?;
        if pending.image.error().is_some() {
            return Some(false);
        }
        self.frame = Some(pending.image);
        self.frame_time = Some(pending.time);
        self.last_applied_time = Some(pending.time);
        self.frame_width = pending.width;
        self.frame_height = pending.height;
        self.frame_bytes = pending.bytes;
        self.last_capture_ms = pending.capture_ms;
        self.frame_seq += 1;
        self.failures = 0;
        Some(true)
    }
}

/// Prefixes a project-scoped media-host request tag so responses route back to the
/// originating tab even when another tab is visible.
pub fn scoped_media_tag(project_id: &str, inner: impl AsRef<str>) -> String {
    format!("tab:{project_id}:{}", inner.as_ref())
}

/// Largest live frame edge captured over loopback (JPEG). Keeps CDP capture/decode quick.
pub fn live_output_size(width: u32, height: u32) -> (u32, u32) {
    if width == 0 || height == 0 {
        return (960, 540);
    }
    let scale = (960.0 / width.max(height) as f32).min(1.0);
    let out_w = ((width as f32 * scale).round() as u32).max(2) & !1;
    let out_h = ((height as f32 * scale).round() as u32).max(2) & !1;
    (out_w, out_h)
}

pub struct WorkspaceState {
    pub project_id: String,
    pub project_slug: String,
    pub project_dir: PathBuf,
    pub project_fps: u32,
    pub project_duration: f64,
    pub engine_ready: bool,
    pub timeline: Option<TimelineDoc>,
    pub timeline_error: Option<String>,
    pub selected_clip: Option<String>,
    pub preview: Option<RenderedPreview>,
    pub preview_error: Option<String>,
    pub preview_stale: bool,
    pub cache_key: String,
    pub rendering: bool,
    pub render_phase: String,
    pub render_pct: f32,
    pub player: Option<Player>,
    pub pending_restore: Option<(f64, bool)>,
    pub restore_frames: u32,
    pub time: f64,
    pub duration: f64,
    pub playing: bool,
    pub speed: f32,
    pub volume: f32,
    pub muted: bool,
    pub looping: bool,
    pub fit: FitMode,
    pub scrub_time: Option<f64>,
    pub last_seek_kind: Option<SeekKind>,
    pub zoom: f32,
    pub scroll: f64,
    pub follow_playhead: bool,
    pub snapping: bool,
    pub strip: Option<ThumbnailStrip>,
    pub waveforms: HashMap<String, WaveformData>,
    pub waveform_requested: HashSet<String>,
    pub audio_inspector_error: Option<String>,
    pub audio_volume_draft: Option<f32>,
    pub watcher: Option<ProjectWatcher>,
    pub export: ExportUi,
    pub export_history: ExportHistory,
    pub export_history_warning: Option<String>,
    pub active_preview: Option<ActivePreviewJob>,
    pub active_export: Option<ActiveExportJob>,
    pub pending_exports: HashMap<u64, ExportRequest>,
    pub issues: ProjectIssues,
    pub issues_dialog_open: bool,
    pub changed_files: Vec<String>,
    pub live: LivePreviewUi,
}

impl WorkspaceState {
    pub fn live_active(&self) -> bool {
        self.engine_ready && self.live.active()
    }

    pub fn live_busy(&self) -> bool {
        self.live.enabled
            && self.live.phase != LivePhase::Fallback
            && self.live.phase != LivePhase::Off
            && (self.live.phase == LivePhase::Opening
                || self.live.playing
                || self.live.inflight.is_some()
                || self.live.queued_time.is_some()
                || self.live.pending_frame.is_some())
    }

    pub fn player_enabled(&self) -> bool {
        self.live_active() || self.player.is_some()
    }

    pub fn is_playing(&self) -> bool {
        if self.live_active() {
            self.live.playing
        } else {
            self.playing
        }
    }

    pub fn timeline_duration(&self) -> f64 {
        self.timeline
            .as_ref()
            .map(|doc| doc.end_time())
            .unwrap_or(self.project_duration)
            .max(0.001)
    }

    pub fn fps_f64(&self) -> f64 {
        (self.project_fps.max(1)) as f64
    }

    pub fn current_time(&self) -> f64 {
        self.scrub_time.unwrap_or(self.time)
    }

    pub fn frame_duration(&self) -> f64 {
        1.0 / self.fps_f64()
    }

    pub fn timecode(&self) -> String {
        let t = self.current_time().max(0.0);
        let minutes = (t / 60.0).floor() as u64;
        let seconds = t - minutes as f64 * 60.0;
        format!("{minutes:02}:{seconds:05.2}")
    }

    pub fn duration_timecode(&self) -> String {
        let t = self.timeline_duration();
        let minutes = (t / 60.0).floor() as u64;
        let seconds = t - minutes as f64 * 60.0;
        format!("{minutes:02}:{seconds:05.2}")
    }

    pub fn visible_start(&self) -> f64 {
        let duration = self.timeline_duration();
        let visible = duration / self.zoom.max(1.0) as f64;
        self.scroll.clamp(0.0, (duration - visible).max(0.0))
    }

    pub fn visible_duration(&self) -> f64 {
        self.timeline_duration() / self.zoom.max(1.0) as f64
    }

    pub fn time_for_x(&self, x: f32, lane_width: f32) -> f64 {
        if lane_width <= 0.0 {
            return 0.0;
        }
        let frac = (x / lane_width).clamp(0.0, 1.0) as f64;
        (self.visible_start() + frac * self.visible_duration()).clamp(0.0, self.timeline_duration())
    }

    pub fn x_for_time(&self, time: f64, lane_width: f32) -> f32 {
        let visible = self.visible_duration();
        if visible <= 0.0 {
            return 0.0;
        }
        let frac = ((time - self.visible_start()) / visible).clamp(0.0, 1.0);
        (frac * lane_width as f64) as f32
    }

    pub fn selected_clip(&self) -> Option<&framekit_core::timeline::TimelineClip> {
        let id = self.selected_clip.as_deref()?;
        self.timeline.as_ref().and_then(|doc| doc.find_clip(id))
    }

    pub fn set_zoom(&mut self, zoom: f32, anchor_time: f64) {
        let duration = self.timeline_duration();
        let old_visible = self.visible_duration();
        let old_start = self.visible_start();
        let relative = if old_visible > 0.0 {
            ((anchor_time - old_start) / old_visible).clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.zoom = zoom.clamp(1.0, 16.0);
        let new_visible = self.visible_duration();
        self.scroll =
            (anchor_time - relative * new_visible).clamp(0.0, (duration - new_visible).max(0.0));
        self.ensure_thumbnails();
    }

    pub fn fit_timeline(&mut self) {
        self.zoom = 1.0;
        self.scroll = 0.0;
        self.ensure_thumbnails();
    }

    pub fn ensure_thumbnails(&mut self) {
        let Some(preview) = &self.preview else {
            self.strip = None;
            return;
        };
        if !preview.player_path.is_file() {
            self.strip = None;
            return;
        }
        let duration = preview.duration_seconds.max(self.timeline_duration());
        let visible = self.visible_duration();
        let start = self.visible_start().min((duration - visible).max(0.0));
        let end = (start + visible).min(duration);
        let count = ((16.0 * self.zoom.sqrt()).round() as usize).clamp(8, 48);
        let signature = format!(
            "{}:{}:{:.4}:{:.4}:{}",
            preview.cache_key,
            count,
            start,
            end,
            preview.player_path.display()
        );
        if self
            .strip
            .as_ref()
            .is_some_and(|strip| strip.signature == signature)
        {
            return;
        }
        if let Some(old) = self.strip.take() {
            old.strip.cancel();
        }
        let times: Vec<f64> = (0..count)
            .map(|index| start + (index as f64 + 0.5) * (end - start) / count as f64)
            .collect();
        let strip = Thumbnails::request(preview.player_path.as_path())
            .times(times.clone())
            .max_size(160)
            .precision(ThumbnailPrecision::Exact)
            .start();
        let _ = (&times, duration);
        self.strip = Some(ThumbnailStrip {
            signature,
            strip,
            last_completed: 0,
        });
    }

    pub fn sync_player(&mut self) {
        let Some(preview) = &self.preview else {
            self.player = None;
            self.playing = false;
            self.time = 0.0;
            return;
        };
        let previous_time = if self.player.is_some() {
            self.player.as_ref().map(Player::time).unwrap_or(self.time)
        } else {
            0.0
        };
        let was_playing = self.playing;
        let player = Player::file(preview.player_path.as_path());
        player.set_looping(self.looping);
        player.set_rate(self.speed);
        player.set_volume(self.volume);
        player.set_muted(self.muted);
        self.duration = preview.duration_seconds.max(self.timeline_duration());
        self.time = previous_time.min(preview.duration_seconds.max(0.0));
        self.pending_restore = Some((self.time, was_playing && self.player.is_some()));
        self.restore_frames = 0;
        self.playing = false;
        self.player = Some(player);
    }

    pub fn poll_player(&mut self) -> bool {
        let mut changed = false;
        if let Some(player) = &self.player {
            if let Some((target, resume)) = self.pending_restore {
                self.restore_frames += 1;
                let duration = player.duration().unwrap_or(self.duration);
                if duration > 0.0 && !matches!(player.state(), rune::PlayerState::Loading) {
                    let clamped = target.clamp(0.0, duration);
                    player.seek(clamped);
                    if resume {
                        player.play();
                    }
                    self.time = clamped;
                    self.pending_restore = None;
                    changed = true;
                } else if self.restore_frames > 600 {
                    self.pending_restore = None;
                }
            } else {
                let t = player.time();
                if (t - self.time).abs() > 0.0005 {
                    self.time = t;
                    changed = true;
                }
                let playing = player.is_playing();
                if playing != self.playing {
                    self.playing = playing;
                    changed = true;
                }
                if playing && self.follow_playhead && self.zoom > 1.0 {
                    let visible = self.visible_duration();
                    let start = self.visible_start();
                    if t > start + visible * 0.92 || t < start {
                        self.scroll = (t - visible * 0.15)
                            .clamp(0.0, (self.timeline_duration() - visible).max(0.0));
                        self.ensure_thumbnails();
                        changed = true;
                    }
                }
            }
        }
        if let Some(strip) = &mut self.strip {
            let completed = strip.strip.completed();
            if completed != strip.last_completed {
                strip.last_completed = completed;
                changed = true;
            }
        }
        changed
    }

    pub fn strip_incomplete(&self) -> bool {
        self.strip
            .as_ref()
            .is_some_and(|strip| !strip.strip.is_done())
    }
}

// ---------------------------------------------------------------------------
// AppState integration
// ---------------------------------------------------------------------------

impl AppState {
    pub fn engine_ready(&self) -> bool {
        self.chromium_status.is_installed() && self.ffmpeg_status.is_installed()
    }

    pub fn chromium_path(&self) -> Option<PathBuf> {
        match &self.chromium_status {
            ComponentStatus::Installed(installed) => installed
                .executable("chrome-headless-shell")
                .map(PathBuf::from),
            _ => None,
        }
    }

    pub fn ffmpeg_paths(&self) -> (Option<PathBuf>, Option<PathBuf>) {
        match &self.ffmpeg_status {
            ComponentStatus::Installed(installed) => (
                installed.executable("ffmpeg").map(PathBuf::from),
                installed.executable("ffprobe").map(PathBuf::from),
            ),
            _ => (None, None),
        }
    }

    pub fn tool_versions(&self) -> Vec<(String, String)> {
        vec![
            ("hyperframes".into(), HYPERFRAMES_VERSION.into()),
            (
                "chromium".into(),
                self.components
                    .component_def(CHROMIUM_COMPONENT)
                    .map(|def| def.version.clone())
                    .unwrap_or_default(),
            ),
            (
                "ffmpeg".into(),
                self.components
                    .component_def(FFMPEG_COMPONENT)
                    .map(|def| def.version.clone())
                    .unwrap_or_default(),
            ),
        ]
    }

    pub fn preview_cache_key_for(&self, project_dir: &std::path::Path, fps: u32) -> String {
        let versions = self.tool_versions();
        let refs: Vec<(&str, &str)> = versions
            .iter()
            .map(|(name, version)| (name.as_str(), version.as_str()))
            .collect();
        compute_cache_key(project_dir, fps, "draft", &refs)
    }

    /// Ensures the Node media-host sidecar is running; returns a handle to send commands.
    pub fn ensure_media(&mut self) -> Result<MediaClient, String> {
        if let Some(client) = &self.media {
            return Ok(client.clone());
        }
        let launch_paths = crate::runtime_paths::media_host_launch(self.app_resources.as_deref());
        let node_bin = launch_paths.node_bin;
        let entry = launch_paths.entry;
        let runtime_root = launch_paths.runtime_root;
        let (chrome, ffmpeg, ffprobe) = (
            self.chromium_path(),
            self.ffmpeg_paths().0,
            self.ffmpeg_paths().1,
        );
        let cache_dir = self.paths.runtime_dir().join("hyperframes-cache");
        let extract_cache_dir = self.paths.runtime_dir().join("frames-cache");
        let live_dir = self.paths.runtime_dir().join("live-preview");
        let config = media_config(
            chrome.as_ref(),
            ffmpeg.as_ref(),
            ffprobe.as_ref(),
            &cache_dir,
            &extract_cache_dir,
            &live_dir,
        );
        let launch = MediaLaunch {
            node_bin,
            entry,
            runtime_root,
            config,
            log_path: self.paths.logs_dir().join("media-host.log"),
        };
        let client = spawn_media_worker(launch, self.bg_tx.clone())?;
        self.media = Some(client.clone());
        Ok(client)
    }

    pub fn refresh_setup(&mut self) {
        let engine = self.engine_ready();
        let agent = self.agent_ready();
        let voice = self.tts_ready();
        let repair = matches!(
            self.chromium_status,
            framekit_core::components::ComponentStatus::RepairNeeded { .. }
        ) || matches!(
            self.ffmpeg_status,
            framekit_core::components::ComponentStatus::RepairNeeded { .. }
        );
        self.setup = framekit_core::setup::SetupStatus::from_all(engine, agent, voice)
            .with_video_repair(repair);
    }

    pub fn video_engine_needs_repair(&self) -> bool {
        matches!(
            self.chromium_status,
            framekit_core::components::ComponentStatus::RepairNeeded { .. }
        ) || matches!(
            self.ffmpeg_status,
            framekit_core::components::ComponentStatus::RepairNeeded { .. }
        )
    }

    /// Cheap status refresh for navigation/render: reads receipts and file metadata only.
    /// Deep checksum verification runs on a background thread via `request_component_audit`.
    pub fn refresh_component_statuses(&mut self) {
        self.chromium_status = self.components.status(CHROMIUM_COMPONENT);
        self.ffmpeg_status = self.components.status(FFMPEG_COMPONENT);
        self.kokoro_status = self.components.status(KOKORO_COMPONENT);
        self.sync_tts_status();
        self.refresh_setup();
    }

    /// Starts a coalesced deep checksum audit of all managed components off the UI thread.
    pub fn request_component_audit(&mut self) {
        if self.component_audit_in_flight {
            self.component_audit_dirty = true;
            return;
        }
        self.component_audit_in_flight = true;
        self.component_audit_dirty = false;
        let manager = self.components.clone();
        let tx = self.bg_tx.clone();
        let spawned = std::thread::Builder::new()
            .name("framekit-component-audit".into())
            .spawn(move || {
                let chromium = manager.status_deep(CHROMIUM_COMPONENT);
                let ffmpeg = manager.status_deep(FFMPEG_COMPONENT);
                let kokoro = manager.status_deep(KOKORO_COMPONENT);
                let _ = tx.send(BackgroundEvent::ComponentAudit {
                    chromium: Box::new(chromium),
                    ffmpeg: Box::new(ffmpeg),
                    kokoro: Box::new(kokoro),
                });
            });
        if spawned.is_err() {
            self.component_audit_in_flight = false;
        }
    }

    pub fn component_ready(&self, id: &str) -> bool {
        match id {
            CHROMIUM_COMPONENT => self.chromium_status.is_installed(),
            FFMPEG_COMPONENT => self.ffmpeg_status.is_installed(),
            KOKORO_COMPONENT => self.kokoro_status.is_installed(),
            _ => false,
        }
    }

    pub fn component_status_for(&self, id: &str) -> &ComponentStatus {
        match id {
            CHROMIUM_COMPONENT => &self.chromium_status,
            FFMPEG_COMPONENT => &self.ffmpeg_status,
            KOKORO_COMPONENT => &self.kokoro_status,
            _ => &self.ffmpeg_status,
        }
    }

    pub fn install_component(&mut self, id: &str) {
        if self.component_install.is_some() {
            return;
        }
        let id = id.to_string();
        let manager = self.components.clone();
        let tx = self.bg_tx.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        self.component_cancel = Some(cancel.clone());
        self.component_install = Some(crate::state::ComponentInstallUi {
            component: id.clone(),
            progress: None,
            cancelling: false,
        });
        let options = InstallOptions::default();
        let component = id.clone();
        let spawned = std::thread::Builder::new()
            .name("framekit-component-install".into())
            .spawn(move || {
                let progress_component = component.clone();
                let tx_progress = tx.clone();
                let result = manager.install(&component, &options, &cancel, move |progress| {
                    let _ = tx_progress.send(BackgroundEvent::ComponentProgress {
                        component: progress_component.clone(),
                        progress,
                    });
                });
                let _ = tx.send(BackgroundEvent::ComponentDone { component, result });
            });
        if let Err(error) = spawned {
            self.component_install = None;
            self.push_toast(
                ToastKind::Error,
                "Could not start installation",
                Some(error.to_string()),
            );
        }
    }

    pub fn start_engine_setup(&mut self) {
        if self.component_install.is_some() || !self.engine_setup_queue.is_empty() {
            return;
        }
        let mut queue = std::collections::VecDeque::new();
        if !self.chromium_status.is_installed() {
            queue.push_back(CHROMIUM_COMPONENT.to_string());
        }
        if !self.ffmpeg_status.is_installed() {
            queue.push_back(FFMPEG_COMPONENT.to_string());
        }
        self.engine_setup_queue = queue;
        self.start_next_engine_install();
    }

    pub fn start_next_engine_install(&mut self) {
        if self.component_install.is_some() {
            return;
        }
        if let Some(next) = self.engine_setup_queue.pop_front() {
            if self.component_ready(&next) {
                self.start_next_engine_install();
                return;
            }
            self.install_component(&next);
        }
    }

    pub fn cancel_component_install(&mut self) {
        if let Some(cancel) = &self.component_cancel {
            cancel.store(true, Ordering::SeqCst);
        }
        if let Some(install) = &mut self.component_install {
            install.cancelling = true;
        }
    }

    pub fn remove_component(&mut self, id: &str) {
        if self.component_install.is_some() {
            return;
        }
        match self.components.remove(id) {
            Ok(()) => {
                self.refresh_component_statuses();
                self.request_component_audit();
                if self.screen == framekit_core::settings::Screen::Settings {
                    self.request_diagnostics_report();
                }
                if id == framekit_core::components::KOKORO_COMPONENT {
                    self.tts_after_component_change();
                }
                let ready = self.engine_ready();
                if let Some(ws) = &mut self.workspace {
                    ws.engine_ready = ready;
                }
                self.push_toast(
                    ToastKind::Info,
                    "Component removed",
                    Some(format!("Removed {id} from this device.")),
                );
            }
            Err(error) => self.push_toast(
                ToastKind::Error,
                "Could not remove component",
                Some(error.to_string()),
            ),
        }
    }

    pub fn verify_component(&mut self, id: &str) {
        if self.component_verify_in_flight.is_some() {
            return;
        }
        let component = id.to_string();
        self.component_verify_in_flight = Some(component.clone());
        let manager = self.components.clone();
        let tx = self.bg_tx.clone();
        let spawned = std::thread::Builder::new()
            .name("framekit-component-verify".into())
            .spawn(move || {
                let status = manager.status_deep(&component);
                let _ = tx.send(BackgroundEvent::ComponentVerifyDone { component, status });
            });
        if spawned.is_err() {
            self.component_verify_in_flight = None;
            self.push_toast(ToastKind::Error, "Could not start verification", None);
        }
    }

    // -----------------------------------------------------------------------
    // Workspace lifecycle
    // -----------------------------------------------------------------------

    pub fn enter_workspace(&mut self) {
        self.leave_workspace();
        self.ensure_tab_for_active_project();
        let Some(summary) = self.selected.clone() else {
            return;
        };
        let project_dir = summary.dir.clone();
        let meta = &summary.meta;
        let (timeline, timeline_error) =
            match parse_project_timeline(&project_dir, meta.fps as f64, meta.duration) {
                Ok(doc) => (Some(doc), None),
                Err(error) => (None, Some(error.to_string())),
            };
        let cache_key = self.preview_cache_key_for(&project_dir, meta.fps);
        let engine_ready = self.engine_ready();
        let fresh = current_preview(&project_dir, &cache_key);
        let old = if fresh.is_none() {
            load_any_preview(&project_dir)
        } else {
            None
        };
        let preview = fresh.clone().or(old);
        let preview_stale = fresh.is_none() && preview.is_some();
        let (export_history, export_history_warning) = load_export_history(&project_dir);
        let watcher = match ProjectWatcher::spawn(&project_dir, self.settings.preview_debounce_ms) {
            Ok(watcher) => Some(watcher),
            Err(error) => {
                self.push_toast(
                    ToastKind::Error,
                    "Could not watch project folder",
                    Some(error),
                );
                None
            }
        };
        let mut ws = WorkspaceState {
            live: LivePreviewUi::new(self.settings.live_preview, meta.resolution(), self.clock),
            project_id: meta.id.clone(),
            project_slug: meta.slug.clone(),
            project_dir,
            project_fps: meta.fps,
            project_duration: meta.duration,
            engine_ready,
            timeline,
            timeline_error,
            selected_clip: None,
            preview,
            preview_error: None,
            preview_stale,
            cache_key,
            rendering: false,
            render_phase: String::new(),
            render_pct: 0.0,
            player: None,
            pending_restore: None,
            restore_frames: 0,
            time: 0.0,
            duration: meta.duration,
            playing: false,
            speed: 1.0,
            volume: 1.0,
            muted: false,
            looping: false,
            fit: FitMode::Fit,
            scrub_time: None,
            last_seek_kind: None,
            zoom: 1.0,
            scroll: 0.0,
            follow_playhead: true,
            snapping: true,
            strip: None,
            waveforms: HashMap::new(),
            waveform_requested: HashSet::new(),
            audio_inspector_error: None,
            audio_volume_draft: None,
            watcher,
            export: ExportUi {
                dialog_open: false,
                quality: self.settings.last_export_quality,
                fps: meta.fps,
                running: false,
                phase: String::new(),
                pct: 0.0,
                error: None,
                last_output: None,
            },
            export_history,
            export_history_warning,
            active_preview: None,
            active_export: None,
            pending_exports: HashMap::new(),
            issues: ProjectIssues::default(),
            issues_dialog_open: false,
            changed_files: Vec::new(),
        };
        ws.sync_player();
        ws.ensure_thumbnails();
        self.workspace = Some(ws);
        self.timeline_reset_project_state();
        self.timeline_refresh_history();
        self.audio.pending_add = None;
        self.audio.pending_replace = None;
        self.audio.import_error = None;
        self.refresh_audio_library();
        self.ensure_waveforms();
        self.ensure_media_durations();
        self.agent_enter_project();
        self.request_lint();
        self.live_start_open(true);
        if let Some(warning) = self
            .workspace
            .as_ref()
            .and_then(|ws| ws.export_history_warning.clone())
        {
            self.push_toast(ToastKind::Error, "Export history", Some(warning));
        }
        if self.settings.auto_preview
            && engine_ready
            && (preview_stale
                || self
                    .workspace
                    .as_ref()
                    .is_some_and(|ws| ws.preview.is_none()))
        {
            self.request_preview_render();
        }
    }

    /// Pauses active playback and closes the live preview session when a tab goes
    /// to the background. The watcher, player and agent session stay alive.
    pub fn suspend_for_tab_switch(&mut self) {
        self.pause_playback();
        self.audio_stop_preview();
        if self.workspace.as_ref().is_some_and(|ws| ws.live.enabled) {
            self.live_send_close();
            if let Some(ws) = &mut self.workspace {
                ws.live.enabled = false;
                ws.live.phase = LivePhase::Off;
                ws.live.session_id = None;
                ws.live.inflight = None;
                ws.live.queued_time = None;
                ws.live.pending_frame = None;
                ws.live.playing = false;
                ws.live.reload_pending = false;
                ws.live.frame = None;
                ws.live.frame_time = None;
                ws.live.frame_seq = 0;
            }
        }
    }

    /// Resumes the active tab after it was packed: refreshes live preview from the
    /// global setting and reopens the single media-host live session for this project.
    pub fn resume_after_tab_switch(&mut self) {
        self.pause_playback();
        let enabled = self.settings.live_preview;
        let engine_ready = self.engine_ready();
        let mut start = false;
        if let Some(ws) = &mut self.workspace {
            ws.live.enabled = enabled;
            if enabled && engine_ready {
                ws.live.phase = LivePhase::Opening;
                ws.live.fallback_reason = None;
                ws.live.failures = 0;
                ws.live.frame = None;
                ws.live.frame_time = None;
                ws.live.frame_seq = 0;
                ws.live.pending_frame = None;
                ws.live.inflight = None;
                ws.live.queued_time = Some(ws.current_time());
                ws.live.reload_pending = false;
                start = true;
            } else if !enabled {
                ws.live.phase = LivePhase::Off;
                ws.live.fallback_reason = None;
                ws.live.info_open = false;
            }
        }
        if start {
            self.live_start_open(true);
        }
    }

    pub fn leave_workspace(&mut self) {
        let leaving_project = self
            .workspace
            .as_ref()
            .map(|ws| ws.project_id.clone())
            .or_else(|| self.selected.as_ref().map(|p| p.id().to_string()));
        self.agent_leave_project();
        self.timeline_reset_project_state();
        self.audio_stop_preview();
        self.audio.pending_add = None;
        self.audio.pending_replace = None;
        if let Some(mut ws) = self.workspace.take() {
            let host_jobs: Vec<String> = [
                ws.active_preview
                    .as_ref()
                    .map(|job| job.host_job_id.clone()),
                ws.active_export.as_ref().map(|job| job.host_job_id.clone()),
            ]
            .into_iter()
            .flatten()
            .collect();
            if let Some(client) = &self.media {
                for host_job in host_jobs {
                    client.send(
                        "cancel-on-leave",
                        "render.cancel",
                        json!({ "jobId": host_job }),
                    );
                }
                if ws.live.enabled {
                    client.send("live-close-on-leave", "live.close", json!({}));
                }
            }
            ws.watcher.take();
            if let Some(strip) = &mut ws.strip {
                strip.strip.cancel();
            }
            ws.player.take();
        }
        // Drop only this project's queue work; background tabs keep their jobs.
        let mut next_actions = Vec::new();
        if let Some(project_id) = leaving_project {
            for action in self.queue.cancel_project(&project_id) {
                match action {
                    QueueAction::Cancel { job_id } => {
                        next_actions.extend(self.queue.on_cancelled(job_id));
                    }
                    other => next_actions.push(other),
                }
            }
        }
        self.dispatch_queue_actions(next_actions);
    }

    pub fn handle_project_changed_paths(&mut self, paths: Vec<PathBuf>) {
        let Some(summary) = self.selected.clone() else {
            return;
        };
        let Some(mut ws) = self.workspace.take() else {
            return;
        };
        let canonical_project = std::fs::canonicalize(&ws.project_dir).ok();
        let mut changed: Vec<String> = paths
            .iter()
            .filter_map(|path| {
                path.strip_prefix(&ws.project_dir).ok().or_else(|| {
                    canonical_project
                        .as_ref()
                        .and_then(|dir| path.strip_prefix(dir).ok())
                })
            })
            .map(|relative| relative.to_string_lossy().replace('\\', "/"))
            .filter(|relative| !relative.is_empty())
            .collect();
        changed.sort();
        changed.dedup();
        changed.truncate(6);
        if !changed.is_empty() {
            ws.changed_files = changed;
        }
        ws.issues.check = ProjectCheck::default();
        match parse_project_timeline(&ws.project_dir, ws.project_fps as f64, ws.project_duration) {
            Ok(doc) => {
                ws.timeline = Some(doc);
                ws.timeline_error = None;
            }
            Err(error) => {
                ws.timeline = None;
                ws.timeline_error = Some(error.to_string());
            }
        }
        let previous_selection = ws.selected_clip.clone();
        ws.selected_clip = previous_selection.filter(|id| {
            ws.timeline
                .as_ref()
                .is_some_and(|doc| doc.find_clip(id).is_some())
        });
        ws.engine_ready = self.engine_ready();
        let new_key = self.preview_cache_key_for(&ws.project_dir, ws.project_fps);
        let old_key = ws.cache_key.clone();
        ws.cache_key = new_key.clone();
        ws.waveform_requested.clear();
        ws.audio_inspector_error = None;
        ws.audio_volume_draft = None;
        ws.selected_clip = None;
        self.workspace = Some(ws);
        self.refresh_audio_library();
        self.ensure_waveforms();
        self.ensure_media_durations();
        let auto = self.settings.auto_preview;
        let engine_ready = self.engine_ready();
        if let Some(ws) = &mut self.workspace
            && old_key != new_key
        {
            ws.preview_stale = ws
                .preview
                .as_ref()
                .is_some_and(|preview| preview.cache_key != new_key);
        }
        let _ = summary;
        if auto && engine_ready {
            self.request_preview_render();
        }
        self.request_lint();
        self.live_reload_after_change();
    }

    pub fn request_lint(&mut self) {
        if self.workspace.is_none() {
            return;
        }
        if !self.engine_ready() {
            if let Some(ws) = &mut self.workspace {
                ws.issues.status = IssueStatus::Unavailable;
                ws.issues.findings.clear();
                ws.issues.error = Some("Install the video engine to check the project.".into());
            }
            return;
        }
        let Some(ws) = &mut self.workspace else {
            return;
        };
        let params = json!({ "projectDir": ws.project_dir });
        let tag = scoped_media_tag(&ws.project_id, "lint");
        ws.issues.status = IssueStatus::Checking;
        ws.issues.error = None;
        let sent = match self.ensure_media() {
            Ok(client) => client.send(tag, "project.lint", params),
            Err(error) => {
                if let Some(ws) = &mut self.workspace {
                    ws.issues.status = IssueStatus::Error;
                    ws.issues.error = Some(error);
                }
                return;
            }
        };
        if !sent && let Some(ws) = &mut self.workspace {
            ws.issues.status = IssueStatus::Error;
            ws.issues.error = Some("Could not start the media engine.".into());
        }
    }

    pub fn request_project_check(&mut self) {
        if !self.engine_ready() {
            self.push_toast(
                ToastKind::Info,
                "Video engine needed",
                Some("Install Chrome and FFmpeg to run the full project check.".into()),
            );
            return;
        }
        let Some(ws) = &mut self.workspace else {
            return;
        };
        if ws.issues.check.running {
            return;
        }
        let params = json!({ "projectDir": ws.project_dir });
        let tag = scoped_media_tag(&ws.project_id, "check");
        ws.issues.check.running = true;
        ws.issues.check.error = None;
        let sent = match self.ensure_media() {
            Ok(client) => client.send(tag, "project.check", params),
            Err(error) => {
                if let Some(ws) = &mut self.workspace {
                    ws.issues.check.running = false;
                    ws.issues.check.error = Some(error);
                }
                return;
            }
        };
        if !sent && let Some(ws) = &mut self.workspace {
            ws.issues.check.running = false;
            ws.issues.check.error = Some("Could not start the media engine.".into());
        }
    }

    pub fn toggle_issues_dialog(&mut self) {
        if let Some(ws) = &mut self.workspace {
            ws.issues_dialog_open = !ws.issues_dialog_open;
        }
    }

    pub fn request_preview_render(&mut self) {
        let Some(mut ws) = self.workspace.take() else {
            return;
        };
        ws.engine_ready = self.engine_ready();
        ws.preview_error = None;
        let project_id = ws.project_id.clone();
        if !ws.engine_ready {
            self.workspace = Some(ws);
            return;
        }
        let project_dir = ws.project_dir.clone();
        let fps = ws.project_fps;
        let cache_key = self.preview_cache_key_for(&project_dir, fps);
        ws.cache_key = cache_key.clone();
        let actions = self.queue.request_preview(&project_id, &cache_key);
        self.workspace = Some(ws);
        self.dispatch_queue_actions(actions);
    }

    // -----------------------------------------------------------------------
    // Queue dispatch and background events
    // -----------------------------------------------------------------------

    fn queue_host_job(&self, job_id: u64) -> Option<String> {
        let lookup = |ws: &WorkspaceState| -> Option<String> {
            ws.active_preview
                .as_ref()
                .filter(|job| job.queue_job_id == job_id)
                .map(|job| job.host_job_id.clone())
                .or_else(|| {
                    ws.active_export
                        .as_ref()
                        .filter(|job| job.queue_job_id == job_id)
                        .map(|job| job.host_job_id.clone())
                })
        };
        if let Some(ws) = &self.workspace
            && let Some(host) = lookup(ws)
        {
            return Some(host);
        }
        for tab in &self.tabs {
            if let Some(ws) = tab
                .state
                .as_ref()
                .and_then(|state| state.workspace.as_ref())
                && let Some(host) = lookup(ws)
            {
                return Some(host);
            }
        }
        None
    }

    pub fn dispatch_queue_actions(&mut self, actions: Vec<QueueAction>) {
        for action in actions {
            match action {
                QueueAction::Cancel { job_id } => {
                    let host_job = self.queue_host_job(job_id);
                    let sent = if let (Some(host_job), Ok(client)) = (host_job, self.ensure_media())
                    {
                        client.send(
                            format!("cancel:{job_id}"),
                            "render.cancel",
                            json!({"jobId": host_job}),
                        )
                    } else {
                        false
                    };
                    if !sent {
                        let next = self.queue.on_cancelled(job_id);
                        self.dispatch_queue_actions(next);
                    }
                }
                QueueAction::Start(job) => self.start_queue_job(job),
            }
        }
    }

    fn start_queue_job(&mut self, job: QueueJob) {
        let project_id = job.spec.project_id.clone();
        let job_for_context = job.clone();
        let handled = self
            .with_tab_context(&project_id, move |state| {
                state.start_queue_job_in_context(job_for_context);
            })
            .is_some();
        if !handled {
            let next = self.queue.on_finished(job.id);
            self.dispatch_queue_actions(next);
        }
    }

    fn start_queue_job_in_context(&mut self, job: QueueJob) {
        match job.kind {
            RenderKind::Preview => {
                let Some(mut ws) = self.workspace.take() else {
                    let next = self.queue.on_finished(job.id);
                    self.dispatch_queue_actions(next);
                    return;
                };
                let host_job_id = format!("preview-{}", job.id);
                let output_path = env::temp_dir().join(format!(
                    "framekit-preview-{}-{}.mp4",
                    std::process::id(),
                    job.id
                ));
                ws.active_preview = Some(ActivePreviewJob {
                    queue_job_id: job.id,
                    host_job_id: host_job_id.clone(),
                    cache_key: job.spec.cache_key.clone(),
                    fps: ws.project_fps,
                    output_path: output_path.clone(),
                });
                ws.rendering = true;
                ws.render_phase = "Starting".into();
                ws.render_pct = 0.0;
                ws.preview_error = None;
                let params = json!({
                    "jobId": host_job_id,
                    "projectDir": ws.project_dir,
                    "fps": ws.project_fps,
                    "outputPath": output_path,
                });
                let project_dir = ws.project_dir.clone();
                let fps = ws.project_fps;
                let project_id = ws.project_id.clone();
                self.workspace = Some(ws);
                let sent = match self.ensure_media() {
                    Ok(client) => client.send(
                        scoped_media_tag(&project_id, format!("preview:{}", job.id)),
                        "preview.render",
                        params,
                    ),
                    Err(_) => false,
                };
                if !sent {
                    self.finish_preview_error(
                        job.id,
                        "The media engine could not be started.".into(),
                        project_dir,
                        fps,
                    );
                }
            }
            RenderKind::Export => {
                let Ok(request) = serde_json::from_str::<ExportRequest>(&job.spec.payload) else {
                    let next = self.queue.on_finished(job.id);
                    self.dispatch_queue_actions(next);
                    return;
                };
                let host_job_id = format!("export-{}", job.id);
                let Some(project_dir) = self
                    .workspace
                    .as_ref()
                    .map(|ws| ws.project_dir.clone())
                    .or_else(|| self.selected.as_ref().map(|summary| summary.dir.clone()))
                else {
                    let next = self.queue.on_finished(job.id);
                    self.dispatch_queue_actions(next);
                    return;
                };
                let params = json!({
                    "jobId": host_job_id,
                    "projectDir": project_dir,
                    "fps": request.fps,
                    "quality": request.quality.as_str(),
                    "outputPath": request.output_path,
                });
                if let Some(ws) = &mut self.workspace {
                    ws.pending_exports.insert(job.id, request.clone());
                    ws.active_export = Some(ActiveExportJob {
                        queue_job_id: job.id,
                        host_job_id: host_job_id.clone(),
                        request,
                    });
                    ws.export.running = true;
                    ws.export.error = None;
                    ws.export.phase = "Starting".into();
                    ws.export.pct = 0.0;
                    ws.export.last_output = None;
                }
                let sent = match self.ensure_media() {
                    Ok(client) => client.send(
                        scoped_media_tag(&job.spec.project_id, format!("export:{}", job.id)),
                        "export.render",
                        params,
                    ),
                    Err(error) => {
                        self.finish_export_error(job.id, error);
                        return;
                    }
                };
                if !sent {
                    self.finish_export_error(
                        job.id,
                        "The media engine could not be started.".into(),
                    );
                }
            }
        }
    }

    pub fn set_live_waker(&mut self, waker: rune::Waker) {
        self.live_cache = Some(ImageCache::new(waker));
    }

    fn live_fallback(&mut self, message: String) {
        let was_fallback = self
            .workspace
            .as_ref()
            .is_some_and(|ws| ws.live.phase == LivePhase::Fallback);
        let clock = self.clock;
        if let Some(ws) = &mut self.workspace {
            ws.live.phase = LivePhase::Fallback;
            ws.live.fallback_reason = Some(crate::desktop_integration::user_facing_error(&message));
            ws.live.session_id = None;
            ws.live.inflight = None;
            ws.live.queued_time = None;
            ws.live.pending_frame = None;
            ws.live.frame = None;
            ws.live.frame_time = None;
            ws.live.playing = false;
            ws.live.reload_pending = false;
            ws.live.info_open = false;
            ws.live.opening_since = clock;
            ws.live.failures += 1;
            ws.playing = false;
            if let Some(player) = &ws.player {
                player.pause();
            }
        }
        self.live_send_close();
        if !was_fallback {
            self.push_toast(
                ToastKind::Info,
                "Live preview unavailable",
                Some("Using the rendered draft preview instead.".into()),
            );
        }
        let should_render = self.settings.auto_preview
            && self.engine_ready()
            && self
                .workspace
                .as_ref()
                .is_some_and(|ws| ws.live.enabled && (ws.preview.is_none() || ws.preview_stale));
        if should_render {
            self.request_preview_render();
        }
    }

    fn live_send_close(&self) {
        if let Some(client) = &self.media {
            client.send("live-close", "live.close", json!({}));
        }
    }

    pub fn toggle_live_info(&mut self) {
        if let Some(ws) = &mut self.workspace {
            ws.live.info_open = !ws.live.info_open;
        }
    }

    /// Promotes a staged live frame once its image decode finishes; falls back when
    /// decoding fails before any frame could be shown or keeps failing.
    fn promote_live_pending_frame(&mut self) -> bool {
        let mut changed = false;
        let mut fallback_message = None;
        if let Some(ws) = &mut self.workspace {
            match ws.live.promote_pending_frame() {
                Some(true) => changed = true,
                Some(false) => {
                    ws.live.failures = ws.live.failures.saturating_add(1);
                    if ws.live.frame.is_none() || ws.live.failures >= 5 {
                        fallback_message = Some("Live preview frames could not be decoded.".into());
                    }
                    changed = true;
                }
                None => {}
            }
        }
        if let Some(message) = fallback_message {
            self.live_fallback(message);
            return true;
        }
        changed
    }

    pub fn toggle_live_preview(&mut self) {
        self.settings.live_preview = !self.settings.live_preview;
        self.persist_settings();
        let enabled = self.settings.live_preview;
        let engine_ready = self.engine_ready();
        let mut in_workspace = false;
        if let Some(ws) = &mut self.workspace {
            in_workspace = true;
            ws.live.enabled = enabled;
            if let Some(player) = &ws.player {
                player.pause();
            }
            ws.playing = false;
            ws.live.playing = false;
            ws.live.inflight = None;
            ws.live.queued_time = None;
            ws.live.pending_frame = None;
            ws.live.reload_pending = false;
            if enabled {
                ws.live.phase = LivePhase::Opening;
                ws.live.fallback_reason = None;
                ws.live.failures = 0;
                ws.live.frame = None;
                ws.live.frame_time = None;
                ws.live.frame_seq = 0;
                ws.live.queued_time = Some(ws.current_time());
            } else {
                ws.live.phase = LivePhase::Off;
                ws.live.session_id = None;
                ws.live.frame = None;
                ws.live.frame_time = None;
                ws.live.fallback_reason = None;
                ws.live.info_open = false;
            }
        }
        if enabled {
            if engine_ready && in_workspace {
                self.live_start_open(true);
            } else if in_workspace {
                self.push_toast(
                    ToastKind::Info,
                    "Live preview needs the video engine",
                    Some("Install Chrome and FFmpeg in Settings → Components.".into()),
                );
                self.live_fallback("The video engine is not installed.".into());
            }
        } else {
            self.live_send_close();
        }
    }

    pub fn retry_live_preview(&mut self) {
        if !self.settings.live_preview {
            self.settings.live_preview = true;
            self.persist_settings();
        }
        if let Some(ws) = &mut self.workspace {
            ws.live.enabled = true;
            ws.live.phase = LivePhase::Opening;
            ws.live.fallback_reason = None;
            ws.live.failures = 0;
            ws.live.frame = None;
            ws.live.pending_frame = None;
            ws.live.frame_time = None;
            ws.live.inflight = None;
            ws.live.queued_time = Some(ws.current_time());
            ws.live.reload_pending = false;
        }
        if self.engine_ready() {
            self.live_start_open(true);
        } else {
            self.live_fallback("The video engine is not installed.".into());
        }
    }

    fn live_start_open(&mut self, clear_frame: bool) {
        if !self.engine_ready() {
            return;
        }
        let clock = self.clock;
        let Some((params, project_id, nonce)) = self.workspace.as_mut().and_then(|ws| {
            if !ws.live.enabled {
                return None;
            }
            ws.live.open_nonce = ws.live.open_nonce.wrapping_add(1);
            let nonce = ws.live.open_nonce;
            let project_id = ws.project_id.clone();
            Some((
                json!({
                    "projectDir": ws.project_dir,
                    "width": ws.live.output_width,
                    "height": ws.live.output_height,
                    "compositionWidth": ws.live.composition_width,
                    "compositionHeight": ws.live.composition_height,
                    "fps": ws.project_fps,
                    "duration": ws.duration.max(ws.timeline_duration()),
                }),
                project_id,
                nonce,
            ))
        }) else {
            return;
        };
        if let Some(ws) = &mut self.workspace {
            if !ws.live.enabled {
                return;
            }
            ws.live.phase = LivePhase::Opening;
            ws.live.opening_since = clock;
            ws.live.session_id = None;
            ws.live.inflight = None;
            ws.live.queued_time = Some(ws.current_time());
            ws.live.pending_frame = None;
            ws.live.playing = false;
            ws.live.reload_pending = false;
            ws.live.fallback_reason = None;
            if clear_frame {
                ws.live.frame = None;
                ws.live.frame_time = None;
                ws.live.last_applied_time = None;
            }
        }
        match self.ensure_media() {
            Ok(client) => {
                let tag = format!("live:open:{project_id}:{nonce}");
                if !client.send(tag, "live.open", params) {
                    self.live_fallback("The media engine is not available.".into());
                }
            }
            Err(error) => self.live_fallback(error),
        }
    }

    fn live_reload_after_change(&mut self) {
        let engine_ready = self.engine_ready();
        if !engine_ready {
            return;
        }
        let action = match self.workspace.as_ref() {
            Some(ws)
                if ws.live.enabled
                    && ws.live.phase != LivePhase::Fallback
                    && ws.live.phase != LivePhase::Off =>
            {
                if ws.live.phase == LivePhase::Opening || ws.live.reload_pending {
                    "defer"
                } else {
                    "reload"
                }
            }
            _ => return,
        };
        if action == "defer" {
            if let Some(ws) = &mut self.workspace {
                ws.live.reload_pending = true;
            }
            return;
        }
        self.live_start_open(true);
    }

    pub fn live_request_seek(&mut self, time: f64) {
        let time = if time.is_finite() { time.max(0.0) } else { 0.0 };
        let send = {
            let Some(ws) = self.workspace.as_mut() else {
                return;
            };
            if !ws.live.enabled
                || ws.live.phase == LivePhase::Fallback
                || ws.live.phase == LivePhase::Off
            {
                return;
            }
            if ws.live.phase != LivePhase::Ready
                || ws.live.session_id.is_none()
                || ws.live.inflight.is_some()
            {
                ws.live.queued_time = Some(time);
                return;
            }
            let seq = ws.live.next_seq;
            ws.live.next_seq += 1;
            ws.live.inflight = Some(seq);
            ws.live.queued_time = None;
            (ws.project_id.clone(), ws.live.open_nonce, seq, time)
        };
        let (project_id, nonce, seq, time) = send;
        match self.ensure_media() {
            Ok(client) => {
                let tag = format!("live:seek:{project_id}:{nonce}:{seq}");
                if !client.send(tag, "live.seek", json!({ "time": time })) {
                    self.live_fallback("The media engine is not available.".into());
                }
            }
            Err(error) => self.live_fallback(error),
        }
    }

    fn live_handle_open(&mut self, result: Result<Value, RpcError>) {
        match result {
            Ok(value) => {
                let session = value
                    .get("sessionId")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let width = value.get("width").and_then(Value::as_u64).unwrap_or(0) as u32;
                let height = value.get("height").and_then(Value::as_u64).unwrap_or(0) as u32;
                let mut reload = false;
                let mut request = None;
                let mut ignored = false;
                if let Some(ws) = &mut self.workspace {
                    if !ws.live.enabled {
                        ignored = true;
                    } else {
                        ws.live.session_id = Some(session);
                        ws.live.phase = LivePhase::Ready;
                        ws.live.inflight = None;
                        ws.live.opening_since = 0.0;
                        ws.live.fallback_reason = None;
                        if width > 0 && height > 0 {
                            ws.live.frame_width = width;
                            ws.live.frame_height = height;
                        }
                        if ws.live.reload_pending {
                            ws.live.reload_pending = false;
                            reload = true;
                        } else {
                            let t = ws.current_time();
                            ws.live.queued_time = Some(t);
                            request = Some(t);
                        }
                    }
                }
                if ignored {
                    self.live_send_close();
                    return;
                }
                if reload {
                    self.live_start_open(true);
                } else if let Some(t) = request {
                    self.live_request_seek(t);
                }
            }
            Err(error) => {
                self.live_fallback(format!("Live preview could not start: {}", error.message))
            }
        }
    }

    fn live_handle_seek(&mut self, seq: u64, result: Result<Value, RpcError>) {
        let current = self
            .workspace
            .as_ref()
            .is_some_and(|ws| ws.live.ready() && ws.live.inflight == Some(seq));
        if !current {
            return;
        }
        match result {
            Ok(value) => {
                let Some(path) = value.get("framePath").and_then(Value::as_str) else {
                    self.live_fallback("Live preview returned no frame path.".into());
                    return;
                };
                let time = value.get("time").and_then(Value::as_f64).unwrap_or(0.0);
                let bytes = value.get("bytes").and_then(Value::as_u64).unwrap_or(0);
                let capture_ms = value
                    .get("captureMs")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0);
                let width = value.get("width").and_then(Value::as_u64).unwrap_or(0) as u32;
                let height = value.get("height").and_then(Value::as_u64).unwrap_or(0) as u32;
                let Ok(bytes_data) = std::fs::read(path) else {
                    self.live_fallback("Live preview frame could not be read.".into());
                    return;
                };
                if self.live_cache.is_none() {
                    self.live_cache = Some(ImageCache::new(std::sync::Arc::new(|| {})));
                }
                let Some(cache) = &self.live_cache else {
                    return;
                };
                let image = cache.load(bytes_data);
                image.warm();
                let mut next_time = None;
                if let Some(ws) = &mut self.workspace {
                    if ws.live.inflight != Some(seq) {
                        return;
                    }
                    ws.live.inflight = None;
                    ws.live.pending_frame = Some(PendingLiveFrame {
                        image,
                        time,
                        width,
                        height,
                        bytes,
                        capture_ms,
                    });
                    if let Some(queued) = ws.live.queued_time.take() {
                        if (queued - time).abs() > 0.0005 || ws.live.playing {
                            next_time = Some(queued);
                        }
                    } else if ws.live.playing {
                        next_time = Some(ws.time);
                    }
                }
                if let Some(t) = next_time {
                    self.live_request_seek(t);
                }
            }
            Err(error) => {
                self.live_fallback(format!("Live preview seek failed: {}", error.message))
            }
        }
    }

    pub fn poll_live(&mut self, now: f64) -> bool {
        let mut changed = self.promote_live_pending_frame();
        let mut request = None;
        let mut timed_out = false;
        let mut stopped = false;
        if let Some(ws) = self.workspace.as_mut() {
            if !ws.engine_ready
                || !ws.live.enabled
                || ws.live.phase == LivePhase::Fallback
                || ws.live.phase == LivePhase::Off
            {
                return changed;
            }
            if ws.live.playing {
                let duration = ws.duration.max(ws.timeline_duration());
                let elapsed = (now - ws.live.play_anchor_clock).max(0.0) * ws.speed as f64;
                let mut t = ws.live.play_anchor_time + elapsed;
                if t >= duration {
                    if ws.looping {
                        ws.live.play_anchor_time = 0.0;
                        ws.live.play_anchor_clock = now;
                        t = 0.0;
                    } else {
                        t = duration;
                        ws.live.playing = false;
                        ws.playing = false;
                        stopped = true;
                    }
                }
                if (ws.time - t).abs() > 0.0002 || stopped {
                    ws.time = t;
                    ws.scrub_time = None;
                    changed = true;
                }
                if ws.live.playing && ws.follow_playhead && ws.zoom > 1.0 {
                    let visible = ws.visible_duration();
                    let start = ws.visible_start();
                    if t > start + visible * 0.92 || t < start {
                        ws.scroll = (t - visible * 0.15)
                            .clamp(0.0, (ws.timeline_duration() - visible).max(0.0));
                        ws.ensure_thumbnails();
                        changed = true;
                    }
                }
                if ws.live.playing {
                    request = Some(ws.time);
                }
            }
            if ws.live.phase == LivePhase::Opening && now - ws.live.opening_since > 20.0 {
                timed_out = true;
            }
        }
        if let Some(t) = request {
            self.live_request_seek(t);
        }
        if timed_out {
            self.live_fallback("Live preview did not respond in time.".into());
            changed = true;
        }
        changed
    }

    pub fn handle_background_event(&mut self, event: BackgroundEvent) -> bool {
        match event {
            BackgroundEvent::MediaResponse { tag, result } => {
                if let Some(rest) = tag.strip_prefix("tab:")
                    && let Some((project_id, inner)) = rest.split_once(':')
                {
                    let project_id = project_id.to_string();
                    let inner = inner.to_string();
                    let orphan_job = inner
                        .strip_prefix("preview:")
                        .or_else(|| inner.strip_prefix("export:"))
                        .and_then(|raw| raw.parse::<u64>().ok());
                    let routed = self.with_tab_context(&project_id, move |state| {
                        state.handle_media_response(inner, result);
                    });
                    if routed.is_none()
                        && let Some(job_id) = orphan_job
                    {
                        let next = self.queue.on_finished(job_id);
                        self.dispatch_queue_actions(next);
                    }
                    return true;
                }
                self.handle_media_response(tag, result);
                true
            }
            BackgroundEvent::RenderProgress {
                host_job_id,
                phase,
                pct,
            } => {
                let mut matched = false;
                if let Some(ws) = &mut self.workspace {
                    if ws
                        .active_preview
                        .as_ref()
                        .is_some_and(|job| job.host_job_id == host_job_id)
                    {
                        ws.render_phase = phase_label(&phase);
                        if let Some(pct) = pct {
                            ws.render_pct = pct;
                        }
                        matched = true;
                    } else if ws
                        .active_export
                        .as_ref()
                        .is_some_and(|job| job.host_job_id == host_job_id)
                    {
                        ws.export.phase = phase_label(&phase);
                        if let Some(pct) = pct {
                            ws.export.pct = pct;
                        }
                        matched = true;
                    }
                }
                if !matched {
                    for tab in &mut self.tabs {
                        let Some(ws) = tab
                            .state
                            .as_mut()
                            .and_then(|state| state.workspace.as_mut())
                        else {
                            continue;
                        };
                        if ws
                            .active_preview
                            .as_ref()
                            .is_some_and(|job| job.host_job_id == host_job_id)
                        {
                            ws.render_phase = phase_label(&phase);
                            if let Some(pct) = pct {
                                ws.render_pct = pct;
                            }
                            matched = true;
                            break;
                        } else if ws
                            .active_export
                            .as_ref()
                            .is_some_and(|job| job.host_job_id == host_job_id)
                        {
                            ws.export.phase = phase_label(&phase);
                            if let Some(pct) = pct {
                                ws.export.pct = pct;
                            }
                            matched = true;
                            break;
                        }
                    }
                }
                matched
            }
            BackgroundEvent::ComponentProgress {
                component,
                progress,
            } => {
                if let Some(install) = &mut self.component_install {
                    install.progress = Some(progress);
                }
                let _ = component;
                true
            }
            BackgroundEvent::ComponentDone { component, result } => {
                self.component_install = None;
                self.component_cancel = None;
                if component == framekit_core::components::KOKORO_COMPONENT {
                    self.tts_after_component_change();
                }
                match result {
                    Ok(installed) => {
                        self.refresh_component_statuses();
                        if component == framekit_core::components::KOKORO_COMPONENT {
                            self.tts_after_component_change();
                        }
                        let name = self
                            .components
                            .component_def(&component)
                            .map(|def| def.name.clone())
                            .unwrap_or_else(|_| component.clone());
                        self.push_toast(
                            ToastKind::Success,
                            format!("{name} installed"),
                            Some(format!("{} is ready.", installed.version)),
                        );
                        let ready = self.engine_ready();
                        let start_live = ready
                            && self.workspace.as_ref().is_some_and(|ws| {
                                ws.live.enabled
                                    && ws.live.phase == LivePhase::Opening
                                    && ws.live.session_id.is_none()
                            });
                        if let Some(ws) = &mut self.workspace {
                            ws.engine_ready = ready;
                        }
                        if ready {
                            self.request_lint();
                        }
                        if start_live {
                            self.live_start_open(true);
                        }
                    }
                    Err(ComponentError::Cancelled) => {
                        self.refresh_component_statuses();
                        self.engine_setup_queue.clear();
                        self.push_toast(ToastKind::Info, "Installation cancelled", None);
                    }
                    Err(error) => {
                        self.refresh_component_statuses();
                        self.engine_setup_queue.clear();
                        let ready = self.engine_ready();
                        if let Some(ws) = &mut self.workspace {
                            ws.engine_ready = ready;
                        }
                        if ready {
                            self.request_lint();
                        }
                        self.push_toast(
                            ToastKind::Error,
                            "Could not install component",
                            Some(error.to_string()),
                        );
                    }
                }
                if self.engine_ready() {
                    self.engine_setup_queue.clear();
                    if self.settings.auto_preview
                        && self
                            .workspace
                            .as_ref()
                            .is_some_and(|ws| ws.preview.is_none() || ws.preview_stale)
                    {
                        self.request_preview_render();
                    }
                } else {
                    self.start_next_engine_install();
                }
                self.request_component_audit();
                if self.screen == framekit_core::settings::Screen::Settings {
                    self.request_diagnostics_report();
                }
                true
            }
            BackgroundEvent::ComponentAudit {
                chromium,
                ffmpeg,
                kokoro,
            } => {
                self.chromium_status = *chromium;
                self.ffmpeg_status = *ffmpeg;
                self.kokoro_status = *kokoro;
                self.component_audit_in_flight = false;
                self.sync_tts_status();
                self.refresh_setup();
                let ready = self.engine_ready();
                if let Some(ws) = &mut self.workspace {
                    ws.engine_ready = ready;
                }
                if self.screen == framekit_core::settings::Screen::Settings
                    || matches!(self.dialog, crate::state::ActiveDialog::Diagnostics)
                {
                    self.request_diagnostics_report();
                }
                if self.component_audit_dirty {
                    self.component_audit_dirty = false;
                    self.request_component_audit();
                }
                true
            }
            BackgroundEvent::ComponentVerifyDone { component, status } => {
                self.component_verify_in_flight = None;
                let ok = status.is_installed();
                let reason = match &status {
                    ComponentStatus::RepairNeeded { reason } => Some(reason.clone()),
                    _ => None,
                };
                match component.as_str() {
                    CHROMIUM_COMPONENT => self.chromium_status = status,
                    FFMPEG_COMPONENT => self.ffmpeg_status = status,
                    KOKORO_COMPONENT => self.kokoro_status = status,
                    _ => {}
                }
                self.sync_tts_status();
                self.refresh_setup();
                let ready = self.engine_ready();
                if let Some(ws) = &mut self.workspace {
                    ws.engine_ready = ready;
                }
                if self.screen == framekit_core::settings::Screen::Settings
                    || matches!(self.dialog, crate::state::ActiveDialog::Diagnostics)
                {
                    self.request_diagnostics_report();
                }
                if ok {
                    self.push_toast(
                        ToastKind::Success,
                        "Component verified",
                        Some(format!("{component} passed checksum verification.")),
                    );
                } else {
                    self.push_toast(
                        ToastKind::Error,
                        "Component needs repair",
                        reason.or_else(|| Some(format!("{component} is not installed."))),
                    );
                }
                true
            }
            BackgroundEvent::DiagnosticsReady { text } => {
                self.diagnostics_text = Some(text);
                self.diagnostics_loading = false;
                if self.diagnostics_dirty {
                    self.diagnostics_dirty = false;
                    self.request_diagnostics_report();
                }
                true
            }
            BackgroundEvent::MediaHostExited { message } => {
                self.media = None;
                if self.workspace.as_ref().is_some_and(|ws| ws.live.active())
                    && let Some(ws) = &mut self.workspace
                {
                    ws.live.phase = LivePhase::Fallback;
                    ws.live.fallback_reason = Some(format!("The media engine stopped: {message}"));
                    ws.live.session_id = None;
                    ws.live.inflight = None;
                    ws.live.playing = false;
                    ws.live.pending_frame = None;
                    ws.live.frame = None;
                }
                let mut jobs: Vec<(String, Option<u64>, Option<u64>)> = Vec::new();
                let mut collect = |project_id: String, ws: &WorkspaceState| {
                    let preview = ws.active_preview.as_ref().map(|job| job.queue_job_id);
                    let export = ws.active_export.as_ref().map(|job| job.queue_job_id);
                    if preview.is_some() || export.is_some() {
                        jobs.push((project_id, preview, export));
                    }
                };
                if let Some(ws) = &self.workspace {
                    collect(ws.project_id.clone(), ws);
                }
                for tab in &self.tabs {
                    if let Some(ws) = tab
                        .state
                        .as_ref()
                        .and_then(|state| state.workspace.as_ref())
                    {
                        collect(ws.project_id.clone(), ws);
                    }
                }
                let error = format!("The media engine stopped: {message}");
                let mut handled = false;
                for (project_id, preview, export) in jobs {
                    if let Some(job_id) = preview {
                        let error = error.clone();
                        let _ = self.with_tab_context(&project_id, move |state| {
                            state.finish_preview_error(job_id, error, PathBuf::new(), 30);
                        });
                        handled = true;
                    } else if let Some(job_id) = export {
                        let error = error.clone();
                        let _ = self.with_tab_context(&project_id, move |state| {
                            state.finish_export_error(job_id, error);
                        });
                        handled = true;
                    }
                }
                handled
            }
            BackgroundEvent::MediaHostUnavailable { message } => {
                self.push_toast(ToastKind::Error, "Media engine unavailable", Some(message));
                true
            }
        }
    }

    fn handle_media_response(
        &mut self,
        tag: String,
        result: Result<Value, framekit_core::bridge::RpcError>,
    ) {
        if tag == "lint" {
            if let Some(ws) = &mut self.workspace {
                match result {
                    Ok(value) => {
                        ws.issues.findings = parse_issue_findings(&value, &ws.project_dir);
                        ws.issues.status = IssueStatus::Ready;
                        ws.issues.error = None;
                    }
                    Err(error) => {
                        ws.issues.status = IssueStatus::Error;
                        ws.issues.error = Some(issue_error_message(&error));
                    }
                }
            }
        } else if tag == "check" {
            if let Some(ws) = &mut self.workspace {
                ws.issues.check.running = false;
                match result {
                    Ok(value) => {
                        let findings = parse_issue_findings(&value, &ws.project_dir);
                        let errors = findings
                            .iter()
                            .filter(|finding| finding.severity == "error")
                            .count();
                        let warnings = findings
                            .iter()
                            .filter(|finding| finding.severity == "warning")
                            .count();
                        ws.issues.check.ok = Some(
                            errors == 0 && value.get("ok").and_then(Value::as_bool).unwrap_or(true),
                        );
                        ws.issues.check.findings = findings;
                        ws.issues.check.summary =
                            Some(format!("{errors} errors · {warnings} warnings"));
                        ws.issues.check.error = None;
                    }
                    Err(error) => {
                        ws.issues.check.error = Some(issue_error_message(&error));
                    }
                }
            }
        } else if tag.starts_with("preview:") {
            let job_id = tag
                .trim_start_matches("preview:")
                .parse::<u64>()
                .unwrap_or(0);
            self.handle_preview_result(job_id, result);
        } else if tag.starts_with("export:") {
            let job_id = tag
                .trim_start_matches("export:")
                .parse::<u64>()
                .unwrap_or(0);
            self.handle_export_result(job_id, result);
        } else if let Some(src) = tag.strip_prefix("waveform:") {
            match result {
                Ok(value) => {
                    if let Some(bins) = value.get("bins").and_then(Value::as_array) {
                        let values: Vec<f32> = bins
                            .iter()
                            .filter_map(Value::as_f64)
                            .map(|value| value as f32)
                            .collect();
                        let duration = value.get("duration").and_then(Value::as_f64).unwrap_or(0.0);
                        if let Some(ws) = &mut self.workspace {
                            ws.waveforms.insert(
                                src.to_string(),
                                crate::workspace::WaveformData {
                                    bins: values,
                                    duration,
                                },
                            );
                        }
                        self.audio.waveform_errors.remove(src);
                    }
                }
                Err(error) => {
                    self.audio.waveform_errors.insert(
                        src.to_string(),
                        crate::desktop_integration::user_facing_error(&error.message),
                    );
                }
            }
        } else if let Some(src) = tag.strip_prefix("media-probe:") {
            let mapped = match result {
                Ok(value) => Ok(value),
                Err(error) => Err(crate::desktop_integration::user_facing_error(
                    &error.message,
                )),
            };
            self.handle_media_probe_result(src, mapped);
        } else if let Some(file) = tag.strip_prefix("audio-probe:") {
            let mapped = match result {
                Ok(value) => Ok(value),
                Err(error) => Err(crate::desktop_integration::user_facing_error(
                    &error.message,
                )),
            };
            self.handle_audio_probe_result(file, mapped);
        } else if let Some(rest) = tag.strip_prefix("live:open:") {
            if let Some((project_id, nonce)) = rest.split_once(':')
                && let Ok(nonce) = nonce.parse::<u64>()
            {
                let current = self.workspace.as_ref().is_some_and(|ws| {
                    ws.project_id == project_id && ws.live.enabled && ws.live.open_nonce == nonce
                });
                if current {
                    self.live_handle_open(result);
                }
            }
        } else if let Some(rest) = tag.strip_prefix("live:seek:") {
            let mut parts = rest.splitn(3, ':');
            if let (Some(project_id), Some(nonce), Some(seq)) =
                (parts.next(), parts.next(), parts.next())
                && let (Ok(nonce), Ok(seq)) = (nonce.parse::<u64>(), seq.parse::<u64>())
            {
                let current = self.workspace.as_ref().is_some_and(|ws| {
                    ws.project_id == project_id && ws.live.enabled && ws.live.open_nonce == nonce
                });
                if current {
                    self.live_handle_seek(seq, result);
                }
            }
        }
    }

    fn handle_preview_result(
        &mut self,
        job_id: u64,
        result: Result<Value, framekit_core::bridge::RpcError>,
    ) {
        let Some(mut ws) = self.workspace.take() else {
            return;
        };
        let Some(active) = ws.active_preview.take() else {
            self.workspace = Some(ws);
            return;
        };
        if active.queue_job_id != job_id {
            ws.active_preview = Some(active);
            self.workspace = Some(ws);
            return;
        }
        ws.rendering = false;
        ws.render_pct = 0.0;
        match result {
            Ok(value) => {
                let bytes = value.get("bytes").and_then(Value::as_u64).unwrap_or(0);
                let duration = value
                    .get("durationSeconds")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0);
                let width = value.get("width").and_then(Value::as_u64).unwrap_or(0) as u32;
                let height = value.get("height").and_then(Value::as_u64).unwrap_or(0) as u32;
                let fps = value
                    .get("fps")
                    .and_then(Value::as_f64)
                    .map(|f| f.round() as u32)
                    .unwrap_or(active.fps);
                let rendered_at = framekit_core::project::now_iso();
                match install_preview(
                    &ws.project_dir,
                    &active.cache_key,
                    &active.output_path,
                    &framekit_core::preview::PreviewMedia {
                        bytes,
                        duration_seconds: duration,
                        width,
                        height,
                        fps,
                    },
                    &rendered_at,
                ) {
                    Ok(rendered) => {
                        ws.preview = Some(rendered);
                        ws.preview_stale = false;
                        ws.preview_error = None;
                        ws.duration = duration.max(ws.timeline_duration());
                        ws.sync_player();
                        ws.ensure_thumbnails();
                        let key = ws.cache_key.clone();
                        ws.preview_stale = active.cache_key != key;
                    }
                    Err(error) => {
                        ws.preview_error = Some(format!("Could not store the preview: {error}"));
                    }
                }
            }
            Err(error) if error.code == framekit_core::bridge::error_codes::CANCELLED => {
                // Stale preview was cancelled; keep whatever preview we had.
            }
            Err(error) => {
                let detail = error
                    .data
                    .as_ref()
                    .and_then(|data| data.get("stderrTail"))
                    .and_then(Value::as_str)
                    .map(|tail| {
                        let text = tail.trim();
                        if text.is_empty() {
                            error.message.clone()
                        } else {
                            format!("{}\n{}", error.message, text)
                        }
                    })
                    .unwrap_or_else(|| error.message.clone());
                ws.preview_error = Some(crate::desktop_integration::user_facing_error(&detail));
            }
        }
        self.workspace = Some(ws);
        let next = self.queue.on_finished(job_id);
        self.dispatch_queue_actions(next);
    }

    fn finish_preview_error(
        &mut self,
        job_id: u64,
        message: String,
        _project_dir: PathBuf,
        _fps: u32,
    ) {
        if let Some(ws) = &mut self.workspace
            && ws
                .active_preview
                .as_ref()
                .is_some_and(|job| job.queue_job_id == job_id)
        {
            ws.active_preview = None;
            ws.rendering = false;
            ws.preview_error = Some(crate::desktop_integration::user_facing_error(&message));
        }
        let next = self.queue.on_finished(job_id);
        self.dispatch_queue_actions(next);
    }

    fn finish_export_error(&mut self, job_id: u64, message: String) {
        let mut cancelled = false;
        if let Some(ws) = &mut self.workspace
            && ws
                .active_export
                .as_ref()
                .is_some_and(|job| job.queue_job_id == job_id)
        {
            ws.active_export = None;
            ws.pending_exports.remove(&job_id);
            ws.export.running = false;
            ws.export.error = Some(crate::desktop_integration::user_facing_error(&message));
            cancelled = false;
        }
        let _ = cancelled;
        if self.queue.is_cancelling() {
            let next = self.queue.on_cancelled(job_id);
            self.dispatch_queue_actions(next);
        } else {
            let next = self.queue.on_finished(job_id);
            self.dispatch_queue_actions(next);
        }
    }

    fn handle_export_result(
        &mut self,
        job_id: u64,
        result: Result<Value, framekit_core::bridge::RpcError>,
    ) {
        let mut cancelled = false;
        let mut succeeded: Option<(ExportRequest, Value)> = None;
        let mut failed: Option<String> = None;
        if let Some(ws) = &mut self.workspace {
            let Some(active) = ws.active_export.take() else {
                return;
            };
            if active.queue_job_id != job_id {
                ws.active_export = Some(active);
                return;
            }
            match result {
                Ok(value) => {
                    succeeded = Some((active.request.clone(), value));
                }
                Err(error) if error.code == framekit_core::bridge::error_codes::CANCELLED => {
                    cancelled = true;
                    ws.export.running = false;
                    ws.export.error = None;
                    ws.export.phase.clear();
                    ws.export.pct = 0.0;
                }
                Err(error) => {
                    let detail = error
                        .data
                        .as_ref()
                        .and_then(|data| data.get("stderrTail"))
                        .and_then(Value::as_str)
                        .map(|tail| format!("{}\n{}", error.message, tail.trim()))
                        .unwrap_or_else(|| error.message.clone());
                    let detail = crate::desktop_integration::user_facing_error(&detail);
                    ws.export.running = false;
                    ws.export.error = Some(detail.clone());
                    failed = Some(detail);
                }
            }
            ws.pending_exports.remove(&job_id);
        }
        if let Some((request, value)) = succeeded {
            let duration = value
                .get("durationSeconds")
                .and_then(Value::as_f64)
                .unwrap_or(0.0);
            let width = value.get("width").and_then(Value::as_u64).unwrap_or(0) as u32;
            let height = value.get("height").and_then(Value::as_u64).unwrap_or(0) as u32;
            let size_bytes = value
                .get("bytes")
                .and_then(Value::as_u64)
                .or_else(|| {
                    std::fs::metadata(&request.output_path)
                        .ok()
                        .map(|meta| meta.len())
                })
                .unwrap_or(0);
            let sha256 = sha256_file(&request.output_path).unwrap_or_default();
            let project_dir = self
                .workspace
                .as_ref()
                .map(|ws| ws.project_dir.clone())
                .unwrap_or_default();
            let record = ExportRecord {
                id: uuid::Uuid::new_v4().to_string(),
                path: String::new(),
                output_dir: request.output_path.parent().map(PathBuf::from),
                output_path: Some(request.output_path.clone()),
                filename: request.filename.clone(),
                created_at: framekit_core::project::now_iso(),
                size_bytes,
                duration_seconds: duration,
                width,
                height,
                fps: request.fps,
                quality: request.quality,
                sha256,
            };
            let append_result = append_export_record(&project_dir, &record);
            let (history, warning) = load_export_history(&project_dir);
            if let Some(ws) = &mut self.workspace {
                ws.export_history = history;
                ws.export.running = false;
                ws.export.error = append_result.as_ref().err().map(|error| error.to_string());
                ws.export.phase = "complete".into();
                ws.export.pct = 100.0;
                ws.export.last_output = Some(request.output_path.clone());
                ws.export.quality = request.quality;
                ws.export.fps = request.fps;
            }
            self.settings.last_export_quality = request.quality;
            self.persist_settings();
            if let Err(error) = append_result {
                self.push_toast(
                    ToastKind::Error,
                    "Export finished but history could not be saved",
                    Some(error.to_string()),
                );
            } else if let Some(warning) = warning {
                self.push_toast(ToastKind::Error, "Export history", Some(warning));
            } else {
                self.push_toast(
                    ToastKind::Success,
                    "Export ready",
                    Some(request.filename.clone()),
                );
            }
        } else if let Some(message) = failed {
            self.push_toast(ToastKind::Error, "Export failed", Some(message));
        }
        if cancelled {
            self.push_toast(ToastKind::Info, "Export cancelled", None);
            let next = self.queue.on_cancelled(job_id);
            self.dispatch_queue_actions(next);
        } else {
            let next = self.queue.on_finished(job_id);
            self.dispatch_queue_actions(next);
        }
    }

    // -----------------------------------------------------------------------
    // Player + timeline actions
    // -----------------------------------------------------------------------

    pub fn toggle_play(&mut self) {
        let clock = self.clock;
        let live = self.workspace.as_ref().is_some_and(|ws| ws.live_active());
        if live {
            let mut request = None;
            if let Some(ws) = &mut self.workspace {
                if ws.live.playing {
                    ws.live.playing = false;
                    ws.playing = false;
                } else {
                    let duration = ws.duration.max(ws.timeline_duration());
                    if ws.time >= duration - 0.001 {
                        ws.time = 0.0;
                    }
                    ws.live.playing = true;
                    ws.playing = true;
                    ws.live.play_anchor_time = ws.time;
                    ws.live.play_anchor_clock = clock;
                    ws.scrub_time = None;
                    if let Some(player) = &ws.player {
                        player.pause();
                    }
                    request = Some(ws.time);
                }
            }
            if let Some(t) = request {
                self.live_request_seek(t);
            }
            return;
        }
        let Some(ws) = &mut self.workspace else {
            return;
        };
        let Some(player) = &ws.player else { return };
        if ws.playing {
            player.pause();
            ws.playing = false;
        } else {
            player.play();
            ws.playing = true;
        }
    }

    pub fn pause_playback(&mut self) {
        let live = self.workspace.as_ref().is_some_and(|ws| ws.live_active());
        if live {
            if let Some(ws) = &mut self.workspace {
                ws.live.playing = false;
                ws.playing = false;
                if let Some(player) = &ws.player {
                    player.pause();
                }
            }
            return;
        }
        if let Some(ws) = &mut self.workspace {
            if let Some(player) = &ws.player {
                player.pause();
            }
            ws.playing = false;
        }
    }

    pub fn seek_exact(&mut self, time: f64) {
        let clock = self.clock;
        let mut live_request = None;
        let Some(ws) = &mut self.workspace else {
            return;
        };
        let duration = ws.duration.max(ws.timeline_duration()).max(0.0);
        let time = time.clamp(0.0, duration);
        if ws.live_active() {
            ws.time = time;
            ws.scrub_time = None;
            ws.last_seek_kind = Some(SeekKind::Exact);
            if ws.live.playing {
                ws.live.play_anchor_time = time;
                ws.live.play_anchor_clock = clock;
            }
            if let Some(player) = &ws.player {
                player.pause();
                player.seek(time);
            }
            live_request = Some(time);
        } else {
            if let Some(player) = &ws.player {
                player.seek(time);
            }
            ws.time = time;
            ws.scrub_time = None;
            ws.last_seek_kind = Some(SeekKind::Exact);
        }
        if let Some(t) = live_request {
            self.live_request_seek(t);
        }
    }

    pub fn seek_fast_preview(&mut self, time: f64) {
        let clock = self.clock;
        let mut live_request = None;
        let Some(ws) = &mut self.workspace else {
            return;
        };
        let duration = ws.duration.max(ws.timeline_duration()).max(0.0);
        let time = time.clamp(0.0, duration);
        if ws.live_active() {
            ws.time = time;
            ws.scrub_time = Some(time);
            ws.last_seek_kind = Some(SeekKind::Fast);
            if ws.live.playing {
                ws.live.play_anchor_time = time;
                ws.live.play_anchor_clock = clock;
            }
            live_request = Some(time);
        } else {
            if let Some(player) = &ws.player {
                player.seek_fast(time);
            }
            ws.scrub_time = Some(time);
            ws.last_seek_kind = Some(SeekKind::Fast);
        }
        if let Some(t) = live_request {
            self.live_request_seek(t);
        }
    }

    pub fn step_frame(&mut self, frames: i32) {
        let mut live_request = None;
        let Some(ws) = &mut self.workspace else {
            return;
        };
        if ws.live_active() {
            ws.live.playing = false;
            ws.playing = false;
            let delta = frames as f64 / ws.fps_f64();
            let target = (ws.time + delta).clamp(0.0, ws.duration);
            ws.time = target;
            ws.scrub_time = None;
            ws.last_seek_kind = Some(SeekKind::Exact);
            if let Some(player) = &ws.player {
                player.pause();
                player.seek(target);
            }
            live_request = Some(target);
        } else {
            let Some(player) = &ws.player else { return };
            player.pause();
            ws.playing = false;
            if frames.abs() == 1 {
                player.step(frames);
            } else {
                let delta = frames as f64 / ws.fps_f64();
                let target = (player.time() + delta).clamp(0.0, ws.duration);
                player.seek(target);
                ws.time = target;
            }
            ws.scrub_time = None;
            ws.last_seek_kind = Some(SeekKind::Exact);
        }
        if let Some(t) = live_request {
            self.live_request_seek(t);
        }
    }

    pub fn jump_time(&mut self, time: f64) {
        self.pause_playback();
        self.seek_exact(time);
    }

    pub fn set_speed(&mut self, speed: f32) {
        let clock = self.clock;
        let Some(ws) = &mut self.workspace else {
            return;
        };
        ws.speed = speed.clamp(0.25, 4.0);
        if ws.live_active() && ws.live.playing {
            ws.live.play_anchor_time = ws.time;
            ws.live.play_anchor_clock = clock;
        }
        if let Some(player) = &ws.player {
            player.set_rate(ws.speed);
        }
    }

    pub fn set_volume(&mut self, volume: f32) {
        let Some(ws) = &mut self.workspace else {
            return;
        };
        ws.volume = volume.clamp(0.0, 1.0);
        if let Some(player) = &ws.player {
            player.set_volume(ws.volume);
            if ws.volume > 0.0 && ws.muted {
                ws.muted = false;
                player.set_muted(false);
            }
        }
    }

    pub fn toggle_mute(&mut self) {
        let Some(ws) = &mut self.workspace else {
            return;
        };
        ws.muted = !ws.muted;
        if let Some(player) = &ws.player {
            player.set_muted(ws.muted);
        }
    }

    pub fn toggle_loop(&mut self) {
        let Some(ws) = &mut self.workspace else {
            return;
        };
        ws.looping = !ws.looping;
        if let Some(player) = &ws.player {
            player.set_looping(ws.looping);
        }
    }

    pub fn cycle_fit(&mut self) {
        if let Some(ws) = &mut self.workspace {
            ws.fit = ws.fit.next();
        }
    }

    pub fn toggle_follow_playhead(&mut self) {
        if let Some(ws) = &mut self.workspace {
            ws.follow_playhead = !ws.follow_playhead;
        }
    }

    pub fn toggle_snapping(&mut self) {
        if let Some(ws) = &mut self.workspace {
            ws.snapping = !ws.snapping;
        }
    }

    pub fn zoom_timeline(&mut self, delta: f32) {
        let Some(ws) = &mut self.workspace else {
            return;
        };
        let anchor = ws.current_time();
        let next = ws.zoom * delta;
        ws.set_zoom(next, anchor);
    }

    pub fn set_timeline_zoom(&mut self, zoom: f32) {
        let Some(ws) = &mut self.workspace else {
            return;
        };
        let anchor = ws.current_time();
        ws.set_zoom(zoom, anchor);
    }

    pub fn fit_timeline(&mut self) {
        if let Some(ws) = &mut self.workspace {
            ws.fit_timeline();
        }
    }

    pub fn toggle_timeline_collapsed(&mut self) {
        self.settings.timeline_collapsed = !self.settings.timeline_collapsed;
        self.persist_settings();
    }

    pub fn scrub_start(&mut self) {
        self.pause_playback();
        if let Some(ws) = &mut self.workspace {
            ws.last_seek_kind = Some(SeekKind::Fast);
        }
    }

    pub fn scrub_to(&mut self, time: f64) {
        self.seek_fast_preview(time);
    }

    pub fn scrub_end(&mut self, time: f64) {
        self.seek_exact(time);
    }

    // -----------------------------------------------------------------------
    // Export actions
    // -----------------------------------------------------------------------

    pub fn open_export_dialog(&mut self) {
        if self.workspace.is_none() {
            return;
        }
        if let Some(ws) = &mut self.workspace {
            ws.export.dialog_open = true;
            ws.export.quality = self.settings.last_export_quality;
            ws.export.fps = ws.project_fps;
            ws.export.error = None;
            ws.export.last_output = None;
        }
    }

    pub fn close_export_dialog(&mut self) {
        if let Some(ws) = &mut self.workspace {
            if ws.export.running {
                return;
            }
            ws.export.dialog_open = false;
            ws.export.error = None;
        }
    }

    pub fn set_export_quality(&mut self, quality: ExportQuality) {
        if let Some(ws) = &mut self.workspace
            && !ws.export.running
        {
            ws.export.quality = quality;
        }
    }

    pub fn set_export_fps(&mut self, fps: u32) {
        if let Some(ws) = &mut self.workspace
            && !ws.export.running
        {
            ws.export.fps = fps;
        }
    }

    pub fn start_export(&mut self) {
        let Some(mut ws) = self.workspace.take() else {
            return;
        };
        if ws.export.running || !ws.engine_ready {
            self.workspace = Some(ws);
            return;
        }
        if let Err(_message) = self.ensure_export_dir_ready() {
            ws.export.error = None;
            ws.export.last_output = None;
            ws.export.running = false;
            self.workspace = Some(ws);
            return;
        }
        let (output_path, filename) = next_export_target_now_in(&self.export_dir, &ws.project_slug);
        let request = ExportRequest {
            project_id: ws.project_id.clone(),
            output_path,
            filename,
            quality: ws.export.quality,
            fps: ws.export.fps,
        };
        let payload = serde_json::to_string(&request).unwrap_or_default();
        let spec = RenderJobSpec {
            project_id: ws.project_id.clone(),
            cache_key: format!(
                "export-{}",
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0)
            ),
            payload,
        };
        ws.export.error = None;
        ws.export.last_output = None;
        ws.export.running = true;
        ws.export.phase = "Queued".into();
        ws.export.pct = 0.0;
        self.workspace = Some(ws);
        let actions = self.queue.request_export(spec);
        self.dispatch_queue_actions(actions);
    }

    pub fn cancel_export(&mut self) {
        let job_id = self
            .workspace
            .as_ref()
            .and_then(|ws| ws.active_export.as_ref().map(|job| job.queue_job_id));
        let Some(job_id) = job_id else { return };
        let actions = self.queue.cancel_export(job_id);
        self.dispatch_queue_actions(actions);
    }

    pub fn ensure_waveforms(&mut self) {
        let Some(ws) = &self.workspace else { return };
        let Some(doc) = &ws.timeline else { return };
        let mut needed: Vec<String> = Vec::new();
        for track in &doc.tracks {
            for clip in &track.clips {
                if clip.kind == framekit_core::timeline::ClipKind::Audio
                    && let Some(src) = &clip.src
                    && !ws.waveform_requested.contains(src)
                    && !self.audio.waveform_errors.contains_key(src)
                    && !needed.contains(src)
                {
                    let path = ws.project_dir.join(src);
                    if path.is_file() {
                        needed.push(src.clone());
                    }
                }
            }
        }
        if needed.is_empty() {
            return;
        }
        let project_dir = ws.project_dir.clone();
        let project_id = ws.project_id.clone();
        let Ok(client) = self.ensure_media() else {
            return;
        };
        let cache_dir = project_dir.join(".framekit/cache");
        if let Some(ws) = &mut self.workspace {
            for src in needed {
                ws.waveform_requested.insert(src.clone());
                let file = ws.project_dir.join(&src);
                client.send(
                    scoped_media_tag(&project_id, format!("waveform:{src}")),
                    "audio.waveform",
                    json!({ "file": file, "bins": 256, "cacheDir": cache_dir }),
                );
            }
        }
    }
}

fn phase_label(code: &str) -> String {
    match code {
        "compile" => "Compiling composition".into(),
        "extract_video" => "Extracting video frames".into(),
        "process_audio" => "Processing audio".into(),
        "start_browsers" => "Starting renderer".into(),
        "capture" => "Capturing frames".into(),
        "encode" => "Encoding video".into(),
        "assemble" => "Assembling video".into(),
        "complete" => "Complete".into(),
        other => other.to_string(),
    }
}

/// Re-exported helper used by state bootstrap (workspace module keeps the lifecycle code).
pub fn enter_workspace_public(state: &mut AppState) {
    state.enter_workspace();
}

pub fn install_fake_engine(state: &mut AppState) {
    state.chromium_status = fake_installed(
        CHROMIUM_COMPONENT,
        "/Applications/Framekit/chrome-headless-shell",
    );
    let mut ffmpeg = fake_installed(FFMPEG_COMPONENT, "/Applications/Framekit/ffmpeg");
    if let ComponentStatus::Installed(installed) = &mut ffmpeg {
        installed.total_bytes = 167_642_880;
        installed.executables.insert(
            "ffmpeg".into(),
            PathBuf::from("/Applications/Framekit/ffmpeg"),
        );
        installed.executables.insert(
            "ffprobe".into(),
            PathBuf::from("/Applications/Framekit/ffprobe"),
        );
    }
    if let ComponentStatus::Installed(installed) = &mut state.chromium_status {
        installed.total_bytes = 289_406_976;
    }
    state.ffmpeg_status = ffmpeg;
    state.setup = framekit_core::setup::SetupStatus::from_video_engine(true);
}

pub enum WorkspaceScene {
    NoEngine,
    NoPreview,
    Preview,
    Playing,
    Rendering,
    Stale,
    Error,
    Installing,
    ExportDialog,
    ExportProgress,
    SettingsComponents,
    SettingsComponentsInstalled,
    OnboardingEngine,
}

fn scene_base(state: &mut AppState, engine: bool) {
    state.seed_demo_project_selected();
    state.onboarding = None;
    state.dialog = crate::state::ActiveDialog::None;
    if engine {
        install_fake_engine(state);
    } else {
        state.chromium_status = ComponentStatus::Missing;
        state.ffmpeg_status = ComponentStatus::Missing;
        state.setup = framekit_core::setup::SetupStatus::from_video_engine(false);
    }
}

fn fixture_workspace(state: &mut AppState, engine: bool, with_preview: bool) -> WorkspaceState {
    let summary = state
        .selected
        .clone()
        .unwrap_or_else(|| state.demo_projects().remove(0));
    let preview = if with_preview {
        fixture_preview()
    } else {
        None
    };
    let (history, warning) = if with_preview {
        let export_path = state
            .export_dir
            .join("summer-launch-film_2026-12-23_09-14-00.mp4");
        let record = ExportRecord {
            id: "fixture-export".into(),
            path: String::new(),
            output_dir: Some(state.export_dir.clone()),
            output_path: Some(export_path),
            filename: "summer-launch-film_2026-12-23_09-14-00.mp4".into(),
            created_at: "2026-12-23T09:14:00Z".into(),
            size_bytes: 8_412_672,
            duration_seconds: 2.0,
            width: 1920,
            height: 1080,
            fps: 30,
            quality: ExportQuality::Looks,
            sha256: "fixture".into(),
        };
        (
            ExportHistory {
                schema_version: 2,
                exports: vec![record],
            },
            None,
        )
    } else {
        (ExportHistory::default(), None)
    };
    let mut ws = WorkspaceState {
        live: LivePreviewUi::new(
            state.settings.live_preview,
            summary.meta.resolution(),
            state.clock,
        ),
        project_id: summary.meta.id.clone(),
        project_slug: summary.meta.slug.clone(),
        project_dir: summary.dir.clone(),
        project_fps: summary.meta.fps,
        project_duration: summary.meta.duration,
        engine_ready: engine,
        timeline: Some(fixture_timeline()),
        timeline_error: None,
        selected_clip: None,
        preview,
        preview_error: None,
        preview_stale: false,
        cache_key: "fixture-preview".into(),
        rendering: false,
        render_phase: String::new(),
        render_pct: 0.0,
        player: None,
        pending_restore: None,
        restore_frames: 0,
        time: 0.0,
        duration: 2.0,
        playing: false,
        speed: 1.0,
        volume: 1.0,
        muted: false,
        looping: false,
        fit: FitMode::Fit,
        scrub_time: None,
        last_seek_kind: None,
        zoom: 1.0,
        scroll: 0.0,
        follow_playhead: true,
        snapping: true,
        strip: None,
        waveforms: HashMap::new(),
        waveform_requested: HashSet::new(),
        audio_inspector_error: None,
        audio_volume_draft: None,
        watcher: None,
        export: ExportUi {
            dialog_open: false,
            quality: ExportQuality::Looks,
            fps: summary.meta.fps,
            running: false,
            phase: String::new(),
            pct: 0.0,
            error: None,
            last_output: None,
        },
        export_history: history,
        export_history_warning: warning,
        active_preview: None,
        active_export: None,
        pending_exports: HashMap::new(),
        issues: ProjectIssues::default(),
        issues_dialog_open: false,
        changed_files: Vec::new(),
    };
    if with_preview {
        ws.sync_player();
        ws.ensure_thumbnails();
        if let Some(strip) = &ws.strip {
            strip.strip.wait();
        }
        ws.time = 0.85;
        ws.duration = 2.0;
        ws.pending_restore = Some((0.85, false));
        // A deterministic fixture waveform for the voice clip.
        let bins: Vec<f32> = (0..256)
            .map(|index| {
                let t = index as f32 / 256.0;
                (0.18 + 0.55 * (t * 42.0).sin().abs() * (1.0 - t * 0.35)).clamp(0.0, 1.0)
            })
            .collect();
        ws.waveforms.insert(
            "assets/voice.wav".into(),
            WaveformData {
                bins: bins.clone(),
                duration: 2.0,
            },
        );
        ws.waveforms.insert(
            "assets/music.wav".into(),
            WaveformData {
                bins,
                duration: 2.0,
            },
        );
    }
    ws
}

pub fn scene_workspace(state: &mut AppState, scene: WorkspaceScene) {
    match scene {
        WorkspaceScene::SettingsComponents => {
            state.seed_demo_projects();
            state.screen = framekit_core::settings::Screen::Settings;
            state.settings.last_screen = framekit_core::settings::Screen::Settings;
            state.settings.last_project_id = None;
            state.selected = None;
            state.chromium_status = ComponentStatus::Missing;
            state.ffmpeg_status = ComponentStatus::Missing;
            state.setup = framekit_core::setup::SetupStatus::from_video_engine(false);
            state.workspace = None;
        }
        WorkspaceScene::SettingsComponentsInstalled => {
            state.seed_demo_projects();
            state.screen = framekit_core::settings::Screen::Settings;
            state.settings.last_screen = framekit_core::settings::Screen::Settings;
            state.settings.last_project_id = None;
            state.selected = None;
            install_fake_engine(state);
            state.workspace = None;
        }
        WorkspaceScene::OnboardingEngine => {
            state.seed_demo_projects();
            state.settings.onboarding_complete = false;
            state.onboarding = Some(crate::state::OnboardingState { step: 1 });
            state.screen = framekit_core::settings::Screen::Home;
            state.chromium_status = ComponentStatus::Missing;
            state.ffmpeg_status = ComponentStatus::Missing;
            state.setup = framekit_core::setup::SetupStatus::from_video_engine(false);
        }
        WorkspaceScene::NoEngine => {
            scene_base(state, false);
            state.workspace = Some(fixture_workspace(state, false, false));
        }
        WorkspaceScene::NoPreview => {
            scene_base(state, true);
            state.workspace = Some(fixture_workspace(state, true, false));
        }
        WorkspaceScene::Preview => {
            scene_base(state, true);
            state.workspace = Some(fixture_workspace(state, true, true));
        }
        WorkspaceScene::Playing => {
            scene_base(state, true);
            let mut ws = fixture_workspace(state, true, true);
            ws.playing = true;
            state.workspace = Some(ws);
        }
        WorkspaceScene::Rendering => {
            scene_base(state, true);
            let mut ws = fixture_workspace(state, true, true);
            ws.rendering = true;
            ws.render_phase = "Capturing frames".into();
            ws.render_pct = 62.0;
            state.workspace = Some(ws);
        }
        WorkspaceScene::Stale => {
            scene_base(state, true);
            let mut ws = fixture_workspace(state, true, true);
            ws.preview_stale = true;
            ws.time = 1.15;
            state.workspace = Some(ws);
        }
        WorkspaceScene::Error => {
            scene_base(state, true);
            let mut ws = fixture_workspace(state, true, false);
            ws.preview_error = Some(
                "framekit render failed (exit 1)\nError: composition has an invalid timeline reference at index.html:42"
                    .into(),
            );
            state.workspace = Some(ws);
        }
        WorkspaceScene::Installing => {
            scene_base(state, false);
            let ws = fixture_workspace(state, false, false);
            state.workspace = Some(ws);
            state.component_install = Some(crate::state::ComponentInstallUi {
                component: CHROMIUM_COMPONENT.into(),
                progress: Some(InstallProgress {
                    component: CHROMIUM_COMPONENT.into(),
                    phase: framekit_core::components::InstallPhase::Downloading,
                    downloaded_bytes: 48_000_000,
                    total_bytes: 111_826_542,
                    percent: 43.0,
                    artifact_index: 0,
                    artifact_count: 1,
                }),
                cancelling: false,
            });
        }
        WorkspaceScene::ExportDialog => {
            scene_base(state, true);
            let mut ws = fixture_workspace(state, true, true);
            ws.export.dialog_open = true;
            ws.export.quality = ExportQuality::Looks;
            ws.export.fps = 30;
            state.workspace = Some(ws);
        }
        WorkspaceScene::ExportProgress => {
            scene_base(state, true);
            let mut ws = fixture_workspace(state, true, true);
            ws.export.dialog_open = true;
            ws.export.quality = ExportQuality::Delivery;
            ws.export.fps = 30;
            ws.export.running = true;
            ws.export.phase = "Capturing frames".into();
            ws.export.pct = 48.0;
            state.workspace = Some(ws);
        }
    }
}

fn live_fixture_frame(state: &mut AppState) -> rune::Image {
    let bytes = include_bytes!("../resources/templates/launch-promo/cover.png").to_vec();
    let cache = state
        .live_cache
        .get_or_insert_with(|| ImageCache::new(std::sync::Arc::new(|| {})));
    let image = cache.load(bytes);
    let _ = image.wait();
    image
}

pub fn scene_live(state: &mut AppState, variant: &str) {
    state.settings.live_preview = true;
    match variant {
        "loading" => {
            scene_workspace(state, WorkspaceScene::NoPreview);
            if let Some(ws) = &mut state.workspace {
                ws.live.enabled = true;
                ws.live.phase = LivePhase::Opening;
                ws.live.opening_since = 0.0;
                ws.live.queued_time = Some(0.0);
            }
        }
        "fallback" => {
            scene_workspace(state, WorkspaceScene::Preview);
            if let Some(ws) = &mut state.workspace {
                ws.live.enabled = true;
                ws.live.phase = LivePhase::Fallback;
                ws.live.fallback_reason =
                    Some("Composition did not expose a seekable timeline within 15 s.".into());
                ws.live.failures = 1;
            }
        }
        _ => {
            scene_workspace(state, WorkspaceScene::Preview);
            let image = live_fixture_frame(state);
            if let Some(ws) = &mut state.workspace {
                ws.live.enabled = true;
                ws.live.phase = LivePhase::Ready;
                ws.live.session_id = Some("live-fixture".into());
                ws.live.frame = Some(image);
                ws.live.frame_time = Some(2.0);
                ws.live.last_applied_time = Some(2.0);
                ws.live.frame_width = 960;
                ws.live.frame_height = 540;
                ws.live.frame_bytes = 48_200;
                ws.live.frame_seq = 1;
                ws.live.last_capture_ms = 64.0;
                ws.live.info_open = variant == "info";
                ws.time = 2.0;
                ws.scrub_time = None;
                ws.rendering = false;
                ws.preview_error = None;
            }
        }
    }
}

/// Builds Installed-like statuses for headless scenes without touching the component folder.
pub fn fake_installed(component: &str, path: &str) -> ComponentStatus {
    let mut executables = std::collections::BTreeMap::new();
    executables.insert("chrome-headless-shell".to_string(), PathBuf::from(path));
    executables.insert("ffmpeg".to_string(), PathBuf::from(path));
    executables.insert("ffprobe".to_string(), PathBuf::from(path));
    ComponentStatus::Installed(InstalledComponent {
        component: component.to_string(),
        version: "fixture".into(),
        dir: PathBuf::from(path)
            .parent()
            .unwrap_or(std::path::Path::new("/"))
            .to_path_buf(),
        executables,
        files: std::collections::BTreeMap::new(),
        total_bytes: 123_456_789,
    })
}

/// Timeline rows ready for a headless scene.
pub fn fixture_timeline() -> TimelineDoc {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../test-fixtures/projects/tracks");
    let mut doc = parse_project_timeline(&path, 30.0, 4.0).unwrap_or_else(|_| TimelineDoc {
        composition: framekit_core::timeline::CompositionInfo {
            id: "empty".into(),
            width: 1920,
            height: 1080,
            start: 0.0,
            duration: 4.0,
            fps: Some(30.0),
        },
        tracks: Vec::<TimelineTrack>::new(),
        duration: 4.0,
        warnings: Vec::new(),
    });
    // The demo snapshot pairs the 4-second tracks fixture with the 2-second video fixture;
    // scale the timeline to 2 seconds so the timeline, frame strip and player agree.
    for track in &mut doc.tracks {
        for clip in &mut track.clips {
            clip.start *= 0.5;
            clip.duration *= 0.5;
            clip.source_in *= 0.5;
        }
    }
    doc.duration *= 0.5;
    doc.composition.duration *= 0.5;
    doc
}

pub fn fixture_preview() -> Option<RenderedPreview> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../test-fixtures/media/fixture-2s.mp4");
    let path = std::fs::canonicalize(&path).ok()?;
    Some(RenderedPreview {
        cache_key: "fixture-preview".into(),
        player_path: path.clone(),
        canonical_path: path,
        bytes: 124_000,
        duration_seconds: 2.0,
        width: 320,
        height: 180,
        fps: 24,
        rendered_at: "2026-12-23T10:42:00Z".into(),
    })
}

fn issue_error_message(error: &framekit_core::bridge::RpcError) -> String {
    let raw = error
        .data
        .as_ref()
        .and_then(|data| data.get("message"))
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| error.message.clone());
    crate::desktop_integration::user_facing_error(&raw)
}

fn parse_issue_findings(value: &Value, project_dir: &std::path::Path) -> Vec<IssueFinding> {
    let mut out = Vec::new();
    let raw = value
        .get("findings")
        .and_then(Value::as_array)
        .cloned()
        .or_else(|| {
            value
                .get("raw")
                .and_then(|raw| raw.get("findings"))
                .and_then(Value::as_array)
                .cloned()
        })
        .unwrap_or_default();
    for item in raw {
        let Some(record) = item.as_object() else {
            continue;
        };
        let text = |key: &str| record.get(key).and_then(Value::as_str).map(str::to_string);
        let file = text("file").map(|path| {
            std::path::Path::new(&path)
                .strip_prefix(project_dir)
                .map(|relative| relative.to_string_lossy().replace('\\', "/"))
                .unwrap_or(path)
        });
        let severity = text("severity").unwrap_or_else(|| "warning".into());
        out.push(IssueFinding {
            code: text("code").unwrap_or_else(|| "lint".into()),
            severity,
            message: text("message").unwrap_or_else(|| "Project issue".into()),
            fix_hint: text("fixHint").or_else(|| text("hint")),
            file,
            line: record.get("line").and_then(Value::as_u64).map(|v| v as u32),
            column: record
                .get("column")
                .and_then(Value::as_u64)
                .map(|v| v as u32),
            snippet: text("snippet"),
        });
    }
    out
}
