//! Local Kokoro TTS metadata: bundled voice catalog, component status helpers and default-voice
//! resolution. The catalog file lives in the app resources (`kokoro-voices.json`) and is embedded
//! here as a compile-time fallback for core-only callers and tests.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::components::{
    ComponentManager, ComponentStatus, ComponentsManifest, InstallOptions, InstallProgress,
    KOKORO_COMPONENT,
};
use crate::error::{CoreError, CoreResult};

pub const KOKORO_VOICES_JSON: &str =
    include_str!("../../../apps/desktop/resources/kokoro-voices.json");
pub const KOKORO_VOICES_FILE: &str = "kokoro-voices.json";
pub const KOKORO_COMPONENT_VERSION: &str = "1.0.0";
pub const KOKORO_MODEL_DIR: &str = "models/kokoro";
pub const KOKORO_VOICES_DIR: &str = "voices";
pub const KOKORO_DEFAULT_VOICE: &str = "af_heart";
pub const KOKORO_SPEED_MIN: f32 = 0.5;
pub const KOKORO_SPEED_MAX: f32 = 2.0;
pub const KOKORO_SPEED_DEFAULT: f32 = 1.0;
pub const KOKORO_SAMPLE_RATE: u32 = 24_000;
pub const MAX_SCRIPT_CHARS: usize = 20_000;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceInfo {
    pub id: String,
    pub name: String,
    pub language: String,
    pub language_label: String,
    pub gender: String,
    pub target_quality: String,
    pub overall_grade: String,
    #[serde(default)]
    pub recommended: bool,
    pub sample_text: String,
    pub file: String,
    pub size_bytes: u64,
    pub sha256: String,
    #[serde(default)]
    pub url: Option<String>,
}

impl VoiceInfo {
    /// `af_heart (Heart, American English, Female)` — compact description for context blocks.
    pub fn describe(&self) -> String {
        format!(
            "{} ({}, {}, {})",
            self.id, self.name, self.language_label, self.gender
        )
    }

    pub fn short_description(&self) -> String {
        format!("{}, {}", self.language_label, self.gender)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceCatalog {
    pub schema_version: u32,
    pub engine: String,
    pub model: String,
    pub revision: String,
    pub dtype: String,
    pub license: String,
    pub source: String,
    pub default_voice: String,
    pub sample_rate: u32,
    pub voices: Vec<VoiceInfo>,
}

impl VoiceCatalog {
    pub fn bundled() -> Self {
        serde_json::from_str(KOKORO_VOICES_JSON).unwrap_or_else(|_| Self {
            schema_version: 1,
            engine: "Kokoro-82M q8 (ONNX, CPU)".into(),
            model: "onnx-community/Kokoro-82M-v1.0-ONNX".into(),
            revision: "1939ad2a8e416c0acfeecc08a694d14ef25f2231".into(),
            dtype: "q8".into(),
            license: "Apache-2.0".into(),
            source: String::new(),
            default_voice: KOKORO_DEFAULT_VOICE.into(),
            sample_rate: KOKORO_SAMPLE_RATE,
            voices: Vec::new(),
        })
    }

    pub fn from_file(path: &Path) -> CoreResult<Self> {
        let text = fs::read_to_string(path).map_err(|error| CoreError::io(path, error))?;
        let catalog: Self =
            serde_json::from_str(&text).map_err(|error| CoreError::json(path, error))?;
        Ok(catalog)
    }

    /// Reads the catalog from app resources when present, otherwise the embedded copy.
    pub fn from_resources(app_resources: Option<&Path>) -> Self {
        if let Some(resources) = app_resources
            && let Ok(catalog) = Self::from_file(&resources.join(KOKORO_VOICES_FILE))
            && !catalog.voices.is_empty()
        {
            return catalog;
        }
        Self::bundled()
    }

    pub fn voice(&self, id: &str) -> Option<&VoiceInfo> {
        self.voices.iter().find(|voice| voice.id == id)
    }

    pub fn ids(&self) -> Vec<&str> {
        self.voices.iter().map(|voice| voice.id.as_str()).collect()
    }

    pub fn is_valid(&self, id: &str) -> bool {
        self.voice(id).is_some()
    }

    pub fn describe(&self, id: &str) -> Option<String> {
        self.voice(id).map(VoiceInfo::describe)
    }

    pub fn valid_ids_message(&self) -> String {
        format!("Valid voices: {}.", self.ids().join(", "))
    }

    pub fn language_groups(&self) -> BTreeMap<String, Vec<&VoiceInfo>> {
        let mut groups: BTreeMap<String, Vec<&VoiceInfo>> = BTreeMap::new();
        for voice in &self.voices {
            groups
                .entry(voice.language_label.clone())
                .or_default()
                .push(voice);
        }
        groups
    }
}

/// Resolves the effective voice id: explicit request (ignoring "default"/empty) → project
/// default → app default → `af_heart`.
pub fn resolve_voice<'a>(
    catalog: &VoiceCatalog,
    explicit: Option<&'a str>,
    project_default: Option<&'a str>,
    app_default: Option<&'a str>,
) -> String {
    let candidates = [explicit, project_default, app_default]
        .into_iter()
        .flatten()
        .map(str::trim)
        .filter(|value| !value.is_empty() && !value.eq_ignore_ascii_case("default"));
    for candidate in candidates {
        if catalog.is_valid(candidate) {
            return candidate.to_string();
        }
    }
    if catalog.is_valid(&catalog.default_voice) {
        catalog.default_voice.clone()
    } else {
        KOKORO_DEFAULT_VOICE.to_string()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TtsState {
    Missing,
    Installed {
        version: String,
        dir: PathBuf,
        model_dir: PathBuf,
        voices_dir: PathBuf,
        voice_count: usize,
    },
    RepairNeeded {
        reason: String,
    },
}

impl TtsState {
    pub fn is_installed(&self) -> bool {
        matches!(self, Self::Installed { .. })
    }

    pub fn status_label(&self) -> &'static str {
        match self {
            Self::Missing => "not installed",
            Self::Installed { .. } => "installed",
            Self::RepairNeeded { .. } => "repair needed",
        }
    }

    pub fn summary(&self) -> String {
        match self {
            Self::Missing => "Not installed".into(),
            Self::Installed {
                version,
                voice_count,
                ..
            } => format!("Installed · Kokoro {version} · {voice_count} voices"),
            Self::RepairNeeded { reason } => format!("Repair needed: {reason}"),
        }
    }
}

pub fn tts_status(components: &ComponentManager) -> TtsState {
    match components.status(KOKORO_COMPONENT) {
        ComponentStatus::Missing => TtsState::Missing,
        ComponentStatus::RepairNeeded { reason } => TtsState::RepairNeeded { reason },
        ComponentStatus::Installed(installed) => {
            let model_dir = installed.dir.join(KOKORO_MODEL_DIR);
            let voices_dir = installed.dir.join(KOKORO_VOICES_DIR);
            let catalog = VoiceCatalog::bundled();
            let voice_count = catalog
                .voices
                .iter()
                .filter(|voice| installed.dir.join(&voice.file).is_file())
                .count();
            TtsState::Installed {
                version: installed.version.clone(),
                dir: installed.dir.clone(),
                model_dir,
                voices_dir,
                voice_count,
            }
        }
    }
}

pub fn components_manager_for(data_dir: &Path) -> CoreResult<ComponentManager> {
    let manifest =
        ComponentsManifest::bundled().map_err(|error| CoreError::Voice(error.to_string()))?;
    Ok(ComponentManager::new(
        manifest,
        data_dir.join("runtime").join("components"),
    ))
}

/// Detects the Kokoro component state from the app data directory (shallow verification).
pub fn detect_tts_status(data_dir: &Path) -> TtsState {
    match components_manager_for(data_dir) {
        Ok(manager) => tts_status(&manager),
        Err(error) => TtsState::RepairNeeded {
            reason: error.to_string(),
        },
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KokoroLaunchPaths {
    pub dir: String,
    pub model_dir: String,
    pub voices_dir: String,
    pub expected_files: Vec<String>,
}

impl KokoroLaunchPaths {
    pub fn from_installed(data_dir: &Path, installed_dir: &Path) -> Self {
        let manifest = ComponentsManifest::bundled().ok();
        let expected_files = manifest
            .as_ref()
            .and_then(|manifest| manifest.component(KOKORO_COMPONENT).ok())
            .map(|def| def.expected_file_paths())
            .unwrap_or_default();
        let _ = data_dir;
        Self {
            dir: installed_dir.display().to_string(),
            model_dir: installed_dir.join(KOKORO_MODEL_DIR).display().to_string(),
            voices_dir: installed_dir.join(KOKORO_VOICES_DIR).display().to_string(),
            expected_files,
        }
    }
}

/// Convenience install wrapper used by tests and headless callers.
pub fn install_kokoro(
    data_dir: &Path,
    options: &InstallOptions,
    cancel: &std::sync::atomic::AtomicBool,
    progress: impl FnMut(InstallProgress),
) -> Result<crate::components::InstalledComponent, crate::components::ComponentError> {
    let manifest = ComponentsManifest::bundled()?;
    let manager = ComponentManager::new(manifest, data_dir.join("runtime").join("components"));
    manager.install(KOKORO_COMPONENT, options, cancel, progress)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_catalog_has_28_voices_and_default() {
        let catalog = VoiceCatalog::bundled();
        assert_eq!(catalog.voices.len(), 28);
        assert_eq!(catalog.default_voice, "af_heart");
        assert!(catalog.is_valid("af_heart"));
        assert!(catalog.is_valid("bm_lewis"));
        assert!(!catalog.is_valid("jf_alpha"));
        assert!(catalog.source.contains(&catalog.revision));
        let heart = catalog.voice("af_heart").unwrap();
        assert_eq!(heart.language_label, "American English");
        assert!(heart.describe().contains("Heart"));
        let groups = catalog.language_groups();
        assert_eq!(groups.get("American English").map(Vec::len), Some(20));
        assert_eq!(groups.get("British English").map(Vec::len), Some(8));
    }

    #[test]
    fn voice_resolution_follows_precedence() {
        let catalog = VoiceCatalog::bundled();
        assert_eq!(
            resolve_voice(
                &catalog,
                Some("bf_emma"),
                Some("am_michael"),
                Some("af_bella")
            ),
            "bf_emma"
        );
        assert_eq!(
            resolve_voice(
                &catalog,
                Some("default"),
                Some("am_michael"),
                Some("af_bella")
            ),
            "am_michael"
        );
        assert_eq!(
            resolve_voice(&catalog, None, None, Some("af_bella")),
            "af_bella"
        );
        assert_eq!(resolve_voice(&catalog, None, None, None), "af_heart");
        // Unknown persisted ids fall back to the next valid default.
        assert_eq!(
            resolve_voice(&catalog, None, Some("nope"), Some("bad")),
            "af_heart"
        );
    }

    #[test]
    fn manifest_files_match_voice_catalog() {
        let manifest = ComponentsManifest::bundled().unwrap();
        let def = manifest.component(KOKORO_COMPONENT).unwrap();
        let catalog = VoiceCatalog::bundled();
        assert_eq!(def.files.len(), 4 + catalog.voices.len());
        for voice in &catalog.voices {
            let file = def
                .files
                .iter()
                .find(|file| file.path == voice.file)
                .unwrap_or_else(|| panic!("missing manifest file for {}", voice.id));
            assert_eq!(file.size_bytes, voice.size_bytes, "{}", voice.id);
            assert_eq!(file.sha256, voice.sha256, "{}", voice.id);
            assert_eq!(file.url, voice.url.clone().unwrap(), "{}", voice.id);
        }
    }
}
