//! Background tts-host process supervisor (local Kokoro synthesis).

use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use framekit_core::bridge::{RpcError, RpcIncoming, decode_incoming, encode_request};
use serde_json::{Value, json};

#[derive(Debug)]
pub enum TtsBackgroundEvent {
    Response {
        tag: String,
        result: Result<Value, RpcError>,
    },
    Progress {
        job_id: String,
        phase: String,
        chunk: u32,
        chunk_total: u32,
        pct: f32,
    },
    Exited {
        message: String,
    },
}

pub enum TtsCommand {
    Request {
        tag: String,
        method: String,
        params: Value,
    },
}

#[derive(Clone)]
pub struct TtsClient {
    commands: Sender<TtsCommand>,
}

impl TtsClient {
    pub fn send(&self, tag: impl Into<String>, method: &str, params: Value) -> bool {
        self.commands
            .send(TtsCommand::Request {
                tag: tag.into(),
                method: method.to_string(),
                params,
            })
            .is_ok()
    }
}

#[derive(Clone, Debug)]
pub struct TtsLaunch {
    pub node_bin: String,
    pub entry: PathBuf,
    pub runtime_root: PathBuf,
    pub config: Value,
    pub log_path: PathBuf,
}

pub fn spawn_tts_worker(
    launch: TtsLaunch,
    events: Sender<TtsBackgroundEvent>,
) -> Result<TtsClient, String> {
    let (command_tx, command_rx) = mpsc::channel::<TtsCommand>();
    let worker_events = events.clone();
    thread::Builder::new()
        .name("framekit-tts-worker".into())
        .spawn(move || {
            if let Err(error) = run_worker(launch, worker_events, command_rx) {
                let _ = events.send(TtsBackgroundEvent::Exited {
                    message: error.clone(),
                });
            }
        })
        .map_err(|error| format!("could not start tts worker: {error}"))?;
    Ok(TtsClient {
        commands: command_tx,
    })
}

fn run_worker(
    launch: TtsLaunch,
    events: Sender<TtsBackgroundEvent>,
    commands: Receiver<TtsCommand>,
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
                "could not start Node 24 tts-host ({} {}): {error}",
                launch.node_bin,
                launch.entry.display()
            )
        })?;
    let stdin = child.stdin.take().ok_or("tts-host stdin unavailable")?;
    let stdout = child.stdout.take().ok_or("tts-host stdout unavailable")?;
    let stderr = child.stderr.take().ok_or("tts-host stderr unavailable")?;
    let log_path = launch.log_path.clone();
    thread::Builder::new()
        .name("framekit-tts-stderr".into())
        .spawn(move || log_stderr(stderr, log_path))
        .ok();

    let (line_tx, line_rx) = mpsc::channel::<String>();
    thread::Builder::new()
        .name("framekit-tts-stdout".into())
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
    let send_request = |writer: &mut ChildStdin,
                        pending: &mut HashMap<u64, String>,
                        next_id: &mut u64,
                        tag: String,
                        method: &str,
                        params: Value|
     -> Result<(), String> {
        let id = *next_id;
        *next_id += 1;
        let line = encode_request(id, method, Some(params)).map_err(|error| error.to_string())?;
        writer
            .write_all(line.as_bytes())
            .and_then(|()| writer.flush())
            .map_err(|error| format!("could not write to tts-host: {error}"))?;
        pending.insert(id, tag);
        Ok(())
    };

    send_request(
        &mut writer,
        &mut pending,
        &mut next_id,
        "__initialize__".into(),
        "initialize",
        launch.config.clone(),
    )?;

    loop {
        loop {
            match line_rx.try_recv() {
                Ok(line) => match decode_incoming(&line) {
                    Ok(RpcIncoming::Response { id, result }) => {
                        let tag = pending
                            .remove(&id)
                            .unwrap_or_else(|| format!("unknown-{id}"));
                        let _ = events.send(TtsBackgroundEvent::Response { tag, result });
                    }
                    Ok(RpcIncoming::Notification { method, params }) => {
                        if method == "tts.progress" {
                            let params = params.unwrap_or(Value::Null);
                            let _ = events.send(TtsBackgroundEvent::Progress {
                                job_id: params
                                    .get("jobId")
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_string(),
                                phase: params
                                    .get("phase")
                                    .and_then(Value::as_str)
                                    .unwrap_or("synthesizing")
                                    .to_string(),
                                chunk: params.get("chunk").and_then(Value::as_u64).unwrap_or(0)
                                    as u32,
                                chunk_total: params
                                    .get("chunkTotal")
                                    .and_then(Value::as_u64)
                                    .unwrap_or(0)
                                    as u32,
                                pct: params.get("pct").and_then(Value::as_f64).unwrap_or(0.0)
                                    as f32,
                            });
                        }
                    }
                    Err(_) => {}
                },
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => break,
            }
        }

        match commands.recv_timeout(Duration::from_millis(16)) {
            Ok(TtsCommand::Request {
                tag,
                method,
                params,
            }) => {
                if let Err(error) = send_request(
                    &mut writer,
                    &mut pending,
                    &mut next_id,
                    tag,
                    &method,
                    params,
                ) {
                    let _ = events.send(TtsBackgroundEvent::Exited { message: error });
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
            let _ = events.send(TtsBackgroundEvent::Exited {
                message: format!("tts-host exited ({status})"),
            });
            return Ok(());
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    Ok(())
}

fn log_stderr(stderr: impl std::io::Read, log_path: PathBuf) {
    if let Some(parent) = log_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let reader = BufReader::new(stderr);
    for line in reader.lines().map_while(Result::ok) {
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&log_path) {
            let _ = writeln!(file, "{line}");
        }
    }
}

/// Builds the initialize config for tts-host from the installed Kokoro component and catalog.
pub fn tts_config(
    data_dir: &std::path::Path,
    installed_dir: Option<&PathBuf>,
    expected_files: &[String],
    catalog: &framekit_core::tts::VoiceCatalog,
    app_default_voice: &str,
) -> Value {
    let cache_dir = data_dir.join("runtime").join("tts-cache");
    let mut config = json!({
        "protocolVersion": framekit_core::BRIDGE_PROTOCOL_VERSION,
        "clientVersion": framekit_core::APP_VERSION,
        "dataDir": data_dir.display().to_string(),
        "catalog": catalog,
        "defaultVoice": app_default_voice,
        "cacheDir": cache_dir.display().to_string(),
    });
    if let Some(dir) = installed_dir {
        config["dir"] = json!(dir.display().to_string());
        config["expectedFiles"] = json!(expected_files);
    }
    config
}
