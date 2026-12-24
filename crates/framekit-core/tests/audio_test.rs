//! Phase 7 core tests: music import/library, shared HTML audio clip editing, transactional
//! project edits, conflict handling and agent audio context.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use framekit_core::agent_context::{build_agent_context, diff_context};
use framekit_core::audio::{
    AddAudioClipDraft, AudioProbeInfo, ImportMusicOptions, add_audio_clip_to_project,
    commit_if_unchanged, duplicate_project_audio_clip, import_music_file, load_audio_library,
    remove_music_file, remove_project_audio_clip, replace_music_clip_source, set_audio_entry_probe,
    update_project_audio_clip,
};
use framekit_core::audio_clip::{
    AudioClipChanges, AudioClipSpec, AudioLaneKind, choose_audio_track_index,
    duplicate_audio_clip_element, find_audio_clip, insert_audio_clip, remove_audio_clip_element,
    update_audio_clip_element,
};
use framekit_core::project::{Aspect, NewProject, ProjectMeta};
use framekit_core::store::ProjectStore;
use framekit_core::timeline::{ClipKind, TrackKind, parse_timeline_html};

fn temp_root(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "framekit-audio-{label}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn make_project(root: &Path, name: &str, duration: f64) -> framekit_core::project::ProjectSummary {
    let store = ProjectStore::new(root.join("data"), root.join("projects"));
    store.ensure_dirs().unwrap();
    store
        .create(NewProject {
            name: name.into(),
            aspect: Aspect::Landscape,
            fps: 30,
            duration,
        })
        .unwrap()
}

fn wav_bytes(samples: u32, rate: u32) -> Vec<u8> {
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
    out.resize(44 + data_bytes as usize, 0);
    out
}

fn write_fixture(root: &Path, name: &str, seconds: u32, rate: u32) -> PathBuf {
    let path = root.join(name);
    fs::write(&path, wav_bytes(seconds * rate, rate)).unwrap();
    path
}

fn run_lint(project_dir: &Path) -> Option<String> {
    let cli = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../services/runtime/node_modules/hyperframes/bin/hyperframes.mjs");
    if !cli.is_file() {
        return None;
    }
    let output = std::process::Command::new("node")
        .arg(&cli)
        .arg("lint")
        .arg(project_dir)
        .arg("--json")
        .current_dir(project_dir)
        .env("HYPERFRAMES_NO_UPDATE_CHECK", "1")
        .env("HYPERFRAMES_NO_TELEMETRY", "1")
        .env("HYPERFRAMES_NO_AUTO_INSTALL", "1")
        .output()
        .ok()?;
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    Some(format!("{} {}", stdout, stderr))
}

#[test]
fn audio_clip_matches_shared_html_goldens() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../test-fixtures/audio/html");
    let mut entries: Vec<PathBuf> = fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|e| e.to_str()) == Some("json"))
        .collect();
    entries.sort();
    assert!(!entries.is_empty());
    for file in entries {
        let value: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        let input = value["input"].as_str().unwrap();
        let spec_value = &value["spec"];
        let spec = AudioClipSpec {
            id: spec_value["id"].as_str().unwrap().into(),
            src: spec_value["src"].as_str().unwrap().into(),
            start: spec_value["start"].as_f64().unwrap(),
            duration: spec_value["duration"].as_f64().unwrap(),
            media_start: spec_value["mediaStart"].as_f64().unwrap(),
            track_index: spec_value["trackIndex"].as_i64().unwrap() as i32,
            volume: spec_value["volume"].as_f64().unwrap() as f32,
            name: spec_value["name"].as_str().map(str::to_string),
            muted: spec_value["muted"].as_bool().unwrap(),
        };
        let out = insert_audio_clip(input, &spec).expect("insert golden");
        assert_eq!(
            out,
            value["expected"].as_str().unwrap(),
            "golden mismatch for {}",
            file.display()
        );
    }
}

#[test]
fn t7_audio_import_copies_dedupes_sanitizes_and_persists() {
    let root = temp_root("import");
    let project = make_project(&root, "Import Film", 10.0);
    let first = write_fixture(&root, "My Launch Track.WAV", 2, 24_000);
    let imported = import_music_file(&project.dir, &first, &ImportMusicOptions::default())
        .expect("import wav");
    assert!(!imported.reused);
    assert_eq!(imported.entry.file, "assets/music/my-launch-track.wav");
    assert_eq!(imported.entry.title, "My Launch Track");
    assert_eq!(imported.entry.origin, "imported");
    assert!((imported.entry.duration_seconds.unwrap() - 2.0).abs() < 0.01);
    assert_eq!(imported.entry.sample_rate, Some(24_000));
    assert_eq!(imported.entry.channels, Some(1));
    assert!(project.dir.join(&imported.entry.file).is_file());

    // Identical content reuses the existing library entry (idempotent).
    let reused = import_music_file(&project.dir, &first, &ImportMusicOptions::default()).unwrap();
    assert!(reused.reused);
    assert_eq!(reused.entry.id, imported.entry.id);
    assert_eq!(load_audio_library(&project.dir).entries.len(), 1);

    // Different bytes with the same name get a -2 suffix.
    let second = root.join("other/My Launch Track.wav");
    fs::create_dir_all(second.parent().unwrap()).unwrap();
    let mut bytes = wav_bytes(24_000, 24_000);
    bytes[45] = 7;
    fs::write(&second, bytes).unwrap();
    let second_entry = import_music_file(
        &project.dir,
        &second,
        &ImportMusicOptions {
            title: Some("Second Take".into()),
            ..ImportMusicOptions::default()
        },
    )
    .unwrap();
    assert_eq!(
        second_entry.entry.file,
        "assets/music/my-launch-track-2.wav"
    );
    assert_eq!(second_entry.entry.title, "Second Take");
    assert_eq!(load_audio_library(&project.dir).entries.len(), 2);

    // Validation failures leave nothing behind.
    let bad_ext = root.join("notes.txt");
    fs::write(&bad_ext, "hello").unwrap();
    assert!(import_music_file(&project.dir, &bad_ext, &ImportMusicOptions::default()).is_err());
    let corrupt = root.join("broken.mp3");
    fs::write(&corrupt, b"not really audio").unwrap();
    let error = import_music_file(&project.dir, &corrupt, &ImportMusicOptions::default())
        .expect_err("corrupt mp3 rejected");
    assert!(error.to_string().contains("does not look like valid mp3"));
    let empty = root.join("empty.wav");
    fs::write(&empty, b"").unwrap();
    assert!(import_music_file(&project.dir, &empty, &ImportMusicOptions::default()).is_err());
    assert_eq!(load_audio_library(&project.dir).entries.len(), 2);

    // Probe metadata updates the persisted entry.
    let probed = set_audio_entry_probe(
        &project.dir,
        &imported.entry.file,
        &AudioProbeInfo {
            duration_seconds: Some(2.04),
            format_name: Some("wav".into()),
            codec_name: Some("pcm_s16le".into()),
            sample_rate: Some(44_100),
            channels: Some(2),
            bit_rate: Some(176_400),
        },
    )
    .unwrap();
    assert_eq!(probed.sample_rate, Some(44_100));
    assert_eq!(probed.channels, Some(2));
    assert!((probed.duration_seconds.unwrap() - 2.04).abs() < 1e-9);

    // Agent-created files under assets/music are discovered on load.
    fs::write(
        project.dir.join("assets/music/agent-loop.wav"),
        wav_bytes(12_000, 24_000),
    )
    .unwrap();
    let library = load_audio_library(&project.dir);
    let agent_entry = library
        .entries
        .iter()
        .find(|entry| entry.file == "assets/music/agent-loop.wav")
        .expect("agent file discovered");
    assert_eq!(agent_entry.origin, "agent");
    assert!((agent_entry.duration_seconds.unwrap() - 0.5).abs() < 0.01);

    // Removing an unreferenced file deletes it; referenced files are protected.
    remove_music_file(&project.dir, &second_entry.entry.file).unwrap();
    assert!(!project.dir.join(&second_entry.entry.file).exists());
    assert_eq!(load_audio_library(&project.dir).entries.len(), 2);
    add_audio_clip_to_project(
        &project.dir,
        &AddAudioClipDraft {
            src: imported.entry.file.clone(),
            start: 0.0,
            duration: Some(2.0),
            media_start: 0.0,
            volume: 1.0,
            name: Some("My Launch Track".into()),
            lane: AudioLaneKind::Music,
        },
    )
    .unwrap();
    let error = remove_music_file(&project.dir, &imported.entry.file)
        .expect_err("referenced file protected");
    assert!(error.to_string().contains("still used by timeline clip"));
    assert!(project.dir.join(&imported.entry.file).exists());
    fs::remove_dir_all(root).ok();
}

#[test]
fn t7_add_edit_mute_trim_duplicate_replace_remove_and_lint() {
    let root = temp_root("edit");
    let project = make_project(&root, "Edit Film", 5.0);
    let first = write_fixture(&root, "short.wav", 2, 24_000);
    let entry = import_music_file(&project.dir, &first, &ImportMusicOptions::default())
        .unwrap()
        .entry;

    // Add music clip.
    let added = add_audio_clip_to_project(
        &project.dir,
        &AddAudioClipDraft {
            src: entry.file.clone(),
            start: 1.0,
            duration: None,
            media_start: 0.0,
            volume: 0.6,
            name: Some("Short Theme".into()),
            lane: AudioLaneKind::Music,
        },
    )
    .unwrap();
    assert!(!added.extended);
    assert!(added.clip.id.starts_with("music-"));
    assert_eq!(added.clip.track_index, 0);
    assert_eq!(added.clip.name.as_deref(), Some("Short Theme"));
    assert!((added.clip.duration - 2.0).abs() < 0.01);
    let html = fs::read_to_string(project.dir.join("index.html")).unwrap();
    assert!(html.contains("class=\"clip\""));
    assert!(html.contains("data-name=\"Short Theme\""));
    assert!(html.contains("data-volume=\"0.6\""));
    assert!(html.contains("data-start=\"1\""));
    assert!(html.contains("data-duration=\"2\""));
    assert!(!html.contains("data-media-start"));
    let doc = parse_timeline_html(&html, &project.dir, 30.0, 5.0).unwrap();
    assert!(
        doc.tracks
            .iter()
            .any(|track| track.kind == TrackKind::Music)
    );
    let lint = run_lint(&project.dir);
    if let Some(text) = &lint {
        assert!(
            !text.contains("\"errors\":0,\"warnings\":1") && !text.contains("error:"),
            "lint output: {text}"
        );
    }

    // Volume edit preserves unrelated markup/comments and updates only data-volume.
    let index = project.dir.join("index.html");
    let mut html = fs::read_to_string(&index).unwrap();
    html = html.replace(
        "<body>",
        "<body>\n    <!-- agent comment -->\n    <div id=\"agent-note\" data-agent=\"keep\">note</div>",
    );
    fs::write(&index, &html).unwrap();
    let updated = update_project_audio_clip(
        &project.dir,
        &added.clip.id,
        &AudioClipChanges {
            volume: Some(0.4),
            ..AudioClipChanges::default()
        },
        Some(2.0),
    )
    .unwrap();
    assert!((updated.volume - 0.4).abs() < 1e-6);
    let html = fs::read_to_string(&index).unwrap();
    assert!(html.contains("<!-- agent comment -->"));
    assert!(html.contains("id=\"agent-note\" data-agent=\"keep\""));
    assert!(html.contains("data-volume=\"0.4\""));

    // Mute adds the muted attribute while preserving volume; unmute removes it.
    let muted = update_project_audio_clip(
        &project.dir,
        &added.clip.id,
        &AudioClipChanges {
            muted: Some(true),
            ..AudioClipChanges::default()
        },
        Some(2.0),
    )
    .unwrap();
    assert!(muted.muted);
    assert!((muted.volume - 0.4).abs() < 1e-6);
    let html = fs::read_to_string(&index).unwrap();
    assert!(html.contains("data-volume=\"0.4\" muted"));
    let doc = parse_timeline_html(&html, &project.dir, 30.0, 5.0).unwrap();
    let clip = doc.find_clip(&added.clip.id).unwrap();
    assert!(clip.muted);
    assert!((clip.volume - 0.4).abs() < 1e-6);
    let unmuted = update_project_audio_clip(
        &project.dir,
        &added.clip.id,
        &AudioClipChanges {
            muted: Some(false),
            ..AudioClipChanges::default()
        },
        Some(2.0),
    )
    .unwrap();
    assert!(!unmuted.muted);
    assert!(!fs::read_to_string(&index).unwrap().contains(" muted"));

    // Trim in +0.5: start 1.5, media-start 0.5, duration 1.5.
    let trimmed_in = update_project_audio_clip(
        &project.dir,
        &added.clip.id,
        &AudioClipChanges {
            start: Some(1.5),
            media_start: Some(0.5),
            duration: Some(1.5),
            ..AudioClipChanges::default()
        },
        Some(2.0),
    )
    .unwrap();
    assert!((trimmed_in.media_start - 0.5).abs() < 1e-6);
    assert!((trimmed_in.start - 1.5).abs() < 1e-6);
    assert!((trimmed_in.duration - 1.5).abs() < 1e-6);
    let html = fs::read_to_string(&index).unwrap();
    assert!(html.contains("data-media-start=\"0.5\""));
    let doc = parse_timeline_html(&html, &project.dir, 30.0, 5.0).unwrap();
    let clip = doc.find_clip(&added.clip.id).unwrap();
    assert!((clip.source_in - 0.5).abs() < 1e-6);

    // Trim out to the very end is accepted; beyond media duration is rejected without writing.
    let before = fs::read_to_string(&index).unwrap();
    let error = update_project_audio_clip(
        &project.dir,
        &added.clip.id,
        &AudioClipChanges {
            duration: Some(1.6),
            ..AudioClipChanges::default()
        },
        Some(2.0),
    )
    .expect_err("trim past audio rejected");
    assert!(error.to_string().contains("only 2 s long"));
    assert_eq!(fs::read_to_string(&index).unwrap(), before);
    for bad in [
        AudioClipChanges {
            volume: Some(1.5),
            ..AudioClipChanges::default()
        },
        AudioClipChanges {
            duration: Some(0.05),
            ..AudioClipChanges::default()
        },
        AudioClipChanges {
            start: Some(-1.0),
            ..AudioClipChanges::default()
        },
        AudioClipChanges {
            volume: Some(f32::NAN),
            ..AudioClipChanges::default()
        },
    ] {
        assert!(update_project_audio_clip(&project.dir, &added.clip.id, &bad, Some(2.0)).is_err());
        assert_eq!(fs::read_to_string(&index).unwrap(), before);
    }

    // Duplicate goes after the clip (same lane if free) and is a distinct clip.
    let duplicate = duplicate_project_audio_clip(&project.dir, &added.clip.id).unwrap();
    assert_ne!(duplicate.clip.id, added.clip.id);
    assert!((duplicate.clip.start - 3.0).abs() < 0.001);
    assert_eq!(duplicate.clip.track_index, trimmed_in.track_index);
    assert_eq!(duplicate.clip.src, trimmed_in.src);

    // Adding near the end extends the root/project duration.
    let extended = add_audio_clip_to_project(
        &project.dir,
        &AddAudioClipDraft {
            src: entry.file.clone(),
            start: 4.5,
            duration: Some(2.0),
            media_start: 0.0,
            volume: 1.0,
            name: Some("Outro".into()),
            lane: AudioLaneKind::Music,
        },
    )
    .unwrap();
    assert!(extended.extended);
    assert!((extended.project_duration - 6.5).abs() < 0.001);
    let meta = ProjectMeta::load_from(&project.dir).unwrap();
    assert!((meta.duration - 6.5).abs() < 0.001);
    assert!(
        fs::read_to_string(&index)
            .unwrap()
            .contains("data-duration=\"6.5\"")
    );

    // Replace with a longer imported file keeps id/start and updates src/name.
    let replacement = write_fixture(&root, "longer.wav", 3, 24_000);
    let new_entry = import_music_file(&project.dir, &replacement, &ImportMusicOptions::default())
        .unwrap()
        .entry;
    let replaced = replace_music_clip_source(
        &project.dir,
        &added.clip.id,
        &new_entry.file,
        Some("Longer Song"),
    )
    .unwrap();
    assert_eq!(replaced.src, new_entry.file);
    assert_eq!(replaced.name.as_deref(), Some("Longer Song"));
    assert_eq!(replaced.id, added.clip.id);
    assert!((replaced.start - 1.5).abs() < 1e-6);
    assert!((replaced.duration - 1.5).abs() < 1e-6);

    // Remove clip deletes the element (assets remain in the library).
    let removed = remove_project_audio_clip(&project.dir, &added.clip.id).unwrap();
    assert_eq!(removed.id, added.clip.id);
    let html = fs::read_to_string(&index).unwrap();
    assert!(!html.contains(&format!("id=\"{}\"", added.clip.id)));
    assert!(project.dir.join(&new_entry.file).is_file());

    // Add music to an existing fixture with voice/music lanes picks a valid free music lane.
    let html = r#"<div data-composition-id="main" data-duration="10">
  <audio id="voice-a" class="clip" src="assets/voice/a.wav" data-start="0" data-duration="2" data-track-index="1" data-volume="1"></audio>
  <audio id="music-a" class="clip" src="assets/music/a.wav" data-start="0" data-duration="3" data-track-index="2" data-volume="1"></audio>
</div>"#;
    let doc = parse_timeline_html(html, &project.dir, 30.0, 10.0).unwrap();
    // Non-overlapping music reuses the music lane.
    assert_eq!(
        choose_audio_track_index(&doc, AudioLaneKind::Music, 3.5, 5.0),
        2
    );
    // Overlapping music picks a free lane, not the voice lane.
    let lane = choose_audio_track_index(&doc, AudioLaneKind::Music, 1.0, 4.0);
    assert_ne!(lane, 1);
    assert_ne!(lane, 2);
    assert_eq!(lane, 0);
    // Voice never reuses the music lane when overlapping.
    let voice_lane = choose_audio_track_index(&doc, AudioLaneKind::Voice, 1.0, 4.0);
    assert_ne!(voice_lane, 2);
    fs::remove_dir_all(root).ok();
}

#[test]
fn t7_concurrent_agent_edit_preserves_changes_and_detects_conflicts() {
    let root = temp_root("conflict");
    let project = make_project(&root, "Conflict Film", 8.0);
    let src = write_fixture(&root, "track.wav", 2, 24_000);
    let entry = import_music_file(&project.dir, &src, &ImportMusicOptions::default())
        .unwrap()
        .entry;
    let added = add_audio_clip_to_project(
        &project.dir,
        &AddAudioClipDraft {
            src: entry.file.clone(),
            start: 0.5,
            duration: Some(2.0),
            media_start: 0.0,
            volume: 1.0,
            name: Some("Track".into()),
            lane: AudioLaneKind::Music,
        },
    )
    .unwrap();
    let index = project.dir.join("index.html");
    let original = fs::read_to_string(&index).unwrap();

    // An external agent edit lands before our edit; our edit re-reads and preserves it.
    let agent_html = original.replace(
        "<body>",
        "<body>\n    <div id=\"agent-banner\" data-hf-id=\"banner\">Agent edit</div>",
    );
    fs::write(&index, &agent_html).unwrap();
    let updated = update_project_audio_clip(
        &project.dir,
        &added.clip.id,
        &AudioClipChanges {
            volume: Some(0.3),
            ..AudioClipChanges::default()
        },
        Some(2.0),
    )
    .unwrap();
    assert!((updated.volume - 0.3).abs() < 1e-6);
    let final_html = fs::read_to_string(&index).unwrap();
    assert!(final_html.contains("Agent edit"));
    assert!(final_html.contains("data-volume=\"0.3\""));

    // Stale-hash commit is refused with a Conflict and leaves bytes unchanged.
    let stale_sha = framekit_core::audio::sha256_hex(original.as_bytes());
    let error = commit_if_unchanged(&index, &stale_sha, b"stale write").expect_err("conflict");
    assert!(matches!(
        error,
        framekit_core::error::CoreError::Conflict(_)
    ));
    assert_eq!(fs::read_to_string(&index).unwrap(), final_html);

    // Element helpers preserve formatting and reject invalid ids.
    let single = "<div data-composition-id=\"main\">\n  <audio id=\"music-a\" class='clip' src=\"assets/music/a.wav\" data-start=\"0\" data-duration=\"1\" data-track-index=\"1\" data-volume=\"1\"></audio>\n  <div id=\"keep\"></div>\n</div>";
    let (patched, info) = update_audio_clip_element(
        single,
        "music-a",
        &AudioClipChanges {
            volume: Some(0.5),
            media_start: Some(0.25),
            ..AudioClipChanges::default()
        },
    )
    .unwrap();
    assert!((info.volume - 0.5).abs() < 1e-6);
    assert!(patched.contains("data-media-start=\"0.25\""));
    assert!(patched.contains("<div id=\"keep\"></div>"));
    assert!(patched.contains("class='clip'"));
    let (copy, copy_info) =
        duplicate_audio_clip_element(&patched, "music-a", "music-b", 1.5, 2).unwrap();
    assert_eq!(copy_info.id, "music-b");
    assert!(copy.contains("id=\"music-b\""));
    assert!(copy.contains("<div id=\"keep\"></div>"));
    let removed = remove_audio_clip_element(&copy, "music-a").unwrap();
    assert!(!removed.contains("id=\"music-a\""));
    assert!(removed.contains("id=\"music-b\""));
    assert!(removed.contains("id=\"keep\""));
    assert!(update_audio_clip_element(single, "missing", &AudioClipChanges::default()).is_err());
    let nested = "<div data-composition-id=\"main\"><div><audio id=\"nested\" class=\"clip\" src=\"x.wav\" data-start=\"0\" data-duration=\"1\" data-track-index=\"0\" data-volume=\"1\"></audio></div></div>";
    let error = update_audio_clip_element(nested, "nested", &AudioClipChanges::default())
        .expect_err("nested audio rejected");
    assert!(error.to_string().contains("direct child"));
    let _ = find_audio_clip(&patched, "music-a").unwrap();
    let _ = (
        ClipKind::Audio,
        AudioClipSpec {
            id: "x".into(),
            src: "x".into(),
            start: 0.0,
            duration: 1.0,
            media_start: 0.0,
            track_index: 0,
            volume: 1.0,
            name: None,
            muted: false,
        },
    );
    let mut map: BTreeMap<String, String> = BTreeMap::new();
    map.clear();
    fs::remove_dir_all(root).ok();
}

#[test]
fn t7_audio_context_lists_files_clips_and_change_notes() {
    let root = temp_root("context");
    let project = make_project(&root, "Context Film", 8.0);
    let data = root.join("data");
    let before = build_agent_context(&project.dir, &data, None, None, None).unwrap();
    assert!(before.snapshot.audio.is_empty());
    assert!(!before.block.contains("Audio files"));
    let src = write_fixture(&root, "launch.wav", 2, 24_000);
    let entry = import_music_file(
        &project.dir,
        &src,
        &ImportMusicOptions {
            title: Some("Launch Theme".into()),
            ..ImportMusicOptions::default()
        },
    )
    .unwrap()
    .entry;

    let added = add_audio_clip_to_project(
        &project.dir,
        &AddAudioClipDraft {
            src: entry.file.clone(),
            start: 0.5,
            duration: Some(2.0),
            media_start: 0.0,
            volume: 0.6,
            name: Some("Launch Theme".into()),
            lane: AudioLaneKind::Music,
        },
    )
    .unwrap();
    let with_audio = build_agent_context(&project.dir, &data, None, None, None).unwrap();
    assert_eq!(with_audio.snapshot.audio.len(), 1);
    let audio = &with_audio.snapshot.audio[0];
    assert_eq!(audio.file, "assets/music/launch.wav");
    assert_eq!(audio.kind, "music");
    assert_eq!(audio.clips.len(), 1);
    let clip = &audio.clips[0];
    assert_eq!(clip.id, added.clip.id);
    assert!((clip.volume - 0.6).abs() < 1e-6);
    assert!(
        with_audio
            .block
            .contains("Audio files (do not remove, overwrite")
    );
    assert!(with_audio.block.contains("assets/music/launch.wav"));
    assert!(with_audio.block.contains(&added.clip.id));
    assert!(with_audio.block.contains("volume 60%"));
    let diff = diff_context(&before.snapshot, &with_audio.snapshot);
    assert!(diff.changed);
    assert!(
        diff.lines
            .iter()
            .any(|line| line == "Audio added: assets/music/launch.wav (music)")
    );

    update_project_audio_clip(
        &project.dir,
        &added.clip.id,
        &AudioClipChanges {
            volume: Some(0.25),
            muted: Some(true),
            ..AudioClipChanges::default()
        },
        Some(2.0),
    )
    .unwrap();
    let edited = build_agent_context(&project.dir, &data, None, None, None).unwrap();
    let diff = diff_context(&with_audio.snapshot, &edited.snapshot);
    assert!(
        diff.lines
            .iter()
            .any(|line| line.contains("volume 60% → 25%") && line.contains("muted"))
    );
    assert!(edited.block.contains("volume 25%"));
    assert!(edited.block.contains("muted"));
    fs::remove_dir_all(root).ok();
}
