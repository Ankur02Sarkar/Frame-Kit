//! Background agent-host supervisor and DTOs for harness cards, catalogs, sessions and events.

use std::collections::BTreeMap;
use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use framekit_core::bridge::{RpcError, RpcIncoming, decode_incoming, encode_request};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const AGENT_AUTH_REQUIRED: i64 = -32030;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct HarnessCard {
    pub id: String,
    pub name: String,
    pub description: String,
    pub state: String,
    pub installed: bool,
    pub path: Option<String>,
    pub version: Option<String>,
    pub minimum_version: String,
    pub tested_version: String,
    pub install_command: String,
    pub update_command: String,
    pub sign_in_command: Option<String>,
    pub docs_url: String,
    pub can_sign_in: bool,
    pub can_locate: bool,
    pub can_logout: bool,
    pub status_message: String,
    pub auth_state: Option<String>,
    pub account_labels: Vec<String>,
    pub model_count: u32,
    pub current_model: Option<String>,
    pub catalog_updated_at: Option<String>,
    pub catalog_revision: u32,
    pub catalog_error: Option<String>,
    pub next_retry_at: Option<String>,
    pub searched_paths: Vec<String>,
    pub diagnostics: Vec<String>,
    pub last_error: Option<String>,
    pub sign_in_active: bool,
}

impl HarnessCard {
    pub fn is_ready(&self) -> bool {
        self.state == "ready"
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ConfigChoice {
    pub value: String,
    pub name: String,
    pub description: Option<String>,
    pub group: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ConfigOption {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub category: Option<String>,
    #[serde(rename = "type")]
    pub option_type: String,
    pub current_value: Value,
    pub options: Vec<ConfigChoice>,
}

impl ConfigOption {
    pub fn current_string(&self) -> String {
        match &self.current_value {
            Value::String(value) => value.clone(),
            Value::Bool(value) => value.to_string(),
            other => other.to_string(),
        }
    }

    pub fn current_bool(&self) -> bool {
        self.current_value.as_bool().unwrap_or(false)
    }

    pub fn current_label(&self) -> String {
        if self.option_type == "boolean" {
            return if self.current_bool() { "On" } else { "Off" }.to_string();
        }
        let current = self.current_string();
        self.options
            .iter()
            .find(|choice| choice.value == current)
            .map(|choice| choice.name.clone())
            .unwrap_or(current)
    }

    pub fn short_name(&self) -> &str {
        match self.id.as_str() {
            "model" => "Model",
            "mode" => "Mode",
            "thought_level" => "Thinking",
            "speed" => "Speed",
            _ => &self.name,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ModelCatalog {
    pub harness: String,
    pub revision: u32,
    pub updated_at: Option<String>,
    pub error: Option<String>,
    pub failure_count: u32,
    pub next_retry_at: Option<String>,
    pub config_options: Vec<ConfigOption>,
    pub model_option_id: Option<String>,
    pub current_model: Option<String>,
    pub model_count: u32,
    pub from_cache: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct HarnessScan {
    pub harnesses: Vec<HarnessCard>,
    pub scanned_at: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct OpenSessionResult {
    pub session_id: String,
    pub harness: String,
    pub model: Option<String>,
    pub config_options: Vec<ConfigOption>,
    pub resumed: bool,
    pub display_command: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AttachmentRef {
    pub kind: String,
    pub path: Option<String>,
    pub url: Option<String>,
    pub name: Option<String>,
    pub mime_type: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct PermissionOptionDto {
    pub option_id: String,
    pub name: String,
    pub kind: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct PermissionToolCall {
    pub tool_call_id: String,
    pub title: String,
    pub kind: Option<String>,
    pub status: Option<String>,
    pub raw_input: Option<Value>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct PlanEntryDto {
    pub content: String,
    pub priority: String,
    pub status: String,
}

/// One normalized session event (matches `services/runtime/src/agent/session.ts`).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AgentEvent {
    #[serde(rename = "type")]
    pub event_type: String,
    pub role: Option<String>,
    pub text: Option<String>,
    pub message_id: Option<String>,
    pub tool_call_id: Option<String>,
    pub title: Option<String>,
    #[serde(rename = "kind")]
    pub tool_kind: Option<String>,
    pub status: Option<String>,
    pub raw_input: Option<Value>,
    pub raw_output: Option<Value>,
    pub content: Option<Value>,
    pub entries: Vec<PlanEntryDto>,
    pub config_options: Vec<ConfigOption>,
    pub permission_id: Option<String>,
    pub option_id: Option<String>,
    pub outcome: Option<String>,
    pub tool_call: Option<PermissionToolCall>,
    pub options: Vec<PermissionOptionDto>,
    pub current_mode_id: Option<String>,
    pub used: Option<u64>,
    pub size: Option<u64>,
    pub stop_reason: Option<String>,
    pub code: Option<String>,
    pub message: Option<String>,
    pub stderr_tail: Option<String>,
    pub level: Option<String>,
    pub attachments: Vec<AttachmentRef>,
    pub at: Option<String>,
    pub raw_kind: Option<String>,
}

impl AgentEvent {
    pub fn text_str(&self) -> &str {
        self.text.as_deref().unwrap_or("")
    }
}

/// Background events from the agent-host worker thread.
#[derive(Debug)]
pub enum AgentBackgroundEvent {
    Response {
        tag: String,
        result: Result<Value, RpcError>,
    },
    Notification {
        method: String,
        params: Value,
    },
    Exited {
        message: String,
    },
    Unavailable {
        message: String,
    },
}

pub enum AgentCommand {
    Request {
        tag: String,
        method: String,
        params: Value,
    },
}

#[derive(Clone)]
pub struct AgentClient {
    commands: Sender<AgentCommand>,
}
#[cfg(test)]
impl AgentClient {
    /// Test seam: builds a connected client whose outgoing commands can be inspected.
    pub fn test_channel() -> (Self, Receiver<AgentCommand>) {
        let (tx, rx) = mpsc::channel();
        (Self { commands: tx }, rx)
    }
}

impl AgentClient {
    pub fn send(&self, tag: impl Into<String>, method: &str, params: Value) -> bool {
        self.commands
            .send(AgentCommand::Request {
                tag: tag.into(),
                method: method.to_string(),
                params,
            })
            .is_ok()
    }
}

#[derive(Clone, Debug)]
pub struct AgentLaunch {
    pub node_bin: String,
    pub entry: PathBuf,
    pub runtime_root: PathBuf,
    pub config: Value,
    pub log_path: PathBuf,
}

pub fn spawn_agent_worker(
    launch: AgentLaunch,
    events: Sender<AgentBackgroundEvent>,
) -> Result<AgentClient, String> {
    let (command_tx, command_rx) = mpsc::channel::<AgentCommand>();
    let worker_events = events.clone();
    thread::Builder::new()
        .name("framekit-agent-worker".into())
        .spawn(move || {
            if let Err(error) = run_worker(launch, worker_events, command_rx) {
                let _ = events.send(AgentBackgroundEvent::Unavailable {
                    message: error.clone(),
                });
                let _ = events.send(AgentBackgroundEvent::Exited { message: error });
            }
        })
        .map_err(|error| format!("could not start agent worker: {error}"))?;
    Ok(AgentClient {
        commands: command_tx,
    })
}

fn run_worker(
    launch: AgentLaunch,
    events: Sender<AgentBackgroundEvent>,
    commands: Receiver<AgentCommand>,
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
                "could not start Node 24 agent-host ({} {}): {error}",
                launch.node_bin,
                launch.entry.display()
            )
        })?;
    let stdin = child.stdin.take().ok_or("agent-host stdin unavailable")?;
    let stdout = child.stdout.take().ok_or("agent-host stdout unavailable")?;
    let stderr = child.stderr.take().ok_or("agent-host stderr unavailable")?;
    let log_path = launch.log_path.clone();
    thread::Builder::new()
        .name("framekit-agent-stderr".into())
        .spawn(move || log_stderr(stderr, log_path))
        .ok();

    let (line_tx, line_rx) = mpsc::channel::<String>();
    thread::Builder::new()
        .name("framekit-agent-stdout".into())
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

    let mut writer: ChildStdin = stdin;
    let mut next_id: u64 = 1;
    let mut pending: BTreeMap<u64, String> = BTreeMap::new();
    let mut send_request = |writer: &mut ChildStdin,
                            pending: &mut BTreeMap<u64, String>,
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
            .map_err(|error| format!("could not write to agent-host: {error}"))?;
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
        loop {
            match line_rx.try_recv() {
                Ok(line) => match decode_incoming(&line) {
                    Ok(RpcIncoming::Response { id, result }) => {
                        let tag = pending
                            .remove(&id)
                            .unwrap_or_else(|| format!("unknown-{id}"));
                        let _ = events.send(AgentBackgroundEvent::Response { tag, result });
                    }
                    Ok(RpcIncoming::Notification { method, params }) => {
                        let _ = events.send(AgentBackgroundEvent::Notification {
                            method,
                            params: params.unwrap_or(Value::Null),
                        });
                    }
                    Err(_) => {}
                },
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => break,
            }
        }

        match commands.recv_timeout(Duration::from_millis(16)) {
            Ok(AgentCommand::Request {
                tag,
                method,
                params,
            }) => {
                if let Err(error) = send_request(&mut writer, &mut pending, tag, &method, params) {
                    let _ = events.send(AgentBackgroundEvent::Exited { message: error });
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
            let _ = events.send(AgentBackgroundEvent::Exited {
                message: format!("agent-host exited ({status})"),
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

pub fn agent_config(
    data_dir: &std::path::Path,
    guidance_path: &std::path::Path,
    resources_dir: &std::path::Path,
    overrides: &BTreeMap<String, String>,
) -> Value {
    json!({
        "dataDir": data_dir.display().to_string(),
        "guidancePath": guidance_path.display().to_string(),
        "resourcesDir": resources_dir.display().to_string(),
        "harnessOverrides": overrides,
        "protocolVersion": framekit_core::BRIDGE_PROTOCOL_VERSION,
        "clientVersion": framekit_core::APP_VERSION,
    })
}

/// Convenience conversions for building request params.
pub fn value_from_serde<T: Serialize>(value: &T) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}
