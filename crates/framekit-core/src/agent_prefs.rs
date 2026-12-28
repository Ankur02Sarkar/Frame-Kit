//! Per-project agent metadata and transcript helpers (`.framekit/agent.json`,
//! `.framekit/sessions/<sessionId>.jsonl`). The agent-host sidecar writes these; the desktop
//! reads them to restore chat state when a project reopens.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{CoreError, CoreResult};
use crate::settings::write_atomic;

pub const AGENT_META_SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AgentPrefs {
    pub schema_version: u32,
    pub harness: Option<String>,
    pub model: Option<String>,
    pub session_id: Option<String>,
    pub updated_at: Option<String>,
    /// Whether Framekit base guidance has been delivered to the session.
    pub guidance_sent: Option<bool>,
    /// SHA-256 of the base guidance last delivered, so updated guidance resends once.
    pub guidance_fingerprint: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LoadedTranscript {
    pub prefs: AgentPrefs,
    /// Normalized events in order (whatever agent-host persisted).
    pub events: Vec<Value>,
    pub warnings: Vec<String>,
}

pub fn agent_meta_path(project_dir: &Path) -> PathBuf {
    project_dir.join(".framekit").join("agent.json")
}

pub fn safe_session_filename(session_id: &str) -> String {
    let cleaned: String = session_id
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.') {
                ch
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "session".to_string()
    } else {
        cleaned
    }
}

pub fn transcript_path(project_dir: &Path, session_id: &str) -> PathBuf {
    project_dir
        .join(".framekit")
        .join("sessions")
        .join(format!("{}.jsonl", safe_session_filename(session_id)))
}

/// Loads `.framekit/agent.json`; corrupt files yield `None` without touching disk.
pub fn load_agent_prefs(project_dir: &Path) -> Option<AgentPrefs> {
    let text = fs::read_to_string(agent_meta_path(project_dir)).ok()?;
    let prefs: AgentPrefs = serde_json::from_str(&text).ok()?;
    Some(prefs)
}

/// Atomically writes `.framekit/agent.json` (used by tests and tooling; agent-host writes its own).
pub fn write_agent_prefs(project_dir: &Path, prefs: &AgentPrefs) -> CoreResult<()> {
    let path = agent_meta_path(project_dir);
    fs::create_dir_all(path.parent().unwrap_or_else(|| Path::new(".")))
        .map_err(|error| CoreError::io(path.parent().unwrap_or(project_dir), error))?;
    let mut normalized = prefs.clone();
    normalized.schema_version = AGENT_META_SCHEMA_VERSION;
    let bytes =
        serde_json::to_vec_pretty(&normalized).map_err(|error| CoreError::json(&path, error))?;
    write_atomic(&path, &bytes)
}

/// Reads the transcript referenced by `.framekit/agent.json`. Malformed lines are skipped with
/// warnings; a missing transcript yields prefs plus no events.
pub fn load_transcript(project_dir: &Path) -> Option<LoadedTranscript> {
    let prefs = load_agent_prefs(project_dir)?;
    let session_id = prefs.session_id.as_deref()?;
    let mut loaded = LoadedTranscript {
        prefs: prefs.clone(),
        events: Vec::new(),
        warnings: Vec::new(),
    };
    let path = transcript_path(project_dir, session_id);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Some(loaded),
        Err(error) => {
            loaded
                .warnings
                .push(format!("Could not read transcript: {error}"));
            return Some(loaded);
        }
    };
    for (index, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        match serde_json::from_str::<Value>(trimmed) {
            Ok(Value::Object(map)) => loaded.events.push(Value::Object(map)),
            Ok(_) => loaded
                .warnings
                .push(format!("Transcript line {} is not an object", index + 1)),
            Err(error) => loaded
                .warnings
                .push(format!("Transcript line {} skipped: {error}", index + 1)),
        }
    }
    Some(loaded)
}

/// Parses a single transcript JSONL payload (exposed for tests and future importers).
pub fn parse_transcript_jsonl(text: &str) -> (Vec<Value>, Vec<String>) {
    let mut events = Vec::new();
    let mut warnings = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        match serde_json::from_str::<Value>(trimmed) {
            Ok(Value::Object(map)) => events.push(Value::Object(map)),
            _ => warnings.push(format!("Transcript line {} skipped", index + 1)),
        }
    }
    (events, warnings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_project(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "framekit-agent-prefs-{label}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(dir.join(".framekit/project.json").parent().unwrap()).expect("dir");
        dir
    }

    #[test]
    fn prefs_roundtrip_and_transcript_restore_skips_corrupt_lines() {
        let root = temp_project("roundtrip");
        let prefs = AgentPrefs {
            schema_version: 1,
            harness: Some("opencode".into()),
            model: Some("model-pro".into()),
            session_id: Some("sess_1".into()),
            updated_at: Some("2026-12-23T10:00:00Z".into()),
            guidance_sent: Some(true),
            guidance_fingerprint: Some("abc123".into()),
        };
        write_agent_prefs(&root, &prefs).expect("write");
        assert_eq!(load_agent_prefs(&root), Some(prefs.clone()));
        let raw: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(agent_meta_path(&root)).expect("agent meta"))
                .expect("json");
        assert_eq!(raw["guidanceSent"], true);
        assert_eq!(raw["guidanceFingerprint"], "abc123");
        let events = [
            r#"{"type":"user_prompt","text":"Hi","attachments":[]}"#,
            r#"{"type":"message_chunk","role":"assistant","text":"Hello"}"#,
            r#"{"type":"turn_complete","stopReason":"end_turn"}"#,
        ];
        let path = transcript_path(&root, "sess_1");
        fs::create_dir_all(path.parent().unwrap()).expect("sessions");
        fs::write(
            &path,
            format!(
                "{}\nnot-json\n[1,2]\n{}\n{}\n",
                events[0], events[1], events[2]
            ),
        )
        .expect("transcript");
        let loaded = load_transcript(&root).expect("loaded");
        assert_eq!(loaded.prefs.model.as_deref(), Some("model-pro"));
        assert_eq!(loaded.events.len(), 3);
        assert_eq!(loaded.events[0]["type"], "user_prompt");
        assert_eq!(loaded.events[2]["stopReason"], "end_turn");
        assert_eq!(loaded.warnings.len(), 2);
        assert!(loaded.warnings[0].contains("line 2"));
        fs::remove_dir_all(root).ok();
    }

    #[test]
    fn missing_or_corrupt_metadata_is_tolerated_and_session_filenames_are_safe() {
        let root = temp_project("missing");
        assert_eq!(load_agent_prefs(&root), None);
        assert!(load_transcript(&root).is_none());
        assert_eq!(safe_session_filename("../../abc/def"), ".._.._abc_def");
        assert_eq!(safe_session_filename(""), "session");
        fs::create_dir_all(root.join(".framekit")).expect("dir");
        fs::write(agent_meta_path(&root), "{broken").expect("corrupt");
        assert_eq!(load_agent_prefs(&root), None);
        assert!(load_transcript(&root).is_none());
        // Valid prefs without a transcript still return the prefs.
        write_agent_prefs(
            &root,
            &AgentPrefs {
                harness: Some("opencode".into()),
                session_id: Some("sess_missing".into()),
                ..AgentPrefs::default()
            },
        )
        .expect("write");
        let loaded = load_transcript(&root).expect("prefs only");
        assert!(loaded.events.is_empty());
        assert_eq!(loaded.warnings.len(), 0);
        fs::remove_dir_all(root).ok();
    }
}
