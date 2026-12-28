//! Agent context payload: project facts, active skill catalogue, references and TTS status,
//! rendered as a deterministic `<framekit_context>` block plus a fingerprint/snapshot used by
//! agent-host to send change notes only when something actually changed.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::project::ProjectMeta;
use crate::skills::{SkillCatalogue, SkillEntry, load_catalogue};
use crate::templates::{TemplateVariableType, format_value_for_context, load_template_record};

pub const CONTEXT_VERSION: u32 = 1;

/// Escapes an untrusted value interpolated into `<framekit_context>` or
/// `<framekit_context_note>` text so content cannot close tags or forge markup.
pub fn escape_context_value(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextSelection {
    /// `"clip"` or `"timecode"`.
    pub kind: String,
    #[serde(default)]
    pub clip_id: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub clip_kind: Option<String>,
    #[serde(default)]
    pub track_index: Option<i32>,
    #[serde(default)]
    pub start: Option<f64>,
    #[serde(default)]
    pub duration: Option<f64>,
    #[serde(default)]
    pub end: Option<f64>,
    #[serde(default)]
    pub source_in: Option<f64>,
    #[serde(default)]
    pub src: Option<String>,
    #[serde(default)]
    pub selector: Option<String>,
    #[serde(default)]
    pub hf_id: Option<String>,
    pub playhead_seconds: f64,
    pub playhead_frame: u32,
    pub timecode: String,
}

impl ContextSelection {
    pub fn clip(clip: &crate::timeline::TimelineClip, playhead_seconds: f64, fps: f64) -> Self {
        let playhead_seconds = playhead_seconds.max(0.0);
        let fps = fps.max(1.0);
        let frame = (playhead_seconds * fps).round() as u32;
        let minutes = (playhead_seconds / 60.0).floor() as u64;
        let seconds = playhead_seconds - minutes as f64 * 60.0;
        Self {
            kind: "clip".into(),
            clip_id: Some(clip.id.clone()),
            label: Some(clip.label.clone()),
            clip_kind: Some(format!("{:?}", clip.kind).to_ascii_lowercase()),
            track_index: Some(clip.track_index),
            start: Some(clip.start),
            duration: Some(clip.duration),
            end: Some(clip.end()),
            source_in: Some(clip.source_in),
            src: clip.src.clone().or_else(|| clip.composition_src.clone()),
            selector: clip.selector.clone(),
            hf_id: clip.hf_id.clone(),
            playhead_seconds,
            playhead_frame: frame,
            timecode: format!("{minutes:02}:{seconds:05.2}"),
        }
    }

    pub fn timecode(playhead_seconds: f64, fps: f64) -> Self {
        let playhead_seconds = playhead_seconds.max(0.0);
        let fps = fps.max(1.0);
        let frame = (playhead_seconds * fps).round() as u32;
        let minutes = (playhead_seconds / 60.0).floor() as u64;
        let seconds = playhead_seconds - minutes as f64 * 60.0;
        Self {
            kind: "timecode".into(),
            clip_id: None,
            label: None,
            clip_kind: None,
            track_index: None,
            start: None,
            duration: None,
            end: None,
            source_in: None,
            src: None,
            selector: None,
            hf_id: None,
            playhead_seconds,
            playhead_frame: frame,
            timecode: format!("{minutes:02}:{seconds:05.2}"),
        }
    }

    pub fn summary(&self) -> String {
        self.selection_summary(false)
    }

    /// Escaped variant for context blocks and notes.
    pub fn summary_escaped(&self) -> String {
        self.selection_summary(true)
    }

    fn selection_summary(&self, escape: bool) -> String {
        let esc = |value: &str| {
            if escape {
                escape_context_value(value)
            } else {
                value.to_string()
            }
        };
        let playhead = format!(
            "playhead {} ({} s, frame {})",
            esc(&self.timecode),
            self.playhead_seconds,
            self.playhead_frame
        );
        if self.kind == "clip" {
            let clip_id = self.clip_id.as_deref().unwrap_or("?");
            let label = self.label.as_deref().unwrap_or(clip_id);
            let kind = self.clip_kind.as_deref().unwrap_or("clip");
            let start = self.start.unwrap_or(0.0);
            let end = self.end.unwrap_or(start + self.duration.unwrap_or(0.0));
            let track = self.track_index.map(|index| index + 1).unwrap_or(0);
            let source = self
                .source_in
                .filter(|value| *value > 0.0005)
                .map(|value| format!(", source in {value} s"))
                .unwrap_or_default();
            let file = self
                .src
                .as_deref()
                .map(|value| format!(", file {}", esc(value)))
                .unwrap_or_default();
            let selector = self
                .selector
                .as_deref()
                .map(|value| format!(", selector {}", esc(value)))
                .unwrap_or_default();
            let hf_id = self
                .hf_id
                .as_deref()
                .map(|value| format!(", data-hf-id {}", esc(value)))
                .unwrap_or_default();
            format!(
                "clip {} \"{}\" ({}, track {track}, {}–{} s{source}{file}{selector}{hf_id}); {playhead}",
                esc(clip_id),
                esc(label),
                esc(kind),
                crate::audio_clip::format_seconds(start),
                crate::audio_clip::format_seconds(end)
            )
        } else {
            format!("timecode {playhead}")
        }
    }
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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextAudioClip {
    pub id: String,
    pub start: f64,
    pub duration: f64,
    #[serde(default)]
    pub source_in: f64,
    pub volume: f64,
    pub muted: bool,
    pub track_index: i32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextAudioFile {
    pub file: String,
    pub kind: String,
    #[serde(default)]
    pub origin: String,
    #[serde(default)]
    pub duration_seconds: Option<f64>,
    #[serde(default)]
    pub clips: Vec<ContextAudioClip>,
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
    #[serde(default)]
    pub audio: Vec<ContextAudioFile>,
    #[serde(default)]
    pub selection: Option<ContextSelection>,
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

fn collect_audio(project_dir: &Path) -> Vec<ContextAudioFile> {
    let clips = crate::audio::project_audio_clips(project_dir);
    let mut files: Vec<ContextAudioFile> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for (file, kind, duration, origin) in crate::audio::audio_context_entries(project_dir) {
        let matching: Vec<ContextAudioClip> = clips
            .iter()
            .filter(|clip| clip.src == file)
            .map(|clip| ContextAudioClip {
                id: clip.id.clone(),
                start: clip.start,
                duration: clip.duration,
                source_in: clip.media_start,
                volume: clip.volume as f64,
                muted: clip.muted,
                track_index: clip.track_index,
            })
            .collect();
        seen.insert(file.clone());
        files.push(ContextAudioFile {
            file,
            kind,
            origin,
            duration_seconds: duration,
            clips: matching,
        });
    }
    for clip in &clips {
        if seen.contains(&clip.src) {
            continue;
        }
        seen.insert(clip.src.clone());
        let kind = crate::audio::audio_clip_kind(clip).to_string();
        files.push(ContextAudioFile {
            file: clip.src.clone(),
            kind,
            origin: "project".into(),
            duration_seconds: None,
            clips: clips
                .iter()
                .filter(|other| other.src == clip.src)
                .map(|other| ContextAudioClip {
                    id: other.id.clone(),
                    start: other.start,
                    duration: other.duration,
                    source_in: other.media_start,
                    volume: other.volume as f64,
                    muted: other.muted,
                    track_index: other.track_index,
                })
                .collect(),
        });
    }
    files.sort_by(|left, right| left.file.cmp(&right.file));
    files
}

pub fn render_context_block(snapshot: &ContextSnapshot) -> String {
    let esc = escape_context_value;
    let mut out = String::new();
    out.push_str("<framekit_context>\n");
    out.push_str(&format!(
        "Project: {} ({}, {}x{}, {} fps, {} s)\n",
        esc(&snapshot.name),
        esc(&snapshot.aspect),
        snapshot.width,
        snapshot.height,
        snapshot.fps,
        crate::scaffold::format_duration(snapshot.duration)
    ));
    out.push_str("Files: AGENTS.md (project brief), design.md (style brief), index.html (root composition)\n");
    if let Some(template) = &snapshot.template {
        out.push_str(&format!(
            "Template: {} ({} v{}) — preserve these values unless the user asks to change them:\n",
            esc(&template.name),
            esc(&template.id),
            esc(&template.version)
        ));
        for value in &template.values {
            out.push_str(&format!(
                "- {} ({}): {}\n",
                esc(&value.label),
                esc(&value.id),
                esc(&value.value)
            ));
        }
    }
    out.push_str("Active skills (call `framekit skill get <uid>` for the full instructions):\n");
    for skill in &snapshot.skills {
        let version = skill
            .version
            .as_ref()
            .map(|value| format!(" v{}", esc(value)))
            .unwrap_or_default();
        out.push_str(&format!(
            "- {} — {}{} · {}\n",
            esc(&skill.uid),
            esc(&skill.title),
            version,
            esc(&skill.description)
        ));
    }
    out.push_str(SkillCatalogue::policy_line());
    out.push('\n');
    if snapshot.tts.installed {
        let engine = esc(snapshot.tts.engine.as_deref().unwrap_or("Kokoro-82M q8"));
        let voice = match (&snapshot.tts.default_voice, &snapshot.tts.voice_name) {
            (Some(id), Some(name)) => format!("{} ({})", esc(id), esc(name)),
            (Some(id), None) => esc(id),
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
            esc(&snapshot.tts.status)
        ));
    }
    if !snapshot.audio.is_empty() {
        out.push_str(
            "Audio files (do not remove, overwrite, retime, mute or re-volume the user's music or voiceovers unless asked; add local music only from the project or `framekit audio add`):\n",
        );
        for file in &snapshot.audio {
            let duration = file
                .duration_seconds
                .map(|value| format!(" · {value:.1} s"))
                .unwrap_or_default();
            let origin = if file.origin.is_empty() {
                String::new()
            } else {
                format!(", {}", esc(&file.origin))
            };
            let mut line = format!(
                "- {} ({}{}{})",
                esc(&file.file),
                esc(&file.kind),
                duration,
                origin
            );
            if !file.clips.is_empty() {
                let clips = file
                    .clips
                    .iter()
                    .map(|clip| {
                        let mut parts = vec![
                            format!(
                                "{} start {} s",
                                esc(&clip.id),
                                crate::audio_clip::format_seconds(clip.start)
                            ),
                            format!(
                                "duration {} s",
                                crate::audio_clip::format_seconds(clip.duration)
                            ),
                        ];
                        if clip.source_in > 0.0005 {
                            parts.push(format!(
                                "trim in {} s",
                                crate::audio_clip::format_seconds(clip.source_in)
                            ));
                        }
                        if (clip.volume - 1.0).abs() > 0.005 {
                            parts.push(format!("volume {:.0}%", clip.volume * 100.0));
                        }
                        if clip.muted {
                            parts.push("muted".into());
                        }
                        parts.push(format!("lane {}", clip.track_index));
                        parts.join(", ")
                    })
                    .collect::<Vec<_>>()
                    .join("; ");
                line.push_str(&format!(" — clips: {clips}"));
            }
            out.push_str(&line);
            out.push('\n');
        }
        out.push_str(
            "Audio clips must be root-level <audio class=\"clip\"> children of the composition root with unique ids and non-overlapping lanes.\n",
        );
    }
    if snapshot.references.is_empty() {
        out.push_str("References: none\n");
    } else {
        out.push_str("References:\n");
        for reference in &snapshot.references {
            out.push_str(&format!(
                "- {} ({}, {} bytes)\n",
                esc(&reference.path),
                esc(&reference.kind),
                reference.size_bytes
            ));
        }
    }
    match &snapshot.selection {
        Some(selection) => {
            out.push_str(&format!(
                "Timeline selection: {}\n",
                selection.summary_escaped()
            ));
        }
        None => out.push_str("Timeline selection: none\n"),
    }
    out.push_str("</framekit_context>");
    out
}

/// Builds the current context for a project, including real local TTS availability.
pub fn build_agent_context(
    project_dir: &Path,
    data_dir: &Path,
    app_resources: Option<&Path>,
    selection: Option<&ContextSelection>,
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
    let audio = collect_audio(project_dir);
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
        audio,
        selection: selection.cloned(),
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
    let esc = escape_context_value;
    let mut lines = Vec::new();
    if previous.name != next.name {
        lines.push(format!(
            "Project renamed: {} → {}",
            esc(&previous.name),
            esc(&next.name)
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
            esc(&previous.aspect),
            previous.width,
            previous.height,
            previous.fps,
            crate::scaffold::format_duration(previous.duration),
            esc(&next.aspect),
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
        lines.push(format!(
            "Skills enabled: {}",
            added
                .iter()
                .map(|uid| esc(uid))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    if !removed.is_empty() {
        lines.push(format!(
            "Skills disabled/removed: {}",
            removed
                .iter()
                .map(|uid| esc(uid))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    for (uid, skill) in &next_skills {
        if let Some(old) = prev_skills.get(uid)
            && (old.description != skill.description
                || old.version != skill.version
                || old.title != skill.title)
        {
            lines.push(format!("Skill updated: {}", esc(uid)));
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
                    next.tts
                        .default_voice
                        .as_deref()
                        .map(esc)
                        .unwrap_or_else(|| "installed".into())
                } else {
                    "not installed".into()
                }
            ));
        } else if previous.tts.default_voice != next.tts.default_voice {
            lines.push(format!(
                "TTS default voice: {} → {}",
                previous
                    .tts
                    .default_voice
                    .as_deref()
                    .map(esc)
                    .unwrap_or_else(|| "none".into()),
                next.tts
                    .default_voice
                    .as_deref()
                    .map(esc)
                    .unwrap_or_else(|| "none".into())
            ));
        } else if previous.tts.status != next.tts.status {
            lines.push(format!(
                "TTS status: {} → {}",
                esc(&previous.tts.status),
                esc(&next.tts.status)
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
        let added: Vec<String> = next_refs
            .iter()
            .filter(|path| !prev_refs.contains(path))
            .map(|path| esc(path))
            .collect();
        let removed: Vec<String> = prev_refs
            .iter()
            .filter(|path| !next_refs.contains(path))
            .map(|path| esc(path))
            .collect();
        if !added.is_empty() {
            lines.push(format!("References added: {}", added.join(", ")));
        }
        if !removed.is_empty() {
            lines.push(format!("References removed: {}", removed.join(", ")));
        }
    }
    if previous.audio != next.audio {
        let prev_files: BTreeMap<&str, &ContextAudioFile> = previous
            .audio
            .iter()
            .map(|file| (file.file.as_str(), file))
            .collect();
        let next_files: BTreeMap<&str, &ContextAudioFile> = next
            .audio
            .iter()
            .map(|file| (file.file.as_str(), file))
            .collect();
        for (file, entry) in &next_files {
            if !prev_files.contains_key(file) {
                lines.push(format!("Audio added: {} ({})", esc(file), esc(&entry.kind)));
            }
        }
        for file in prev_files.keys() {
            if !next_files.contains_key(*file) {
                lines.push(format!("Audio removed: {}", esc(file)));
            }
        }
        for (file, next_file) in &next_files {
            let Some(prev_file) = prev_files.get(file) else {
                continue;
            };
            if prev_file.duration_seconds != next_file.duration_seconds
                || prev_file.kind != next_file.kind
                || prev_file.origin != next_file.origin
            {
                lines.push(format!(
                    "Audio file updated: {} ({})",
                    esc(file),
                    esc(&next_file.kind)
                ));
            }
            let prev_clips: BTreeMap<&str, &ContextAudioClip> = prev_file
                .clips
                .iter()
                .map(|clip| (clip.id.as_str(), clip))
                .collect();
            let next_clips: BTreeMap<&str, &ContextAudioClip> = next_file
                .clips
                .iter()
                .map(|clip| (clip.id.as_str(), clip))
                .collect();
            for (id, clip) in &next_clips {
                if !prev_clips.contains_key(id) {
                    lines.push(format!(
                        "Audio clip added: {} ({}) at {} s",
                        esc(id),
                        esc(&next_file.kind),
                        crate::audio_clip::format_seconds(clip.start)
                    ));
                }
            }
            for id in prev_clips.keys() {
                if !next_clips.contains_key(*id) {
                    lines.push(format!("Audio clip removed: {}", esc(id)));
                }
            }
            for (id, clip) in &next_clips {
                let Some(old) = prev_clips.get(id) else {
                    continue;
                };
                let mut changes = Vec::new();
                if (old.start - clip.start).abs() > 0.0005 {
                    changes.push(format!(
                        "start {} → {} s",
                        crate::audio_clip::format_seconds(old.start),
                        crate::audio_clip::format_seconds(clip.start)
                    ));
                }
                if (old.duration - clip.duration).abs() > 0.0005 {
                    changes.push(format!(
                        "duration {} → {} s",
                        crate::audio_clip::format_seconds(old.duration),
                        crate::audio_clip::format_seconds(clip.duration)
                    ));
                }
                if (old.source_in - clip.source_in).abs() > 0.0005 {
                    changes.push(format!(
                        "trim in {} → {} s",
                        crate::audio_clip::format_seconds(old.source_in),
                        crate::audio_clip::format_seconds(clip.source_in)
                    ));
                }
                if (old.volume - clip.volume).abs() > 0.0005 {
                    changes.push(format!(
                        "volume {:.0}% → {:.0}%",
                        old.volume * 100.0,
                        clip.volume * 100.0
                    ));
                }
                if old.muted != clip.muted {
                    changes.push(if clip.muted {
                        "muted".into()
                    } else {
                        "unmuted".into()
                    });
                }
                if old.track_index != clip.track_index {
                    changes.push(format!("lane {} → {}", old.track_index, clip.track_index));
                }
                if !changes.is_empty() {
                    lines.push(format!(
                        "Audio clip updated: {} ({})",
                        esc(id),
                        changes.join(", ")
                    ));
                }
            }
        }
    }
    if previous.selection != next.selection {
        let summarize = |selection: &Option<ContextSelection>| {
            selection
                .as_ref()
                .map(ContextSelection::summary_escaped)
                .unwrap_or_else(|| "none".into())
        };
        lines.push(format!(
            "Timeline selection: {} → {}",
            summarize(&previous.selection),
            summarize(&next.selection)
        ));
    }
    if previous.template != next.template {
        match (&previous.template, &next.template) {
            (Some(old), Some(new)) => {
                if old.id != new.id || old.name != new.name || old.version != new.version {
                    lines.push(format!(
                        "Template: {} ({}) → {} ({})",
                        esc(&old.name),
                        esc(&old.id),
                        esc(&new.name),
                        esc(&new.id)
                    ));
                }
                for value in &new.values {
                    let old_value = old.values.iter().find(|item| item.id == value.id);
                    match old_value {
                        Some(old_value) if old_value.value != value.value => lines.push(format!(
                            "Template value {} ({}): {} → {}",
                            esc(&value.label),
                            esc(&value.id),
                            esc(&old_value.value),
                            esc(&value.value)
                        )),
                        None => lines.push(format!(
                            "Template value added {} ({}): {}",
                            esc(&value.label),
                            esc(&value.id),
                            esc(&value.value)
                        )),
                        _ => {}
                    }
                }
                for old_value in &old.values {
                    if !new.values.iter().any(|item| item.id == old_value.id) {
                        lines.push(format!(
                            "Template value removed {} ({})",
                            esc(&old_value.label),
                            esc(&old_value.id)
                        ));
                    }
                }
            }
            (None, Some(new)) => {
                lines.push(format!("Template: {} ({})", esc(&new.name), esc(&new.id)));
            }
            (Some(old), None) => {
                lines.push(format!(
                    "Template removed: {} ({})",
                    esc(&old.name),
                    esc(&old.id)
                ));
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
