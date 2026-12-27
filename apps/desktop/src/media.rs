//! Background media-host process supervisor and shared background event channel.

use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use framekit_core::bridge::{RpcError, RpcIncoming, decode_incoming, encode_request};
use framekit_core::components::{
    ComponentError, ComponentStatus, InstallProgress, InstalledComponent,
};
use serde_json::{Value, json};

/// Events delivered from background workers (media-host process, component installs) to the UI.
#[derive(Debug)]
pub enum BackgroundEvent {
    MediaResponse {
        tag: String,
        result: Result<Value, RpcError>,
    },
    RenderProgress {
        host_job_id: String,
        phase: String,
        pct: Option<f32>,
    },
    MediaHostExited {
        message: String,
    },
    MediaHostUnavailable {
        message: String,
    },
    ComponentProgress {
        component: String,
        progress: InstallProgress,
    },
    ComponentDone {
        component: String,
        result: Result<InstalledComponent, ComponentError>,
    },
    ComponentAudit {
        chromium: Box<ComponentStatus>,
        ffmpeg: Box<ComponentStatus>,
        kokoro: Box<ComponentStatus>,
    },
    ComponentVerifyDone {
        component: String,
        status: ComponentStatus,
    },
    DiagnosticsReady {
        text: String,
    },
}

pub enum MediaCommand {
    Request {
        tag: String,
        method: String,
        params: Value,
    },
}

#[derive(Clone)]
pub struct MediaClient {
    commands: Sender<MediaCommand>,
}

impl MediaClient {
    #[cfg(test)]
    pub fn test_channel() -> (Self, Receiver<MediaCommand>) {
        let (commands, receiver) = mpsc::channel();
        (Self { commands }, receiver)
    }

    pub fn send(&self, tag: impl Into<String>, method: &str, params: Value) -> bool {
        self.commands
            .send(MediaCommand::Request {
                tag: tag.into(),
                method: method.to_string(),
                params,
            })
            .is_ok()
    }
}

/// Inputs needed to launch the Node 24 media-host sidecar.
#[derive(Clone, Debug)]
pub struct MediaLaunch {
    pub node_bin: String,
    pub entry: PathBuf,
    pub runtime_root: PathBuf,
    pub config: Value,
    pub log_path: PathBuf,
}

/// Spawns the media-host worker thread. It owns the Node child process, writes stdin requests
/// from UI commands, and forwards stdout JSON-RPC frames as `BackgroundEvent`s.
pub fn spawn_media_worker(
    launch: MediaLaunch,
    events: Sender<BackgroundEvent>,
) -> Result<MediaClient, String> {
    let (command_tx, command_rx) = mpsc::channel::<MediaCommand>();
    let worker_events = events.clone();
    thread::Builder::new()
        .name("framekit-media-worker".into())
        .spawn(move || {
            if let Err(error) = run_worker(launch, worker_events, command_rx) {
                let _ = events.send(BackgroundEvent::MediaHostUnavailable {
                    message: error.clone(),
                });
                let _ = events.send(BackgroundEvent::MediaHostExited { message: error });
            }
        })
        .map_err(|error| format!("could not start media worker: {error}"))?;
    Ok(MediaClient {
        commands: command_tx,
    })
}

fn run_worker(
    launch: MediaLaunch,
    events: Sender<BackgroundEvent>,
    commands: Receiver<MediaCommand>,
) -> Result<(), String> {
    let mut child: Child = Command::new(&launch.node_bin)
        .arg(&launch.entry)
        .current_dir(&launch.runtime_root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| {
            format!(
                "could not start Node 24 media-host ({} {}): {error}",
                launch.node_bin,
                launch.entry.display()
            )
        })?;
    let stdin = child.stdin.take().ok_or("media-host stdin unavailable")?;
    let stdout = child.stdout.take().ok_or("media-host stdout unavailable")?;
    let stderr = child.stderr.take().ok_or("media-host stderr unavailable")?;
    let log_path = launch.log_path.clone();
    thread::Builder::new()
        .name("framekit-media-stderr".into())
        .spawn(move || log_stderr(stderr, log_path))
        .ok();

    let (line_tx, line_rx) = mpsc::channel::<String>();
    thread::Builder::new()
        .name("framekit-media-stdout".into())
        .spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines() {
                match line {
                    Ok(line) => {
                        if !line.trim().is_empty() && line_tx.send(line).is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
        })
        .ok();

    let mut writer = stdin;
    let mut next_id: u64 = 1;
    let mut pending: HashMap<u64, String> = HashMap::new();
    let mut send_request = |writer: &mut ChildStdin,
                            pending: &mut HashMap<u64, String>,
                            tag: String,
                            method: &str,
                            params: Value|
     -> Result<(), String> {
        let id = next_id;
        next_id += 1;
        let line = encode_request(id, method, Some(params)).map_err(|error| error.to_string())?;
        writer
            .write_all(line.as_bytes())
            .and_then(|()| writer.flush())
            .map_err(|error| format!("could not write to media-host: {error}"))?;
        pending.insert(id, tag);
        Ok(())
    };

    send_request(
        &mut writer,
        &mut pending,
        "__initialize__".into(),
        "initialize",
        launch.config.clone(),
    )?;

    loop {
        // Drain any incoming stdout lines first.
        loop {
            match line_rx.try_recv() {
                Ok(line) => match decode_incoming(&line) {
                    Ok(RpcIncoming::Response { id, result }) => {
                        let tag = pending
                            .remove(&id)
                            .unwrap_or_else(|| format!("unknown-{id}"));
                        let _ = events.send(BackgroundEvent::MediaResponse { tag, result });
                    }
                    Ok(RpcIncoming::Notification { method, params }) => {
                        if method == "render.progress" {
                            let params = params.unwrap_or(Value::Null);
                            let host_job_id = params
                                .get("jobId")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string();
                            let phase = params
                                .get("phase")
                                .and_then(Value::as_str)
                                .unwrap_or("render")
                                .to_string();
                            let _ = events.send(BackgroundEvent::RenderProgress {
                                host_job_id,
                                phase,
                                pct: params
                                    .get("pct")
                                    .and_then(Value::as_f64)
                                    .map(|value| value as f32),
                            });
                        }
                    }
                    Err(_) => {
                        // Ignore non-protocol stdout lines; logs belong on stderr.
                    }
                },
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => break,
            }
        }

        match commands.recv_timeout(Duration::from_millis(16)) {
            Ok(MediaCommand::Request {
                tag,
                method,
                params,
            }) => {
                if let Err(error) = send_request(&mut writer, &mut pending, tag, &method, params) {
                    let _ = events.send(BackgroundEvent::MediaHostExited { message: error });
                    break;
                }
            }
            Err(RecvTimeoutError::Disconnected) => {
                drop(writer);
                let _ = child.kill();
                let _ = child.wait();
                return Ok(());
            }
            Err(RecvTimeoutError::Timeout) => {}
        }

        if let Ok(Some(status)) = child.try_wait() {
            let _ = events.send(BackgroundEvent::MediaHostExited {
                message: format!("media-host exited ({status})"),
            });
            return Ok(());
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    Ok(())
}

fn log_stderr(stderr: impl std::io::Read, log_path: PathBuf) {
    let reader = BufReader::new(stderr);
    for line in reader.lines().map_while(Result::ok) {
        let _ = framekit_core::logging::append_log_line(&log_path, &line);
    }
}

/// Builds the initialize configuration for media-host from installed components.
pub fn media_config(
    chrome: Option<&PathBuf>,
    ffmpeg: Option<&PathBuf>,
    ffprobe: Option<&PathBuf>,
    cache_dir: &std::path::Path,
    extract_cache_dir: &std::path::Path,
    live_dir: &std::path::Path,
) -> Value {
    let mut components = BTreeMap::new();
    if let Some(path) = chrome {
        components.insert("chromePath", json!(path));
    }
    if let Some(path) = ffmpeg {
        components.insert("ffmpegPath", json!(path));
    }
    if let Some(path) = ffprobe {
        components.insert("ffprobePath", json!(path));
    }
    json!({
        "protocolVersion": framekit_core::BRIDGE_PROTOCOL_VERSION,
        "clientVersion": framekit_core::APP_VERSION,
        "components": components,
        "cacheDir": cache_dir.display().to_string(),
        "extractCacheDir": extract_cache_dir.display().to_string(),
        "liveDir": live_dir.display().to_string(),
    })
}
