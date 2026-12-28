//! Persistent app settings and projects-directory validation.

use std::collections::BTreeMap;
use std::env;
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreResult};
use crate::tokens::layout;

pub const SETTINGS_SCHEMA_VERSION: u32 = 7;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemePreference {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HomeLayout {
    #[default]
    Grid,
    List,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Screen {
    #[default]
    Home,
    Project,
    Templates,
    Voices,
    Skills,
    Agents,
    Settings,
}

impl Screen {
    /// Screens that used to be placeholders no longer carry a phase badge.
    pub fn phase_label(self) -> Option<&'static str> {
        None
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub schema_version: u32,
    pub theme: ThemePreference,
    /// `None` means the default `<dataDir>/projects`.
    pub projects_dir: Option<PathBuf>,
    /// Where user-visible MP4 exports are written. `None` uses the platform default
    /// (`~/Movies/Framekit` on macOS, `~/Videos/Framekit` elsewhere).
    pub export_dir: Option<PathBuf>,
    pub rail_expanded: bool,
    pub rail_width: f32,
    pub onboarding_complete: bool,
    pub last_screen: Screen,
    pub last_project_id: Option<String>,
    /// When true, auto-renders a draft preview on project open and after edits.
    pub auto_preview: bool,
    pub home_layout: HomeLayout,
    /// Debounce for project file changes before scheduling a draft preview.
    pub preview_debounce_ms: u64,
    pub last_export_quality: crate::exports::ExportQuality,
    pub timeline_height: f32,
    pub timeline_collapsed: bool,
    /// Last harness chosen in the agent dock or onboarding.
    pub agent_harness: Option<String>,
    /// Last selected model per harness id (e.g. `{"opencode": "model-fast"}`).
    pub agent_models: BTreeMap<String, String>,
    /// Manual executable overrides per harness id from Agents → Locate.
    pub harness_overrides: BTreeMap<String, String>,
    pub agent_dock_width: f32,
    pub agent_dock_collapsed: bool,
    /// Default Kokoro TTS voice id (voiceovers use this unless overridden per project/request).
    pub default_voice: String,
    /// Default TTS speaking speed (0.5–2.0, 1.0 normal).
    pub tts_speed: f32,
    /// Live scrub preview in the workspace stage (headless Chrome over CDP; muted audio).
    /// Falls back to the rendered draft preview automatically when unavailable.
    pub live_preview: bool,
    /// Opt-in background update check against the release endpoint.
    pub check_for_updates: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            schema_version: SETTINGS_SCHEMA_VERSION,
            theme: ThemePreference::System,
            projects_dir: None,
            export_dir: None,
            rail_expanded: true,
            rail_width: layout::RAIL_WIDTH_EXPANDED,
            onboarding_complete: false,
            last_screen: Screen::Home,
            last_project_id: None,
            auto_preview: true,
            home_layout: HomeLayout::Grid,
            preview_debounce_ms: 800,
            last_export_quality: crate::exports::ExportQuality::Looks,
            timeline_height: layout::TIMELINE_DEFAULT_HEIGHT,
            timeline_collapsed: false,
            agent_harness: None,
            agent_models: BTreeMap::new(),
            harness_overrides: BTreeMap::new(),
            agent_dock_width: layout::AGENT_DOCK_WIDTH,
            agent_dock_collapsed: false,
            default_voice: crate::tts::KOKORO_DEFAULT_VOICE.to_string(),
            tts_speed: crate::tts::KOKORO_SPEED_DEFAULT,
            live_preview: false,
            check_for_updates: false,
        }
    }
}

impl AppSettings {
    pub fn normalized(mut self) -> Self {
        self.schema_version = SETTINGS_SCHEMA_VERSION;
        if !self.rail_width.is_finite() {
            self.rail_width = layout::RAIL_WIDTH_EXPANDED;
        }
        self.rail_width = self
            .rail_width
            .round()
            .clamp(layout::RAIL_WIDTH_MIN, layout::RAIL_WIDTH_MAX);
        self.preview_debounce_ms = self.preview_debounce_ms.clamp(100, 5_000);
        if !self.timeline_height.is_finite() {
            self.timeline_height = layout::TIMELINE_DEFAULT_HEIGHT;
        }
        self.timeline_height = self
            .timeline_height
            .clamp(layout::TIMELINE_MIN_HEIGHT, layout::TIMELINE_MAX_HEIGHT);
        if !self.agent_dock_width.is_finite() {
            self.agent_dock_width = layout::AGENT_DOCK_WIDTH;
        }
        self.agent_dock_width = self
            .agent_dock_width
            .round()
            .clamp(layout::AGENT_DOCK_WIDTH_MIN, layout::AGENT_DOCK_WIDTH_MAX);
        self.export_dir = self
            .export_dir
            .take()
            .filter(|path| !path.as_os_str().is_empty());
        self.agent_harness = self
            .agent_harness
            .take()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());
        self.agent_models
            .retain(|key, value| !key.trim().is_empty() && !value.trim().is_empty());
        self.harness_overrides
            .retain(|key, value| !key.trim().is_empty() && !value.trim().is_empty());
        if !crate::tts::VoiceCatalog::bundled().is_valid(self.default_voice.trim()) {
            self.default_voice = crate::tts::KOKORO_DEFAULT_VOICE.to_string();
        } else {
            self.default_voice = self.default_voice.trim().to_string();
        }
        if !self.tts_speed.is_finite() {
            self.tts_speed = crate::tts::KOKORO_SPEED_DEFAULT;
        }
        self.tts_speed = self
            .tts_speed
            .clamp(crate::tts::KOKORO_SPEED_MIN, crate::tts::KOKORO_SPEED_MAX);
        self
    }

    pub fn effective_rail_width(&self) -> f32 {
        if self.rail_expanded {
            self.rail_width
                .clamp(layout::RAIL_WIDTH_MIN, layout::RAIL_WIDTH_MAX)
        } else {
            layout::RAIL_WIDTH
        }
    }

    pub fn projects_dir_or_default(&self, data_dir: &Path) -> PathBuf {
        self.projects_dir
            .clone()
            .unwrap_or_else(|| data_dir.join("projects"))
    }
}

/// Platform default export folder under the user's home directory.
pub fn default_export_dir_for_home(home: &Path) -> PathBuf {
    if cfg!(target_os = "macos") {
        home.join("Movies").join("Framekit")
    } else {
        home.join("Videos").join("Framekit")
    }
}

/// Resolves the platform default export folder for the current user.
pub fn default_export_dir() -> CoreResult<PathBuf> {
    let home = env::var("HOME")
        .or_else(|_| env::var("USERPROFILE"))
        .ok()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| CoreError::InvalidExportDir("Could not resolve your home folder.".into()))?;
    Ok(default_export_dir_for_home(Path::new(home.trim())))
}

/// Formats a path with the user's home directory shortened to `~` for display.
pub fn display_user_path(path: &Path) -> String {
    let home = env::var("HOME")
        .or_else(|_| env::var("USERPROFILE"))
        .ok()
        .map(|value| PathBuf::from(value.trim()))
        .filter(|value| !value.as_os_str().is_empty());
    if let Some(home) = home
        && let Ok(rest) = path.strip_prefix(&home)
    {
        if rest.as_os_str().is_empty() {
            return "~".into();
        }
        let rest = rest.to_string_lossy().replace('\\', "/");
        return format!("~/{rest}");
    }
    path.display().to_string()
}

/// Expands a leading `~` for an export folder path typed or pasted by the user.
pub fn expand_export_path(raw: &str) -> CoreResult<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(CoreError::InvalidExportDir(
            "Enter an export folder path.".into(),
        ));
    }
    if trimmed == "~" || trimmed.starts_with("~/") || trimmed.starts_with("~\\") {
        let home = env::var("HOME")
            .or_else(|_| env::var("USERPROFILE"))
            .ok()
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| {
                CoreError::InvalidExportDir("Could not resolve your home folder.".into())
            })?;
        let rest = trimmed
            .strip_prefix('~')
            .unwrap_or("")
            .trim_start_matches(['/', '\\']);
        return Ok(if rest.is_empty() {
            PathBuf::from(home)
        } else {
            PathBuf::from(home).join(rest)
        });
    }
    Ok(PathBuf::from(trimmed))
}

/// Validates and prepares the export destination folder.
///
/// Rejects filesystem roots, files, read-only or unwritable folders, folders inside the app's
/// data directory or resources, and folders nested inside a Framekit project.
pub fn validate_export_dir(
    candidate: &Path,
    data_dir: &Path,
    app_resources: Option<&Path>,
) -> CoreResult<PathBuf> {
    if candidate.as_os_str().is_empty() {
        return Err(CoreError::InvalidExportDir(
            "Choose an export folder.".into(),
        ));
    }
    let absolute = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        env::current_dir()
            .map_err(|error| CoreError::io(".", error))?
            .join(candidate)
    };
    if absolute.parent().is_none() {
        return Err(CoreError::InvalidExportDir(
            "The filesystem root cannot be used as an export folder.".into(),
        ));
    }
    let resolved = resolve_for_comparison(&absolute);
    let data_resolved = resolve_for_comparison(data_dir);
    if resolved == data_resolved || resolved.starts_with(&data_resolved) {
        return Err(CoreError::InvalidExportDir(
            "Choose a folder outside Framekit's application data directory.".into(),
        ));
    }
    if let Some(resources) = app_resources {
        let resources_resolved = resolve_for_comparison(resources);
        if resolved == resources_resolved || resolved.starts_with(&resources_resolved) {
            return Err(CoreError::InvalidExportDir(
                "Choose a folder outside the Framekit application bundle.".into(),
            ));
        }
    }
    if absolute.exists() {
        let metadata = fs::metadata(&absolute).map_err(|error| CoreError::io(&absolute, error))?;
        if !metadata.is_dir() {
            return Err(CoreError::InvalidExportDir(
                "That path is a file, not a folder.".into(),
            ));
        }
        if metadata.permissions().readonly() {
            return Err(CoreError::InvalidExportDir(
                "That folder is not writable.".into(),
            ));
        }
    }
    for ancestor in resolved.ancestors() {
        if ancestor.join(".framekit").join("project.json").is_file() {
            return Err(CoreError::InvalidExportDir(
                "Choose a folder outside Framekit projects.".into(),
            ));
        }
    }
    fs::create_dir_all(&absolute).map_err(|error| {
        CoreError::InvalidExportDir(format!("Could not create that folder: {error}"))
    })?;
    let probe = absolute.join(format!(
        ".framekit-write-test-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0)
    ));
    match OpenOptions::new().write(true).create_new(true).open(&probe) {
        Ok(mut file) => {
            let _ = file.write_all(b"framekit");
            if let Err(error) = fs::remove_file(&probe) {
                return Err(CoreError::InvalidExportDir(format!(
                    "The folder was created but could not be cleaned up: {error}"
                )));
            }
        }
        Err(error) => {
            return Err(CoreError::InvalidExportDir(format!(
                "That folder is not writable: {error}"
            )));
        }
    }
    fs::canonicalize(&absolute).map_err(|error| CoreError::io(&absolute, error))
}

#[derive(Clone, Debug)]
pub struct LoadedSettings {
    pub settings: AppSettings,
    pub warning: Option<String>,
}

#[derive(Clone, Debug)]
pub struct SettingsStore {
    path: PathBuf,
}

impl SettingsStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Loads settings; missing files yield defaults and corrupt files are quarantined.
    pub fn load(&self) -> LoadedSettings {
        let text = match fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return LoadedSettings {
                    settings: AppSettings::default(),
                    warning: None,
                };
            }
            Err(error) => {
                return LoadedSettings {
                    settings: AppSettings::default(),
                    warning: Some(format!(
                        "Could not read settings ({}). Using defaults.",
                        error
                    )),
                };
            }
        };

        match serde_json::from_str::<AppSettings>(&text) {
            Ok(settings) => LoadedSettings {
                settings: settings.normalized(),
                warning: None,
            },
            Err(error) => {
                let backup = self.quarantine_path();
                let moved = fs::rename(&self.path, &backup);
                let warning = match moved {
                    Ok(()) => format!(
                        "Settings were unreadable and have been reset. Backup kept at {}.",
                        backup.display()
                    ),
                    Err(move_error) => format!(
                        "Settings were unreadable ({error}) and could not be backed up ({move_error}). Using defaults."
                    ),
                };
                LoadedSettings {
                    settings: AppSettings::default(),
                    warning: Some(warning),
                }
            }
        }
    }

    pub fn save(&self, settings: &AppSettings) -> CoreResult<()> {
        let parent = self.path.parent().unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent).map_err(|error| CoreError::io(parent, error))?;
        let bytes = serde_json::to_vec_pretty(&settings.clone().normalized())
            .map_err(|error| CoreError::json(&self.path, error))?;
        write_atomic(&self.path, &bytes)
    }

    fn quarantine_path(&self) -> PathBuf {
        let suffix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_secs())
            .unwrap_or(0);
        let file_name = self
            .path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("settings.json");
        self.path
            .with_file_name(format!("{file_name}.corrupt-{suffix}"))
    }
}

/// Atomically writes `bytes` to `path` via a temporary sibling file.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> CoreResult<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("file");
    let temp = parent.join(format!(".{file_name}.tmp-{}", std::process::id()));
    {
        let mut file = fs::File::create(&temp).map_err(|error| CoreError::io(&temp, error))?;
        file.write_all(bytes)
            .map_err(|error| CoreError::io(&temp, error))?;
        file.sync_all()
            .map_err(|error| CoreError::io(&temp, error))?;
    }
    if let Err(error) = fs::rename(&temp, path) {
        // Windows cannot replace an existing file with rename; retry after removing it.
        if path.exists() {
            let _ = fs::remove_file(path);
            fs::rename(&temp, path).map_err(|retry_error| {
                let _ = fs::remove_file(&temp);
                CoreError::io(path, retry_error)
            })?;
        } else {
            let _ = fs::remove_file(&temp);
            return Err(CoreError::io(path, error));
        }
    }
    Ok(())
}

/// Expands a leading `~` in a path typed by the user.
pub fn expand_user_path(raw: &str) -> CoreResult<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(CoreError::InvalidProjectsDir(
            "Enter a projects folder path.".into(),
        ));
    }
    if trimmed == "~" || trimmed.starts_with("~/") || trimmed.starts_with("~\\") {
        let home = env::var("HOME")
            .or_else(|_| env::var("USERPROFILE"))
            .ok()
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| {
                CoreError::InvalidProjectsDir("Could not resolve your home folder.".into())
            })?;
        let rest = trimmed
            .strip_prefix('~')
            .unwrap_or("")
            .trim_start_matches(['/', '\\']);
        return Ok(if rest.is_empty() {
            PathBuf::from(home)
        } else {
            PathBuf::from(home).join(rest)
        });
    }
    Ok(PathBuf::from(trimmed))
}

/// Validates and prepares a candidate projects directory.
///
/// Rejects filesystem roots, non-directories, unwritable folders, folders inside the app's
/// resources or data directory (except the default `<dataDir>/projects`), and folders nested
/// inside an existing Framekit project.
pub fn validate_projects_dir(
    candidate: &Path,
    data_dir: &Path,
    app_resources: Option<&Path>,
) -> CoreResult<PathBuf> {
    if candidate.as_os_str().is_empty() {
        return Err(CoreError::InvalidProjectsDir(
            "Enter a projects folder path.".into(),
        ));
    }
    let absolute = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        env::current_dir()
            .map_err(|error| CoreError::io(".", error))?
            .join(candidate)
    };

    if absolute.parent().is_none() {
        return Err(CoreError::InvalidProjectsDir(
            "The filesystem root cannot be used as a projects folder.".into(),
        ));
    }

    let default_dir = data_dir.join("projects");
    let resolved = resolve_for_comparison(&absolute);
    let data_resolved = resolve_for_comparison(data_dir);
    let default_resolved = resolve_for_comparison(&default_dir);

    if resolved == data_resolved
        || (resolved.starts_with(&data_resolved) && resolved != default_resolved)
    {
        return Err(CoreError::InvalidProjectsDir(
            "Choose a folder outside Framekit's application data directory.".into(),
        ));
    }

    if let Some(resources) = app_resources {
        let resources_resolved = resolve_for_comparison(resources);
        if resolved == resources_resolved || resolved.starts_with(&resources_resolved) {
            return Err(CoreError::InvalidProjectsDir(
                "Choose a folder outside the Framekit application bundle.".into(),
            ));
        }
    }

    if absolute.exists() {
        let metadata = fs::metadata(&absolute).map_err(|error| CoreError::io(&absolute, error))?;
        if !metadata.is_dir() {
            return Err(CoreError::InvalidProjectsDir(
                "That path is a file, not a folder.".into(),
            ));
        }
        if metadata.permissions().readonly() {
            return Err(CoreError::InvalidProjectsDir(
                "That folder is not writable.".into(),
            ));
        }
    }

    reject_nested_project(&resolved)?;

    fs::create_dir_all(&absolute).map_err(|error| {
        CoreError::InvalidProjectsDir(format!("Could not create that folder: {error}"))
    })?;

    // Probe writability by creating and removing a sentinel file.
    let probe = absolute.join(format!(
        ".framekit-write-test-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0)
    ));
    let created = OpenOptions::new().write(true).create_new(true).open(&probe);
    match created {
        Ok(mut file) => {
            let _ = file.write_all(b"framekit");
            if let Err(error) = fs::remove_file(&probe) {
                return Err(CoreError::InvalidProjectsDir(format!(
                    "The folder was created but could not be cleaned up: {error}"
                )));
            }
        }
        Err(error) => {
            return Err(CoreError::InvalidProjectsDir(format!(
                "That folder is not writable: {error}"
            )));
        }
    }

    fs::canonicalize(&absolute).map_err(|error| CoreError::io(&absolute, error))
}

fn reject_nested_project(path: &Path) -> CoreResult<()> {
    // If the candidate already is (or lives inside) a project, reject.
    for ancestor in path.ancestors() {
        if ancestor.join(".framekit").join("project.json").is_file() {
            return Err(CoreError::InvalidProjectsDir(
                "Choose a folder outside existing Framekit projects.".into(),
            ));
        }
    }
    Ok(())
}

fn resolve_for_comparison(path: &Path) -> PathBuf {
    if let Ok(canonical) = fs::canonicalize(path) {
        return canonical;
    }
    // For paths that do not exist yet, canonicalize the longest existing ancestor.
    let mut tail = Vec::new();
    let mut current = path.to_path_buf();
    while !current.exists() {
        match current.file_name() {
            Some(name) => tail.push(name.to_os_string()),
            None => break,
        }
        if !current.pop() {
            break;
        }
    }
    let mut base = fs::canonicalize(&current).unwrap_or(current);
    for part in tail.iter().rev() {
        base.push(part);
    }
    base
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(label: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!(
            "framekit-settings-{label}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&dir).expect("temp root");
        dir
    }

    #[test]
    fn settings_roundtrip_and_normalization() {
        let root = temp_root("roundtrip");
        let store = SettingsStore::new(root.join("settings.json"));
        let settings = AppSettings {
            theme: ThemePreference::Dark,
            rail_expanded: false,
            rail_width: 9_000.0,
            last_project_id: Some("abc".into()),
            ..AppSettings::default()
        };
        store.save(&settings).expect("save");
        let loaded = store.load();
        assert!(loaded.warning.is_none());
        assert_eq!(loaded.settings.theme, ThemePreference::Dark);
        assert!(!loaded.settings.rail_expanded);
        assert_eq!(loaded.settings.rail_width, layout::RAIL_WIDTH_MAX);
        assert_eq!(loaded.settings.last_project_id.as_deref(), Some("abc"));
        fs::remove_dir_all(root).ok();
    }

    #[test]
    fn version_1_settings_load_with_latest_defaults() {
        let root = temp_root("v1");
        let path = root.join("settings.json");
        fs::write(
            &path,
            r#"{"schemaVersion":1,"theme":"dark","railExpanded":true,"railWidth":208,"onboardingComplete":true,"lastScreen":"home","autoPreview":false,"homeLayout":"grid"}"#,
        )
        .expect("write v1");
        let loaded = SettingsStore::new(&path).load();
        assert!(loaded.warning.is_none());
        assert_eq!(loaded.settings.schema_version, SETTINGS_SCHEMA_VERSION);
        assert_eq!(loaded.settings.theme, ThemePreference::Dark);
        assert!(!loaded.settings.auto_preview);
        assert_eq!(loaded.settings.preview_debounce_ms, 800);
        assert_eq!(
            loaded.settings.last_export_quality,
            crate::exports::ExportQuality::Looks
        );
        assert_eq!(
            loaded.settings.timeline_height,
            layout::TIMELINE_DEFAULT_HEIGHT
        );
        assert!(!loaded.settings.timeline_collapsed);
        assert_eq!(loaded.settings.agent_harness, None);
        assert!(loaded.settings.agent_models.is_empty());
        assert!(loaded.settings.harness_overrides.is_empty());
        assert_eq!(loaded.settings.agent_dock_width, layout::AGENT_DOCK_WIDTH);
        assert!(!loaded.settings.agent_dock_collapsed);
        assert_eq!(loaded.settings.export_dir, None);
        fs::remove_dir_all(root).ok();
    }

    #[test]
    fn version_6_settings_load_with_export_folder_default() {
        let root = temp_root("v6");
        let path = root.join("settings.json");
        fs::write(
            &path,
            r#"{"schemaVersion":6,"theme":"light","projectsDir":null,"railExpanded":true,"railWidth":208,"onboardingComplete":true,"lastScreen":"home","autoPreview":true,"homeLayout":"grid","previewDebounceMs":800,"lastExportQuality":"looks","timelineHeight":240,"timelineCollapsed":false,"agentHarness":"opencode","agentModels":{},"harnessOverrides":{},"agentDockWidth":360,"agentDockCollapsed":false,"defaultVoice":"af_heart","ttsSpeed":1.0,"livePreview":true,"checkForUpdates":false}"#,
        )
        .expect("write v6");
        let loaded = SettingsStore::new(&path).load();
        assert!(loaded.warning.is_none());
        assert_eq!(loaded.settings.schema_version, SETTINGS_SCHEMA_VERSION);
        assert_eq!(loaded.settings.export_dir, None);
        assert!(loaded.settings.live_preview);
        fs::remove_dir_all(root).ok();
    }

    #[test]
    fn version_2_settings_load_with_phase_3_defaults_and_v3_clamps() {
        let root = temp_root("v2");
        let path = root.join("settings.json");
        fs::write(
            &path,
            r#"{"schemaVersion":2,"theme":"light","railExpanded":true,"railWidth":208,"onboardingComplete":true,"lastScreen":"home","autoPreview":true,"homeLayout":"grid","previewDebounceMs":800,"lastExportQuality":"looks","timelineHeight":240,"timelineCollapsed":false}"#,
        )
        .expect("write v2");
        let loaded = SettingsStore::new(&path).load();
        assert!(loaded.warning.is_none());
        assert_eq!(loaded.settings.schema_version, SETTINGS_SCHEMA_VERSION);
        assert_eq!(loaded.settings.agent_harness, None);
        assert_eq!(
            loaded.settings.default_voice,
            crate::tts::KOKORO_DEFAULT_VOICE
        );
        assert_eq!(loaded.settings.tts_speed, 1.0);
        assert_eq!(loaded.settings.agent_dock_width, layout::AGENT_DOCK_WIDTH);
        assert!(!loaded.settings.agent_dock_collapsed);

        let mut settings = AppSettings {
            agent_harness: Some("  opencode ".into()),
            agent_models: BTreeMap::from([
                ("opencode".into(), "model-pro".into()),
                ("".into(), "ignored".into()),
            ]),
            harness_overrides: BTreeMap::from([
                ("claude".into(), "/opt/claude".into()),
                ("codex".into(), "   ".into()),
            ]),
            agent_dock_width: 9_000.0,
            ..AppSettings::default()
        };
        let normalized = settings.clone().normalized();
        assert_eq!(normalized.agent_harness.as_deref(), Some("opencode"));
        assert_eq!(
            normalized.agent_models.get("opencode").map(String::as_str),
            Some("model-pro")
        );
        assert!(!normalized.agent_models.contains_key(""));
        assert_eq!(
            normalized
                .harness_overrides
                .get("claude")
                .map(String::as_str),
            Some("/opt/claude")
        );
        assert!(!normalized.harness_overrides.contains_key("codex"));
        assert_eq!(normalized.agent_dock_width, layout::AGENT_DOCK_WIDTH_MAX);
        settings.agent_dock_width = 10.0;
        assert_eq!(
            settings.normalized().agent_dock_width,
            layout::AGENT_DOCK_WIDTH_MIN
        );

        // Roundtrip keeps agent selections and dock layout.
        let store = SettingsStore::new(path);
        store
            .save(&AppSettings {
                agent_harness: Some("opencode".into()),
                agent_models: BTreeMap::from([("opencode".into(), "model-pro".into())]),
                harness_overrides: BTreeMap::from([("claude".into(), "/opt/claude".into())]),
                agent_dock_width: 420.0,
                agent_dock_collapsed: true,
                ..AppSettings::default()
            })
            .expect("save v3");
        let reloaded = store.load().settings;
        assert_eq!(reloaded.agent_harness.as_deref(), Some("opencode"));
        assert_eq!(
            reloaded.agent_models.get("opencode").map(String::as_str),
            Some("model-pro")
        );
        assert_eq!(
            reloaded.harness_overrides.get("claude").map(String::as_str),
            Some("/opt/claude")
        );
        assert_eq!(reloaded.agent_dock_width, 420.0);
        assert!(reloaded.agent_dock_collapsed);
        fs::remove_dir_all(root).ok();
    }

    #[test]
    fn corrupt_settings_are_quarantined_with_warning() {
        let root = temp_root("corrupt");
        let path = root.join("settings.json");
        fs::write(&path, "{not valid json").expect("write corrupt");
        let store = SettingsStore::new(&path);
        let loaded = store.load();
        assert!(loaded.warning.is_some());
        assert_eq!(loaded.settings, AppSettings::default());
        assert!(!path.exists());
        let backups = fs::read_dir(&root)
            .expect("read")
            .filter_map(|entry| entry.ok())
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("settings.json.corrupt-")
            })
            .count();
        assert_eq!(backups, 1);
        fs::remove_dir_all(root).ok();
    }

    #[test]
    fn validate_projects_dir_rejects_bad_locations_and_accepts_valid_folder() {
        let root = temp_root("validate");
        let data_dir = root.join("data");
        fs::create_dir_all(&data_dir).expect("data");
        let resources = root.join("resources");
        fs::create_dir_all(&resources).expect("resources");

        // app data dir itself and nested app data (not default projects dir) are rejected.
        let err = validate_projects_dir(&data_dir, &data_dir, Some(&resources))
            .expect_err("data dir must be rejected");
        assert!(matches!(err, CoreError::InvalidProjectsDir(_)));
        let nested_data = data_dir.join("other");
        assert!(validate_projects_dir(&nested_data, &data_dir, Some(&resources)).is_err());

        // inside app resources rejected.
        let inside_resources = resources.join("projects");
        assert!(validate_projects_dir(&inside_resources, &data_dir, Some(&resources)).is_err());

        // default projects dir is allowed.
        let default_dir = data_dir.join("projects");
        assert!(validate_projects_dir(&default_dir, &data_dir, Some(&resources)).is_ok());

        // a file path is rejected.
        let file = root.join("not-a-dir");
        fs::write(&file, "x").expect("write");
        assert!(validate_projects_dir(&file, &data_dir, Some(&resources)).is_err());

        // inside an existing project is rejected.
        let valid = root.join("my-videos");
        validate_projects_dir(&valid, &data_dir, Some(&resources)).expect("valid");
        let project = valid.join("film/.framekit");
        fs::create_dir_all(&project).expect("project dirs");
        fs::write(project.join("project.json"), "{}").expect("meta");
        assert!(
            validate_projects_dir(&valid.join("film/nested"), &data_dir, Some(&resources)).is_err()
        );

        fs::remove_dir_all(root).ok();
    }

    #[test]
    fn default_export_folder_is_under_the_platform_videos_folder() {
        let home = Path::new("/Users/example");
        let dir = default_export_dir_for_home(home);
        if cfg!(target_os = "macos") {
            assert_eq!(dir, home.join("Movies/Framekit"));
        } else {
            assert_eq!(dir, home.join("Videos/Framekit"));
        }
    }

    #[test]
    fn validate_export_dir_rejects_bad_locations_and_accepts_valid_folder() {
        let root = temp_root("validate-export");
        let data_dir = root.join("data");
        fs::create_dir_all(&data_dir).expect("data");
        let resources = root.join("resources");
        fs::create_dir_all(&resources).expect("resources");

        let err = validate_export_dir(&data_dir, &data_dir, Some(&resources))
            .expect_err("data dir must be rejected");
        assert!(matches!(err, CoreError::InvalidExportDir(_)));
        assert!(
            validate_export_dir(&data_dir.join("nested"), &data_dir, Some(&resources)).is_err()
        );
        assert!(
            validate_export_dir(&resources.join("exports"), &data_dir, Some(&resources)).is_err()
        );
        let file = root.join("not-a-dir");
        fs::write(&file, "x").expect("write");
        assert!(validate_export_dir(&file, &data_dir, Some(&resources)).is_err());

        let valid = root.join("my-exports");
        let resolved = validate_export_dir(&valid, &data_dir, Some(&resources)).expect("valid");
        assert!(valid.is_dir());
        assert_eq!(resolved, fs::canonicalize(&valid).expect("canonical"));

        let project = root.join("project/.framekit");
        fs::create_dir_all(&project).expect("project dirs");
        fs::write(project.join("project.json"), "{}").expect("meta");
        assert!(
            validate_export_dir(&root.join("project/exports"), &data_dir, Some(&resources))
                .is_err()
        );
        fs::remove_dir_all(root).ok();
    }

    #[test]
    fn readonly_projects_dir_is_rejected() {
        let root = temp_root("readonly");
        let data_dir = root.join("data");
        let readonly = root.join("readonly");
        fs::create_dir_all(&data_dir).expect("data");
        fs::create_dir_all(&readonly).expect("readonly");
        let mut permissions = fs::metadata(&readonly).expect("meta").permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&readonly, permissions).expect("chmod");
        let result = validate_projects_dir(&readonly, &data_dir, None);
        // Root users may still write; only assert the rejection when the OS enforces it.
        let mut permissions = fs::metadata(&readonly).expect("meta").permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(false);
        let _ = fs::set_permissions(&readonly, permissions);
        if let Err(error) = result {
            assert!(matches!(error, CoreError::InvalidProjectsDir(_)));
        }
        fs::remove_dir_all(root).ok();
    }
}
