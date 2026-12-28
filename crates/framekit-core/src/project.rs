//! Project metadata and naming rules.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::error::{CoreError, CoreResult};
use crate::settings::write_atomic;

pub const PROJECT_SCHEMA_VERSION: u32 = 1;
pub const SUPPORTED_FPS: [u32; 3] = [24, 30, 60];
pub const MIN_DURATION_SECS: f64 = 1.0;
pub const MAX_DURATION_SECS: f64 = 600.0;
const MAX_NAME_CHARS: usize = 80;
const MAX_SLUG_CHARS: usize = 32;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Aspect {
    #[default]
    #[serde(rename = "16:9")]
    Landscape,
    #[serde(rename = "9:16")]
    Portrait,
    #[serde(rename = "1:1")]
    Square,
    #[serde(rename = "4:5")]
    Portrait45,
}

impl Aspect {
    pub const ALL: [Aspect; 4] = [
        Aspect::Landscape,
        Aspect::Portrait,
        Aspect::Square,
        Aspect::Portrait45,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Landscape => "16:9",
            Self::Portrait => "9:16",
            Self::Square => "1:1",
            Self::Portrait45 => "4:5",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Landscape => "Landscape",
            Self::Portrait => "Portrait",
            Self::Square => "Square",
            Self::Portrait45 => "Social portrait",
        }
    }

    /// Pixel resolution used by the blank HyperFrames composition.
    pub const fn resolution(self) -> (u32, u32) {
        match self {
            Self::Landscape => (1920, 1080),
            Self::Portrait => (1080, 1920),
            Self::Square => (1080, 1080),
            Self::Portrait45 => (1080, 1350),
        }
    }

    /// Size of a card poster placeholder for this aspect (logical points).
    pub fn poster_box(self, width: f32) -> (f32, f32) {
        let (w, h) = self.resolution();
        (width, (width * h as f32 / w as f32).round())
    }
}

impl std::fmt::Display for Aspect {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.id())
    }
}

pub fn is_supported_fps(fps: u32) -> bool {
    SUPPORTED_FPS.contains(&fps)
}

pub fn now_iso() -> String {
    OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".to_string())
}

fn parse_timestamp(value: &str) -> Option<OffsetDateTime> {
    OffsetDateTime::parse(value, &Rfc3339).ok()
}

/// Validates and normalizes a user-entered display name.
///
/// Empty/control-only names become "Untitled video"; slashes and emoji are preserved in the
/// display name and sanitized only when forming the folder slug.
pub fn normalize_display_name(name: &str) -> CoreResult<String> {
    let cleaned: String = name
        .chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return Ok("Untitled video".to_string());
    }
    let count = trimmed.chars().count();
    if count > MAX_NAME_CHARS {
        return Err(CoreError::InvalidName(format!(
            "Project names can be at most {MAX_NAME_CHARS} characters (got {count})."
        )));
    }
    Ok(trimmed.to_string())
}

/// Converts a display name into a safe, ASCII, lowercase folder slug.
pub fn slugify(name: &str) -> String {
    let mut out = String::new();
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches('-');
    let mut slug = String::new();
    for ch in trimmed.chars() {
        if slug.chars().count() >= MAX_SLUG_CHARS {
            break;
        }
        slug.push(ch);
    }
    let slug = slug.trim_matches('-').to_string();
    if slug.is_empty() {
        "video".to_string()
    } else {
        slug
    }
}

pub fn short_id(id: &str) -> String {
    let compact: String = id
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_lowercase();
    compact.chars().take(8).collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct NewProject {
    pub name: String,
    pub aspect: Aspect,
    pub fps: u32,
    pub duration: f64,
}

impl Default for NewProject {
    fn default() -> Self {
        Self {
            name: "Untitled video".to_string(),
            aspect: Aspect::Landscape,
            fps: 30,
            duration: 10.0,
        }
    }
}

impl NewProject {
    pub fn validate(mut self) -> CoreResult<Self> {
        self.name = normalize_display_name(&self.name)?;
        self.duration = validate_duration(self.duration)?;
        if !is_supported_fps(self.fps) {
            return Err(CoreError::InvalidFps(self.fps));
        }
        Ok(self)
    }
}

pub fn validate_duration(duration: f64) -> CoreResult<f64> {
    if !duration.is_finite() || !(MIN_DURATION_SECS..=MAX_DURATION_SECS).contains(&duration) {
        return Err(CoreError::InvalidDuration(duration));
    }
    Ok((duration * 100.0).round() / 100.0)
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectTemplateRef {
    pub id: String,
    pub name: String,
    pub version: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectMeta {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub slug: String,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default)]
    pub last_opened_at: Option<String>,
    pub aspect: Aspect,
    pub fps: u32,
    pub duration: f64,
    #[serde(default)]
    pub template: Option<ProjectTemplateRef>,
    /// Optional per-project TTS voice override (Kokoro voice id).
    #[serde(default)]
    pub default_voice: Option<String>,
}

fn default_schema_version() -> u32 {
    PROJECT_SCHEMA_VERSION
}

impl ProjectMeta {
    pub fn new(
        id: String,
        name: String,
        aspect: Aspect,
        fps: u32,
        duration: f64,
    ) -> CoreResult<Self> {
        let name = normalize_display_name(&name)?;
        let duration = validate_duration(duration)?;
        if !is_supported_fps(fps) {
            return Err(CoreError::InvalidFps(fps));
        }
        let slug = slugify(&name);
        let now = now_iso();
        Ok(Self {
            schema_version: PROJECT_SCHEMA_VERSION,
            id,
            name,
            slug,
            created_at: now.clone(),
            updated_at: now,
            last_opened_at: None,
            aspect,
            fps,
            duration,
            template: None,
            default_voice: None,
        })
    }

    /// Opaque private-library folder name for this project (its id, never its display name).
    pub fn folder_name(&self) -> String {
        self.id.clone()
    }

    pub fn resolution(&self) -> (u32, u32) {
        self.aspect.resolution()
    }

    pub fn total_frames(&self) -> u64 {
        (self.duration * self.fps as f64).round().max(1.0) as u64
    }

    pub fn updated_sort_key(&self) -> OffsetDateTime {
        parse_timestamp(&self.updated_at).unwrap_or(OffsetDateTime::UNIX_EPOCH)
    }

    pub fn last_opened_sort_key(&self) -> OffsetDateTime {
        self.last_opened_at
            .as_deref()
            .and_then(parse_timestamp)
            .unwrap_or_else(|| self.updated_sort_key())
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.id.trim().is_empty() {
            return Err("missing project id".into());
        }
        if self.name.trim().is_empty() {
            return Err("missing project name".into());
        }
        if self.slug.trim().is_empty() {
            return Err("missing project slug".into());
        }
        if !is_supported_fps(self.fps) {
            return Err(format!("unsupported fps {}", self.fps));
        }
        if !self.duration.is_finite()
            || !(MIN_DURATION_SECS..=MAX_DURATION_SECS).contains(&self.duration)
        {
            return Err(format!("invalid duration {}", self.duration));
        }
        if parse_timestamp(&self.created_at).is_none()
            || parse_timestamp(&self.updated_at).is_none()
        {
            return Err("invalid timestamps".into());
        }
        if let Some(voice) = &self.default_voice
            && !crate::tts::VoiceCatalog::bundled().is_valid(voice)
        {
            return Err(format!("unknown default voice {voice}"));
        }
        Ok(())
    }

    pub fn metadata_path(project_dir: &Path) -> PathBuf {
        project_dir.join(".framekit").join("project.json")
    }

    pub fn save_in(&self, project_dir: &Path) -> CoreResult<()> {
        let path = Self::metadata_path(project_dir);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| CoreError::io(parent, error))?;
        }
        let bytes =
            serde_json::to_vec_pretty(self).map_err(|error| CoreError::json(&path, error))?;
        write_atomic(&path, &bytes)
    }

    pub fn load_from(project_dir: &Path) -> Result<Self, String> {
        let path = Self::metadata_path(project_dir);
        let text = fs::read_to_string(&path)
            .map_err(|error| format!("missing or unreadable .framekit/project.json: {error}"))?;
        let meta: Self = serde_json::from_str(&text)
            .map_err(|error| format!("invalid .framekit/project.json: {error}"))?;
        meta.validate()?;
        Ok(meta)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProjectSummary {
    pub meta: ProjectMeta,
    pub dir: PathBuf,
}

impl ProjectSummary {
    pub fn new(meta: ProjectMeta, dir: impl Into<PathBuf>) -> Self {
        Self {
            meta,
            dir: dir.into(),
        }
    }

    pub fn id(&self) -> &str {
        &self.meta.id
    }

    pub fn has_poster(&self) -> bool {
        self.dir.join("preview").join("poster.png").is_file()
            || self.dir.join("preview").join("poster.jpg").is_file()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BrokenProject {
    pub dir: PathBuf,
    pub folder_name: String,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ProjectListEntry {
    Ok(Box<ProjectSummary>),
    Broken(BrokenProject),
}

impl ProjectListEntry {
    pub fn summary(&self) -> Option<&ProjectSummary> {
        match self {
            Self::Ok(summary) => Some(summary),
            Self::Broken(_) => None,
        }
    }

    pub fn broken(&self) -> Option<&BrokenProject> {
        match self {
            Self::Ok(_) => None,
            Self::Broken(broken) => Some(broken),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugify_keeps_folders_safe() {
        assert_eq!(slugify("../../etc/passwd"), "etc-passwd");
        assert_eq!(slugify("summer/launch 🎬"), "summer-launch");
        assert_eq!(slugify("   "), "video");
        assert_eq!(slugify("..."), "video");
        assert_eq!(slugify("My Film: Part 2"), "my-film-part-2");
        assert!(slugify(&"A".repeat(200)).len() <= 32);
        assert!(!slugify("../../x").contains('.'));
        assert!(!slugify("../../x").contains('/'));
    }

    #[test]
    fn display_name_allows_slashes_emoji_but_caps_length() {
        assert_eq!(
            normalize_display_name("  summer/launch 🎬 ").expect("valid"),
            "summer/launch 🎬"
        );
        assert_eq!(
            normalize_display_name("   ").expect("fallback"),
            "Untitled video"
        );
        assert!(normalize_display_name(&"x".repeat(81)).is_err());
        assert_eq!(
            normalize_display_name("line\nbreak").expect("clean"),
            "line break"
        );
    }

    #[test]
    fn aspect_resolutions_are_locked() {
        assert_eq!(Aspect::Landscape.resolution(), (1920, 1080));
        assert_eq!(Aspect::Portrait.resolution(), (1080, 1920));
        assert_eq!(Aspect::Square.resolution(), (1080, 1080));
        assert_eq!(Aspect::Portrait45.resolution(), (1080, 1350));
        let meta = ProjectMeta::new("id".into(), "Film".into(), Aspect::Landscape, 30, 10.0)
            .expect("meta");
        assert_eq!(meta.total_frames(), 300);
        assert_eq!(meta.folder_name(), "id");
    }

    #[test]
    fn new_project_validates_fps_and_duration() {
        let base = NewProject::default();
        assert!(
            NewProject {
                fps: 25,
                ..base.clone()
            }
            .validate()
            .is_err()
        );
        assert!(
            NewProject {
                duration: 0.0,
                ..base.clone()
            }
            .validate()
            .is_err()
        );
        assert!(
            NewProject {
                duration: 601.0,
                ..base.clone()
            }
            .validate()
            .is_err()
        );
        let valid = NewProject {
            name: "  Demo  ".into(),
            aspect: Aspect::Portrait,
            fps: 24,
            duration: 7.5,
        }
        .validate()
        .expect("valid");
        assert_eq!(valid.name, "Demo");
        assert_eq!(valid.duration, 7.5);
    }
}
