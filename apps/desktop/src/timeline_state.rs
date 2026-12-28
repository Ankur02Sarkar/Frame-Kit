//! Direct timeline editing state: drag drafts, history actions, structured selection context
//! and lazy media durations.

use std::collections::{BTreeMap, HashSet};

use framekit_core::agent_context::ContextSelection;
use framekit_core::audio::{commit_if_unchanged, sha256_hex};
use framekit_core::error::{CoreError, CoreResult};
use framekit_core::history::{self, HistoryOutcome, HistoryState};
use framekit_core::project::ProjectMeta;
use framekit_core::timeline::{ClipKind, TimelineClip};
use framekit_core::timeline_edit::{
    ClipChanges, EditContext, EditOutcome, apply_clip_changes, delete_clip, reorder_track,
};
use rune::TextEdit;
use serde_json::Value;

use crate::state::{ActiveDialog, AppState, ToastKind};

pub const CLIP_MIN_SECONDS: f64 = 0.1;
const SNAP_PIXELS: f32 = 8.0;
pub const TRACK_ROW_HEIGHT: f32 = 28.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipDragKind {
    Move,
    TrimStart,
    TrimEnd,
}

#[derive(Clone, Debug)]
pub struct ClipDrag {
    pub clip_id: String,
    pub kind: ClipDragKind,
    pub origin_sha: String,
    pub origin_html: String,
    pub origin_start: f64,
    pub origin_duration: f64,
    pub origin_source_in: f64,
    pub origin_track: i32,
    pub origin_track_position: usize,
    pub media_kind: bool,
    pub media_duration: Option<f64>,
    pub draft_start: f64,
    pub draft_duration: f64,
    pub draft_source_in: f64,
    pub draft_track: i32,
    pub valid: bool,
    pub error: Option<String>,
    pub detached: Vec<String>,
    pub snap_time: Option<f64>,
    /// True once any pointer movement occurred (so a plain click does not count as an edit).
    pub moved: bool,
}

#[derive(Clone, Debug, Default)]
pub struct TimelineUi {
    pub history: HistoryState,
    pub drag: Option<ClipDrag>,
    pub edit_error: Option<String>,
    pub notice: Option<String>,
    pub selection_timecode: bool,
    pub media_durations: BTreeMap<String, f64>,
    pub media_probe_requested: HashSet<String>,
}

impl AppState {
    pub fn timeline_reset_project_state(&mut self) {
        self.timeline.drag = None;
        self.timeline.edit_error = None;
        self.timeline.notice = None;
        self.timeline.selection_timecode = false;
        self.timeline.media_durations.clear();
        self.timeline.media_probe_requested.clear();
    }

    pub fn history_begin(&self) -> Option<(std::path::PathBuf, history::EditCapture)> {
        let ws = self.workspace.as_ref()?;
        let project_dir = ws.project_dir.clone();
        let capture = history::begin_capture(&project_dir).ok()?;
        Some((project_dir, capture))
    }

    pub fn history_commit(
        &mut self,
        capture: Option<(std::path::PathBuf, history::EditCapture)>,
        label: &str,
        operation: &str,
        clip_id: Option<&str>,
    ) {
        let Some((project_dir, capture)) = capture else {
            return;
        };
        if let Err(error) =
            history::commit_capture(&project_dir, capture, label, operation, clip_id)
        {
            self.timeline.notice = Some(format!("History was not recorded: {error}"));
        }
        self.timeline.history = history::state(&project_dir);
    }

    pub fn timeline_refresh_history(&mut self) {
        if let Some(ws) = &self.workspace {
            self.timeline.history = history::state(&ws.project_dir);
        }
    }

    fn timeline_edit_context(&self, project_dir: &std::path::Path) -> EditContext {
        let meta = ProjectMeta::load_from(project_dir).ok();
        let fps = meta
            .as_ref()
            .map(|meta| meta.fps as f64)
            .or_else(|| self.workspace.as_ref().map(|ws| ws.project_fps as f64))
            .unwrap_or(30.0);
        let project_duration = meta
            .as_ref()
            .map(|meta| meta.duration)
            .or_else(|| self.workspace.as_ref().map(|ws| ws.project_duration))
            .unwrap_or(10.0);
        EditContext {
            base_dir: project_dir.to_path_buf(),
            fps,
            project_duration,
            media_durations: self.timeline.media_durations.clone(),
        }
    }

    pub fn media_duration_for_clip(&self, clip: &TimelineClip) -> Option<f64> {
        let src = clip.src.as_deref()?;
        if let Some(duration) = self.timeline.media_durations.get(src) {
            return Some(*duration);
        }
        if let Some(duration) = self
            .audio
            .entry(src)
            .and_then(|entry| entry.media_duration_seconds())
        {
            return Some(duration);
        }
        let project_dir = self.workspace.as_ref().map(|ws| ws.project_dir.clone())?;
        if let Some(record) = framekit_core::voiceover::list_project_voiceovers(&project_dir)
            .into_iter()
            .find(|record| record.file == src)
        {
            return Some(record.duration_seconds);
        }
        let bytes = std::fs::read(project_dir.join(src)).ok()?;
        framekit_core::voiceover::parse_wav(&bytes, false)
            .ok()
            .map(|info| info.duration_seconds())
    }

    pub fn ensure_media_durations(&mut self) {
        if !self.engine_ready() {
            return;
        }
        let Some(ws) = &self.workspace else {
            return;
        };
        let project_dir = ws.project_dir.clone();
        let project_id = ws.project_id.clone();
        let mut wanted: Vec<String> = Vec::new();
        if let Some(doc) = &ws.timeline {
            for clip in doc.tracks.iter().flat_map(|track| track.clips.iter()) {
                if matches!(clip.kind, ClipKind::Audio | ClipKind::Video)
                    && let Some(src) = &clip.src
                    && !self.timeline.media_durations.contains_key(src)
                    && !self.timeline.media_probe_requested.contains(src)
                    && !self
                        .audio
                        .entry(src)
                        .is_some_and(|entry| entry.duration_seconds.is_some())
                {
                    wanted.push(src.clone());
                }
            }
        }
        for src in wanted {
            self.timeline.media_probe_requested.insert(src.clone());
            let path = project_dir.join(&src);
            let Ok(client) = self.ensure_media() else {
                self.timeline.media_probe_requested.remove(&src);
                continue;
            };
            if !client.send(
                crate::workspace::scoped_media_tag(&project_id, format!("media-probe:{src}")),
                "audio.probe",
                serde_json::json!({ "file": path }),
            ) {
                self.timeline.media_probe_requested.remove(&src);
            }
        }
    }

    pub fn handle_media_probe_result(&mut self, src: &str, result: Result<Value, String>) -> bool {
        self.timeline.media_probe_requested.remove(src);
        if let Ok(value) = result
            && let Some(duration) = value.get("duration").and_then(Value::as_f64)
            && duration > 0.0
        {
            self.timeline
                .media_durations
                .insert(src.to_string(), duration);
            return true;
        }
        false
    }

    // -----------------------------------------------------------------------
    // Structured agent selection
    // -----------------------------------------------------------------------

    pub fn current_agent_selection(&self) -> Option<ContextSelection> {
        let ws = self.workspace.as_ref()?;
        if let Some(clip) = ws.selected_clip() {
            return Some(ContextSelection::clip(
                clip,
                ws.current_time(),
                ws.fps_f64(),
            ));
        }
        if self.timeline.selection_timecode {
            return Some(ContextSelection::timecode(ws.current_time(), ws.fps_f64()));
        }
        None
    }

    pub fn select_clip(&mut self, id: Option<String>) {
        if let Some(ws) = &mut self.workspace {
            ws.selected_clip = id;
        }
        if self
            .workspace
            .as_ref()
            .is_some_and(|ws| ws.selected_clip.is_some())
        {
            self.timeline.selection_timecode = false;
        }
        self.timeline.edit_error = None;
    }

    pub fn toggle_timecode_selection(&mut self) {
        let Some(ws) = &self.workspace else {
            return;
        };
        if ws.selected_clip.is_some() {
            if let Some(ws) = &mut self.workspace {
                ws.selected_clip = None;
            }
            self.timeline.selection_timecode = true;
        } else {
            self.timeline.selection_timecode = !self.timeline.selection_timecode;
        }
        self.timeline.edit_error = None;
    }

    pub fn clear_timeline_selection(&mut self) {
        if let Some(ws) = &mut self.workspace {
            ws.selected_clip = None;
        }
        self.timeline.selection_timecode = false;
        self.timeline.edit_error = None;
    }

    pub fn selection_touched_after_prompt(&mut self) {
        self.clear_timeline_selection();
    }

    fn selected_clip_snapshot(&self) -> Option<TimelineClip> {
        self.workspace.as_ref()?.selected_clip().cloned()
    }

    // -----------------------------------------------------------------------
    // Generic edit transaction
    // -----------------------------------------------------------------------

    fn commit_clip_edit(
        &mut self,
        label: &str,
        operation: &str,
        clip_id: Option<String>,
        apply: impl FnOnce(&str, &EditContext) -> CoreResult<EditOutcome>,
    ) -> bool {
        let Some(ws) = &self.workspace else {
            return false;
        };
        let project_dir = ws.project_dir.clone();
        let index_path = project_dir.join("index.html");
        let meta_path = project_dir.join(".framekit/project.json");
        let Ok(html) = std::fs::read_to_string(&index_path) else {
            self.timeline.edit_error = Some("Could not read index.html.".into());
            return false;
        };
        let expected_sha = sha256_hex(html.as_bytes());
        let capture = match history::begin_capture(&project_dir) {
            Ok(capture) => capture,
            Err(error) => {
                self.timeline.edit_error = Some(error.to_string());
                return false;
            }
        };
        let old_meta_bytes = std::fs::read(&meta_path).ok();
        let ctx = self.timeline_edit_context(&project_dir);
        let outcome = match apply(&html, &ctx) {
            Ok(outcome) => outcome,
            Err(CoreError::Conflict(message)) => {
                self.timeline_handle_conflict(message);
                return false;
            }
            Err(error) => {
                let message = error.to_string();
                self.timeline.edit_error = Some(message.clone());
                self.push_toast(ToastKind::Error, "Edit blocked", Some(message));
                return false;
            }
        };
        if let Err(error) = commit_if_unchanged(&index_path, &expected_sha, outcome.html.as_bytes())
        {
            let message = match error {
                CoreError::Conflict(message) => message,
                other => other.to_string(),
            };
            self.timeline_handle_conflict(message);
            return false;
        }
        // Update project metadata (duration when extended, plus updatedAt).
        let mut meta_changed = false;
        let meta_after = ProjectMeta::load_from(&project_dir).map(|mut meta| {
            if outcome.extended && (outcome.project_duration - meta.duration).abs() > 0.0005 {
                meta.duration = outcome.project_duration;
                meta_changed = true;
            }
            let now = framekit_core::project::now_iso();
            if meta.updated_at != now {
                meta.updated_at = now.clone();
                meta_changed = true;
            }
            meta
        });
        if let Ok(meta) = meta_after
            && meta_changed
            && let Err(error) = meta.save_in(&project_dir)
        {
            // Roll back HTML if metadata writing failed.
            let _ = std::fs::write(&index_path, html.as_bytes());
            if let Some(old) = old_meta_bytes {
                let _ = std::fs::write(&meta_path, old);
            }
            self.timeline.edit_error = Some(error.to_string());
            return false;
        }
        if let Err(error) =
            history::commit_capture(&project_dir, capture, label, operation, clip_id.as_deref())
        {
            self.timeline.notice = Some(format!("History was not recorded: {error}"));
        }
        if !outcome.detached_expressions.is_empty() {
            self.timeline.notice = Some(format!(
                "Detached timing expression: {}",
                outcome.detached_expressions.join(", ")
            ));
        } else {
            self.timeline.notice = None;
        }
        self.timeline.edit_error = None;
        self.reload_after_timeline_edit(clip_id);
        true
    }

    fn timeline_handle_conflict(&mut self, message: String) {
        self.push_toast(ToastKind::Error, "Project changed", Some(message.clone()));
        let index = self
            .workspace
            .as_ref()
            .map(|ws| ws.project_dir.join("index.html"))
            .unwrap_or_default();
        if !index.as_os_str().is_empty() {
            self.handle_project_changed_paths(vec![index]);
        }
        self.timeline.edit_error = Some(message);
        self.timeline.drag = None;
    }

    /// Reloads timeline, audio library, history and preview state after a successful edit.
    pub fn reload_after_timeline_edit(&mut self, keep_selection: Option<String>) {
        let Some(mut ws) = self.workspace.take() else {
            return;
        };
        let project_dir = ws.project_dir.clone();
        let meta = ProjectMeta::load_from(&project_dir).ok();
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
        let keep = keep_selection.filter(|id| {
            ws.timeline
                .as_ref()
                .and_then(|doc| doc.find_clip(id))
                .is_some()
        });
        ws.selected_clip = keep;
        if ws.selected_clip.is_some() {
            self.timeline.selection_timecode = false;
        }
        ws.engine_ready = self.engine_ready();
        ws.issues.check = crate::workspace::ProjectCheck::default();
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
        self.ensure_media_durations();
        self.ensure_waveforms();
        self.refresh_audio_library();
        self.timeline_refresh_history();
        let auto = self.settings.auto_preview;
        let engine_ready = self.engine_ready();
        if auto && engine_ready {
            self.request_preview_render();
        }
        self.request_lint();
    }

    // -----------------------------------------------------------------------
    // Drag gestures
    // -----------------------------------------------------------------------

    pub fn timeline_drag_start(&mut self, clip_id: &str, kind: ClipDragKind) {
        let Some(clip) = self
            .workspace
            .as_ref()
            .and_then(|ws| ws.timeline.as_ref())
            .and_then(|doc| doc.find_clip(clip_id))
            .cloned()
        else {
            return;
        };
        self.finish_drag_start_without_selection(clip, kind);
    }

    fn finish_drag_start_without_selection(&mut self, clip: TimelineClip, kind: ClipDragKind) {
        let Some(ws) = &self.workspace else {
            return;
        };
        if clip.locked {
            self.timeline.edit_error = Some(format!("Clip '{}' is locked.", clip.label));
            return;
        }
        let track_locked = ws
            .timeline
            .as_ref()
            .and_then(|doc| {
                doc.tracks
                    .iter()
                    .find(|track| track.index == clip.track_index)
            })
            .is_some_and(|track| track.locked);
        if track_locked {
            self.timeline.edit_error = Some(format!("Track {} is locked.", clip.track_index + 1));
            return;
        }
        let Ok(html) = std::fs::read_to_string(ws.project_dir.join("index.html")) else {
            self.timeline.edit_error = Some("Could not read index.html.".into());
            return;
        };
        let origin_sha = sha256_hex(html.as_bytes());
        let track_position = ws
            .timeline
            .as_ref()
            .and_then(|doc| {
                let mut indexes: Vec<i32> = doc.tracks.iter().map(|track| track.index).collect();
                indexes.sort_unstable();
                indexes.iter().position(|index| *index == clip.track_index)
            })
            .unwrap_or(0);
        let media_duration = self.media_duration_for_clip(&clip);
        self.timeline.drag = Some(ClipDrag {
            clip_id: clip.id.clone(),
            kind,
            origin_sha,
            origin_html: html,
            origin_start: clip.start,
            origin_duration: clip.duration,
            origin_source_in: clip.source_in,
            origin_track: clip.track_index,
            origin_track_position: track_position,
            media_kind: matches!(clip.kind, ClipKind::Audio | ClipKind::Video),
            media_duration,
            draft_start: clip.start,
            draft_duration: clip.duration,
            draft_source_in: clip.source_in,
            draft_track: clip.track_index,
            valid: true,
            error: None,
            detached: Vec::new(),
            snap_time: None,
            moved: false,
        });
        self.timeline.edit_error = None;
        if let Some(ws) = &mut self.workspace {
            ws.selected_clip = Some(clip.id.clone());
        }
        self.timeline.selection_timecode = false;
    }

    pub fn timeline_drag_update(&mut self, dx: f32, dy: f32, lane_width: f32, snap: bool) {
        let Some(ws) = &self.workspace else {
            return;
        };
        let Some(mut drag) = self.timeline.drag.clone() else {
            return;
        };
        if lane_width <= 0.0 {
            return;
        }
        let visible_duration = ws.visible_duration().max(0.001);
        let seconds_per_px = visible_duration / lane_width as f64;
        let fps = ws.fps_f64();
        let project_end = ws.timeline_duration().max(ws.project_duration);
        let tolerance = SNAP_PIXELS as f64 * seconds_per_px;
        let mut candidates: Vec<f64> = vec![0.0, project_end, ws.current_time()];
        if let Some(doc) = &ws.timeline {
            for clip in doc.tracks.iter().flat_map(|track| track.clips.iter()) {
                if clip.id != drag.clip_id {
                    candidates.push(clip.start);
                    candidates.push(clip.end());
                }
            }
        }
        let snap_value = |value: f64, candidates: &[f64], tolerance: f64| -> Option<f64> {
            let mut best: Option<f64> = None;
            for candidate in candidates {
                let distance = (value - *candidate).abs();
                if distance <= tolerance
                    && best.is_none_or(|current: f64| distance < (value - current).abs())
                {
                    best = Some(*candidate);
                }
            }
            best
        };
        let frame = 1.0 / fps.max(1.0);
        let delta = dx as f64 * seconds_per_px;
        let mut snap_time = None;
        drag.moved = drag.moved || dx.abs() > 0.01 || dy.abs() > 0.01;
        match drag.kind {
            ClipDragKind::Move => {
                let mut start = drag.origin_start + delta;
                let duration = drag.origin_duration;
                if snap {
                    let start_snap = snap_value(start, &candidates, tolerance);
                    let end_snap = snap_value(start + duration, &candidates, tolerance);
                    if let Some(value) = start_snap {
                        start = value;
                        snap_time = Some(value);
                    } else if let Some(value) = end_snap {
                        start = value - duration;
                        snap_time = Some(value);
                    } else {
                        start = (start / frame).round() * frame;
                    }
                }
                start = start.clamp(0.0, (600.0 - duration).max(0.0));
                drag.draft_start = start;
                if dy.abs() > TRACK_ROW_HEIGHT / 2.0
                    && let Some(doc) = &ws.timeline
                {
                    let mut indexes: Vec<i32> =
                        doc.tracks.iter().map(|track| track.index).collect();
                    indexes.sort_unstable();
                    let offset = (dy / TRACK_ROW_HEIGHT).round() as i32;
                    let target_position = (drag.origin_track_position as i32 + offset)
                        .clamp(0, indexes.len().saturating_sub(1) as i32)
                        as usize;
                    if let Some(index) = indexes.get(target_position) {
                        drag.draft_track = *index;
                    }
                }
            }
            ClipDragKind::TrimStart => {
                let is_media = drag.origin_source_in > 0.0001
                    || ws
                        .selected_clip()
                        .is_some_and(|clip| matches!(clip.kind, ClipKind::Audio | ClipKind::Video));
                let mut effective = delta;
                let max_negative = -drag.origin_start;
                let max_media_negative = if is_media {
                    -drag.origin_source_in
                } else {
                    0.0
                };
                let max_trim = drag.origin_duration - CLIP_MIN_SECONDS;
                effective = effective
                    .max(-max_trim)
                    .max(max_negative)
                    .max(max_media_negative);
                let mut start = drag.origin_start + effective;
                if snap && let Some(value) = snap_value(start, &candidates, tolerance) {
                    let snapped_delta = value - drag.origin_start;
                    let duration = drag.origin_duration - snapped_delta;
                    if duration >= CLIP_MIN_SECONDS
                        && value >= 0.0
                        && (!is_media || drag.origin_source_in + snapped_delta >= -0.0005)
                    {
                        effective = snapped_delta;
                        start = value;
                        snap_time = Some(value);
                    }
                }
                if snap_time.is_none() {
                    start = (start / frame).round() * frame;
                    effective = start - drag.origin_start;
                }
                let duration = drag.origin_duration - effective;
                if duration < CLIP_MIN_SECONDS {
                    return;
                }
                drag.draft_start = start;
                drag.draft_duration = duration;
                if is_media {
                    drag.draft_source_in = (drag.origin_source_in + effective).max(0.0);
                }
            }
            ClipDragKind::TrimEnd => {
                let is_media = drag.origin_source_in > 0.0001
                    || ws
                        .selected_clip()
                        .is_some_and(|clip| matches!(clip.kind, ClipKind::Audio | ClipKind::Video));
                let mut duration = drag.origin_duration + delta;
                let mut max_duration = 600.0 - drag.origin_start;
                if is_media && let Some(limit) = drag.media_duration {
                    max_duration = max_duration.min(limit - drag.origin_source_in);
                }
                duration = duration.clamp(CLIP_MIN_SECONDS, max_duration.max(CLIP_MIN_SECONDS));
                if snap {
                    let end = drag.origin_start + duration;
                    if let Some(value) = snap_value(end, &candidates, tolerance) {
                        let snapped = value - drag.origin_start;
                        if snapped >= CLIP_MIN_SECONDS && snapped <= max_duration + 0.0005 {
                            duration = snapped;
                            snap_time = Some(value);
                        }
                    } else {
                        let frames = (duration * fps).round();
                        duration = (frames / fps).clamp(CLIP_MIN_SECONDS, max_duration);
                    }
                } else {
                    let frames = (duration * fps).round();
                    duration = (frames / fps).clamp(CLIP_MIN_SECONDS, max_duration);
                }
                drag.draft_duration = duration;
            }
        }
        drag.snap_time = snap_time;
        let changes = ClipChanges {
            start: Some(round_ms(drag.draft_start)),
            duration: Some(round_ms(drag.draft_duration)),
            source_in: drag.media_kind.then(|| round_ms(drag.draft_source_in)),
            track_index: Some(drag.draft_track),
            muted: None,
            hidden: None,
            locked: None,
        };
        let ctx = self.timeline_edit_context(&ws.project_dir);
        match apply_clip_changes(&drag.origin_html, &drag.clip_id, &changes, &ctx) {
            Ok(outcome) => {
                drag.valid = true;
                drag.error = None;
                drag.detached = outcome.detached_expressions;
            }
            Err(error) => {
                drag.valid = false;
                drag.error = Some(error.to_string());
            }
        }
        self.timeline.drag = Some(drag);
    }

    pub fn timeline_drag_finish(&mut self, escaped: bool) {
        let Some(drag) = self.timeline.drag.take() else {
            return;
        };
        if escaped {
            self.timeline.edit_error = None;
            return;
        }
        if !drag.moved {
            return;
        }
        if !drag.valid {
            self.timeline.edit_error = drag
                .error
                .clone()
                .or_else(|| Some("That edit is not valid.".into()));
            return;
        }
        let Some(ws) = &self.workspace else {
            return;
        };
        let project_dir = ws.project_dir.clone();
        let Ok(current) = std::fs::read_to_string(project_dir.join("index.html")) else {
            self.timeline.edit_error = Some("Could not read index.html.".into());
            return;
        };
        if sha256_hex(current.as_bytes()) != drag.origin_sha {
            self.timeline_handle_conflict(
                "index.html changed while you were dragging — reloaded; try again.".into(),
            );
            return;
        }
        let changes = ClipChanges {
            start: Some(round_ms(drag.draft_start)),
            duration: Some(round_ms(drag.draft_duration)),
            source_in: drag.media_kind.then(|| round_ms(drag.draft_source_in)),
            track_index: Some(drag.draft_track),
            muted: None,
            hidden: None,
            locked: None,
        };
        let label = drag_label(drag.kind);
        let operation = match drag.kind {
            ClipDragKind::Move => {
                if drag.draft_track != drag.origin_track {
                    "move_track"
                } else {
                    "move"
                }
            }
            ClipDragKind::TrimStart | ClipDragKind::TrimEnd => "trim",
        };
        self.commit_clip_edit(
            label,
            operation,
            Some(drag.clip_id.clone()),
            move |html, ctx| apply_clip_changes(html, &drag.clip_id, &changes, ctx),
        );
    }

    pub fn timeline_cancel_drag(&mut self) {
        if let Some(drag) = self.timeline.drag.take() {
            let _ = drag;
            self.timeline.edit_error = None;
        }
    }

    // -----------------------------------------------------------------------
    // Inspector actions (flags, delete, track reorder)
    // -----------------------------------------------------------------------

    pub fn toggle_selected_clip_flag(&mut self, flag: &str) {
        let Some(clip) = self.selected_clip_snapshot() else {
            return;
        };
        let mut changes = ClipChanges::default();
        match flag {
            "muted" => changes.muted = Some(!clip.muted),
            "hidden" => changes.hidden = Some(!clip.hidden),
            "locked" => changes.locked = Some(!clip.locked),
            _ => return,
        }
        let label = match flag {
            "muted" => {
                if clip.muted {
                    "Unmute clip"
                } else {
                    "Mute clip"
                }
            }
            "hidden" => {
                if clip.hidden {
                    "Show clip"
                } else {
                    "Hide clip"
                }
            }
            _ => {
                if clip.locked {
                    "Unlock clip"
                } else {
                    "Lock clip"
                }
            }
        };
        self.commit_clip_edit(label, flag, Some(clip.id.clone()), move |html, ctx| {
            apply_clip_changes(html, &clip.id, &changes, ctx)
        });
    }

    pub fn request_delete_selected_clip(&mut self) {
        if let Some(clip) = self.selected_clip_snapshot() {
            self.timeline.edit_error = None;
            self.dialog = ActiveDialog::ConfirmDeleteClip(clip.id);
        }
    }

    pub fn confirm_delete_clip(&mut self, clip_id: &str) {
        self.dialog = ActiveDialog::None;
        let id = clip_id.to_string();
        let id_for_op = id.clone();
        self.commit_clip_edit(
            "Delete clip",
            "delete",
            Some(clip_id.to_string()),
            move |html, ctx| delete_clip(html, &id_for_op, ctx),
        );
        let _ = id;
    }

    pub fn reorder_selected_track(&mut self, direction: i32) {
        let Some(clip) = self.selected_clip_snapshot() else {
            return;
        };
        let track_index = clip.track_index;
        let clip_id = clip.id.clone();
        self.commit_clip_edit(
            if direction < 0 {
                "Move track up"
            } else {
                "Move track down"
            },
            "reorder_track",
            Some(clip_id),
            move |html, ctx| reorder_track(html, track_index, direction, ctx),
        );
    }

    // -----------------------------------------------------------------------
    // Undo / redo
    // -----------------------------------------------------------------------

    fn apply_history_action(&mut self, redo: bool) {
        let Some(ws) = &self.workspace else {
            return;
        };
        let project_dir = ws.project_dir.clone();
        let result = if redo {
            history::redo(&project_dir)
        } else {
            history::undo(&project_dir)
        };
        match result {
            Ok(outcome) => {
                self.timeline.edit_error = None;
                self.timeline.notice = Some(format!(
                    "{}: {}",
                    if redo { "Redid" } else { "Undid" },
                    outcome.label
                ));
                self.finish_history_reload(outcome);
            }
            Err(CoreError::Conflict(message)) => {
                self.timeline_handle_conflict(message);
            }
            Err(error) => {
                let message = error.to_string();
                self.timeline.edit_error = Some(message.clone());
                self.push_toast(ToastKind::Error, "History", Some(message));
            }
        }
    }

    fn finish_history_reload(&mut self, outcome: HistoryOutcome) {
        let Some(ws) = &mut self.workspace else {
            return;
        };
        let project_dir = ws.project_dir.clone();
        let meta = ProjectMeta::load_from(&project_dir).ok();
        let duration = meta
            .as_ref()
            .map(|meta| meta.duration)
            .unwrap_or(outcome.project_duration)
            .max(outcome.project_duration);
        ws.project_duration = duration;
        ws.duration = duration.max(ws.duration);
        self.reload_after_timeline_edit(outcome.clip_id.clone());
    }

    pub fn timeline_undo(&mut self) {
        self.apply_history_action(false);
    }

    pub fn timeline_redo(&mut self) {
        self.apply_history_action(true);
    }

    // -----------------------------------------------------------------------
    // Composer chip / Ask agent
    // -----------------------------------------------------------------------

    pub fn agent_ask_edit_selected(&mut self) {
        let Some(clip) = self.selected_clip_snapshot() else {
            self.push_toast(
                ToastKind::Info,
                "Select a clip first",
                Some("Pick a timeline clip, then ask the agent to edit it.".into()),
            );
            return;
        };
        if self.agent_ui.dock.is_none() {
            self.agent_enter_project();
        }
        if self.settings.agent_dock_collapsed {
            self.agent_toggle_dock();
        }
        let selection = self.current_agent_selection();
        let context_line = selection
            .as_ref()
            .map(ContextSelection::summary)
            .unwrap_or_default();
        if let Some(dock) = &mut self.agent_ui.dock {
            dock.error = None;
            let current = dock.composer.text.clone();
            if current.trim().is_empty() {
                dock.composer = TextEdit::new(format!(
                    "Edit the selected clip ({})\\n{}: ",
                    clip.label, context_line
                ));
            }
        }
    }
}

fn round_ms(value: f64) -> f64 {
    (value * 1000.0).round() / 1000.0
}

fn drag_label(kind: ClipDragKind) -> &'static str {
    match kind {
        ClipDragKind::Move => "Move clip",
        ClipDragKind::TrimStart => "Trim clip start",
        ClipDragKind::TrimEnd => "Trim clip end",
    }
}
