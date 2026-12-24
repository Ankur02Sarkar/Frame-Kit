//! Agent context payload: project facts, active skill catalogue, references and TTS status,
//! rendered as a deterministic `<framekit_context>` block plus a fingerprint/snapshot used by
//! agent-host to send change notes only when something actually changed.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::project::ProjectMeta;
use crate::skills::{SkillCatalogue, SkillEntry, load_catalogue};
use crate::templates::{TemplateVariableType, format_value_for_context, load_template_record};

pub const CONTEXT_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextSkill {
    pub uid: String,
    pub name: String,
    pub title: String,
    pub description: String,
    pub version: Option<String>,
    pub tools: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextReference {
    pub name: String,
    pub kind: String,
    pub path: String,
    pub size_bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TtsContext {
    pub installed: bool,
    pub status: String,
    pub default_voice: Option<String>,
    #[serde(default)]
    pub engine: Option<String>,
    #[serde(default)]
    pub voice_name: Option<String>,
    #[serde(default)]
    pub voices_count: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextTemplateValue {
    pub id: String,
    pub label: String,
    pub kind: TemplateVariableType,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextTemplate {
    pub id: String,
    pub name: String,
    pub version: String,
    pub values: Vec<ContextTemplateValue>,
}

fn format_record_value(kind: TemplateVariableType, value: &serde_json::Value) -> String {
    match kind {
        TemplateVariableType::Boolean => match value.as_bool() {
            Some(true) => "Yes".into(),
            Some(false) => "No".into(),
            None => value.to_string(),
        },
        TemplateVariableType::Media => value.as_str().unwrap_or_default().to_string(),
        _ => match value {
            serde_json::Value::String(text) => text.clone(),
            other => other.to_string(),
        },
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextSnapshot {
    pub project_id: String,
    pub name: String,
    pub aspect: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub duration: f64,
    pub skills: Vec<ContextSkill>,
    pub tts: TtsContext,
    pub references: Vec<ContextReference>,
    pub selection: Option<String>,
    pub model: Option<String>,
    #[serde(default)]
    pub template: Option<ContextTemplate>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentContext {
    pub version: u32,
    pub fingerprint: String,
    pub snapshot: ContextSnapshot,
    pub block: String,
}

fn extension_kind(name: &str) -> &'static str {
    let lower = name.to_ascii_lowercase();
    let extension = lower.rsplit('.').next().unwrap_or("");
    match extension {
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "svg" => "image",
        "mp4" | "mov" | "webm" | "mkv" => "video",
        "wav" | "mp3" | "m4a" | "flac" | "ogg" | "aac" => "audio",
        _ => "file",
    }
}

fn collect_references(project_dir: &Path) -> Vec<ContextReference> {
    let root = project_dir.join("references");
    let mut out = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(metadata) = fs::symlink_metadata(&path) else {
                continue;
            };
            if metadata.is_dir() {
                stack.push(path);
                continue;
            }
            if !metadata.is_file() {
                continue;
            }
            let relative = path
                .strip_prefix(project_dir)
                .map(|value| value.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|_| path.display().to_string());
            let name = entry.file_name().to_string_lossy().to_string();
            let kind = extension_kind(&name).to_string();
            out.push(ContextReference {
                name,
                kind,
                path: relative,
                size_bytes: metadata.len(),
            });
        }
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

fn context_skill(entry: &SkillEntry) -> ContextSkill {
    ContextSkill {
        uid: entry.uid.clone(),
        name: entry.name.clone(),
        title: entry.title.clone(),
        description: entry.description.clone(),
        version: entry.version.clone(),
        tools: entry.tools.clone(),
    }
}

/// Deterministic fingerprint over the snapshot (volatile fields such as model excluded from
/// change notes by the caller if needed).
pub fn fingerprint(snapshot: &ContextSnapshot) -> String {
    let bytes = serde_json::to_vec(snapshot).unwrap_or_default();
    let digest = Sha256::digest(&bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

pub fn render_context_block(snapshot: &ContextSnapshot) -> String {
    let mut out = String::new();
    out.push_str("<framekit_context>\n");
    out.push_str(&format!(
        "Project: {} ({}, {}x{}, {} fps, {} s)\n",
        snapshot.name,
        snapshot.aspect,
        snapshot.width,
        snapshot.height,
        snapshot.fps,
        crate::scaffold::format_duration(snapshot.duration)
    ));
    out.push_str("Files: AGENTS.md (project brief), design.md (style brief), index.html (root composition)\n");
    if let Some(template) = &snapshot.template {
        out.push_str(&format!(
            "Template: {} ({} v{}) — preserve these values unless the user asks to change them:\n",
            template.name, template.id, template.version
        ));
        for value in &template.values {
            out.push_str(&format!(
                "- {} ({}): {}\n",
                value.label, value.id, value.value
            ));
        }
    }
    out.push_str("Active skills (call `framekit skill get <uid>` for the full instructions):\n");
    for skill in &snapshot.skills {
        let version = skill
            .version
            .as_ref()
            .map(|value| format!(" v{value}"))
            .unwrap_or_default();
        out.push_str(&format!(
            "- {} — {}{} · {}\n",
            skill.uid, skill.title, version, skill.description
        ));
    }
    out.push_str(SkillCatalogue::policy_line());
    out.push('\n');
    if snapshot.tts.installed {
        let engine = snapshot
            .tts
            .engine
            .clone()
            .unwrap_or_else(|| "Kokoro-82M q8".into());
        let voice = match (&snapshot.tts.default_voice, &snapshot.tts.voice_name) {
            (Some(id), Some(name)) => format!("{id} ({name})"),
            (Some(id), None) => id.clone(),
            (None, _) => "no default voice".into(),
        };
        let voices = snapshot
            .tts
            .voices_count
            .map(|count| format!(" · {count} English voices"))
            .unwrap_or_default();
        out.push_str(&format!(
            "TTS: installed · {engine} · default voice {voice}{voices}\n"
        ));
        out.push_str(
            "TTS command: framekit tts \"text\" --voice default --output assets/voice/<name>.wav --json (or omit --voice for the default). Insert voiceovers as a root-level <audio id=\"voice-…\" class=\"clip\" src=\"assets/voice/…\" data-start=\"0\" data-duration=\"<seconds>\" data-track-index=\"<free lane>\" data-volume=\"1\"></audio>. Never run `npx hyperframes tts` or `framekit hf tts`.\n",
        );
    } else {
        out.push_str(&format!(
            "TTS: Not installed ({}). Do not promise voiceovers; tell the user to install Kokoro in Voices.\n",
            snapshot.tts.status
        ));
    }
    if snapshot.references.is_empty() {
        out.push_str("References: none\n");
    } else {
        out.push_str("References:\n");
        for reference in &snapshot.references {
            out.push_str(&format!(
                "- {} ({}, {} bytes)\n",
                reference.path, reference.kind, reference.size_bytes
            ));
        }
    }
    match &snapshot.selection {
        Some(selection) if !selection.trim().is_empty() => {
            out.push_str(&format!("Timeline selection: {selection}\n"));
        }
        _ => out.push_str("Timeline selection: none\n"),
    }
    out.push_str("</framekit_context>");
    out
}

/// Builds the current context for a project, including real local TTS availability.
pub fn build_agent_context(
    project_dir: &Path,
    data_dir: &Path,
    app_resources: Option<&Path>,
    selection: Option<&str>,
    model: Option<&str>,
) -> Option<AgentContext> {
    let meta = ProjectMeta::load_from(project_dir).ok()?;
    let catalogue = load_catalogue(data_dir, app_resources, Some(project_dir));
    let (width, height) = meta.resolution();
    let skills = catalogue
        .active_entries()
        .into_iter()
        .map(context_skill)
        .collect();
    let references = collect_references(project_dir);
    let template = load_template_record(project_dir).map(|record| ContextTemplate {
        id: record.template_id,
        name: record.template_name,
        version: record.template_version,
        values: record
            .variables
            .into_iter()
            .map(|variable| ContextTemplateValue {
                id: variable.id,
                label: variable.label,
                kind: variable.kind,
                value: format_value_for_context(&format_record_value(
                    variable.kind,
                    &variable.value,
                )),
            })
            .collect(),
    });
    let tts_context = {
        let catalog = crate::tts::VoiceCatalog::from_resources(app_resources);
        let app_settings = crate::settings::SettingsStore::new(data_dir.join("settings.json"))
            .load()
            .settings;
        let state = crate::tts::detect_tts_status(data_dir);
        match state {
            crate::tts::TtsState::Installed { voice_count, .. } => {
                let voice = crate::tts::resolve_voice(
                    &catalog,
                    None,
                    meta.default_voice.as_deref(),
                    Some(&app_settings.default_voice),
                );
                let info = catalog.voice(&voice);
                TtsContext {
                    installed: true,
                    status: "installed".into(),
                    default_voice: Some(voice),
                    engine: Some(catalog.engine.clone()),
                    voice_name: info.map(|voice| voice.name.clone()),
                    voices_count: Some(voice_count as u32),
                }
            }
            crate::tts::TtsState::RepairNeeded { reason } => TtsContext {
                installed: false,
                status: format!("repair needed: {reason}"),
                default_voice: None,
                engine: Some(catalog.engine.clone()),
                voice_name: None,
                voices_count: None,
            },
            crate::tts::TtsState::Missing => TtsContext {
                installed: false,
                status: "not installed".into(),
                default_voice: None,
                engine: Some(catalog.engine.clone()),
                voice_name: None,
                voices_count: None,
            },
        }
    };
    let snapshot = ContextSnapshot {
        project_id: meta.id.clone(),
        name: meta.name.clone(),
        aspect: meta.aspect.to_string(),
        width,
        height,
        fps: meta.fps,
        duration: meta.duration,
        skills,
        tts: tts_context,
        references,
        selection: selection.map(str::to_string),
        model: model.map(str::to_string),
        template,
    };
    let fingerprint = fingerprint(&snapshot);
    let block = render_context_block(&snapshot);
    Some(AgentContext {
        version: CONTEXT_VERSION,
        fingerprint,
        snapshot,
        block,
    })
}

/// Serializes a context for JSON-RPC params.
pub fn context_to_value(context: &AgentContext) -> serde_json::Value {
    serde_json::to_value(context).unwrap_or(serde_json::Value::Null)
}

#[derive(Clone, Debug, Default)]
pub struct ContextDiff {
    pub changed: bool,
    pub lines: Vec<String>,
}

/// Human-readable change lines between two snapshots; used by tests and the desktop preview.
pub fn diff_context(previous: &ContextSnapshot, next: &ContextSnapshot) -> ContextDiff {
    let mut lines = Vec::new();
    if previous.name != next.name {
        lines.push(format!(
            "Project renamed: {} → {}",
            previous.name, next.name
        ));
    }
    if previous.aspect != next.aspect
        || previous.width != next.width
        || previous.height != next.height
        || previous.fps != next.fps
        || (previous.duration - next.duration).abs() > 0.001
    {
        lines.push(format!(
            "Project settings: {} {}x{} {} fps {} s → {} {}x{} {} fps {} s",
            previous.aspect,
            previous.width,
            previous.height,
            previous.fps,
            crate::scaffold::format_duration(previous.duration),
            next.aspect,
            next.width,
            next.height,
            next.fps,
            crate::scaffold::format_duration(next.duration)
        ));
    }
    let prev_skills: BTreeMap<&str, &ContextSkill> = previous
        .skills
        .iter()
        .map(|skill| (skill.uid.as_str(), skill))
        .collect();
    let next_skills: BTreeMap<&str, &ContextSkill> = next
        .skills
        .iter()
        .map(|skill| (skill.uid.as_str(), skill))
        .collect();
    let added: Vec<&str> = next_skills
        .keys()
        .filter(|uid| !prev_skills.contains_key(*uid))
        .copied()
        .collect();
    let removed: Vec<&str> = prev_skills
        .keys()
        .filter(|uid| !next_skills.contains_key(*uid))
        .copied()
        .collect();
    if !added.is_empty() {
        lines.push(format!("Skills enabled: {}", added.join(", ")));
    }
    if !removed.is_empty() {
        lines.push(format!("Skills disabled/removed: {}", removed.join(", ")));
    }
    for (uid, skill) in &next_skills {
        if let Some(old) = prev_skills.get(uid)
            && (old.description != skill.description
                || old.version != skill.version
                || old.title != skill.title)
        {
            lines.push(format!("Skill updated: {uid}"));
        }
    }
    if previous.tts != next.tts {
        if previous.tts.installed != next.tts.installed {
            lines.push(format!(
                "TTS: {} → {}",
                if previous.tts.installed {
                    "installed"
                } else {
                    "not installed"
                },
                if next.tts.installed {
                    next.tts.default_voice.as_deref().unwrap_or("installed")
                } else {
                    "not installed"
                }
            ));
        } else if previous.tts.default_voice != next.tts.default_voice {
            lines.push(format!(
                "TTS default voice: {} → {}",
                previous.tts.default_voice.as_deref().unwrap_or("none"),
                next.tts.default_voice.as_deref().unwrap_or("none")
            ));
        } else if previous.tts.status != next.tts.status {
            lines.push(format!(
                "TTS status: {} → {}",
                previous.tts.status, next.tts.status
            ));
        }
    }
    let prev_refs: Vec<&str> = previous
        .references
        .iter()
        .map(|reference| reference.path.as_str())
        .collect();
    let next_refs: Vec<&str> = next
        .references
        .iter()
        .map(|reference| reference.path.as_str())
        .collect();
    if prev_refs != next_refs {
        let added: Vec<&str> = next_refs
            .iter()
            .filter(|path| !prev_refs.contains(path))
            .copied()
            .collect();
        let removed: Vec<&str> = prev_refs
            .iter()
            .filter(|path| !next_refs.contains(path))
            .copied()
            .collect();
        if !added.is_empty() {
            lines.push(format!("References added: {}", added.join(", ")));
        }
        if !removed.is_empty() {
            lines.push(format!("References removed: {}", removed.join(", ")));
        }
    }
    if previous.selection != next.selection {
        lines.push(format!(
            "Timeline selection: {} → {}",
            previous.selection.as_deref().unwrap_or("none"),
            next.selection.as_deref().unwrap_or("none")
        ));
    }
    if previous.template != next.template {
        match (&previous.template, &next.template) {
            (Some(old), Some(new)) => {
                if old.id != new.id || old.name != new.name || old.version != new.version {
                    lines.push(format!(
                        "Template: {} ({}) → {} ({})",
                        old.name, old.id, new.name, new.id
                    ));
                }
                for value in &new.values {
                    let old_value = old.values.iter().find(|item| item.id == value.id);
                    match old_value {
                        Some(old_value) if old_value.value != value.value => lines.push(format!(
                            "Template value {} ({}): {} → {}",
                            value.label, value.id, old_value.value, value.value
                        )),
                        None => lines.push(format!(
                            "Template value added {} ({}): {}",
                            value.label, value.id, value.value
                        )),
                        _ => {}
                    }
                }
                for old_value in &old.values {
                    if !new.values.iter().any(|item| item.id == old_value.id) {
                        lines.push(format!(
                            "Template value removed {} ({})",
                            old_value.label, old_value.id
                        ));
                    }
                }
            }
            (None, Some(new)) => {
                lines.push(format!("Template: {} ({})", new.name, new.id));
            }
            (Some(old), None) => {
                lines.push(format!("Template removed: {} ({})", old.name, old.id));
            }
            _ => {}
        }
    }
    ContextDiff {
        changed: !lines.is_empty(),
        lines,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{Aspect, NewProject};
    use crate::store::ProjectStore;

    fn temp_root(label: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!(
            "framekit-context-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|value| value.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn builds_deterministic_block_and_fingerprint() {
        let root = temp_root("build");
        let data = root.join("data");
        let projects = data.join("projects");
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
        let first = build_agent_context(&summary.dir, &data, None, None, None).unwrap();
        let second = build_agent_context(&summary.dir, &data, None, None, None).unwrap();
        assert_eq!(first.fingerprint, second.fingerprint);
        assert!(first.block.contains("<framekit_context>"));
        assert!(
            first
                .block
                .contains("Project: Context Film (16:9, 1920x1080, 30 fps, 10 s)")
        );
        assert!(first.block.contains(K_POLICY));
        assert!(first.block.contains("TTS: Not installed (not installed)"));
        assert!(first.block.contains("Timeline selection: none"));
        assert!(first.block.contains("</framekit_context>"));
        let _ = fs::remove_dir_all(root);
    }

    const K_POLICY: &str = "Mandatory: every video task must load `framekit/hyperframes` first";

    #[test]
    fn diff_reports_skill_and_reference_changes() {
        let root = temp_root("diff");
        let data = root.join("data");
        let projects = data.join("projects");
        let store = ProjectStore::new(&data, &projects);
        store.ensure_dirs().unwrap();
        let summary = store
            .create(NewProject {
                name: "Diff Film".into(),
                aspect: Aspect::Landscape,
                fps: 30,
                duration: 5.0,
            })
            .unwrap();
        let one = build_agent_context(&summary.dir, &data, None, None, None).unwrap();
        fs::create_dir_all(data.join("skills/acme/style")).unwrap();
        fs::write(
            data.join("skills/acme/style/SKILL.md"),
            "---\nname: style\ndescription: House style\n---\n",
        )
        .unwrap();
        fs::write(
            data.join("skills/acme/style/framekit.json"),
            r#"{"id":"acme/style","title":"House Style","priority":50}"#,
        )
        .unwrap();
        fs::write(summary.dir.join("references/ref.png"), b"png").unwrap();
        let two = build_agent_context(&summary.dir, &data, None, None, None).unwrap();
        assert_ne!(one.fingerprint, two.fingerprint);
        let diff = diff_context(&one.snapshot, &two.snapshot);
        assert!(diff.changed);
        assert!(diff.lines.iter().any(|line| line.contains("acme/style")));
        assert!(
            diff.lines
                .iter()
                .any(|line| line.contains("References added: references/ref.png"))
        );
        let _ = fs::remove_dir_all(root);
    }
}
