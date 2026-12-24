//! Local fixture-server tests for the component manager (T2-component-downloader).

use std::io::{Cursor, Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use framekit_core::components::{
    ArchiveKind, ArtifactDef, ComponentDef, ComponentError, ComponentManager, ComponentStatus,
    ComponentsManifest, InstallOptions, InstallPhase, Target, sha256_file,
};

struct FixtureServer {
    port: u16,
    stop: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl FixtureServer {
    fn start(zip_bytes: Vec<u8>, slow: bool) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        listener
            .set_nonblocking(true)
            .expect("nonblocking listener");
        let port = listener.local_addr().expect("addr").port();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = stop.clone();
        let handle = thread::spawn(move || {
            let data = Arc::new(zip_bytes);
            while !stop_thread.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let data = data.clone();
                        thread::spawn(move || {
                            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                            let mut buffer = [0_u8; 4096];
                            let read = stream.read(&mut buffer).unwrap_or(0);
                            let request = String::from_utf8_lossy(&buffer[..read]).to_string();
                            let path = request
                                .lines()
                                .next()
                                .and_then(|line| line.split_whitespace().nth(1))
                                .unwrap_or("/");
                            let range_start = request
                                .lines()
                                .find_map(|line| {
                                    let lower = line.to_ascii_lowercase();
                                    lower.strip_prefix("range: bytes=").and_then(|rest| {
                                        rest.split('-').next().and_then(|n| n.parse::<usize>().ok())
                                    })
                                })
                                .unwrap_or(0);
                            if path == "/redirect" {
                                let _ = stream.write_all(
                                    b"HTTP/1.1 302 Found\r\nLocation: https://evil.example/file.zip\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                                );
                                return;
                            }
                            let start = range_start.min(data.len());
                            let body = &data[start..];
                            let status = if range_start > 0 {
                                "HTTP/1.1 206 Partial Content"
                            } else {
                                "HTTP/1.1 200 OK"
                            };
                            let header = format!(
                                "{status}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                                data.len()
                            );
                            let _ = stream.write_all(header.as_bytes());
                            if slow {
                                for chunk in body.chunks(4) {
                                    if stream.write_all(chunk).is_err() {
                                        break;
                                    }
                                    let _ = stream.flush();
                                    thread::sleep(Duration::from_millis(40));
                                }
                            } else {
                                let _ = stream.write_all(body);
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

impl Drop for FixtureServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn fixture_zip(entries: &[(&str, &[u8], u32)]) -> Vec<u8> {
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut cursor);
        for (name, bytes, mode) in entries {
            let options = zip::write::SimpleFileOptions::default().unix_permissions(*mode);
            writer.start_file(*name, options).expect("start file");
            writer.write_all(bytes).expect("write entry");
        }
        writer.finish().expect("finish zip");
    }
    cursor.into_inner()
}

fn temp_root(label: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "framekit-components-{label}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn manifest_for(url: String, zip: &[u8], sha: String) -> ComponentsManifest {
    ComponentsManifest {
        schema_version: 1,
        allowed_hosts: vec!["127.0.0.1".into()],
        components: vec![ComponentDef {
            id: "fake".into(),
            name: "Fake Engine".into(),
            version: "1.0.0".into(),
            license: "MIT".into(),
            source: "fixture".into(),
            install_bytes: 1024,
            executables: vec!["fake-tool".into()],
            artifacts: vec![ArtifactDef {
                target: Target::host(),
                url,
                size_bytes: zip.len() as u64,
                sha256: sha,
                archive: ArchiveKind::Zip,
                binary_name: None,
            }],
            files: Vec::new(),
        }],
    }
}

fn options() -> InstallOptions {
    InstallOptions {
        free_space_override: Some(1024 * 1024 * 1024),
        allow_insecure_loopback: true,
        resume: true,
    }
}

fn zip_sha(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(bytes);
    framekit_core::components::hex_encode(&digest)
}

#[test]
fn install_verifies_receipt_repairs_and_removes() {
    let zip = fixture_zip(&[("bin/fake-tool", b"#!/bin/sh\necho fake\n", 0o755)]);
    let sha = zip_sha(&zip);
    let server = FixtureServer::start(zip.clone(), false);
    let manifest = manifest_for(server.url("/fixture.zip"), &zip, sha);
    let root = temp_root("install");
    let manager = ComponentManager::new(manifest, root.join("components"));
    assert_eq!(manager.status("fake"), ComponentStatus::Missing);

    let cancel = AtomicBool::new(false);
    let mut phases = Vec::new();
    let installed = manager
        .install("fake", &options(), &cancel, |progress| {
            phases.push(progress.phase);
        })
        .expect("install succeeds");
    assert!(phases.contains(&InstallPhase::Downloading));
    assert!(phases.contains(&InstallPhase::Extracting));
    assert!(phases.contains(&InstallPhase::Finalizing));
    assert!(installed.dir.join(".framekit-component.json").is_file());
    let exe = installed
        .executable("fake-tool")
        .expect("exe")
        .to_path_buf();
    assert!(exe.is_file());
    assert_eq!(
        std::fs::read(&exe).expect("read exe"),
        b"#!/bin/sh\necho fake\n"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(&exe).expect("meta").permissions().mode();
        assert_eq!(mode & 0o111, 0o111, "executable bit set");
    }
    assert_eq!(
        sha256_file(&exe).expect("sha"),
        zip_sha(b"#!/bin/sh\necho fake\n")
    );

    let status = manager.status("fake");
    assert!(status.is_installed(), "status was {status:?}");
    assert!(manager.status_deep("fake").is_installed());
    assert!(manager.verify("fake").expect("verify"));

    // Corrupting the executable triggers repair, which reinstalls cleanly.
    std::fs::write(&exe, b"tampered").expect("corrupt");
    let status = manager.status_deep("fake");
    assert!(matches!(status, ComponentStatus::RepairNeeded { .. }));
    let repaired = manager
        .repair("fake", &options(), &cancel, |_| {})
        .expect("repair succeeds");
    assert!(repaired.executable("fake-tool").expect("exe").is_file());
    assert!(manager.status_deep("fake").is_installed());

    manager.remove("fake").expect("remove");
    assert_eq!(manager.status("fake"), ComponentStatus::Missing);
    assert!(!manager.components_dir().join("fake/1.0.0").exists());
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn tampered_checksum_aborts_and_cleans_partial_files() {
    let zip = fixture_zip(&[("fake-tool", b"binary", 0o755)]);
    let server = FixtureServer::start(zip.clone(), false);
    let manifest = manifest_for(server.url("/fixture.zip"), &zip, "0".repeat(64));
    let root = temp_root("tamper");
    let manager = ComponentManager::new(manifest, root.join("components"));
    let cancel = AtomicBool::new(false);
    let error = manager
        .install("fake", &options(), &cancel, |_| {})
        .expect_err("must reject checksum");
    assert!(matches!(error, ComponentError::ChecksumMismatch { .. }));
    assert!(matches!(manager.status("fake"), ComponentStatus::Missing));
    let leftovers: Vec<_> = std::fs::read_dir(root.join("components/fake"))
        .map(|entries| entries.flatten().map(|entry| entry.path()).collect())
        .unwrap_or_default();
    assert!(leftovers.is_empty(), "leftover files: {leftovers:?}");
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn cancel_stops_download_and_removes_part_file() {
    let zip = fixture_zip(&[("fake-tool", &vec![7_u8; 256 * 1024], 0o755)]);
    let sha = zip_sha(&zip);
    let server = FixtureServer::start(zip.clone(), true);
    let manifest = manifest_for(server.url("/fixture.zip"), &zip, sha);
    let root = temp_root("cancel");
    let manager = ComponentManager::new(manifest, root.join("components"));
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_cb = cancel.clone();
    let error = manager
        .install("fake", &options(), &cancel, move |progress| {
            if progress.phase == InstallPhase::Downloading && progress.downloaded_bytes > 0 {
                cancel_cb.store(true, Ordering::SeqCst);
            }
        })
        .expect_err("must cancel");
    assert!(matches!(error, ComponentError::Cancelled));
    assert!(matches!(manager.status("fake"), ComponentStatus::Missing));
    let leftovers: Vec<_> = std::fs::read_dir(root.join("components/fake"))
        .map(|entries| entries.flatten().map(|entry| entry.path()).collect())
        .unwrap_or_default();
    assert!(leftovers.is_empty(), "leftover files: {leftovers:?}");
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn disk_space_and_zip_slip_and_redirect_host_are_rejected() {
    let zip = fixture_zip(&[("../evil.sh", b"nope", 0o755)]);
    let sha = zip_sha(&zip);
    let server = FixtureServer::start(zip.clone(), false);
    let root = temp_root("guards");

    // Disk space.
    let manifest = manifest_for(server.url("/fixture.zip"), &zip, sha.clone());
    let manager = ComponentManager::new(manifest, root.join("components"));
    let mut tight = options();
    tight.free_space_override = Some(1);
    let error = manager
        .install("fake", &tight, &AtomicBool::new(false), |_| {})
        .expect_err("disk check");
    assert!(matches!(error, ComponentError::InsufficientDisk { .. }));

    // Zip slip.
    let error = manager
        .install("fake", &options(), &AtomicBool::new(false), |_| {})
        .expect_err("zip slip");
    assert!(matches!(error, ComponentError::UnsafeArchiveEntry(_)));
    assert!(!root.join("evil.sh").exists());
    assert!(!root.join("components/evil.sh").exists());

    // Redirect to a non-allowlisted host.
    let manifest_redirect = manifest_for(server.url("/redirect"), &zip, sha);
    let manager_redirect =
        ComponentManager::new(manifest_redirect, root.join("components-redirect"));
    let error = manager_redirect
        .install("fake", &options(), &AtomicBool::new(false), |_| {})
        .expect_err("redirect host");
    assert!(matches!(error, ComponentError::HostNotAllowed(_)));
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn bundled_manifest_pins_https_artifacts_for_every_target() {
    let manifest = ComponentsManifest::bundled().expect("bundled manifest parses");
    assert_eq!(manifest.schema_version, 1);
    for id in ["chromium", "ffmpeg"] {
        let def = manifest.component(id).expect("component exists");
        assert!(!def.version.is_empty());
        assert!(!def.license.is_empty());
        assert!(!def.executables.is_empty());
        for target in [
            Target::MacX64,
            Target::MacArm64,
            Target::LinuxX64,
            Target::WinX64,
        ] {
            let artifacts = def.artifacts_for(target);
            assert!(!artifacts.is_empty(), "{id} missing {target:?}");
            for artifact in artifacts {
                assert!(artifact.url.starts_with("https://"), "{}", artifact.url);
                assert!(artifact.size_bytes > 0);
                assert_eq!(artifact.sha256.len(), 64);
                assert!(artifact.sha256.chars().all(|ch| ch.is_ascii_hexdigit()));
                let host = url::Url::parse(&artifact.url)
                    .expect("url")
                    .host_str()
                    .expect("host")
                    .to_string();
                assert!(manifest.allowed_hosts.contains(&host), "{host} not allowed");
                if matches!(artifact.archive, ArchiveKind::Binary) {
                    assert!(artifact.binary_name.is_some());
                }
            }
        }
    }
    // Chrome's pinned version matches HyperFrames 0.10.63.
    assert_eq!(
        manifest.component("chromium").unwrap().version,
        "158.0.8127.107"
    );

    // Kokoro is a file-based component pinned to a Hugging Face revision.
    let kokoro = manifest.component("kokoro").expect("kokoro component");
    assert!(kokoro.artifacts.is_empty());
    assert!(!kokoro.files.is_empty());
    assert!(
        kokoro
            .source
            .contains("1939ad2a8e416c0acfeecc08a694d14ef25f2231")
    );
    for file in &kokoro.files {
        assert!(file.url.starts_with("https://"));
        assert!(
            file.url
                .contains("1939ad2a8e416c0acfeecc08a694d14ef25f2231")
        );
        assert!(file.size_bytes > 0);
        assert_eq!(file.sha256.len(), 64);
        assert!(file.sha256.chars().all(|ch| ch.is_ascii_hexdigit()));
        assert!(!file.path.starts_with('/') && !file.path.contains(".."));
        let host = url::Url::parse(&file.url)
            .expect("url")
            .host_str()
            .expect("host")
            .to_string();
        let host_lower = host.to_ascii_lowercase();
        assert!(
            manifest.allowed_hosts.iter().any(|entry| {
                entry == &host
                    || entry.strip_prefix('.').is_some_and(|suffix| {
                        host_lower == suffix.to_ascii_lowercase()
                            || host_lower.ends_with(&format!(".{}", suffix.to_ascii_lowercase()))
                    })
            }),
            "{host} not allowed"
        );
    }
}

/// Opt-in real download test: `cargo test -p framekit-core --test components_test real_install
/// -- --ignored --nocapture`. Downloads the real Chromium + FFmpeg artifacts and verifies the
/// installed executables run.
#[test]
#[ignore]
fn real_install_from_bundled_manifest() {
    let manifest = ComponentsManifest::bundled().expect("manifest");
    let root = temp_root("real-install");
    let manager = ComponentManager::new(manifest, root.join("components"));
    let cancel = AtomicBool::new(false);
    for id in ["chromium", "ffmpeg"] {
        let installed = manager
            .install(id, &InstallOptions::default(), &cancel, |_| {})
            .expect("real install succeeds");
        assert!(
            manager.status_deep(id).is_installed(),
            "{id} deep verification passed"
        );
        let exe_name = if id == "chromium" {
            "chrome-headless-shell"
        } else {
            "ffmpeg"
        };
        let exe = installed.executable(exe_name).expect("executable");
        let out = std::process::Command::new(exe)
            .arg(if id == "chromium" {
                "--version"
            } else {
                "-version"
            })
            .output()
            .expect("run installed executable");
        assert!(out.status.success(), "{id} executable ran");
        println!("{id}: {} bytes -> {}", installed.total_bytes, exe.display());
    }
    manager.remove("chromium").expect("remove chromium");
    manager.remove("ffmpeg").expect("remove ffmpeg");
    assert_eq!(manager.status("chromium"), ComponentStatus::Missing);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn unreachable_component_server_reports_download_error_without_writes() {
    // Pick a loopback port, then close it so connections are refused immediately.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    drop(listener);
    let root = temp_root("unreachable");
    let manifest = manifest_for(
        format!("http://127.0.0.1:{port}/fixture.zip"),
        b"unused",
        "0".repeat(64),
    );
    let manager = ComponentManager::new(manifest, root.join("components"));
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let started = std::time::Instant::now();
    let error = manager
        .install("fake", &options(), &cancel, |_| {})
        .expect_err("unreachable server should fail");
    let message = error.to_string().to_lowercase();
    assert!(
        message.contains("download") || message.contains("http") || message.contains("connect"),
        "unexpected error: {message}"
    );
    assert!(started.elapsed() < std::time::Duration::from_secs(30));
    let install_dir = manager.install_dir("fake").expect("install dir");
    assert!(!install_dir.join(".framekit-component.json").exists());
    let _ = std::fs::remove_dir_all(&root);
}
