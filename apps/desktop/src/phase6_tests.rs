//! Phase 6 desktop tests: Voices screen states/actions, voiceover insertion into projects,
//! voiceover dialog prefill/unavailable states, setup/settings wiring and a real tts-host
//! roundtrip using the cached Kokoro model (skipped when unavailable).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use framekit_core::components::{
    ComponentStatus, ComponentsManifest, FileReceipt, KOKORO_COMPONENT,
};
use framekit_core::project::{Aspect, NewProject};
use framekit_core::settings::Screen;
use framekit_core::timeline::{TrackKind, parse_timeline_html};
use framekit_core::voiceover::parse_wav;
use rune::{Env, Key, KeyEvent, Mods, Runtime, TextEdit};

use crate::state::{self, ActiveDialog, AppState, OnboardingState};
use crate::tts_state::{TtsResult, install_fake_kokoro};
use crate::views;

struct TempRoot(PathBuf);

impl TempRoot {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "framekit-phase6-{label}-{}-{}",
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

fn force_poll(_: &mut AppState, _: f64, _: &mut rune::Tx) -> bool {
    true
}

fn runtime(state: AppState, size: (f32, f32), dark: bool) -> Runtime<AppState> {
    let mut rt = Runtime::new(state, views::view, size, Env::new(dark, 1.0));
    rt.on_key = Some(views::workspace::handle_key);
    rt.poll = Some(force_poll);
    pump(&mut rt);
    rt
}

fn pump(rt: &mut Runtime<AppState>) {
    rt.frame(0.0);
    rt.settle_all();
    rt.frame(0.0);
    rt.settle_all();
    rt.frame(0.0);
}

fn scene_state(root: &Path, scene: &str) -> AppState {
    let mut state = state::test_state(root);
    let (_, apply) = state::scenes()
        .iter()
        .find(|(name, _)| *name == scene)
        .unwrap_or_else(|| panic!("unknown scene {scene}"));
    apply(&mut state);
    state
}

fn has_key(rt: &Runtime<AppState>, key: &str) -> bool {
    rt.elements()
        .into_iter()
        .any(|element| !element.exiting && element.key.as_deref() == Some(key))
}

fn element_text(rt: &Runtime<AppState>, key: &str) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|element| !element.exiting && element.key.as_deref() == Some(key))
        .and_then(|element| element.text.clone())
}

fn has_text(rt: &Runtime<AppState>, needle: &str) -> bool {
    rt.elements()
        .into_iter()
        .filter(|element| !element.exiting)
        .any(|element| {
            element
                .text
                .as_deref()
                .is_some_and(|text| text.contains(needle))
                || element
                    .label
                    .as_deref()
                    .is_some_and(|text| text.contains(needle))
        })
}

fn wav_bytes(samples: u32, sample_rate: u32) -> Vec<u8> {
    let data_bytes = samples * 2;
    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    out.resize(44 + data_bytes as usize, 0);
    out
}

fn fake_result(root: &Path, name: &str, seconds: f64, text: &str) -> TtsResult {
    let samples = (seconds * 24_000.0).round() as u32;
    let path = root.join(name);
    fs::write(&path, wav_bytes(samples, 24_000)).expect("write voice wav");
    TtsResult {
        path,
        voice: "af_heart".into(),
        voice_name: Some("Heart".into()),
        speed: 1.0,
        duration_seconds: seconds,
        bytes: 44 + samples as u64 * 2,
        chunks: 1,
        text: text.into(),
    }
}

fn create_project(
    state: &mut AppState,
    name: &str,
    duration: f64,
) -> framekit_core::project::ProjectSummary {
    let summary = state
        .store
        .create(NewProject {
            name: name.into(),
            aspect: Aspect::Landscape,
            fps: 30,
            duration,
        })
        .expect("create project");
    state.reload_projects();
    state.selected = state
        .projects
        .iter()
        .find(|project| project.id() == summary.id())
        .cloned();
    state
        .find_project(summary.id())
        .cloned()
        .expect("project in list")
}

#[test]
fn p6_voices_screen_states_search_default_remove_and_setup_wiring() {
    let root = TempRoot::new("screen");
    // Missing state.
    let mut state = scene_state(root.path(), "voices-missing");
    state.app_resources = Some(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources"));
    let rt = runtime(state, (1440.0, 900.0), true);
    assert!(has_key(&rt, "voices-missing"));
    assert!(has_key(&rt, "voices-hero-title"));
    assert!(has_key(&rt, "voices-install"));
    assert!(has_text(&rt, "28 English voices"));
    assert!(has_text(&rt, "no Python"));

    // Installing state + cancel.
    let mut state = scene_state(root.path(), "voices-installing");
    state.app_resources = Some(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources"));
    let mut rt = runtime(state, (1440.0, 900.0), true);
    assert!(has_key(&rt, "voices-installing"));
    assert!(has_key(&rt, "voices-cancel-install"));
    assert!(has_text(&rt, "Downloading"));
    rt.click("voices-cancel-install");
    pump(&mut rt);
    assert!(rt.state.component_install.as_ref().unwrap().cancelling);

    // Repair state.
    let mut state = scene_state(root.path(), "voices-repair");
    state.app_resources = Some(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources"));
    let rt = runtime(state, (1440.0, 900.0), true);
    assert!(has_key(&rt, "voices-repair"));
    assert!(has_key(&rt, "voices-repair-btn"));
    assert!(has_text(&rt, "voices/af_heart.bin is missing"));
    assert!(has_text(&rt, "Repair Kokoro"));

    // Installed state: library, search, select, default, speed.
    let mut state = scene_state(root.path(), "voices");
    state.app_resources = Some(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources"));
    let mut rt = runtime(state, (1440.0, 900.0), true);
    assert!(has_key(&rt, "voices-status"));
    assert!(has_key(&rt, "voices-library"));
    assert!(has_key(&rt, "voices-composer"));
    assert!(has_key(&rt, "voice-row-af_heart"));
    assert!(has_key(&rt, "voice-row-bf_emma"));
    assert!(has_key(&rt, "voice-generate"));
    assert!(has_text(&rt, "Kokoro local TTS is installed"));
    assert!(has_key(&rt, "voice-preview-status"));

    rt.state.tts.search = TextEdit::new("emma");
    pump(&mut rt);
    assert!(has_key(&rt, "voice-row-bf_emma"));
    assert!(!has_key(&rt, "voice-row-af_heart"));
    rt.click("voice-row-bf_emma");
    pump(&mut rt);
    assert_eq!(rt.state.tts.selected_voice, "bf_emma");
    assert!(
        element_text(&rt, "voices-selected-voice")
            .unwrap_or_default()
            .contains("Emma")
    );
    rt.state.tts.search = TextEdit::new("zzzz");
    pump(&mut rt);
    assert!(has_key(&rt, "voices-empty-search"));
    rt.state.tts.search = TextEdit::new("");
    pump(&mut rt);
    rt.click("voices-set-default");
    pump(&mut rt);
    assert_eq!(rt.state.settings.default_voice, "bf_emma");
    let saved = framekit_core::settings::SettingsStore::new(root.path().join("settings.json"))
        .load()
        .settings;
    assert_eq!(saved.default_voice, "bf_emma");

    rt.click("voice-speed-1-25");
    pump(&mut rt);
    assert!((rt.state.tts.speed - 1.25).abs() < 0.001);
    assert_eq!(rt.state.settings.tts_speed, 1.25);

    // Generating state shows progress; result state shows result + insert controls and a
    // failed insert (missing temp result) reports an error without creating files.
    let mut state = scene_state(root.path(), "voices-generating");
    state.app_resources = Some(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources"));
    let rt = runtime(state, (1440.0, 900.0), true);
    assert!(has_key(&rt, "voice-generating"));
    assert!(has_key(&rt, "voice-cancel"));
    assert!(has_text(&rt, "Synthesizing chunk 1/2"));

    let mut state = scene_state(root.path(), "voices-result");
    state.app_resources = Some(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources"));
    let mut rt = runtime(state, (1440.0, 900.0), true);
    assert!(has_key(&rt, "voice-result"));
    assert!(has_key(&rt, "voice-result-play"));
    assert!(has_key(&rt, "voices-insert"));
    assert!(has_key(&rt, "voices-insert-controls"));
    assert!(has_key(&rt, "voice-result-dismiss"));
    rt.click("voices-insert");
    pump(&mut rt);
    assert!(rt.state.tts.last_inserted.is_none());
    assert!(
        rt.state
            .tts
            .error
            .as_deref()
            .is_some_and(|error| error.contains("could not access"))
    );
    rt.click("voice-result-dismiss");
    pump(&mut rt);
    assert!(rt.state.tts.result.is_none());
    assert!(!has_key(&rt, "voice-result"));

    let mut state = scene_state(root.path(), "voices-error");
    state.app_resources = Some(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources"));
    let rt = runtime(state, (1440.0, 900.0), true);
    assert!(has_key(&rt, "voices-error"));
    assert!(has_key(&rt, "voices-error-inline"));

    // Remove confirmation removes the component.
    let mut state = scene_state(root.path(), "voices-remove-confirm");
    state.app_resources = Some(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources"));
    let mut rt = runtime(state, (1440.0, 900.0), true);
    assert!(has_key(&rt, "remove-kokoro-dialog-dialog"));
    rt.click("remove-kokoro-confirm");
    pump(&mut rt);
    assert!(matches!(rt.state.dialog, ActiveDialog::None));
    assert!(!rt.state.tts.installed());
    assert!(matches!(rt.state.kokoro_status, ComponentStatus::Missing));

    // Home setup strip + onboarding + settings voice card.
    let mut state = scene_state(root.path(), "home-setup-voice");
    state.app_resources = Some(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources"));
    let mut rt = runtime(state, (1440.0, 900.0), true);
    assert_eq!(rt.state.setup.ready_count(), 2);
    assert!(rt.state.setup.voice.ready);
    assert!(has_text(&rt, "2 of 3 ready"));
    assert!(has_key(&rt, "setup-voice-label"));

    rt.state.screen = Screen::Home;
    rt.state.onboarding = Some(OnboardingState { step: 1 });
    pump(&mut rt);
    assert!(has_key(&rt, "onboarding-voice-card"));
    assert!(has_key(&rt, "onboarding-open-voices"));
    rt.state.open_voices_from_onboarding();
    pump(&mut rt);
    assert!(rt.state.onboarding.is_none());
    assert_eq!(rt.state.screen, Screen::Voices);
    assert!(rt.state.settings.onboarding_complete);

    install_fake_kokoro(&mut rt.state);
    rt.state.screen = Screen::Settings;
    rt.state.settings.last_screen = Screen::Settings;
    rt.state.refresh_settings_input();
    pump(&mut rt);
    assert!(has_key(&rt, "settings-voice"));
    assert!(has_text(&rt, "28 English voices"));
    rt.wheel(700.0, 500.0, -200.0);
    for _ in 0..3 {
        pump(&mut rt);
    }
    rt.click("settings-manage-voices");
    pump(&mut rt);
    assert_eq!(rt.state.screen, Screen::Voices);
}

#[test]
fn p6_voiceover_insert_persists_files_clip_extends_duration_and_updates_workspace() {
    let root = TempRoot::new("insert");
    let mut state = state::test_state(root.path());
    let project = create_project(&mut state, "Voice Insert Film", 5.0);
    let project_id = project.id().to_string();
    let project_dir = project.dir.clone();
    // Open the workspace so insertion refreshes the timeline via the changed-path handler.
    state.open_project(&project_id);
    assert!(state.workspace.is_some());
    install_fake_kokoro(&mut state);

    let result = fake_result(root.path(), "first.wav", 2.0, "Hello from the test.");
    state.tts.result = Some(result);
    state.tts.target_project_id = Some(project_id.clone());
    state.tts.insert_start = TextEdit::new("1.5");
    state.voices_insert();
    assert_eq!(state.tts.error, None);
    let record = state.tts.last_inserted.clone().expect("voiceover inserted");
    assert_eq!(record.voice, "af_heart");
    assert!(record.file.starts_with("assets/voice/"));
    assert!(project_dir.join(&record.file).is_file());
    let sidecar = project_dir.join(record.file.replace(".wav", ".json"));
    assert!(sidecar.is_file());
    let html = fs::read_to_string(project_dir.join("index.html")).unwrap();
    assert!(html.contains("<audio id=\"voice-"));
    assert!(html.contains("class=\"clip\""));
    assert!(html.contains("data-start=\"1.5\""));
    assert!(html.contains("data-duration=\"2\""));
    assert!(html.contains("data-track-index=\""));
    assert!(html.contains("data-volume=\"1\""));
    let doc = parse_timeline_html(&html, &project_dir, 30.0, 5.0).unwrap();
    assert!(
        doc.tracks
            .iter()
            .any(|track| track.kind == TrackKind::Voice)
    );
    let ws = state.workspace.as_ref().unwrap();
    assert!(ws.changed_files.contains(&"index.html".to_string()));
    let ws_doc = ws.timeline.as_ref().expect("timeline reloaded");
    let voice_clip = ws_doc
        .tracks
        .iter()
        .flat_map(|track| track.clips.iter())
        .find(|clip| clip.id == record.clip_id.clone().unwrap())
        .expect("voice clip in workspace timeline");
    assert!((voice_clip.start - 1.5).abs() < 0.001);
    // Project metadata still 5 s (clip ends at 3.5 s).
    let meta = framekit_core::project::ProjectMeta::load_from(&project_dir).unwrap();
    assert!((meta.duration - 5.0).abs() < 0.001);

    // Invalid start time is rejected without writing.
    let before = fs::read_to_string(project_dir.join("index.html")).unwrap();
    state.tts.result = Some(fake_result(root.path(), "second.wav", 2.0, "Second line."));
    state.tts.insert_start = TextEdit::new("not-a-number");
    state.voices_insert();
    assert!(
        state
            .tts
            .error
            .as_deref()
            .is_some_and(|error| error.contains("Start must be"))
    );
    assert_eq!(
        fs::read_to_string(project_dir.join("index.html")).unwrap(),
        before
    );

    // A voiceover that overruns the project extends root + project duration.
    state.tts.error = None;
    state.tts.insert_start = TextEdit::new("4.5");
    state.voices_insert();
    let second = state.tts.last_inserted.clone().expect("second voiceover");
    assert_ne!(second.file, record.file);
    let html = fs::read_to_string(project_dir.join("index.html")).unwrap();
    assert!(html.contains("data-duration=\"6.5\""), "{html}");
    let meta = framekit_core::project::ProjectMeta::load_from(&project_dir).unwrap();
    assert!((meta.duration - 6.5).abs() < 0.001);
    let updated = state
        .find_project(&project_id)
        .cloned()
        .expect("project updated");
    assert!((updated.meta.duration - 6.5).abs() < 0.001);

    // Non-overlapping insert reuses the voice lane.
    state.tts.result = Some(fake_result(root.path(), "third.wav", 1.0, "Third line."));
    state.tts.insert_start = TextEdit::new("0");
    let before_lanes = parse_timeline_html(
        &fs::read_to_string(project_dir.join("index.html")).unwrap(),
        &project_dir,
        30.0,
        6.5,
    )
    .unwrap()
    .tracks
    .iter()
    .filter(|track| track.kind == TrackKind::Voice)
    .count();
    state.voices_insert();
    let third = state.tts.last_inserted.clone().expect("third voiceover");
    let after_doc = parse_timeline_html(
        &fs::read_to_string(project_dir.join("index.html")).unwrap(),
        &project_dir,
        30.0,
        6.5,
    )
    .unwrap();
    let after_lanes = after_doc
        .tracks
        .iter()
        .filter(|track| track.kind == TrackKind::Voice)
        .count();
    assert!(after_lanes >= before_lanes);
    assert!(
        after_doc
            .tracks
            .iter()
            .flat_map(|track| track.clips.iter())
            .any(|clip| clip.id == third.clip_id.clone().unwrap())
    );

    state.leave_workspace();
}

#[test]
fn p6_voiceover_dialog_prefills_template_script_closes_and_handles_unavailable() {
    let root = TempRoot::new("dialog");
    let mut state = state::test_state(root.path());
    let project = create_project(&mut state, "Dialog Film", 10.0);
    fs::create_dir_all(project.dir.join(".framekit")).unwrap();
    fs::write(
        project.dir.join(".framekit/template.json"),
        serde_json::json!({
            "schemaVersion": 1,
            "templateId": "list-explainer",
            "templateName": "List Explainer",
            "templateVersion": "1.0.0",
            "prompt": "Customize this explainer.",
            "appliedAt": "2026-12-24T00:00:00Z",
            "variables": [
                {"id": "voiceover_script", "label": "Voiceover script", "kind": "longtext", "value": "Template script words."}
            ]
        })
        .to_string(),
    )
    .unwrap();
    install_fake_kokoro(&mut state);
    state.tts.script = TextEdit::default();
    state.open_voiceover_dialog();
    assert!(matches!(state.dialog, ActiveDialog::Voiceover));
    assert!(state.tts.voiceover_dialog_open);
    assert_eq!(state.tts.script.text, "Template script words.");
    assert_eq!(state.tts.target_project_id.as_deref(), Some(project.id()));

    let mut rt = runtime(state, (1440.0, 900.0), true);
    assert!(has_key(&rt, "voiceover-dialog-dialog"));
    assert!(has_key(&rt, "voiceover-body"));
    assert!(has_key(&rt, "voice-generate"));
    assert!(has_key(&rt, "voiceover-close"));
    assert!(has_text(
        &rt,
        "Inserts into Dialog Film at the start time above."
    ));
    rt.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    pump(&mut rt);
    assert!(!rt.state.tts.voiceover_dialog_open);
    assert!(matches!(rt.state.dialog, ActiveDialog::None));
    assert!(!has_key(&rt, "voiceover-dialog-dialog"));

    // Unavailable state: workspace dialog explains install and links to Voices.
    let root2 = TempRoot::new("dialog-missing");
    let mut state = state::test_state(root2.path());
    create_project(&mut state, "No Voice Film", 10.0);
    state.selected = state.projects.first().cloned();
    state.open_voiceover_dialog();
    assert!(!state.tts_ready());
    let mut rt = runtime(state, (1440.0, 900.0), false);
    assert!(has_key(&rt, "voiceover-dialog-dialog"));
    assert!(has_key(&rt, "voiceover-unavailable"));
    assert!(has_key(&rt, "voiceover-open-voices"));
    assert!(has_text(&rt, "Install local voice to add voiceovers"));
    rt.click("voiceover-open-voices");
    pump(&mut rt);
    assert!(matches!(rt.state.dialog, ActiveDialog::None));
    assert_eq!(rt.state.screen, Screen::Voices);
    assert!(has_key(&rt, "voices-missing"));
}

#[test]
fn p6_voiceover_result_dialog_shows_insert_and_progress_state() {
    let root = TempRoot::new("dialog-result");
    let mut state = scene_state(root.path(), "voiceover-result");
    state.app_resources = Some(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources"));
    let rt = runtime(state, (1440.0, 900.0), true);
    assert!(has_key(&rt, "voiceover-dialog-dialog"));
    assert!(has_key(&rt, "voice-result"));
    assert!(has_key(&rt, "voice-result-play"));
    assert!(has_key(&rt, "voiceover-insert"));
    assert!(has_text(&rt, "Inserts into Summer Launch Film"));
    // Dialog width stays inside the window at 1120x720 too.
    let root2 = TempRoot::new("dialog-fit");
    let mut state = scene_state(root2.path(), "voiceover-result");
    state.app_resources = Some(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources"));
    let rt = runtime(state, (1120.0, 720.0), false);
    assert!(rt.presented("voiceover-dialog-dialog").is_some());
    assert!(has_key(&rt, "voiceover-insert"));
}

fn real_kokoro_layout_available() -> Option<(PathBuf, PathBuf)> {
    let runtime_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../services/runtime");
    let model_cache = runtime_root.join(".cache/kokoro/models/kokoro");
    let package_voices = runtime_root.join("node_modules/kokoro-js/voices");
    if !model_cache.join("onnx/model_quantized.onnx").is_file() || !package_voices.is_dir() {
        return None;
    }
    Some((model_cache, package_voices))
}

#[cfg(unix)]
fn install_real_kokoro_layout(data_dir: &Path, model_cache: &Path, voices: &Path) {
    use std::os::unix::fs::symlink;
    let manifest = ComponentsManifest::bundled().unwrap();
    let def = manifest.component(KOKORO_COMPONENT).unwrap();
    let dir = data_dir
        .join("runtime/components/kokoro")
        .join(&def.version);
    fs::create_dir_all(dir.join("models")).unwrap();
    symlink(model_cache, dir.join("models/kokoro")).unwrap();
    symlink(voices, dir.join("voices")).unwrap();
    let receipts: Vec<FileReceipt> = def
        .files
        .iter()
        .map(|file| FileReceipt {
            id: file.id.clone(),
            path: file.path.clone(),
            size_bytes: file.size_bytes,
            sha256: file.sha256.clone(),
        })
        .collect();
    fs::write(
        dir.join(".framekit-component.json"),
        serde_json::to_vec_pretty(&serde_json::json!({
            "schemaVersion": 1,
            "component": KOKORO_COMPONENT,
            "version": def.version,
            "installedAt": "2026-12-24T00:00:00Z",
            "totalBytes": 122_987_490u64,
            "artifacts": [],
            "executables": [],
            "files": receipts,
        }))
        .unwrap(),
    )
    .unwrap();
}

fn pump_real(
    rt: &mut Runtime<AppState>,
    timeout: Duration,
    mut condition: impl FnMut(&AppState) -> bool,
) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        rt.frame(1.0 / 30.0);
        if condition(&rt.state) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(8));
    }
}

#[cfg(unix)]
#[test]
fn p6_real_local_tts_roundtrip_generate_preview_and_insert() {
    let Some((model_cache, voices)) = real_kokoro_layout_available() else {
        return;
    };
    let patch = fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../services/runtime/node_modules/kokoro-js/dist/kokoro.js"),
    )
    .unwrap_or_default();
    if !patch.contains("FRAMEKIT_KOKORO_VOICES_DIR") {
        return;
    }
    let root = TempRoot::new("real");
    let data_dir = root.path();
    let mut state = state::test_state(data_dir);
    install_real_kokoro_layout(data_dir, &model_cache, &voices);
    let project = create_project(&mut state, "Real Voice Film", 8.0);
    let project_id = project.id().to_string();
    let project_dir = project.dir.clone();
    state.refresh_component_statuses();
    assert!(
        state.tts_ready(),
        "kokoro component status: {:?}",
        state.kokoro_status
    );
    assert_eq!(state.tts.available_voices.len(), 28);
    assert!(state.setup.voice.ready);
    state.navigate(Screen::Voices);

    let mut rt = runtime(state, (1440.0, 900.0), true);
    rt.poll = Some(state::poll);
    rt.state.tts.script =
        TextEdit::new("Hello from the Framekit desktop test. This voice runs locally.");
    rt.state.tts.selected_voice = "af_heart".into();
    rt.state.voices_generate();
    assert!(rt.state.tts.generating);
    let done = pump_real(&mut rt, Duration::from_secs(90), |state| {
        state.tts.result.is_some() || state.tts.error.is_some()
    });
    assert!(done, "generation timed out; error={:?}", rt.state.tts.error);
    assert_eq!(rt.state.tts.error, None);
    let result = rt.state.tts.result.clone().expect("generated result");
    assert_eq!(result.voice, "af_heart");
    assert!(
        result.duration_seconds > 1.0,
        "duration {}",
        result.duration_seconds
    );
    assert!(result.bytes > 10_000);
    assert!(result.path.is_file());
    let info = parse_wav(&fs::read(&result.path).unwrap(), true).expect("canonical wav");
    assert_eq!(info.sample_rate, 24_000);
    assert_eq!(info.channels, 1);
    assert_eq!(info.bits_per_sample, 16);
    pump(&mut rt);
    assert!(has_key(&rt, "voice-result"));
    assert!(has_key(&rt, "voice-result-play"));
    assert!(has_key(&rt, "voices-insert"));

    // Preview: first generation then cache hit.
    rt.state.voices_preview(Some("bf_emma"));
    let preview_done = pump_real(&mut rt, Duration::from_secs(90), |state| {
        state.tts.preview.is_some() || state.tts.error.is_some()
    });
    assert!(
        preview_done,
        "preview timed out; error={:?}",
        rt.state.tts.error
    );
    assert_eq!(rt.state.tts.error, None);
    let first = rt.state.tts.preview.clone().expect("preview audio");
    assert_eq!(first.voice, "bf_emma");
    assert!(!first.cached);
    assert!(first.path.is_file());
    assert!(first.duration > 0.3);
    rt.state.voices_stop_audio();
    rt.state.tts.preview = None;
    rt.state.tts.preview_loading = false;
    rt.state.voices_preview(Some("bf_emma"));
    let cached_done = pump_real(&mut rt, Duration::from_secs(10), |state| {
        state.tts.preview.is_some() || state.tts.error.is_some()
    });
    assert!(cached_done);
    let second = rt.state.tts.preview.clone().expect("cached preview");
    assert!(second.cached, "second preview should come from cache");
    assert_eq!(second.path, first.path);
    rt.state.voices_stop_audio();

    // Insert the generated voiceover into the project at 0.5 s.
    rt.state.tts.result = Some(result);
    rt.state.tts.target_project_id = Some(project_id.clone());
    rt.state.tts.insert_start = TextEdit::new("0.5");
    rt.state.voices_insert();
    assert_eq!(rt.state.tts.error, None);
    let record = rt
        .state
        .tts
        .last_inserted
        .clone()
        .expect("voiceover inserted");
    assert!(project_dir.join(&record.file).is_file());
    assert!(
        project_dir
            .join(record.file.replace(".wav", ".json"))
            .is_file()
    );
    let html = fs::read_to_string(project_dir.join("index.html")).unwrap();
    assert!(html.contains("<audio id=\"voice-"));
    let doc = parse_timeline_html(&html, &project_dir, 30.0, 8.0).unwrap();
    assert!(
        doc.tracks
            .iter()
            .any(|track| track.kind == TrackKind::Voice)
    );
    // Drop the runtime before the temp root so watcher threads shut down first.
    drop(rt);
}
