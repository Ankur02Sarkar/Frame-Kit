//! Agent Skills catalogue: SKILL.md + framekit.json loading, validation, layers, state and
//! folder installation. Bundled skills live in `<resources>/skills`, user-installed skills in
//! `<dataDir>/skills`, and an optional `<project>/skills` layer.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::CoreError;
use crate::settings::write_atomic;

pub const CORE_SKILL_UID: &str = "framekit/core";
pub const HYPERFRAMES_BUNDLE_VERSION: &str = "0.10.63";
pub const SKILLS_STATE_SCHEMA_VERSION: u32 = 1;
pub const MAX_SKILL_FILES: usize = 400;
pub const MAX_SKILL_BYTES: u64 = 20 * 1024 * 1024;
pub const MAX_SKILL_DEPTH: usize = 4;
pub const MAX_DESCRIPTION_CHARS: usize = 1024;
pub const ALLOWED_SKILL_OWNERS: &[&str] = &["framekit", "local"];

const POLICY_LINE: &str = "Mandatory: every video task must load `framekit/hyperframes` first (plus any relevant HyperFrames sibling skills) with `framekit skill get <uid>` before writing or editing composition HTML.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkillError {
    pub code: String,
    pub message: String,
}

impl SkillError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}

impl fmt::Display for SkillError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for SkillError {}

impl From<CoreError> for SkillError {
    fn from(error: CoreError) -> Self {
        Self::new("io_error", error.to_string())
    }
}

pub type SkillResult<T> = Result<T, SkillError>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SkillLayer {
    Bundled,
    User,
    Project,
}

impl SkillLayer {
    pub fn label(self) -> &'static str {
        match self {
            Self::Bundled => "bundled",
            Self::User => "user",
            Self::Project => "project",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SkillMeta {
    pub id: String,
    pub version: Option<String>,
    pub title: Option<String>,
    pub description: Option<String>,
    pub source: Option<String>,
    pub license: Option<String>,
    pub requires: Vec<String>,
    pub tags: Vec<String>,
    pub priority: i32,
    pub default_enabled: bool,
    pub locked: bool,
    pub tools: Vec<String>,
}

impl Default for SkillMeta {
    fn default() -> Self {
        Self {
            id: String::new(),
            version: None,
            title: None,
            description: None,
            source: None,
            license: None,
            requires: Vec::new(),
            tags: Vec::new(),
            priority: 100,
            default_enabled: true,
            locked: false,
            tools: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkillFrontMatter {
    pub name: String,
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillEntry {
    pub uid: String,
    pub owner: String,
    pub name: String,
    pub title: String,
    pub description: String,
    pub version: Option<String>,
    pub source: String,
    pub license: Option<String>,
    pub requires: Vec<String>,
    pub tags: Vec<String>,
    pub priority: i32,
    pub tools: Vec<String>,
    pub locked: bool,
    pub enabled: bool,
    pub layer: SkillLayer,
    pub folder: String,
    pub files: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SkillCatalogue {
    pub entries: Vec<SkillEntry>,
    pub warnings: Vec<String>,
    /// Active entries in injection order (dependencies first, then priority, then uid).
    pub active: Vec<String>,
}

impl SkillCatalogue {
    pub fn by_uid(&self, uid: &str) -> Option<&SkillEntry> {
        self.entries.iter().find(|entry| entry.uid == uid)
    }

    pub fn active_entries(&self) -> Vec<&SkillEntry> {
        self.active
            .iter()
            .filter_map(|uid| self.by_uid(uid))
            .collect()
    }

    pub fn active_count(&self) -> usize {
        self.active.len()
    }

    pub fn policy_line() -> &'static str {
        POLICY_LINE
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct InstalledSkill {
    pub uid: String,
    pub installed_at: String,
    pub source: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SkillsState {
    pub schema_version: u32,
    pub disabled: BTreeSet<String>,
    pub installed: BTreeMap<String, InstalledSkill>,
}

impl SkillsState {
    pub fn fresh() -> Self {
        Self {
            schema_version: SKILLS_STATE_SCHEMA_VERSION,
            ..Self::default()
        }
    }

    pub fn is_disabled(&self, uid: &str) -> bool {
        self.disabled.contains(uid)
    }
}

pub fn skills_state_path(data_dir: &Path) -> PathBuf {
    data_dir.join("skills-state.json")
}

pub fn bundled_skills_dir(app_resources: &Path) -> PathBuf {
    app_resources.join("skills")
}

pub fn user_skills_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("skills")
}

pub fn project_skills_dir(project_dir: &Path) -> PathBuf {
    project_dir.join("skills")
}

pub fn load_state(data_dir: &Path) -> (SkillsState, Vec<String>) {
    let path = skills_state_path(data_dir);
    let mut warnings = Vec::new();
    if !path.exists() {
        return (SkillsState::fresh(), warnings);
    }
    match fs::read_to_string(&path) {
        Ok(text) => match serde_json::from_str::<SkillsState>(&text) {
            Ok(mut state) => {
                state.schema_version = SKILLS_STATE_SCHEMA_VERSION;
                (state, warnings)
            }
            Err(error) => {
                warnings.push(format!(
                    "Skills state could not be read: {error}. Using defaults."
                ));
                (SkillsState::fresh(), warnings)
            }
        },
        Err(error) => {
            warnings.push(format!(
                "Skills state could not be read: {error}. Using defaults."
            ));
            (SkillsState::fresh(), warnings)
        }
    }
}

pub fn save_state(data_dir: &Path, state: &SkillsState) -> SkillResult<()> {
    let path = skills_state_path(data_dir);
    fs::create_dir_all(data_dir)
        .map_err(|error| SkillError::from(CoreError::io(data_dir, error)))?;
    let mut normalized = state.clone();
    normalized.schema_version = SKILLS_STATE_SCHEMA_VERSION;
    let bytes = serde_json::to_vec_pretty(&normalized)
        .map_err(|error| SkillError::from(CoreError::json(&path, error)))?;
    write_atomic(&path, &bytes).map_err(SkillError::from)
}

fn is_valid_slug(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
        && !value.starts_with('-')
        && !value.ends_with('-')
}

fn is_valid_uid(uid: &str) -> bool {
    let Some((owner, name)) = uid.split_once('/') else {
        return false;
    };
    !name.is_empty() && !name.contains('/') && is_valid_slug(owner) && is_valid_slug(name)
}

fn unquote(value: &str) -> String {
    let trimmed = value.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        if let Ok(parsed) = serde_json::from_str::<String>(trimmed) {
            return parsed;
        }
        return trimmed[1..trimmed.len() - 1].to_string();
    }
    if trimmed.len() >= 2 && trimmed.starts_with('\'') && trimmed.ends_with('\'') {
        return trimmed[1..trimmed.len() - 1].replace("''", "'");
    }
    trimmed.to_string()
}

/// Parses the YAML front matter subset used by Agent Skills: `name` and `description`
/// (single-line, quoted, or folded/literal block scalars).
pub fn parse_front_matter(text: &str) -> SkillResult<SkillFrontMatter> {
    let mut lines = text.lines();
    let first = lines.next().unwrap_or("");
    if first.trim() != "---" {
        return Err(SkillError::new(
            "invalid_front_matter",
            "SKILL.md must start with a --- front matter block",
        ));
    }
    let mut body: Vec<&str> = Vec::new();
    let mut closed = false;
    for line in lines {
        if line.trim() == "---" {
            closed = true;
            break;
        }
        body.push(line);
    }
    if !closed {
        return Err(SkillError::new(
            "invalid_front_matter",
            "SKILL.md front matter is missing its closing --- line",
        ));
    }
    let mut fields: BTreeMap<String, String> = BTreeMap::new();
    let mut index = 0;
    while index < body.len() {
        let line = body[index];
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            index += 1;
            continue;
        }
        if line.starts_with(' ') || line.starts_with('\t') {
            return Err(SkillError::new(
                "invalid_front_matter",
                format!("unexpected indented line in front matter: {trimmed}"),
            ));
        }
        let Some((key, value)) = line.split_once(':') else {
            return Err(SkillError::new(
                "invalid_front_matter",
                format!("front matter line is missing a colon: {trimmed}"),
            ));
        };
        let key = key.trim().to_string();
        if key.is_empty() {
            return Err(SkillError::new(
                "invalid_front_matter",
                "front matter key is empty",
            ));
        }
        let raw_value = value.trim();
        let value_text: String;
        if raw_value.starts_with('>') || raw_value.starts_with('|') {
            let literal = raw_value.starts_with('|');
            let strip = raw_value.ends_with('-');
            let mut collected: Vec<&str> = Vec::new();
            index += 1;
            while index < body.len() {
                let next = body[index];
                if next.trim().is_empty() {
                    collected.push("");
                    index += 1;
                    continue;
                }
                if !(next.starts_with(' ') || next.starts_with('\t')) {
                    break;
                }
                collected.push(next.trim());
                index += 1;
            }
            while collected.last().is_some_and(|line| line.is_empty()) {
                collected.pop();
            }
            let joined = if literal {
                collected.join("\n")
            } else {
                collected.join(" ")
            };
            value_text = if strip {
                joined.trim_end().to_string()
            } else {
                joined
            };
        } else {
            value_text = unquote(raw_value);
            index += 1;
        }
        fields.insert(key, value_text);
    }
    let name = fields.get("name").cloned().unwrap_or_default();
    let description = fields.get("description").cloned().unwrap_or_default();
    if name.trim().is_empty() {
        return Err(SkillError::new(
            "missing_name",
            "SKILL.md front matter needs a non-empty name",
        ));
    }
    if description.trim().is_empty() {
        return Err(SkillError::new(
            "missing_description",
            "SKILL.md front matter needs a non-empty description",
        ));
    }
    if description.chars().count() > MAX_DESCRIPTION_CHARS {
        return Err(SkillError::new(
            "description_too_long",
            format!(
                "SKILL.md description is {} characters (max {MAX_DESCRIPTION_CHARS})",
                description.chars().count()
            ),
        ));
    }
    Ok(SkillFrontMatter { name, description })
}

fn validate_relative_path(relative: &Path) -> SkillResult<()> {
    if relative.is_absolute() {
        return Err(SkillError::new(
            "invalid_path",
            format!("path must be relative: {}", relative.display()),
        ));
    }
    for component in relative.components() {
        match component {
            Component::Normal(_) => {}
            Component::CurDir => {}
            _ => {
                return Err(SkillError::new(
                    "invalid_path",
                    format!("path may not contain '..': {}", relative.display()),
                ));
            }
        }
    }
    Ok(())
}

fn collect_files(root: &Path) -> SkillResult<Vec<(PathBuf, u64)>> {
    let mut files = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let entries =
            fs::read_dir(&dir).map_err(|error| SkillError::from(CoreError::io(&dir, error)))?;
        for entry in entries {
            let entry = entry.map_err(|error| SkillError::from(CoreError::io(&dir, error)))?;
            let path = entry.path();
            let metadata = fs::symlink_metadata(&path)
                .map_err(|error| SkillError::from(CoreError::io(&path, error)))?;
            let file_name = entry.file_name();
            if file_name == ".git" || file_name == "__pycache__" {
                continue;
            }
            if metadata.file_type().is_symlink() {
                let target = fs::canonicalize(&path)
                    .map_err(|error| SkillError::from(CoreError::io(&path, error)))?;
                let canonical_root = fs::canonicalize(root)
                    .map_err(|error| SkillError::from(CoreError::io(root, error)))?;
                if !target.starts_with(&canonical_root) {
                    return Err(SkillError::new(
                        "symlink_escape",
                        format!(
                            "skill contains a symlink leaving its folder: {}",
                            path.display()
                        ),
                    ));
                }
                return Err(SkillError::new(
                    "invalid_path",
                    format!("skill may not contain symlinks: {}", path.display()),
                ));
            }
            if metadata.is_dir() {
                stack.push(path);
            } else if metadata.is_file() {
                files.push((path, metadata.len()));
            }
        }
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(files)
}

pub fn validate_skill_files(
    root: &Path,
) -> SkillResult<(SkillFrontMatter, SkillMeta, Option<String>)> {
    if !root.is_dir() {
        return Err(SkillError::new(
            "not_a_skill",
            format!("skill folder does not exist: {}", root.display()),
        ));
    }
    let skill_path = root.join("SKILL.md");
    if !skill_path.is_file() {
        return Err(SkillError::new(
            "missing_skill_md",
            "skill folder needs a SKILL.md file",
        ));
    }
    let text = fs::read_to_string(&skill_path)
        .map_err(|error| SkillError::from(CoreError::io(&skill_path, error)))?;
    let front = parse_front_matter(&text)?;
    let meta_path = root.join("framekit.json");
    let meta = if meta_path.is_file() {
        let raw = fs::read_to_string(&meta_path)
            .map_err(|error| SkillError::from(CoreError::io(&meta_path, error)))?;
        let parsed: SkillMeta = serde_json::from_str(&raw).map_err(|error| {
            SkillError::new("invalid_metadata", format!("framekit.json: {error}"))
        })?;
        parsed
    } else {
        SkillMeta {
            id: format!("local/{}", front.name),
            title: Some(front.name.clone()),
            source: Some("user".to_string()),
            ..SkillMeta::default()
        }
    };
    if !is_valid_uid(&meta.id) {
        return Err(SkillError::new(
            "invalid_id",
            format!(
                "framekit.json id must look like owner/name with lowercase letters, digits and hyphens (got {:?})",
                meta.id
            ),
        ));
    }
    for requirement in &meta.requires {
        if !is_valid_uid(requirement) {
            return Err(SkillError::new(
                "invalid_requires",
                format!("invalid required skill id: {requirement}"),
            ));
        }
    }
    if let Some(description) = &meta.description
        && description.chars().count() > MAX_DESCRIPTION_CHARS
    {
        return Err(SkillError::new(
            "description_too_long",
            format!("framekit.json description exceeds {MAX_DESCRIPTION_CHARS} characters"),
        ));
    }
    // Validate every relative path and the size limits before copying/loading.
    let files = collect_files(root)?;
    if files.len() > MAX_SKILL_FILES {
        return Err(SkillError::new(
            "too_many_files",
            format!("skill has {} files (max {MAX_SKILL_FILES})", files.len()),
        ));
    }
    let total: u64 = files.iter().map(|(_, size)| *size).sum();
    if total > MAX_SKILL_BYTES {
        return Err(SkillError::new(
            "too_large",
            format!(
                "skill is {:.1} MB (max {} MB)",
                total as f64 / (1024.0 * 1024.0),
                MAX_SKILL_BYTES / (1024 * 1024)
            ),
        ));
    }
    let body = text
        .splitn(3, "---")
        .nth(2)
        .unwrap_or("")
        .trim()
        .to_string();
    Ok((front, meta, Some(body)))
}

fn discover_skill_dirs(root: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > MAX_SKILL_DEPTH || !root.is_dir() {
        return;
    }
    if root.join("SKILL.md").is_file() {
        out.push(root.to_path_buf());
        return;
    }
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    let mut dirs: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .filter(|path| {
            !path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with('.') || name == "node_modules")
        })
        .collect();
    dirs.sort();
    for dir in dirs {
        discover_skill_dirs(&dir, depth + 1, out);
    }
}

fn load_layer(
    root: &Path,
    layer: SkillLayer,
    state: &SkillsState,
    entries: &mut Vec<SkillEntry>,
    warnings: &mut Vec<String>,
) -> SkillResult<()> {
    let mut dirs = Vec::new();
    discover_skill_dirs(root, 0, &mut dirs);
    for dir in dirs {
        let display = dir.display().to_string();
        match validate_skill_files(&dir) {
            Ok((front, meta, _body)) => {
                if layer != SkillLayer::Bundled && meta.id.starts_with("framekit/") {
                    warnings.push(format!(
                        "{display}: skill id {} uses the reserved framekit owner; skipped",
                        meta.id
                    ));
                    continue;
                }
                if let Some(existing) = entries.iter().find(|entry| entry.uid == meta.id) {
                    warnings.push(format!(
                        "{display}: duplicate skill id {} (already provided by {}); skipped",
                        meta.id, existing.folder
                    ));
                    continue;
                }
                let files = collect_files(&dir).map(|list| list.len()).unwrap_or(0);
                let name = front.name.clone();
                let locked = layer == SkillLayer::Bundled && meta.locked;
                let default_enabled = meta.default_enabled || locked;
                let enabled = if locked {
                    true
                } else {
                    default_enabled && !state.is_disabled(&meta.id)
                };
                let title = meta
                    .title
                    .clone()
                    .filter(|title| !title.trim().is_empty())
                    .unwrap_or_else(|| name.clone());
                entries.push(SkillEntry {
                    uid: meta.id.clone(),
                    owner: meta
                        .id
                        .split_once('/')
                        .map(|(owner, _)| owner.to_string())
                        .unwrap_or_default(),
                    name,
                    title,
                    description: meta
                        .description
                        .clone()
                        .filter(|description| !description.trim().is_empty())
                        .unwrap_or(front.description),
                    version: meta.version,
                    source: meta.source.unwrap_or_else(|| layer.label().to_string()),
                    license: meta.license,
                    requires: meta.requires,
                    tags: meta.tags,
                    priority: meta.priority,
                    tools: meta.tools,
                    locked,
                    enabled,
                    layer,
                    folder: display,
                    files,
                });
            }
            Err(error) => {
                warnings.push(format!("{display}: {} ({})", error.message, error.code));
            }
        }
    }
    Ok(())
}

/// Loads every layer and returns the catalogue with entries sorted by uid; `active` is the
/// dependency-ordered, enabled subset used for agent context.
pub fn load_catalogue(
    data_dir: &Path,
    app_resources: Option<&Path>,
    project_dir: Option<&Path>,
) -> SkillCatalogue {
    let (state, mut warnings) = load_state(data_dir);
    let mut entries: Vec<SkillEntry> = Vec::new();
    if let Some(resources) = app_resources {
        let _ = load_layer(
            &bundled_skills_dir(resources),
            SkillLayer::Bundled,
            &state,
            &mut entries,
            &mut warnings,
        );
    }
    let _ = load_layer(
        &user_skills_dir(data_dir),
        SkillLayer::User,
        &state,
        &mut entries,
        &mut warnings,
    );
    if let Some(project) = project_dir {
        let _ = load_layer(
            &project_skills_dir(project),
            SkillLayer::Project,
            &state,
            &mut entries,
            &mut warnings,
        );
    }
    entries.sort_by(|a, b| a.uid.cmp(&b.uid));
    let active = resolve_active_order(&entries, &mut warnings);
    SkillCatalogue {
        entries,
        warnings,
        active,
    }
}

fn resolve_active_order(entries: &[SkillEntry], warnings: &mut Vec<String>) -> Vec<String> {
    let by_uid: BTreeMap<&str, &SkillEntry> = entries
        .iter()
        .map(|entry| (entry.uid.as_str(), entry))
        .collect();
    let mut ordered: Vec<String> = Vec::new();
    let mut visiting: BTreeSet<String> = BTreeSet::new();
    let mut visited: BTreeSet<String> = BTreeSet::new();

    fn visit(
        uid: &str,
        by_uid: &BTreeMap<&str, &SkillEntry>,
        visiting: &mut BTreeSet<String>,
        visited: &mut BTreeSet<String>,
        ordered: &mut Vec<String>,
        warnings: &mut Vec<String>,
    ) -> bool {
        if visited.contains(uid) {
            return true;
        }
        if visiting.contains(uid) {
            warnings.push(format!("Skill dependency cycle includes {uid}"));
            return false;
        }
        let Some(entry) = by_uid.get(uid) else {
            return false;
        };
        if !entry.enabled {
            return false;
        }
        visiting.insert(uid.to_string());
        let mut usable = true;
        for requirement in &entry.requires {
            match by_uid.get(requirement.as_str()) {
                Some(dep) if dep.enabled => {
                    if !visit(requirement, by_uid, visiting, visited, ordered, warnings) {
                        usable = false;
                        break;
                    }
                }
                Some(_) => {
                    warnings.push(format!(
                        "{} requires {} which is disabled; omitted from agent context",
                        entry.uid, requirement
                    ));
                    usable = false;
                    break;
                }
                None => {
                    warnings.push(format!(
                        "{} requires missing skill {}; omitted from agent context",
                        entry.uid, requirement
                    ));
                    usable = false;
                    break;
                }
            }
        }
        visiting.remove(uid);
        if usable {
            visited.insert(uid.to_string());
            ordered.push(uid.to_string());
            true
        } else {
            false
        }
    }

    let mut enabled: Vec<&SkillEntry> = entries.iter().filter(|entry| entry.enabled).collect();
    enabled.sort_by(|a, b| a.priority.cmp(&b.priority).then_with(|| a.uid.cmp(&b.uid)));
    for entry in enabled {
        visit(
            &entry.uid,
            &by_uid,
            &mut visiting,
            &mut visited,
            &mut ordered,
            warnings,
        );
    }
    ordered
}

pub fn read_skill_markdown(folder: &Path) -> SkillResult<String> {
    let path = folder.join("SKILL.md");
    fs::read_to_string(&path).map_err(|error| SkillError::from(CoreError::io(&path, error)))
}

pub fn list_skill_files(folder: &Path) -> SkillResult<Vec<String>> {
    let files = collect_files(folder)?;
    Ok(files
        .into_iter()
        .filter_map(|(path, _)| {
            path.strip_prefix(folder)
                .ok()
                .map(|relative| relative.to_string_lossy().replace('\\', "/"))
        })
        .collect())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstalledSkillResult {
    pub entry: SkillEntry,
    pub folder: PathBuf,
}

/// Installs a validated skill folder into `<dataDir>/skills/<owner>/<name>/`, enables it and
/// persists state. Symlinks, traversal paths, duplicates and reserved framekit ids are rejected.
pub fn install_skill_folder(
    source: &Path,
    data_dir: &Path,
    app_resources: Option<&Path>,
) -> SkillResult<InstalledSkillResult> {
    let (front, meta, _) = validate_skill_files(source)?;
    if meta.id.starts_with("framekit/") {
        return Err(SkillError::new(
            "reserved_id",
            "skills may not use the reserved framekit/ owner",
        ));
    }
    let catalogue = load_catalogue(data_dir, app_resources, None);
    if catalogue.by_uid(&meta.id).is_some() {
        return Err(SkillError::new(
            "duplicate_id",
            format!("a skill with id {} is already installed", meta.id),
        ));
    }
    for requirement in &meta.requires {
        if catalogue.by_uid(requirement).is_none() {
            return Err(SkillError::new(
                "unknown_requires",
                format!("required skill {} is not installed or bundled", requirement),
            ));
        }
    }
    let source_canonical =
        fs::canonicalize(source).map_err(|error| SkillError::from(CoreError::io(source, error)))?;
    let destination_root = user_skills_dir(data_dir);
    fs::create_dir_all(&destination_root)
        .map_err(|error| SkillError::from(CoreError::io(&destination_root, error)))?;
    let (owner, name) = meta.id.split_once('/').unwrap();
    let destination = destination_root.join(owner).join(name);
    if destination.exists() {
        return Err(SkillError::new(
            "duplicate_id",
            format!("skill folder already exists: {}", destination.display()),
        ));
    }
    let staging = destination_root.join(format!(".staging-{}", uuid::Uuid::new_v4()));
    let copy_result = (|| -> SkillResult<()> {
        let files = collect_files(source)?;
        for (path, _) in files {
            let relative = path
                .strip_prefix(source)
                .map_err(|_| SkillError::new("invalid_path", "file left the skill folder"))?;
            validate_relative_path(relative)?;
            let target = staging.join(relative);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)
                    .map_err(|error| SkillError::from(CoreError::io(parent, error)))?;
            }
            fs::copy(&path, &target)
                .map_err(|error| SkillError::from(CoreError::io(&target, error)))?;
        }
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent)
                .map_err(|error| SkillError::from(CoreError::io(parent, error)))?;
        }
        fs::rename(&staging, &destination)
            .map_err(|error| SkillError::from(CoreError::io(&destination, error)))?;
        Ok(())
    })();
    if let Err(error) = copy_result {
        let _ = fs::remove_dir_all(&staging);
        return Err(error);
    }
    let _ = source_canonical;
    let (mut state, _) = load_state(data_dir);
    state.disabled.remove(&meta.id);
    state.installed.insert(
        meta.id.clone(),
        InstalledSkill {
            uid: meta.id.clone(),
            installed_at: crate::project::now_iso(),
            source: source.display().to_string(),
        },
    );
    save_state(data_dir, &state)?;
    let entry = SkillEntry {
        uid: meta.id.clone(),
        owner: owner.to_string(),
        name: front.name.clone(),
        title: meta.title.unwrap_or(front.name),
        description: meta.description.unwrap_or(front.description),
        version: meta.version,
        source: meta.source.unwrap_or_else(|| "user".into()),
        license: meta.license,
        requires: meta.requires,
        tags: meta.tags,
        priority: meta.priority,
        tools: meta.tools,
        locked: false,
        enabled: true,
        layer: SkillLayer::User,
        folder: destination.display().to_string(),
        files: collect_files(&destination)
            .map(|list| list.len())
            .unwrap_or(0),
    };
    Ok(InstalledSkillResult {
        entry,
        folder: destination,
    })
}

pub fn set_skill_enabled(
    uid: &str,
    enabled: bool,
    data_dir: &Path,
    app_resources: Option<&Path>,
    project_dir: Option<&Path>,
) -> SkillResult<SkillEntry> {
    let catalogue = load_catalogue(data_dir, app_resources, project_dir);
    let entry = catalogue
        .by_uid(uid)
        .ok_or_else(|| SkillError::new("not_found", format!("skill not found: {uid}")))?;
    if entry.locked {
        return Err(SkillError::new(
            "locked",
            format!(
                "{} is required for video tasks and cannot be disabled",
                entry.uid
            ),
        ));
    }
    if entry.layer == SkillLayer::Bundled {
        return Err(SkillError::new(
            "locked",
            format!(
                "bundled skills can only be managed by updating Framekit ({})",
                entry.uid
            ),
        ));
    }
    if enabled {
        for requirement in &entry.requires {
            let dep = catalogue.by_uid(requirement).ok_or_else(|| {
                SkillError::new(
                    "unknown_requires",
                    format!("{} requires missing skill {}", entry.uid, requirement),
                )
            })?;
            if !dep.enabled {
                return Err(SkillError::new(
                    "requires_disabled",
                    format!("enable {} first (required by {})", dep.uid, entry.uid),
                ));
            }
        }
    }
    let (mut state, _) = load_state(data_dir);
    if enabled {
        state.disabled.remove(uid);
    } else {
        state.disabled.insert(uid.to_string());
    }
    save_state(data_dir, &state)?;
    Ok(SkillEntry {
        enabled,
        ..entry.clone()
    })
}

/// Moves a user-installed skill folder to `<dataDir>/trash/skills/` and forgets its state.
pub fn remove_user_skill(
    uid: &str,
    data_dir: &Path,
    app_resources: Option<&Path>,
) -> SkillResult<PathBuf> {
    let catalogue = load_catalogue(data_dir, app_resources, None);
    let entry = catalogue
        .by_uid(uid)
        .ok_or_else(|| SkillError::new("not_found", format!("skill not found: {uid}")))?;
    if entry.layer != SkillLayer::User {
        return Err(SkillError::new(
            "not_removable",
            "only user-installed skills can be removed",
        ));
    }
    let folder = PathBuf::from(&entry.folder);
    let trash = data_dir.join("trash").join("skills");
    fs::create_dir_all(&trash).map_err(|error| SkillError::from(CoreError::io(&trash, error)))?;
    let base = format!("{}-{}", entry.owner, entry.name);
    let mut destination = trash.join(&base);
    let mut suffix = 1u32;
    while destination.exists() {
        destination = trash.join(format!("{base}-{suffix}"));
        suffix += 1;
    }
    fs::rename(&folder, &destination)
        .map_err(|error| SkillError::from(CoreError::io(&folder, error)))?;
    let (mut state, _) = load_state(data_dir);
    state.disabled.remove(uid);
    state.installed.remove(uid);
    save_state(data_dir, &state)?;
    Ok(destination)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_root(label: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "framekit-skills-{label}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|value| value.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&root).unwrap();
        root
    }

    fn write_skill(root: &Path, owner: &str, name: &str, meta: &str, front: &str) {
        let dir = root.join(owner).join(name);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("SKILL.md"), format!("---\n{front}\n---\n\nBody\n")).unwrap();
        if !meta.is_empty() {
            fs::write(dir.join("framekit.json"), meta).unwrap();
        }
    }

    #[test]
    fn front_matter_parses_quotes_and_blocks() {
        let parsed =
            parse_front_matter("---\nname: demo\ndescription: >\n  hello\n  world\n---\nbody")
                .unwrap();
        assert_eq!(parsed.name, "demo");
        assert_eq!(parsed.description, "hello world");
        let quoted =
            parse_front_matter("---\nname: \"demo-two\"\ndescription: 'It''s fine: yes'\n---\n")
                .unwrap();
        assert_eq!(quoted.name, "demo-two");
        assert_eq!(quoted.description, "It's fine: yes");
        assert!(parse_front_matter("no front matter").is_err());
        assert!(parse_front_matter("---\nname: x\n---\n").is_err());
    }

    #[test]
    fn loads_layers_orders_requires_and_hides_disabled() {
        let root = temp_root("layers");
        let data = root.join("data");
        let resources = root.join("resources");
        let bundled = bundled_skills_dir(&resources);
        write_skill(
            &bundled,
            "framekit",
            "core",
            r#"{"id":"framekit/core","title":"Framekit Core","locked":true,"priority":0,"defaultEnabled":true}"#,
            "name: core\ndescription: Core rules",
        );
        write_skill(
            &bundled,
            "framekit",
            "beta",
            r#"{"id":"framekit/beta","requires":["framekit/core"],"priority":20,"locked":true}"#,
            "name: beta\ndescription: Beta",
        );
        write_skill(
            &bundled,
            "framekit",
            "alpha",
            r#"{"id":"framekit/alpha","priority":10,"locked":true}"#,
            "name: alpha\ndescription: Alpha",
        );
        write_skill(
            &user_skills_dir(&data),
            "acme",
            "style",
            r#"{"id":"acme/style","requires":["framekit/core"],"priority":5}"#,
            "name: style\ndescription: Style",
        );
        let catalogue = load_catalogue(&data, Some(&resources), None);
        assert_eq!(
            catalogue.active,
            vec![
                "framekit/core",
                "acme/style",
                "framekit/alpha",
                "framekit/beta"
            ]
        );
        assert_eq!(catalogue.active_count(), 4);
        assert!(catalogue.by_uid("framekit/core").unwrap().locked);
        let state = SkillsState {
            schema_version: 1,
            disabled: ["acme/style".to_string()].into_iter().collect(),
            installed: BTreeMap::new(),
        };
        save_state(&data, &state).unwrap();
        let catalogue = load_catalogue(&data, Some(&resources), None);
        assert!(!catalogue.active.contains(&"acme/style".to_string()));
        assert!(!catalogue.by_uid("acme/style").unwrap().enabled);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn rejects_invalid_and_installs_removes_folder() {
        let root = temp_root("install");
        let data = root.join("data");
        let source = root.join("source");
        write_skill(
            &root.join("source-parent"),
            "x",
            "y",
            "",
            "name: y\ndescription: Y",
        );
        let good = root.join("source-parent/x/y");
        let (_, meta, _) = validate_skill_files(&good).unwrap();
        assert_eq!(meta.id, "local/y");
        let entry = install_skill_folder(&good, &data, None).unwrap();
        assert_eq!(entry.entry.uid, "local/y");
        assert!(entry.folder.join("SKILL.md").is_file());
        assert!(install_skill_folder(&good, &data, None).is_err());

        fs::create_dir_all(&source).unwrap();
        fs::write(source.join("SKILL.md"), "---\nname: bad\n---\n").unwrap();
        assert!(install_skill_folder(&source, &data, None).is_err());

        let reserved = root.join("reserved");
        write_skill(
            &root.join("reserved-parent"),
            "acme",
            "bad",
            r#"{"id":"framekit/evil"}"#,
            "name: bad\ndescription: Bad",
        );
        let _ = reserved;
        assert!(install_skill_folder(&root.join("reserved-parent/acme/bad"), &data, None).is_err());

        let removed = remove_user_skill("local/y", &data, None).unwrap();
        assert!(removed.is_dir());
        assert!(!entry.folder.exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn locks_state_and_rejects_traversal() {
        let root = temp_root("state");
        let data = root.join("data");
        let resources = root.join("resources");
        let bundled = bundled_skills_dir(&resources);
        write_skill(
            &bundled,
            "framekit",
            "core",
            r#"{"id":"framekit/core","locked":true,"priority":0}"#,
            "name: core\ndescription: Core",
        );
        let err =
            set_skill_enabled("framekit/core", false, &data, Some(&resources), None).unwrap_err();
        assert_eq!(err.code, "locked");
        let bad = root.join("bad");
        fs::create_dir_all(&bad).unwrap();
        fs::write(
            bad.join("SKILL.md"),
            "---\nname: bad\ndescription: Bad\n---\n",
        )
        .unwrap();
        fs::write(bad.join("framekit.json"), r#"{"id":"../escape"}"#).unwrap();
        assert_eq!(validate_skill_files(&bad).unwrap_err().code, "invalid_id");
        assert!(validate_relative_path(Path::new("../x")).is_err());
        let _ = fs::remove_dir_all(root);
    }
}
