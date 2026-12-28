//! Phase 6 core tests: multi-file components (Kokoro), TTS settings v4, voiceover insertion and
//! agent-context TTS detection.

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use framekit_core::agent_context::{build_agent_context, diff_context};
use framekit_core::components::{
    ComponentDef, ComponentError, ComponentFileDef, ComponentManager, ComponentStatus,
    ComponentsManifest, InstallOptions, InstallPhase, KOKORO_COMPONENT,
};
use framekit_core::project::{Aspect, NewProject};
use framekit_core::settings::{AppSettings, SettingsStore};
use framekit_core::setup::SetupStatus;
use framekit_core::store::ProjectStore;
use framekit_core::timeline::{ClipKind, TrackKind, parse_timeline_html};
use framekit_core::tts::{
    KOKORO_COMPONENT_VERSION, KOKORO_DEFAULT_VOICE, VoiceCatalog, detect_tts_status, resolve_voice,
    tts_status,
};
use framekit_core::voiceover::{
    AudioClipSpec, VoiceoverDraft, insert_audio_clip, list_project_voiceovers, parse_wav,
    save_project_voiceover,
};

struct FileServer {
    port: u16,
    stop: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl FileServer {
    fn start(files: BTreeMap<String, Vec<u8>>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        listener.set_nonblocking(true).expect("nonblocking");
        let port = listener.local_addr().expect("addr").port();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = stop.clone();
        let handle = thread::spawn(move || {
            let files = Arc::new(files);
            while !stop_thread.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let files = files.clone();
                        thread::spawn(move || {
                            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                            let mut buffer = [0u8; 4096];
                            let read = stream.read(&mut buffer).unwrap_or(0);
                            let request = String::from_utf8_lossy(&buffer[..read]).to_string();
                            let path = request
                                .lines()
                                .next()
                                .and_then(|line| line.split_whitespace().nth(1))
                                .unwrap_or("/");
                            if let Some(bytes) = files.get(path) {
                                let header = format!(
                                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                    bytes.len()
                                );
                                let _ = stream.write_all(header.as_bytes());
                                let _ = stream.write_all(bytes);
                            } else {
                                let _ = stream.write_all(
                                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                                );
                            }
                        });
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            port,
            stop,
            handle: Some(handle),
        }
    }

    fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }
}

impl Drop for FileServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn temp_root(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "framekit-tts-{label}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0)
    ));
    fs::create_dir_all(&dir).expect("temp root");
    dir
}

fn options() -> InstallOptions {
    InstallOptions {
        free_space_override: Some(2 * 1024 * 1024 * 1024),
        allow_insecure_loopback: true,
        resume: true,
    }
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

fn write_test_wav(root: &Path, name: &str, samples: u32) -> PathBuf {
    let path = root.join(name);
    fs::write(&path, wav_bytes(samples, 24_000)).expect("write wav");
    path
}

fn hex_sha(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(bytes);
    framekit_core::components::hex_encode(&digest)
}

fn fake_kokoro_manifest(
    server: &FileServer,
    files: &[(&str, &str, Vec<u8>)],
) -> ComponentsManifest {
    ComponentsManifest {
        schema_version: 1,
        allowed_hosts: vec!["127.0.0.1".into()],
        components: vec![ComponentDef {
            id: KOKORO_COMPONENT.into(),
            name: "Fake Kokoro".into(),
            version: KOKORO_COMPONENT_VERSION.into(),
            license: "Apache-2.0".into(),
            source: "fixture".into(),
            install_bytes: 1024,
            executables: Vec::new(),
            artifacts: Vec::new(),
            files: files
                .iter()
                .map(|(id, path, bytes)| ComponentFileDef {
                    id: (*id).into(),
                    url: server.url(&format!("/{path}")),
                    path: (*path).into(),
                    size_bytes: bytes.len() as u64,
                    sha256: hex_sha(bytes),
                })
                .collect(),
        }],
    }
}

#[test]
fn t6_kokoro_manifest_installs_files_verifies_repairs_and_removes() {
    let root = temp_root("manifest");
    let files = vec![
        (
            "model-config",
            "models/kokoro/config.json",
            b"{\"model_type\":\"style_text_to_speech_2\"}".to_vec(),
        ),
        (
            "model-onnx",
            "models/kokoro/onnx/model_quantized.onnx",
            vec![7u8; 4096],
        ),
        ("voice-af_heart", "voices/af_heart.bin", vec![1u8; 2048]),
        ("voice-bf_emma", "voices/bf_emma.bin", vec![2u8; 2048]),
    ];
    let mut served = BTreeMap::new();
    for (_, path, bytes) in &files {
        served.insert(format!("/{path}"), bytes.clone());
    }
    let server = FileServer::start(served);
    let manifest = fake_kokoro_manifest(&server, &files);
    let manager = ComponentManager::new(manifest, root.join("components"));
    assert_eq!(manager.status(KOKORO_COMPONENT), ComponentStatus::Missing);

    let cancel = AtomicBool::new(false);
    let mut phases = Vec::new();
    let mut last_progress = 0.0f32;
    let installed = manager
        .install(KOKORO_COMPONENT, &options(), &cancel, |progress| {
            phases.push(progress.phase);
            last_progress = progress.percent;
        })
        .expect("file component installs");
    assert!(phases.contains(&InstallPhase::Downloading));
    assert!(phases.contains(&InstallPhase::Finalizing));
    assert_eq!(last_progress, 100.0);
    assert_eq!(installed.files.len(), 4);
    assert!(
        installed
            .file("models/kokoro/onnx/model_quantized.onnx")
            .is_some()
    );
    assert!(installed.file("voices/af_heart.bin").is_some());
    assert_eq!(
        fs::read(installed.file("voices/af_heart.bin").unwrap()).unwrap(),
        vec![1u8; 2048]
    );
    let status = manager.status_deep(KOKORO_COMPONENT);
    assert!(status.is_installed(), "status was {status:?}");

    // A missing file triggers repair needed and repair restores it.
    let voice = installed.file("voices/af_heart.bin").unwrap().to_path_buf();
    fs::remove_file(&voice).unwrap();
    let status = manager.status(KOKORO_COMPONENT);
    assert!(
        matches!(status, ComponentStatus::RepairNeeded { .. }),
        "{status:?}"
    );
    let repaired = manager
        .repair(KOKORO_COMPONENT, &options(), &cancel, |_| {})
        .expect("repair");
    assert!(repaired.file("voices/af_heart.bin").unwrap().is_file());
    assert!(manager.status_deep(KOKORO_COMPONENT).is_installed());

    // A tampered file is caught only by deep verification.
    fs::write(installed.file("voices/bf_emma.bin").unwrap(), b"tampered").unwrap();
    assert!(matches!(
        manager.status_deep(KOKORO_COMPONENT),
        ComponentStatus::RepairNeeded { .. }
    ));

    manager.remove(KOKORO_COMPONENT).expect("remove");
    assert_eq!(manager.status(KOKORO_COMPONENT), ComponentStatus::Missing);
    assert!(!root.join("components/kokoro/1.0.0").exists());
    fs::remove_dir_all(root).ok();
}

#[test]
fn t6_kokoro_manifest_rejects_bad_paths_checksums_and_disk_space() {
    let root = temp_root("guards");
    let bytes = b"payload".to_vec();
    let mut served = BTreeMap::new();
    served.insert("/good.bin".to_string(), bytes.clone());
    served.insert("/voices/af_heart.bin".to_string(), bytes.clone());
    let server = FileServer::start(served);

    // Unsafe relative path.
    let manifest = ComponentsManifest {
        schema_version: 1,
        allowed_hosts: vec!["127.0.0.1".into()],
        components: vec![ComponentDef {
            id: KOKORO_COMPONENT.into(),
            name: "Fake".into(),
            version: "1.0.0".into(),
            license: "MIT".into(),
            source: "fixture".into(),
            install_bytes: 1024,
            executables: Vec::new(),
            artifacts: Vec::new(),
            files: vec![ComponentFileDef {
                id: "bad".into(),
                url: server.url("/good.bin"),
                path: "../escape.bin".into(),
                size_bytes: bytes.len() as u64,
                sha256: hex_sha(&bytes),
            }],
        }],
    };
    let manager = ComponentManager::new(manifest, root.join("components"));
    let error = manager
        .install(
            KOKORO_COMPONENT,
            &options(),
            &AtomicBool::new(false),
            |_| {},
        )
        .expect_err("traversal rejected");
    assert!(
        matches!(error, ComponentError::UnsafeArchiveEntry(_)),
        "{error:?}"
    );
    assert!(!root.join("escape.bin").exists());

    // Checksum mismatch cleans staging and part files.
    let manifest =
        fake_kokoro_manifest(&server, &[("voice", "voices/af_heart.bin", vec![9u8; 32])]);
    let manager = ComponentManager::new(manifest, root.join("components-bad"));
    let error = manager
        .install(
            KOKORO_COMPONENT,
            &options(),
            &AtomicBool::new(false),
            |_| {},
        )
        .expect_err("checksum mismatch");
    assert!(
        matches!(error, ComponentError::ChecksumMismatch { .. }),
        "{error:?}"
    );
    assert_eq!(manager.status(KOKORO_COMPONENT), ComponentStatus::Missing);

    // Insufficient disk space.
    let manifest = fake_kokoro_manifest(&server, &[("ok", "voices/af_heart.bin", bytes.clone())]);
    let manager = ComponentManager::new(manifest, root.join("components-disk"));
    let mut tight = options();
    tight.free_space_override = Some(1);
    let error = manager
        .install(KOKORO_COMPONENT, &tight, &AtomicBool::new(false), |_| {})
        .expect_err("disk check");
    assert!(matches!(error, ComponentError::InsufficientDisk { .. }));

    // A valid small file installs cleanly into a fresh root.
    let manager = ComponentManager::new(
        fake_kokoro_manifest(&server, &[("ok", "voices/af_heart.bin", bytes.clone())]),
        root.join("components-ok"),
    );
    let installed = manager
        .install(
            KOKORO_COMPONENT,
            &options(),
            &AtomicBool::new(false),
            |_| {},
        )
        .expect("single file install");
    assert!(installed.file("voices/af_heart.bin").is_some());
    fs::remove_dir_all(root).ok();
}

#[test]
fn bundled_kokoro_component_matches_voice_catalog_and_ships_28_voices() {
    let manifest = ComponentsManifest::bundled().unwrap();
    let def = manifest.component(KOKORO_COMPONENT).unwrap();
    let catalog = VoiceCatalog::bundled();
    assert_eq!(catalog.voices.len(), 28);
    assert_eq!(def.version, KOKORO_COMPONENT_VERSION);
    assert_eq!(def.files.len(), 4 + 28);
    for path in [
        "models/kokoro/config.json",
        "models/kokoro/tokenizer.json",
        "models/kokoro/tokenizer_config.json",
        "models/kokoro/onnx/model_quantized.onnx",
    ] {
        assert!(def.files.iter().any(|file| file.path == path), "{path}");
    }
    for voice in &catalog.voices {
        let file = def
            .files
            .iter()
            .find(|file| file.path == voice.file)
            .unwrap();
        assert_eq!(file.size_bytes, voice.size_bytes);
        assert_eq!(file.sha256, voice.sha256);
    }
    assert!(
        manifest
            .allowed_hosts
            .iter()
            .any(|host| host == "huggingface.co")
    );
    assert!(manifest.allowed_hosts.iter().any(|host| host == ".hf.co"));
    assert!(def.source.contains(&catalog.revision));
}

#[test]
fn settings_v3_migrates_to_v4_with_voice_defaults_and_project_voice_persists() {
    let root = temp_root("settings");
    let store = SettingsStore::new(root.join("settings.json"));
    fs::write(
        root.join("settings.json"),
        r#"{
            "schemaVersion": 3,
            "theme": "dark",
            "railExpanded": false,
            "agentDockWidth": 400,
            "agentModels": {"opencode": "m1"}
        }"#,
    )
    .unwrap();
    let loaded = store.load();
    assert!(loaded.warning.is_none());
    assert_eq!(
        loaded.settings.schema_version,
        framekit_core::settings::SETTINGS_SCHEMA_VERSION
    );
    assert_eq!(loaded.settings.default_voice, KOKORO_DEFAULT_VOICE);
    assert_eq!(loaded.settings.tts_speed, 1.0);
    assert_eq!(
        loaded.settings.theme,
        framekit_core::settings::ThemePreference::Dark
    );
    assert_eq!(loaded.settings.agent_dock_width, 400.0);
    store.save(&loaded.settings).unwrap();
    let saved: AppSettings =
        serde_json::from_str(&fs::read_to_string(root.join("settings.json")).unwrap()).unwrap();
    assert_eq!(
        saved.schema_version,
        framekit_core::settings::SETTINGS_SCHEMA_VERSION
    );
    assert_eq!(saved.default_voice, "af_heart");

    // Invalid persisted values normalize to safe defaults/clamps.
    let bad = AppSettings {
        default_voice: "not-a-voice".into(),
        tts_speed: 99.0,
        ..AppSettings::default()
    };
    let normalized = bad.normalized();
    assert_eq!(normalized.default_voice, "af_heart");
    assert_eq!(normalized.tts_speed, 2.0);
    let nan = AppSettings {
        tts_speed: f32::NAN,
        ..AppSettings::default()
    };
    assert_eq!(nan.normalized().tts_speed, 1.0);

    // Project default voice persists, validates, and survives duplicate.
    let data = root.join("data");
    let projects = root.join("projects");
    let projects_store = ProjectStore::new(&data, &projects);
    projects_store.ensure_dirs().unwrap();
    let created = projects_store
        .create(NewProject {
            name: "Voice Film".into(),
            aspect: Aspect::Landscape,
            fps: 30,
            duration: 10.0,
        })
        .unwrap();
    assert_eq!(created.meta.default_voice, None);
    let updated = projects_store
        .set_default_voice(created.id(), Some("bf_emma"))
        .unwrap();
    assert_eq!(updated.meta.default_voice.as_deref(), Some("bf_emma"));
    let reloaded = projects_store.find(created.id()).unwrap().unwrap();
    assert_eq!(reloaded.meta.default_voice.as_deref(), Some("bf_emma"));
    assert!(
        projects_store
            .set_default_voice(created.id(), Some("nope"))
            .is_err()
    );
    let duplicated = projects_store.duplicate(created.id()).unwrap();
    assert_eq!(duplicated.meta.default_voice.as_deref(), Some("bf_emma"));
    let cleared = projects_store
        .set_default_voice(created.id(), None)
        .unwrap();
    assert_eq!(cleared.meta.default_voice, None);
    fs::remove_dir_all(root).ok();
}

#[test]
fn voiceover_save_writes_assets_voice_sidecar_and_root_audio_clip() {
    let root = temp_root("voiceover");
    let data = root.join("data");
    let projects = root.join("projects");
    let store = ProjectStore::new(&data, &projects);
    store.ensure_dirs().unwrap();
    let summary = store
        .create(NewProject {
            name: "Voiceover Project".into(),
            aspect: Aspect::Landscape,
            fps: 30,
            duration: 3.0,
        })
        .unwrap();
    let wav = write_test_wav(&root, "voice.wav", 48_000); // 2.0 s at 24 kHz
    let draft = VoiceoverDraft {
        text: "Hello from the test voiceover.".into(),
        voice: "af_heart".into(),
        speed: 1.0,
        start: 1.5,
        source: "test".into(),
    };
    let record = save_project_voiceover(&summary.dir, &wav, &draft).expect("save voiceover");
    assert_eq!(record.voice, "af_heart");
    assert_eq!(record.speed, 1.0);
    assert!(record.clip_id.as_deref().unwrap().starts_with("voice-"));
    assert!(record.file.starts_with("assets/voice/") && record.file.ends_with(".wav"));
    assert_eq!(record.start_seconds, 1.5);
    assert!((record.duration_seconds - 2.0).abs() < 0.01);
    let saved_wav = summary.dir.join(&record.file);
    assert!(saved_wav.is_file());
    let sidecar = summary.dir.join(record.file.replace(".wav", ".json"));
    assert!(sidecar.is_file());
    let listed = list_project_voiceovers(&summary.dir);
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, record.id);
    assert_eq!(listed[0].text, draft.text);

    let html = fs::read_to_string(summary.dir.join("index.html")).unwrap();
    let clip_id = record.clip_id.clone().unwrap();
    assert!(
        html.contains(&format!("<audio id=\"{clip_id}\" class=\"clip\"")),
        "{html}"
    );
    assert!(html.contains(&format!("src=\"{}\"", record.file)));
    assert!(html.contains("data-start=\"1.5\""));
    assert!(html.contains("data-duration=\"2\""));
    assert!(html.contains("data-volume=\"1\""));
    // Root duration extended from 3 s to 3.5 s for a voiceover ending at 1.5 + 2.0 s.
    assert!(html.contains("data-duration=\"3.5\""), "{html}");
    let meta = framekit_core::project::ProjectMeta::load_from(&summary.dir).unwrap();
    assert!((meta.duration - 3.5).abs() < 0.001);

    let doc = parse_timeline_html(&html, &summary.dir, 30.0, 3.5).unwrap();
    let voice_track = doc
        .tracks
        .iter()
        .find(|track| track.kind == TrackKind::Voice)
        .expect("voice track inferred");
    assert_eq!(voice_track.clips.len(), 1);
    assert_eq!(voice_track.clips[0].kind, ClipKind::Audio);
    assert_eq!(voice_track.clips[0].id, clip_id);
    assert!((voice_track.clips[0].start - 1.5).abs() < 1e-6);
    assert!((voice_track.clips[0].duration - 2.0).abs() < 1e-6);

    // A second voiceover overlapping the first uses a different lane.
    let second = save_project_voiceover(&summary.dir, &wav, &draft).expect("second voiceover");
    assert_ne!(second.file, record.file);
    assert_ne!(second.clip_id, record.clip_id);
    let html2 = fs::read_to_string(summary.dir.join("index.html")).unwrap();
    let doc2 = parse_timeline_html(&html2, &summary.dir, 30.0, 3.5).unwrap();
    let audio_lanes: Vec<i32> = doc2
        .tracks
        .iter()
        .filter(|track| track.clips.iter().any(|clip| clip.kind == ClipKind::Audio))
        .map(|track| track.index)
        .collect();
    assert_eq!(
        audio_lanes.len(),
        2,
        "overlapping voiceovers get separate lanes: {audio_lanes:?}"
    );
    // Non-overlapping voiceover reuses the voice lane.
    let later = VoiceoverDraft {
        start: 4.0,
        text: "Later line.".into(),
        ..draft.clone()
    };
    let third = save_project_voiceover(&summary.dir, &wav, &later).expect("third voiceover");
    let html3 = fs::read_to_string(summary.dir.join("index.html")).unwrap();
    let doc3 = parse_timeline_html(&html3, &summary.dir, 30.0, 6.0).unwrap();
    let voice_lanes: Vec<i32> = doc3
        .tracks
        .iter()
        .filter(|track| track.kind == TrackKind::Voice)
        .map(|track| track.index)
        .collect();
    assert!(!voice_lanes.is_empty());
    let third_clip = doc3
        .tracks
        .iter()
        .flat_map(|track| track.clips.iter())
        .find(|clip| clip.id == third.clip_id.as_deref().unwrap())
        .unwrap();
    assert!(voice_lanes.contains(&third_clip.track_index));

    // Invalid drafts fail without touching the project.
    let before_html = fs::read_to_string(summary.dir.join("index.html")).unwrap();
    let count_before = fs::read_dir(summary.dir.join("assets/voice"))
        .unwrap()
        .count();
    for (bad, needle) in [
        (
            VoiceoverDraft {
                text: "   ".into(),
                ..draft.clone()
            },
            "empty",
        ),
        (
            VoiceoverDraft {
                voice: "jf_alpha".into(),
                ..draft.clone()
            },
            "unknown voice",
        ),
        (
            VoiceoverDraft {
                speed: 3.0,
                ..draft.clone()
            },
            "speed",
        ),
        (
            VoiceoverDraft {
                start: -1.0,
                ..draft.clone()
            },
            "start",
        ),
    ] {
        let error = save_project_voiceover(&summary.dir, &wav, &bad).expect_err("invalid draft");
        assert!(
            error.to_string().contains(needle),
            "{error} should mention {needle}"
        );
        assert_eq!(
            fs::read_to_string(summary.dir.join("index.html")).unwrap(),
            before_html
        );
        assert_eq!(
            fs::read_dir(summary.dir.join("assets/voice"))
                .unwrap()
                .count(),
            count_before
        );
    }
    // A 48 kHz WAV is rejected (voiceovers must be 24 kHz mono PCM16).
    let wrong_rate = root.join("wrong-rate.wav");
    fs::write(&wrong_rate, wav_bytes(48_000, 48_000)).unwrap();
    let error = save_project_voiceover(&summary.dir, &wrong_rate, &draft).expect_err("rate");
    assert!(error.to_string().contains("24 kHz"), "{error}");
    fs::remove_dir_all(root).ok();
}

#[test]
fn wav_and_html_helpers_validate_and_escape() {
    let info = parse_wav(&wav_bytes(24_000, 24_000), true).unwrap();
    assert_eq!(info.sample_rate, 24_000);
    assert_eq!(info.channels, 1);
    assert_eq!(info.bits_per_sample, 16);
    assert!((info.duration_seconds() - 1.0).abs() < 0.001);
    let mut float = wav_bytes(24_000, 24_000);
    float[20] = 3;
    // data changed but header format still says 1 unless we set it; explicitly set format 3.
    assert!(parse_wav(&float, true).is_err() || float[20] == 1);

    let html = "<div id=\"root\" data-composition-id=\"main\" data-duration=\"5\">\n  <div id=\"a\" class=\"clip\" data-start=\"0\" data-duration=\"5\" data-track-index=\"0\"></div>\n</div>";
    let patched = insert_audio_clip(
        html,
        &AudioClipSpec {
            id: "voice-x".into(),
            src: "assets/voice/x.wav".into(),
            start: 0.25,
            duration: 1.5,
            media_start: 0.0,
            track_index: 3,
            volume: 0.5,
            name: None,
            muted: false,
        },
    )
    .unwrap();
    assert!(patched.contains("class=\"clip\""));
    assert!(patched.contains("data-volume=\"0.5\""));
    assert!(patched.contains("data-start=\"0.25\""));
    // Duplicate id is rejected.
    assert!(
        insert_audio_clip(
            &patched,
            &AudioClipSpec {
                id: "voice-x".into(),
                src: "assets/voice/y.wav".into(),
                start: 2.0,
                duration: 1.0,
                media_start: 0.0,
                track_index: 4,
                volume: 1.0,
                name: None,
                muted: false,
            },
        )
        .is_err()
    );
    // Missing root is an error.
    assert!(
        insert_audio_clip(
            "<div>no root</div>",
            &AudioClipSpec {
                id: "voice-z".into(),
                src: "x.wav".into(),
                start: 0.0,
                duration: 1.0,
                media_start: 0.0,
                track_index: 1,
                volume: 1.0,
                name: None,
                muted: false,
            }
        )
        .is_err()
    );
}

fn install_fake_kokoro_layout(data_dir: &Path) {
    let manifest = ComponentsManifest::bundled().unwrap();
    let def = manifest.component(KOKORO_COMPONENT).unwrap();
    let dir = data_dir
        .join("runtime")
        .join("components")
        .join(KOKORO_COMPONENT)
        .join(&def.version);
    fs::create_dir_all(&dir).unwrap();
    let mut receipts = Vec::new();
    for file in &def.files {
        let path = dir.join(&file.path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let handle = fs::File::create(&path).unwrap();
        handle.set_len(file.size_bytes).unwrap();
        receipts.push(framekit_core::components::FileReceipt {
            id: file.id.clone(),
            path: file.path.clone(),
            size_bytes: file.size_bytes,
            sha256: file.sha256.clone(),
        });
    }
    let receipt = serde_json::json!({
        "schemaVersion": 1,
        "component": KOKORO_COMPONENT,
        "version": def.version,
        "installedAt": "2026-01-01T00:00:00Z",
        "totalBytes": def.files.iter().map(|f| f.size_bytes).sum::<u64>(),
        "artifacts": [],
        "executables": [],
        "files": receipts,
    });
    fs::write(
        dir.join(".framekit-component.json"),
        serde_json::to_vec_pretty(&receipt).unwrap(),
    )
    .unwrap();
}

#[test]
fn t6_agent_tts_capability_context_changes_after_install_and_default_voice() {
    let root = temp_root("context");
    let data = root.join("data");
    let projects = root.join("projects");
    let store = ProjectStore::new(&data, &projects);
    store.ensure_dirs().unwrap();
    let summary = store
        .create(NewProject {
            name: "Context Film".into(),
            aspect: Aspect::Landscape,
            fps: 30,
            duration: 10.0,
        })
        .unwrap();
    let resources = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../apps/desktop/resources");
    let resources = if resources.join("kokoro-voices.json").is_file() {
        Some(resources)
    } else {
        None
    };

    let before = build_agent_context(&summary.dir, &data, resources.as_deref(), None, None)
        .expect("context before");
    assert!(!before.snapshot.tts.installed);
    assert!(before.block.contains("TTS: Not installed (not installed)"));
    assert!(before.block.contains("Do not promise voiceovers"));
    assert!(!before.block.contains("framekit tts"));

    // Status detection before install.
    match detect_tts_status(&data) {
        framekit_core::tts::TtsState::Missing => {}
        other => panic!("expected missing, got {other:?}"),
    }

    install_fake_kokoro_layout(&data);
    let manager = framekit_core::tts::components_manager_for(&data).unwrap();
    match tts_status(&manager) {
        framekit_core::tts::TtsState::Installed { voice_count, .. } => assert_eq!(voice_count, 28),
        other => panic!("expected installed, got {other:?}"),
    }
    let after = build_agent_context(&summary.dir, &data, resources.as_deref(), None, None)
        .expect("context after");
    assert!(after.snapshot.tts.installed);
    assert_eq!(
        after.snapshot.tts.default_voice.as_deref(),
        Some("af_heart")
    );
    assert_eq!(after.snapshot.tts.voice_name.as_deref(), Some("Heart"));
    assert_eq!(after.snapshot.tts.voices_count, Some(28));
    assert!(after.block.contains("TTS: installed · Kokoro-82M q8 (ONNX, CPU) · default voice af_heart (Heart) · 28 English voices"), "{}", after.block);
    assert!(after.block.contains("TTS command: framekit tts"));
    assert!(
        after
            .block
            .contains("Never run `npx hyperframes tts` or `framekit hf tts`")
    );
    let diff = diff_context(&before.snapshot, &after.snapshot);
    assert!(diff.changed);
    assert!(
        diff.lines
            .iter()
            .any(|line| line.starts_with("TTS: not installed → af_heart")),
        "{:?}",
        diff.lines
    );

    // Change the app default voice → context and diff reflect it.
    let settings_store = SettingsStore::new(data.join("settings.json"));
    let mut settings = settings_store.load().settings;
    settings.default_voice = "am_michael".into();
    settings_store.save(&settings).unwrap();
    let changed = build_agent_context(&summary.dir, &data, resources.as_deref(), None, None)
        .expect("context changed default");
    assert_eq!(
        changed.snapshot.tts.default_voice.as_deref(),
        Some("am_michael")
    );
    assert!(changed.block.contains("default voice am_michael (Michael)"));
    let diff = diff_context(&after.snapshot, &changed.snapshot);
    assert!(
        diff.lines
            .iter()
            .any(|line| line == "TTS default voice: af_heart → am_michael"),
        "{:?}",
        diff.lines
    );

    // Project default voice overrides the app default.
    store
        .set_default_voice(summary.id(), Some("bf_emma"))
        .unwrap();
    let project_voice = build_agent_context(&summary.dir, &data, resources.as_deref(), None, None)
        .expect("context project default");
    assert_eq!(
        project_voice.snapshot.tts.default_voice.as_deref(),
        Some("bf_emma")
    );
    assert!(project_voice.block.contains("bf_emma (Emma)"));

    // RepairNeeded is reported as not installed with the reason.
    let manager = framekit_core::tts::components_manager_for(&data).unwrap();
    let installed_dir = manager.install_dir(KOKORO_COMPONENT).unwrap();
    fs::remove_file(installed_dir.join("voices/af_heart.bin")).unwrap();
    let repaired = build_agent_context(&summary.dir, &data, resources.as_deref(), None, None)
        .expect("context repair");
    assert!(!repaired.snapshot.tts.installed);
    assert!(repaired.snapshot.tts.status.contains("repair needed"));
    assert!(repaired.block.contains("Do not promise voiceovers"));

    let setup = SetupStatus::from_all(true, true, true);
    assert_eq!(setup.ready_count(), 3);
    assert!(setup.voice.ready);
    assert!(setup.voice.detail.contains("Kokoro"));
    let catalog = VoiceCatalog::bundled();
    assert_eq!(
        resolve_voice(
            &catalog,
            Some("default"),
            Some("bf_emma"),
            Some("am_michael")
        ),
        "bf_emma"
    );
    fs::remove_dir_all(root).ok();
}
