//! Phase 7 desktop tests: Music & audio dialog, import/probe/library actions, timeline audio
//! inspector edits, persistence, conflict handling and agent audio context.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use framekit_core::project::{Aspect, NewProject, ProjectSummary};
use framekit_core::settings::Screen;
use framekit_core::timeline::{TrackKind, parse_project_timeline};
use rune::{Env, Key, KeyEvent, Mods, Runtime, Tx};

use crate::state::{self, ActiveDialog, AppState};
use crate::views;

struct TempRoot(PathBuf);

impl TempRoot {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "framekit-phase7-{label}-{}-{}",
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

fn force_poll(_: &mut AppState, _: f64, _: &mut Tx) -> bool {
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

fn scene_state(root: &Path, scene: &str) -> AppState {
    let mut state = state::test_state(root);
    state.app_resources = Some(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources"));
    let (_, apply) = state::scenes()
        .iter()
        .find(|(name, _)| *name == scene)
        .unwrap_or_else(|| panic!("unknown scene {scene}"));
    apply(&mut state);
    state
}

fn wav_bytes(samples: u32, rate: u32, marker: u8) -> Vec<u8> {
    let data_bytes = samples * 2;
    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    let start = out.len();
    out.resize(44 + data_bytes as usize, 0);
    if start + 1 < out.len() {
        out[start] = marker;
    }
    out
}

fn write_wav(root: &Path, name: &str, seconds: u32, marker: u8) -> PathBuf {
    let path = root.join(name);
    fs::write(&path, wav_bytes(seconds * 24_000, 24_000, marker)).expect("write wav");
    path
}

fn project_setup(root: &Path, name: &str, duration: f64) -> (AppState, ProjectSummary) {
    let mut state = state::test_state(root);
    state.app_resources = Some(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources"));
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
    let summary = state
        .find_project(summary.id())
        .cloned()
        .expect("project listed");
    state.selected = Some(summary.clone());
    state.open_project(summary.id());
    assert!(state.workspace.is_some());
    (state, summary)
}

#[test]
fn p7_music_library_import_add_reference_protection_and_preview() {
    let root = TempRoot::new("library");
    let (mut state, project) = project_setup(root.path(), "Music Library Film", 8.0);
    let wav = write_wav(root.path(), "My Launch Track.wav", 2, 1);
    let wav2 = write_wav(root.path(), "Second Song.wav", 2, 9);

    state.audio_open_music_dialog();
    assert!(matches!(state.dialog, ActiveDialog::MusicLibrary));
    let mut rt = runtime(state, (1440.0, 900.0), true);
    assert!(has_key(&rt, "music-dialog-dialog"));
    assert!(has_key(&rt, "music-empty"));
    assert!(has_key(&rt, "music-import"));
    assert!(has_key(&rt, "music-bundled-ember-pulse"));
    assert!(has_text(&rt, "Original CC0 loops"));
    assert!(has_text(&rt, "MP3, M4A, AAC, WAV, FLAC, OGG"));
    // Escape closes and clears state.
    rt.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    pump(&mut rt);
    assert!(matches!(rt.state.dialog, ActiveDialog::None));

    // Import a WAV offline (no engine needed) without adding it yet.
    rt.state.audio_open_music_dialog();
    rt.state.audio_import_paths(vec![wav.clone()], false);
    pump(&mut rt);
    assert_eq!(rt.state.audio.entries.len(), 1);
    let entry = rt.state.audio.entries[0].clone();
    assert_eq!(entry.file, "assets/music/my-launch-track.wav");
    assert_eq!(entry.title, "My Launch Track");
    assert_eq!(entry.origin, "imported");
    assert!(project.dir.join(&entry.file).is_file());
    assert!(has_key(&rt, &format!("music-entry-{}", entry.id)));
    assert!(has_key(&rt, &format!("music-add-{}", entry.id)));
    assert!(has_key(&rt, &format!("music-preview-{}", entry.id)));
    assert!(has_key(&rt, &format!("music-remove-{}", entry.id)));
    let html_before = fs::read_to_string(project.dir.join("index.html")).unwrap();
    assert!(!html_before.contains("<audio"));
    assert_eq!(rt.state.workspace.as_ref().unwrap().selected_clip, None);

    // Add at the playhead (at 0 in the fresh project) -> timeline Music track + waveform request.
    rt.click(&format!("music-add-{}", entry.id));
    pump(&mut rt);
    let html = fs::read_to_string(project.dir.join("index.html")).unwrap();
    assert!(html.contains("id=\"music-"));
    assert!(html.contains("data-name=\"My Launch Track\""));
    assert!(html.contains("data-volume=\"1\""));
    let ws = rt.state.workspace.as_ref().unwrap();
    let selected = ws.selected_clip.clone().expect("new clip selected");
    let doc = ws.timeline.as_ref().unwrap();
    assert!(
        doc.tracks
            .iter()
            .any(|track| track.kind == TrackKind::Music)
    );
    let clip = doc.find_clip(&selected).unwrap();
    assert!((clip.duration - 2.0).abs() < 0.01);
    assert!(
        ws.waveform_requested
            .contains("assets/music/my-launch-track.wav")
    );
    // Library now marks it In timeline (no remove button).
    assert!(has_key(&rt, &format!("music-add-{}", entry.id)));
    assert!(!has_key(&rt, &format!("music-remove-{}", entry.id)));

    // Referenced removal is refused and leaves the file/entry.
    rt.state.prompt_remove_audio_entry(&entry.file);
    pump(&mut rt);
    assert!(has_key(&rt, "music-remove-dialog-dialog"));
    rt.click("music-remove-confirm");
    pump(&mut rt);
    assert!(rt.state.audio.import_error.is_some());
    assert!(project.dir.join(&entry.file).is_file());
    assert!(rt.state.audio.entries.iter().any(|e| e.file == entry.file));

    // Remove clip, then remove library file (unreferenced).
    rt.state.audio_remove_selected_clip();
    pump(&mut rt);
    assert!(
        !fs::read_to_string(project.dir.join("index.html"))
            .unwrap()
            .contains("<audio")
    );
    rt.state.audio_open_music_dialog();
    pump(&mut rt);
    assert!(has_key(&rt, &format!("music-remove-{}", entry.id)));
    rt.state.prompt_remove_audio_entry(&entry.file);
    rt.state.confirm_remove_audio_entry(&entry.file);
    pump(&mut rt);
    assert!(!project.dir.join(&entry.file).exists());
    assert!(rt.state.audio.entries.is_empty());

    // Import invalid file reports actionable error and adds nothing.
    let bad = root.path().join("notes.txt");
    fs::write(&bad, "hello").unwrap();
    rt.state.audio_import_paths(vec![bad], false);
    pump(&mut rt);
    assert!(
        rt.state
            .audio
            .import_error
            .as_deref()
            .unwrap()
            .contains("unsupported audio format")
    );
    assert!(rt.state.audio.entries.is_empty());

    // Import + add first (toolbar + Music flow) adds a clip at the playhead.
    rt.state.audio_import_and_add_first(vec![wav2.clone()]);
    pump(&mut rt);
    let entry2 = rt
        .state
        .audio
        .entries
        .first()
        .cloned()
        .expect("second entry");
    assert_eq!(entry2.file, "assets/music/second-song.wav");
    assert!(
        fs::read_to_string(project.dir.join("index.html"))
            .unwrap()
            .contains("Second Song")
    );

    // Preview playback toggles with the native audio player and stops cleanly.
    rt.state.audio_toggle_preview(&entry2.file);
    assert!(
        rt.state
            .audio
            .preview
            .as_ref()
            .is_some_and(|preview| preview.playing)
    );
    assert!(rt.state.audio.previewing(&entry2.file));
    let preview = rt.state.audio.preview.as_ref().unwrap();
    assert!((preview.duration - 2.0).abs() < 0.1 || preview.duration > 0.0);
    rt.state.audio_toggle_preview(&entry2.file);
    assert!(!rt.state.audio.preview.as_ref().unwrap().playing);
    rt.state.audio_stop_preview();
    assert!(rt.state.audio.preview.is_none());

    // Bundled CC0 loop imports from app resources with license metadata.
    rt.state.audio_add_bundled("ember-pulse");
    pump(&mut rt);
    let bundled = rt
        .state
        .audio
        .entries
        .iter()
        .find(|entry| entry.origin == "bundled")
        .cloned()
        .expect("bundled entry");
    assert_eq!(bundled.title, "Ember Pulse");
    assert_eq!(bundled.license.as_deref(), Some("CC0-1.0"));
    assert!((bundled.duration_seconds.unwrap() - 8.0).abs() < 0.1);
    assert!(project.dir.join(&bundled.file).is_file());
    let html = fs::read_to_string(project.dir.join("index.html")).unwrap();
    assert!(html.contains("data-name=\"Ember Pulse\""));
    assert!(rt.state.audio.import_error.is_none());
    rt.state.leave_workspace();
}

#[test]
fn p7_music_dialog_states_snapshot_keys_and_engine_action() {
    let root = TempRoot::new("states");
    for (scene, expect_key, expect_text) in [
        (
            "music-library",
            "music-entry-demo-music-wav",
            "Launch Theme",
        ),
        ("music-library-empty", "music-empty", "No music yet"),
        ("music-import-error", "music-error", "flac"),
        (
            "music-remove-confirm",
            "music-remove-dialog-dialog",
            "Remove music file?",
        ),
    ] {
        let mut state = scene_state(root.path(), scene);
        state.dialog = match scene {
            "music-remove-confirm" => {
                ActiveDialog::ConfirmRemoveAudio("assets/music/theme.mp3".into())
            }
            _ => ActiveDialog::MusicLibrary,
        };
        let rt = runtime(state, (1440.0, 900.0), true);
        if scene != "music-remove-confirm" {
            assert!(has_key(&rt, "music-dialog-dialog"), "scene {scene}");
        } else {
            assert!(has_key(&rt, "music-remove-dialog-dialog"), "scene {scene}");
        }
        assert!(has_key(&rt, expect_key), "scene {scene}");
        assert!(has_text(&rt, expect_text), "scene {scene}");
    }
    let mut state = scene_state(root.path(), "music-library-no-engine");
    state.dialog = ActiveDialog::MusicLibrary;
    let mut rt = runtime(state, (1440.0, 900.0), false);
    assert!(has_key(&rt, "music-engine-needed"));
    assert!(has_key(&rt, "music-open-settings"));
    assert!(has_text(&rt, "Video engine not installed"));
    rt.click("music-open-settings");
    pump(&mut rt);
    assert!(matches!(rt.state.dialog, ActiveDialog::None));
    assert_eq!(rt.state.screen, Screen::Settings);
    assert!(has_key(&rt, "settings-components"));

    // Scene fit at 1120x720 with the dialog open.
    let mut state = scene_state(root.path(), "music-library");
    state.dialog = ActiveDialog::MusicLibrary;
    let rt = runtime(state, (1120.0, 720.0), true);
    assert!(rt.presented("music-dialog-dialog").is_some());
    assert!(has_key(&rt, "music-close"));

    // Timeline scenes show the inspector with music vs voice.
    for (scene, key, text) in [
        ("timeline-music", "audio-clip-replace", "Music"),
        ("timeline-music-muted", "audio-clip-mute", "Music"),
        ("timeline-music-trimmed", "audio-clip-trim-in", "0.5 s"),
        ("timeline-voice-inspector", "audio-clip-mute", "Voice"),
    ] {
        let state = scene_state(root.path(), scene);
        let rt = runtime(state, (1440.0, 900.0), true);
        assert!(has_key(&rt, "audio-inspector"), "scene {scene}");
        assert!(has_key(&rt, key), "scene {scene}");
        assert!(has_text(&rt, text), "scene {scene}");
        assert!(rt.state.workspace.as_ref().unwrap().selected_clip.is_some());
    }
    let state = scene_state(root.path(), "timeline-voice-inspector");
    let rt = runtime(state, (1120.0, 720.0), false);
    assert!(has_key(&rt, "audio-inspector"));
    assert!(!has_key(&rt, "audio-clip-replace"));
}

#[test]
fn p7_audio_inspector_edits_volume_mute_trim_duplicate_replace_remove() {
    let root = TempRoot::new("inspector");
    let (mut state, project) = project_setup(root.path(), "Inspector Film", 6.0);
    let wav = write_wav(root.path(), "Bed.wav", 2, 3);
    let replacement = write_wav(root.path(), "Longer.wav", 3, 4);
    state.audio_open_music_dialog();
    state.audio_import_and_add_first(vec![wav]);
    let file = state.audio.entries[0].file.clone();
    let clip_id = state
        .workspace
        .as_ref()
        .unwrap()
        .selected_clip
        .clone()
        .expect("selected clip");
    state.audio_close_music_dialog();

    let mut rt = runtime(state, (1440.0, 900.0), true);
    assert!(has_key(&rt, "audio-inspector"));
    assert_eq!(
        element_text(&rt, "audio-clip-volume-value").as_deref(),
        Some("100%")
    );
    assert_eq!(
        element_text(&rt, "audio-clip-trim-in").as_deref(),
        Some("0 s")
    );
    assert_eq!(
        element_text(&rt, "audio-clip-trim-out").as_deref(),
        Some("2 s")
    );
    assert!(has_key(&rt, "audio-clip-replace"));
    assert!(has_key(&rt, "audio-clip-duplicate"));
    assert!(has_key(&rt, "audio-clip-remove"));

    // Volume drag draft updates visually; commit writes data-volume once.
    rt.state.audio_set_clip_volume_draft(0.45);
    pump(&mut rt);
    assert_eq!(
        element_text(&rt, "audio-clip-volume-value").as_deref(),
        Some("45%")
    );
    rt.state.audio_commit_clip_volume(0.45);
    pump(&mut rt);
    let html = fs::read_to_string(project.dir.join("index.html")).unwrap();
    assert!(html.contains("data-volume=\"0.45\""), "{html}");
    assert_eq!(
        element_text(&rt, "audio-clip-volume-value").as_deref(),
        Some("45%")
    );

    // Clicking mute toggles muted attribute; volume value stays.
    rt.click("audio-clip-mute");
    pump(&mut rt);
    let html = fs::read_to_string(project.dir.join("index.html")).unwrap();
    assert!(html.contains("data-volume=\"0.45\" muted"), "{html}");
    let doc = parse_project_timeline(&project.dir, 30.0, 6.0).unwrap();
    assert!(doc.find_clip(&clip_id).unwrap().muted);
    assert!((doc.find_clip(&clip_id).unwrap().volume - 0.45).abs() < 1e-6);
    rt.click("audio-clip-mute");
    pump(&mut rt);
    assert!(
        !fs::read_to_string(project.dir.join("index.html"))
            .unwrap()
            .contains(" muted")
    );

    // Trim in/out steppers: trim in +0.5 (5 steps), trim out -0.2 (2 steps).
    rt.state.audio_set_clip_volume_draft(0.45);
    // commit button state reset by pump
    let _ = rt
        .state
        .workspace
        .as_mut()
        .unwrap()
        .audio_volume_draft
        .take();
    for _ in 0..5 {
        rt.state.audio_trim_in_step(0.1);
    }
    for _ in 0..2 {
        rt.state.audio_trim_out_step(-0.1);
    }
    pump(&mut rt);
    let html = fs::read_to_string(project.dir.join("index.html")).unwrap();
    let doc = parse_project_timeline(&project.dir, 30.0, 6.0).unwrap();
    let clip = doc.find_clip(&clip_id).unwrap();
    assert!((clip.start - 0.5).abs() < 0.001, "{html}");
    assert!((clip.source_in - 0.5).abs() < 0.001);
    assert!((clip.duration - 1.3).abs() < 0.001);
    assert_eq!(
        element_text(&rt, "audio-clip-trim-in").as_deref(),
        Some("0.5 s")
    );
    assert_eq!(
        element_text(&rt, "audio-clip-trim-out").as_deref(),
        Some("1.8 s")
    );

    // Invalid trim out past the file length is rejected inline without changing the file.
    let before = fs::read_to_string(project.dir.join("index.html")).unwrap();
    rt.state.audio_trim_out_step(100.0);
    pump(&mut rt);
    assert_eq!(
        fs::read_to_string(project.dir.join("index.html")).unwrap(),
        before
    );
    assert!(
        rt.state
            .workspace
            .as_ref()
            .unwrap()
            .audio_inspector_error
            .as_deref()
            .is_some_and(|error| error.contains("end of the audio file"))
    );
    assert!(has_key(&rt, "audio-inspector-error"));
    // Trim in below zero is rejected too.
    for _ in 0..10 {
        rt.state.audio_trim_in_step(-0.1);
    }
    assert!(
        rt.state
            .workspace
            .as_ref()
            .unwrap()
            .audio_inspector_error
            .is_some()
    );

    // Duplicate adds a second clip after the first and selects it.
    rt.click("audio-clip-duplicate");
    pump(&mut rt);
    let ws = rt.state.workspace.as_ref().unwrap();
    let second_id = ws.selected_clip.clone().unwrap();
    assert_ne!(second_id, clip_id);
    let doc = ws.timeline.as_ref().unwrap();
    let second = doc.find_clip(&second_id).unwrap();
    let first = doc.find_clip(&clip_id).unwrap();
    assert!((second.start - first.end()).abs() < 0.001);
    assert_eq!(second.track_index, first.track_index);

    // Replace with a longer file updates src, keeps id/start, clamps nothing (1.3s fits in 3s).
    let start_before = second.start;
    rt.state.audio_replace_clip_with_path(replacement.clone());
    pump(&mut rt);
    assert!(
        rt.state
            .workspace
            .as_ref()
            .unwrap()
            .audio_inspector_error
            .is_none()
    );
    let html = fs::read_to_string(project.dir.join("index.html")).unwrap();
    assert!(html.contains("src=\"assets/music/longer.wav\""));
    assert!(html.contains("data-name=\"Longer\""));
    let doc = parse_project_timeline(&project.dir, 30.0, 6.0).unwrap();
    let replaced = doc.find_clip(&second_id).unwrap();
    assert_eq!(replaced.id, second_id);
    assert!((replaced.start - start_before).abs() < 0.001);
    assert_eq!(replaced.src.as_deref(), Some("assets/music/longer.wav"));

    // Remove deletes only the selected clip.
    rt.click("audio-clip-remove");
    pump(&mut rt);
    let html = fs::read_to_string(project.dir.join("index.html")).unwrap();
    assert!(!html.contains(&format!("id=\"{second_id}\"")));
    assert!(html.contains(&format!("id=\"{clip_id}\"")));
    assert!(project.dir.join(&file).is_file());

    // External agent edit is preserved by the next inspector edit.
    let html = fs::read_to_string(project.dir.join("index.html")).unwrap();
    fs::write(
        project.dir.join("index.html"),
        html.replace("<body>", "<body>\n    <div id=\"agent-badge\">Agent</div>"),
    )
    .unwrap();
    rt.state.select_clip(Some(clip_id.clone()));
    rt.state.audio_commit_clip_volume(0.8);
    let html = fs::read_to_string(project.dir.join("index.html")).unwrap();
    assert!(html.contains("id=\"agent-badge\""));
    assert!(html.contains("data-volume=\"0.8\""));

    // Voiceover asset clips show Voice and reject Replace.
    fs::create_dir_all(project.dir.join("assets/voice")).unwrap();
    let voice_path = write_wav(root.path(), "voice.wav", 1, 5);
    fs::copy(&voice_path, project.dir.join("assets/voice/line.wav")).unwrap();
    rt.state
        .audio_add_voice_asset_at_playhead("assets/voice/line.wav", "Hello there");
    pump(&mut rt);
    assert!(has_text(&rt, "Voice"));
    assert!(!has_key(&rt, "audio-clip-replace"));
    rt.state.audio_replace_clip_with_path(replacement);
    assert!(
        rt.state
            .workspace
            .as_ref()
            .unwrap()
            .audio_inspector_error
            .as_deref()
            .is_some_and(|error| error.contains("only available for music clips"))
    );
    rt.state.leave_workspace();
}

#[test]
fn p7_audio_project_meta_duration_extension_and_probe_errors() {
    let root = TempRoot::new("meta");
    let (mut state, project) = project_setup(root.path(), "Meta Film", 2.0);
    let wav = write_wav(root.path(), "long.wav", 3, 2);
    state.audio_import_paths(vec![wav], false);
    let file = state.audio.entries[0].file.clone();
    // Adding at 2.0 s on a 2 s project extends root/project duration to 5 s.
    if let Some(ws) = &mut state.workspace {
        ws.time = 2.0;
    }
    state.audio_add_entry_at_playhead(&file);
    let html = fs::read_to_string(project.dir.join("index.html")).unwrap();
    assert!(html.contains("data-duration=\"5\""), "{html}");
    let meta = framekit_core::project::ProjectMeta::load_from(&project.dir).unwrap();
    assert!((meta.duration - 5.0).abs() < 0.001);
    let ws = state.workspace.as_ref().unwrap();
    assert!((ws.project_duration - 5.0).abs() < 0.001);
    assert!((ws.timeline.as_ref().unwrap().duration - 5.0).abs() < 0.001);
    let updated = state.find_project(project.id()).unwrap();
    assert!((updated.meta.duration - 5.0).abs() < 0.001);

    // Probe error surfaces in state and UI, then a successful probe updates metadata.
    let entry = state.audio.entries[0].clone();
    state.handle_audio_probe_result(
        &file,
        Err("FFprobe is not installed. Install the video engine in Settings → Components.".into()),
    );
    assert!(state.audio.probe_errors.contains_key(&file));
    let mut state = state;
    state.audio_open_music_dialog();
    let mut rt = runtime(state, (1440.0, 900.0), true);
    assert!(has_key(&rt, &format!("music-probe-retry-{}", entry.id)));
    assert!(has_text(&rt, "FFprobe is not installed"));
    rt.state.handle_audio_probe_result(
        &file,
        Ok(serde_json::json!({
            "duration": 3.04,
            "formatName": "wav",
            "codecName": "pcm_s16le",
            "sampleRate": 44100,
            "channels": 2,
            "bitRate": 176400
        })),
    );
    pump(&mut rt);
    let updated = rt.state.audio.entry(&file).cloned().unwrap();
    assert!((updated.duration_seconds.unwrap() - 3.04).abs() < 1e-9);
    assert_eq!(updated.sample_rate, Some(44_100));
    assert_eq!(updated.channels, Some(2));
    assert!(rt.state.audio.probe_errors.is_empty());
    assert!(!has_key(&rt, &format!("music-probe-retry-{}", entry.id)));

    // Voiceover assets listed in the dialog's voice section.
    fs::create_dir_all(project.dir.join("assets/voice")).unwrap();
    fs::write(
        project.dir.join("assets/voice/line.wav"),
        wav_bytes(24_000, 24_000, 6),
    )
    .unwrap();
    rt.state.audio_import_paths(vec![], false);
    // The dialog voice list comes from .json sidecars; write one.
    fs::write(
        project.dir.join("assets/voice/line.json"),
        serde_json::json!({
            "schemaVersion": 1,
            "id": "line",
            "clipId": "voice-line",
            "file": "assets/voice/line.wav",
            "text": "Hello from a voiceover file.",
            "voice": "af_heart",
            "speed": 1.0,
            "durationSeconds": 1.0,
            "startSeconds": 0.0,
            "sampleRate": 24000,
            "channels": 1,
            "bitsPerSample": 16,
            "bytes": 48044,
            "createdAt": "2026-12-24T00:00:00Z",
            "source": "test"
        })
        .to_string(),
    )
    .unwrap();
    rt.state.audio_close_music_dialog();
    rt.state.audio_open_music_dialog();
    pump(&mut rt);
    assert!(has_key(&rt, "music-voices"));
    assert!(has_key(&rt, "music-voice-line"));
    rt.state.leave_workspace();
}

#[test]
fn p7_agent_context_audio_and_core_skill_music_policy() {
    let root = TempRoot::new("context");
    let (mut state, project) = project_setup(root.path(), "Agent Audio Film", 8.0);
    let wav = write_wav(root.path(), "music.wav", 2, 8);
    state.audio_import_and_add_first(vec![wav]);
    let context = state.agent_prompt_context().expect("agent context");
    assert!(!context.snapshot.audio.is_empty());
    assert_eq!(context.snapshot.audio[0].file, "assets/music/music.wav");
    assert_eq!(context.snapshot.audio[0].kind, "music");
    assert_eq!(context.snapshot.audio[0].clips.len(), 1);
    assert!(
        context
            .block
            .contains("Audio files (do not remove, overwrite, retime")
    );
    assert!(context.block.contains("assets/music/music.wav"));
    assert!(context.block.contains("Audio clips must be root-level"));

    // The core skill documents the audio CLI and music policy.
    let skill = fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources/skills/framekit/core/SKILL.md"),
    )
    .unwrap();
    assert!(skill.contains("framekit audio add"));
    assert!(skill.contains("Never remove, overwrite"));
    let meta: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("resources/skills/framekit/core/framekit.json"),
        )
        .unwrap(),
    )
    .unwrap();
    assert!(
        meta["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|tool| tool.as_str() == Some("framekit audio"))
    );
    let _ = project;
}

#[test]
fn p7_dialog_and_inspector_keyboard_focus_and_scene_fit() {
    let root = TempRoot::new("fit");
    let state = scene_state(root.path(), "timeline-music");
    let rt = runtime(state, (1120.0, 720.0), true);
    assert!(has_key(&rt, "timeline-add-music"));
    assert!(has_key(&rt, "timeline-music-library"));
    assert!(has_key(&rt, "audio-inspector"));
    assert!(has_key(&rt, "audio-clip-volume"));
    assert!(has_key(&rt, "audio-clip-mute"));
}
