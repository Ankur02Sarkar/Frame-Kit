//! Phase 8b desktop tests: live scrub preview state, frame decoding, coalesced seeks,
//! playback clock, fallback to rendered preview, retry and reviewed scene keys.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::time::{SystemTime, UNIX_EPOCH};

use framekit_core::bridge::RpcError;
use framekit_core::components::{CHROMIUM_COMPONENT, FFMPEG_COMPONENT};
use framekit_core::project::{Aspect, NewProject, ProjectMeta, ProjectSummary};
use framekit_core::settings::Screen;
use rune::{Env, Runtime};
use serde_json::{Value, json};

use crate::media::{BackgroundEvent, MediaClient, MediaCommand};
use crate::state::{self, AppState};
use crate::views;
use crate::workspace::{LivePhase, live_fps_estimate, scene_live};

struct TempRoot(PathBuf);

impl TempRoot {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "framekit-phase8b-{label}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&root).expect("temp root");
        Self(root)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn pump(rt: &mut Runtime<AppState>) {
    for _ in 0..4 {
        rt.frame(0.016);
        rt.settle_all();
    }
}

fn runtime(state: AppState, size: (f32, f32), dark: bool) -> Runtime<AppState> {
    let mut rt = Runtime::new(state, views::view, size, Env::new(dark, 1.0));
    rt.on_key = Some(views::workspace::handle_key);
    rt.poll = Some(|_, _, _| true);
    pump(&mut rt);
    rt
}

fn has_key(rt: &Runtime<AppState>, key: &str) -> bool {
    rt.elements()
        .into_iter()
        .any(|element| !element.exiting && element.key.as_deref() == Some(key))
}

fn text_of(rt: &Runtime<AppState>, key: &str) -> String {
    rt.elements()
        .into_iter()
        .filter(|element| !element.exiting)
        .find(|element| element.key.as_deref() == Some(key))
        .and_then(|element| {
            element
                .text
                .clone()
                .or_else(|| element.label.clone())
                .or_else(|| element.accessible_name.clone())
        })
        .unwrap_or_default()
}

fn live_open_tag(state: &AppState) -> String {
    let ws = state.workspace.as_ref().expect("workspace");
    format!("live:open:{}:{}", ws.project_id, ws.live.open_nonce)
}

fn live_seek_tag(state: &AppState, seq: u64) -> String {
    let ws = state.workspace.as_ref().expect("workspace");
    format!("live:seek:{}:{}:{}", ws.project_id, ws.live.open_nonce, seq)
}

fn seek_seq(tag: &str) -> u64 {
    tag.rsplit(':')
        .next()
        .and_then(|raw| raw.parse::<u64>().ok())
        .expect("seek sequence")
}

fn next_request(rx: &Receiver<MediaCommand>) -> (String, String, Value) {
    match rx.try_recv().expect("expected a media-host request") {
        MediaCommand::Request {
            tag,
            method,
            params,
        } => (tag, method, params),
    }
}

fn frame_fixture() -> String {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("resources/templates/launch-promo/cover.png")
        .display()
        .to_string()
}

fn copy_dir(source: &Path, dest: &Path) {
    fs::create_dir_all(dest).expect("create copy dir");
    for entry in fs::read_dir(source).expect("read fixture dir").flatten() {
        let path = entry.path();
        let target = dest.join(entry.file_name());
        if path.is_dir() {
            copy_dir(&path, &target);
        } else {
            fs::copy(&path, &target).expect("copy fixture file");
        }
    }
}

fn fixture_state(root: &Path) -> (AppState, ProjectSummary) {
    let mut state = state::test_state(root);
    state.app_resources = Some(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources"));
    let summary = state
        .store
        .create(NewProject {
            name: "Phase 8b Live Film".into(),
            aspect: Aspect::Landscape,
            fps: 24,
            duration: 2.0,
        })
        .expect("create project");
    let fixture_dir =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../test-fixtures/projects/render");
    copy_dir(&fixture_dir, &summary.dir);
    let mut meta = ProjectMeta::load_from(&summary.dir).expect("project meta");
    meta.fps = 24;
    meta.duration = 2.0;
    meta.save_in(&summary.dir).expect("save meta");
    state.reload_projects();
    let summary = state.find_project(summary.id()).cloned().expect("listed");
    state.selected = Some(summary.clone());
    state.open_project(summary.id());
    assert!(state.workspace.is_some());
    (state, summary)
}

fn install_fake_engine(state: &mut AppState) {
    state.chromium_status = crate::workspace::fake_installed(
        CHROMIUM_COMPONENT,
        "/Applications/Framekit/chrome-headless-shell",
    );
    state.ffmpeg_status =
        crate::workspace::fake_installed(FFMPEG_COMPONENT, "/Applications/Framekit/ffmpeg");
    state.setup = framekit_core::setup::SetupStatus::from_video_engine(true);
    if let Some(ws) = &mut state.workspace {
        ws.engine_ready = true;
    }
}

fn prime_live(state: &mut AppState, rx_client: Option<MediaClient>) {
    state.settings.live_preview = true;
    if let Some(client) = rx_client {
        state.media = Some(client);
    }
    if let Some(ws) = &mut state.workspace {
        ws.engine_ready = true;
        ws.live.enabled = true;
        ws.live.phase = LivePhase::Ready;
        ws.live.session_id = Some("sess-1".into());
        ws.live.inflight = None;
        ws.live.queued_time = None;
        ws.live.pending_frame = None;
        ws.live.playing = false;
        ws.live.failures = 0;
    }
}

/// Waits for Rune's background image decode to finish, then lets the live poll promote it.
fn promote_live_frame(state: &mut AppState) {
    if let Some(pending) = state
        .workspace
        .as_ref()
        .and_then(|ws| ws.live.pending_frame.as_ref())
    {
        let _ = pending.image.wait();
    }
    state.poll_live(state.clock);
}

fn ok_frame(path: &str, time: f64) -> Value {
    json!({
        "ok": true,
        "framePath": path,
        "time": time,
        "presentedTime": time,
        "duration": 2.0,
        "width": 960,
        "height": 540,
        "bytes": 12_345,
        "captureMs": 64.0,
        "seq": 1,
    })
}

#[test]
fn p8b_settings_toggle_persists_schema_5_and_settings_shows_control() {
    let root = TempRoot::new("settings");
    let mut state = state::test_state(root.path());
    assert!(!state.settings.live_preview);
    state.toggle_live_preview();
    assert!(state.settings.live_preview);
    let store = framekit_core::settings::SettingsStore::new(state.paths.settings_path());
    let loaded = store.load();
    assert!(loaded.settings.live_preview);
    assert_eq!(
        loaded.settings.schema_version,
        framekit_core::settings::SETTINGS_SCHEMA_VERSION
    );
    state.toggle_live_preview();
    assert!(!state.settings.live_preview);

    let mut settings_state = state::test_state(root.path());
    settings_state.seed_demo_projects();
    settings_state.screen = Screen::Settings;
    settings_state.settings.last_screen = Screen::Settings;
    settings_state.selected = None;
    let rt = runtime(settings_state, (1440.0, 900.0), true);
    assert!(has_key(&rt, "settings-live-preview"));
}

#[test]
fn p8b_live_open_and_seek_decode_frames_and_coalesce_latest_time() {
    let root = TempRoot::new("open-seek");
    let (mut state, summary) = fixture_state(root.path());
    install_fake_engine(&mut state);
    let (client, rx) = MediaClient::test_channel();
    state.media = Some(client);

    state.toggle_live_preview();
    assert!(state.settings.live_preview);
    let (tag, method, params) = next_request(&rx);
    assert_eq!(method, "live.open");
    assert!(
        tag.starts_with(&format!("live:open:{}:", summary.id())),
        "scoped live.open tag: {tag}"
    );
    assert_eq!(
        params.get("projectDir").and_then(Value::as_str),
        Some(summary.dir.display().to_string().as_str())
    );
    assert_eq!(params.get("width").and_then(Value::as_u64), Some(960));
    assert_eq!(params.get("height").and_then(Value::as_u64), Some(540));
    assert_eq!(
        params.get("compositionWidth").and_then(Value::as_u64),
        Some(1920)
    );
    assert_eq!(
        params.get("compositionHeight").and_then(Value::as_u64),
        Some(1080)
    );
    assert_eq!(params.get("fps").and_then(Value::as_u64), Some(24));
    assert!(state.workspace.as_ref().unwrap().live.phase == LivePhase::Opening);

    let opened = state.handle_background_event(BackgroundEvent::MediaResponse {
        tag: live_open_tag(&state),
        result: Ok(json!({
            "ok": true,
            "sessionId": "sess-1",
            "width": 960,
            "height": 540,
            "duration": 2.0,
            "timelineKeys": ["render-fixture"],
            "runtimeInjected": true,
            "playerMode": "runtime",
            "readyMs": 420,
            "subcompositions": 0
        })),
    });
    assert!(opened);
    let ws = state.workspace.as_ref().unwrap();
    assert_eq!(ws.live.phase, LivePhase::Ready);
    assert_eq!(ws.live.session_id.as_deref(), Some("sess-1"));
    let (tag, method, params) = next_request(&rx);
    assert_eq!(method, "live.seek");
    assert_eq!(params.get("time").and_then(Value::as_f64), Some(0.0));
    let first_seq = seek_seq(&tag);

    // While a seek is in flight newer scrub positions overwrite the queued target.
    state.live_request_seek(0.4);
    state.live_request_seek(0.75);
    assert!(rx.try_recv().is_err(), "no overlapping live.seek requests");
    assert_eq!(
        state.workspace.as_ref().unwrap().live.queued_time,
        Some(0.75)
    );

    let frame_path = frame_fixture();
    state.handle_background_event(BackgroundEvent::MediaResponse {
        tag: live_seek_tag(&state, first_seq),
        result: Ok(ok_frame(&frame_path, 0.0)),
    });
    let ws = state.workspace.as_ref().unwrap();
    assert!(
        ws.live.pending_frame.is_some(),
        "captured frame is staged until decoded"
    );
    assert!(
        ws.live.frame.is_none(),
        "an undecoded image must not replace the displayed frame"
    );
    assert!(
        ws.live_busy(),
        "a staged frame keeps the fast live poll active"
    );
    assert_eq!(ws.live.frame_seq, 0);
    assert!(ws.live.inflight.is_some(), "queued target sent next");
    let (tag, method, params) = next_request(&rx);
    assert_eq!(method, "live.seek");
    assert_eq!(params.get("time").and_then(Value::as_f64), Some(0.75));
    let second_seq = seek_seq(&tag);
    promote_live_frame(&mut state);
    let ws = state.workspace.as_ref().unwrap();
    assert!(ws.live.frame.is_some(), "frame image should be promoted");
    assert!(ws.live.pending_frame.is_none());
    assert_eq!(ws.live.frame_time, Some(0.0));
    assert_eq!(ws.live.frame_seq, 1);
    assert_eq!(ws.live.last_capture_ms, 64.0);
    state.handle_background_event(BackgroundEvent::MediaResponse {
        tag: live_seek_tag(&state, second_seq),
        result: Ok(ok_frame(&frame_path, 0.75)),
    });
    let ws = state.workspace.as_ref().unwrap();
    assert!(
        ws.live.frame.is_some(),
        "the previous frame stays visible while the next decodes"
    );
    assert_eq!(ws.live.frame_time, Some(0.0));
    assert_eq!(ws.live.frame_seq, 1);
    assert!(ws.live.pending_frame.is_some());
    promote_live_frame(&mut state);
    let ws = state.workspace.as_ref().unwrap();
    assert_eq!(ws.live.frame_time, Some(0.75));
    assert_eq!(ws.live.frame_seq, 2);
    assert!(ws.live.pending_frame.is_none());
    assert_eq!(ws.live.queued_time, None);
    assert!(rx.try_recv().is_err());
}

#[test]
fn p8b_live_prevents_blank_frames_and_clears_stale_pending_frames() {
    let root = TempRoot::new("staged-frames");
    let mut state = state::test_state(root.path());
    scene_live(&mut state, "stage");
    let (client, rx) = MediaClient::test_channel();
    state.media = Some(client);
    if let Some(ws) = &mut state.workspace {
        ws.live.phase = LivePhase::Ready;
        ws.live.session_id = Some("sess-1".into());
        ws.live.inflight = None;
        ws.live.queued_time = None;
        ws.live.frame_seq = 1;
    }
    let frame_path = frame_fixture();

    // A new capture stays staged; the previously displayed frame remains on screen.
    state.live_request_seek(0.5);
    let (tag, method, _params) = next_request(&rx);
    assert_eq!(method, "live.seek");
    let seq = seek_seq(&tag);
    state.handle_background_event(BackgroundEvent::MediaResponse {
        tag: live_seek_tag(&state, seq),
        result: Ok(ok_frame(&frame_path, 0.5)),
    });
    let ws = state.workspace.as_ref().unwrap();
    assert!(ws.live.frame.is_some());
    assert_eq!(ws.live.frame_time, Some(2.0), "old frame stays visible");
    assert_eq!(ws.live.frame_seq, 1);
    assert!(ws.live.pending_frame.is_some());
    promote_live_frame(&mut state);
    let ws = state.workspace.as_ref().unwrap();
    assert_eq!(ws.live.frame_time, Some(0.5));
    assert_eq!(ws.live.frame_seq, 2);
    assert!(ws.live.pending_frame.is_none());

    // Toggling live off drops any staged frame.
    state.live_request_seek(0.75);
    let (tag, _method, _params) = next_request(&rx);
    let seq = seek_seq(&tag);
    state.handle_background_event(BackgroundEvent::MediaResponse {
        tag: live_seek_tag(&state, seq),
        result: Ok(ok_frame(&frame_path, 0.75)),
    });
    assert!(
        state
            .workspace
            .as_ref()
            .unwrap()
            .live
            .pending_frame
            .is_some()
    );
    state.toggle_live_preview();
    let ws = state.workspace.as_ref().unwrap();
    assert_eq!(ws.live.phase, LivePhase::Off);
    assert!(ws.live.frame.is_none());
    assert!(ws.live.pending_frame.is_none());
    let (_tag, method, _params) = next_request(&rx);
    assert_eq!(method, "live.close");
}

#[test]
fn p8b_live_decode_failure_falls_back_instead_of_blanking() {
    let root = TempRoot::new("decode-failure");
    let (mut state, _summary) = fixture_state(root.path());
    install_fake_engine(&mut state);
    let (client, rx) = MediaClient::test_channel();
    prime_live(&mut state, Some(client));
    let bad_path = root.path().join("broken-frame.jpg");
    fs::write(&bad_path, b"not an image").expect("write broken frame");

    state.live_request_seek(0.0);
    let (tag, method, _params) = next_request(&rx);
    assert_eq!(method, "live.seek");
    let seq = seek_seq(&tag);
    state.handle_background_event(BackgroundEvent::MediaResponse {
        tag: live_seek_tag(&state, seq),
        result: Ok(ok_frame(&bad_path.display().to_string(), 0.0)),
    });
    assert!(
        state
            .workspace
            .as_ref()
            .unwrap()
            .live
            .pending_frame
            .is_some()
    );
    promote_live_frame(&mut state);
    let ws = state.workspace.as_ref().unwrap();
    assert_eq!(ws.live.phase, LivePhase::Fallback);
    assert!(ws.live.frame.is_none());
    assert!(ws.live.pending_frame.is_none());
    assert!(
        ws.live
            .fallback_reason
            .as_deref()
            .is_some_and(|reason| reason.contains("could not be decoded"))
    );
    let (_tag, method, _params) = next_request(&rx);
    assert_eq!(method, "live.close");
}

#[test]
fn p8b_live_playback_clock_seek_step_and_toggle_reset() {
    let root = TempRoot::new("playback");
    let (mut state, _summary) = fixture_state(root.path());
    install_fake_engine(&mut state);
    let (client, rx) = MediaClient::test_channel();
    prime_live(&mut state, Some(client));

    state.clock = 0.0;
    state.toggle_play();
    let ws = state.workspace.as_ref().unwrap();
    assert!(ws.live.playing);
    assert!(ws.is_playing());
    assert!(ws.player_enabled());
    // Starting live playback requests the current frame immediately.
    let (_tag, method, params) = next_request(&rx);
    assert_eq!(method, "live.seek");
    assert_eq!(params.get("time").and_then(Value::as_f64), Some(0.0));
    {
        let ws = state.workspace.as_mut().unwrap();
        ws.live.inflight = None;
        ws.live.queued_time = None;
    }
    state.clock = 0.5;
    assert!(state.poll_live(0.5));
    let ws = state.workspace.as_ref().unwrap();
    assert!((ws.time - 0.5).abs() < 0.001);
    let (_tag, method, params) = next_request(&rx);
    assert_eq!(method, "live.seek");
    assert!((params.get("time").and_then(Value::as_f64).unwrap() - 0.5).abs() < 0.001);

    // While in-flight, another tick only queues the newest time.
    state.clock = 0.8;
    assert!(state.poll_live(0.8));
    assert!(rx.try_recv().is_err());
    assert!(state.workspace.as_ref().unwrap().live.queued_time.is_some());

    state.pause_playback();
    assert!(!state.workspace.as_ref().unwrap().live.playing);
    // Release the in-flight slot and clear the queued target.
    let ws = state.workspace.as_mut().unwrap();
    ws.live.inflight = None;
    ws.live.queued_time = None;

    state.seek_exact(1.25);
    let (_tag, method, params) = next_request(&rx);
    assert_eq!(method, "live.seek");
    assert_eq!(params.get("time").and_then(Value::as_f64), Some(1.25));
    assert_eq!(state.workspace.as_ref().unwrap().time, 1.25);
    state.workspace.as_mut().unwrap().live.inflight = None;

    state.step_frame(1);
    let expected = 1.25 + 1.0 / 24.0;
    let ws = state.workspace.as_ref().unwrap();
    assert!((ws.time - expected).abs() < 0.001);
    let (_tag, method, params) = next_request(&rx);
    assert_eq!(method, "live.seek");
    assert!((params.get("time").and_then(Value::as_f64).unwrap() - expected).abs() < 0.001);
    state.workspace.as_mut().unwrap().live.inflight = None;

    // Reaching the end stops playback; enabling loop wraps around on the next play.
    state.clock = 10.0;
    state.toggle_play();
    state.clock = 20.0;
    assert!(state.poll_live(20.0));
    let ws = state.workspace.as_ref().unwrap();
    assert!(!ws.live.playing);
    assert!((ws.time - 2.0).abs() < 0.001);
    let (_tag, method, _params) = next_request(&rx);
    assert_eq!(method, "live.seek");

    // Toggling live preview off stops live requests and persists the setting.
    state.toggle_live_preview();
    assert!(!state.settings.live_preview);
    let ws = state.workspace.as_ref().unwrap();
    assert_eq!(ws.live.phase, LivePhase::Off);
    assert!(ws.live.frame.is_none());
    let (_tag, method, _params) = next_request(&rx);
    assert_eq!(method, "live.close");

    state.toggle_live_preview();
    assert!(state.settings.live_preview);
    let (_tag, method, _params) = next_request(&rx);
    assert_eq!(method, "live.open");
    assert_eq!(
        state.workspace.as_ref().unwrap().live.phase,
        LivePhase::Opening
    );
}

#[test]
fn p8b_live_fallback_shows_rendered_preview_and_retry_reopens() {
    let root = TempRoot::new("fallback");
    let mut state = state::test_state(root.path());
    scene_live(&mut state, "stage");
    let (client, rx) = MediaClient::test_channel();
    state.media = Some(client);
    if let Some(ws) = &mut state.workspace {
        ws.live.phase = LivePhase::Ready;
        ws.live.session_id = Some("sess-1".into());
        ws.live.inflight = Some(1);
    }
    assert!(
        state.handle_background_event(BackgroundEvent::MediaResponse {
            tag: live_seek_tag(&state, 1),
            result: Err(RpcError {
                code: -32020,
                message: "frame capture failed".into(),
                data: None,
            }),
        })
    );
    let ws = state.workspace.as_ref().unwrap();
    assert_eq!(ws.live.phase, LivePhase::Fallback);
    assert!(ws.live.frame.is_none());
    assert!(ws.live.pending_frame.is_none());
    assert!(
        ws.live
            .fallback_reason
            .as_deref()
            .is_some_and(|reason| reason.contains("frame capture failed"))
    );
    assert!(!ws.live_busy());
    let (_tag, method, _params) = next_request(&rx);
    assert_eq!(method, "live.close");

    let mut rt = runtime(state, (1440.0, 900.0), true);
    assert!(has_key(&rt, "stage-live-fallback"));
    assert!(has_key(&rt, "stage-retry-live"));
    assert!(has_key(&rt, "workspace-video"));
    assert!(!has_key(&rt, "live-stage-frame"));
    assert!(has_key(&rt, "timeline-live"));

    // Retrying reopens the live session and shows the loading state.
    rt.click("stage-retry-live");
    pump(&mut rt);
    let (_tag, method, _params) = next_request(&rx);
    assert_eq!(method, "live.open");
    assert_eq!(
        rt.state.workspace.as_ref().unwrap().live.phase,
        LivePhase::Opening
    );
    pump(&mut rt);
    assert!(has_key(&rt, "live-loading-card"));
}

#[test]
fn p8b_live_frame_rate_badge_and_info_banner_explain_slower_playback() {
    assert_eq!(live_fps_estimate(74.0), Some(13));
    assert_eq!(live_fps_estimate(64.0), Some(15));
    assert_eq!(live_fps_estimate(2500.0), Some(1));
    assert_eq!(live_fps_estimate(0.0), None);
    assert_eq!(live_fps_estimate(-4.0), None);

    let root = TempRoot::new("fps-info");
    let mut state = state::test_state(root.path());
    scene_live(&mut state, "stage");
    let mut rt = runtime(state, (1440.0, 900.0), true);
    assert!(has_key(&rt, "live-stage-badge"));
    assert!(has_key(&rt, "live-stage-info"));
    assert_eq!(text_of(&rt, "live-stage-detail"), "2.00 s · ~15/30 fps");
    assert!(!has_key(&rt, "live-stage-info-banner"));

    rt.click("live-stage-info");
    pump(&mut rt);
    assert!(has_key(&rt, "live-stage-info-banner"));
    let info = text_of(&rt, "live-stage-info-text");
    assert!(info.contains("about 15 fps"), "banner copy: {info}");
    assert!(info.contains("30 fps"), "banner copy: {info}");
    assert!(info.contains("Frames hold"), "banner copy: {info}");
    assert!(rt.state.workspace.as_ref().unwrap().live.info_open);

    rt.click("live-stage-info");
    pump(&mut rt);
    assert!(!has_key(&rt, "live-stage-info-banner"));
    assert!(!rt.state.workspace.as_ref().unwrap().live.info_open);

    // Turning live mode off resets the info panel state.
    rt.click("live-stage-info");
    pump(&mut rt);
    assert!(has_key(&rt, "live-stage-info-banner"));
    rt.state.toggle_live_preview();
    pump(&mut rt);
    let ws = rt.state.workspace.as_ref().unwrap();
    assert_eq!(ws.live.phase, LivePhase::Off);
    assert!(!ws.live.info_open);
    assert!(!has_key(&rt, "live-stage-info-banner"));
}

#[test]
fn p8b_live_scenes_render_stage_loading_fallback_and_docked() {
    let root = TempRoot::new("scenes");
    for (variant, size, dark, expected) in [
        ("stage", (1440.0, 900.0), true, "live-stage-frame"),
        ("stage", (1120.0, 720.0), false, "live-stage-badge"),
        ("info", (1440.0, 900.0), true, "live-stage-info-banner"),
        ("info", (1120.0, 720.0), false, "live-stage-info-banner"),
        ("loading", (1440.0, 900.0), true, "live-loading-card"),
        ("fallback", (1440.0, 900.0), true, "stage-live-fallback"),
    ] {
        let mut state = state::test_state(root.path());
        scene_live(&mut state, variant);
        let rt = runtime(state, size, dark);
        assert!(
            has_key(&rt, expected),
            "scene live-{variant} should render {expected}"
        );
        assert!(has_key(&rt, "timeline-live"));
        assert!(has_key(&rt, "workspace-transport"));
    }
    let mut state = state::test_state(root.path());
    scene_live(&mut state, "stage");
    crate::agent_state::attach_demo_dock(&mut state, "empty");
    let rt = runtime(state, (1120.0, 720.0), false);
    assert!(has_key(&rt, "live-stage-frame"));
    assert!(has_key(&rt, "timeline-live"));
    assert!(has_key(&rt, "workspace-transport"));
    assert!(has_key(&rt, "agent-dock") || has_key(&rt, "dock-composer"));
}
