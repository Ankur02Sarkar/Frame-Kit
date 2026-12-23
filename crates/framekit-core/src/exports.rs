//! Export history (`.framekit/renders.json`) and export naming helpers.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreResult};
use crate::settings::write_atomic;

pub const RENDERS_SCHEMA_VERSION: u32 = 1;
pub const HISTORY_FILE: &str = ".framekit/renders.json";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExportQuality {
    Draft,
    #[default]
    Looks,
    Delivery,
}

impl ExportQuality {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Looks => "looks",
            Self::Delivery => "delivery",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Draft => "Draft",
            Self::Looks => "Looks",
            Self::Delivery => "Delivery",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Draft => "Fastest render for quick sharing",
            Self::Looks => "Recommended balance of quality and speed",
            Self::Delivery => "Highest quality for publishing",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "draft" => Some(Self::Draft),
            "looks" => Some(Self::Looks),
            "delivery" => Some(Self::Delivery),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ExportRecord {
    pub id: String,
    /// Path relative to the project folder, e.g. `renders/summer-launch-film_2026-12-23_10-42-00.mp4`.
    pub path: String,
    pub filename: String,
    pub created_at: String,
    pub size_bytes: u64,
    pub duration_seconds: f64,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub quality: ExportQuality,
    pub sha256: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ExportHistory {
    #[serde(default = "default_schema")]
    pub schema_version: u32,
    #[serde(default)]
    pub exports: Vec<ExportRecord>,
}

fn default_schema() -> u32 {
    RENDERS_SCHEMA_VERSION
}

impl Default for ExportHistory {
    fn default() -> Self {
        Self {
            schema_version: RENDERS_SCHEMA_VERSION,
            exports: Vec::new(),
        }
    }
}

pub fn history_path(project_dir: &Path) -> PathBuf {
    project_dir.join(HISTORY_FILE)
}

/// Loads export history. Missing or corrupt files yield empty history plus an optional warning.
pub fn load_export_history(project_dir: &Path) -> (ExportHistory, Option<String>) {
    let path = history_path(project_dir);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return (ExportHistory::default(), None);
        }
        Err(error) => {
            return (
                ExportHistory::default(),
                Some(format!("Could not read export history: {error}")),
            );
        }
    };
    match serde_json::from_str::<ExportHistory>(&text) {
        Ok(mut history) => {
            history.schema_version = RENDERS_SCHEMA_VERSION;
            (history, None)
        }
        Err(error) => (
            ExportHistory::default(),
            Some(format!(
                "Export history was unreadable and ignored: {error}"
            )),
        ),
    }
}

pub fn append_export_record(project_dir: &Path, record: &ExportRecord) -> CoreResult<()> {
    let (mut history, _) = load_export_history(project_dir);
    history.exports.push(record.clone());
    history.schema_version = RENDERS_SCHEMA_VERSION;
    let path = history_path(project_dir);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| CoreError::io(parent, error))?;
    }
    let bytes =
        serde_json::to_vec_pretty(&history).map_err(|error| CoreError::json(&path, error))?;
    write_atomic(&path, &bytes)
}

/// Same as [`next_export_target`] using the current UTC time.
pub fn next_export_target_now(project_dir: &Path, slug: &str) -> (PathBuf, String, String) {
    next_export_target(project_dir, slug, time::OffsetDateTime::now_utc())
}

/// Produces a unique timestamped export path under `renders/` and its relative path/filename.
pub fn next_export_target(
    project_dir: &Path,
    slug: &str,
    now: time::OffsetDateTime,
) -> (PathBuf, String, String) {
    let stamp = format!(
        "{:04}-{:02}-{:02}_{:02}-{:02}-{:02}",
        now.year(),
        u8::from(now.month()),
        now.day(),
        now.hour(),
        now.minute(),
        now.second()
    );
    let base_slug = if slug.trim().is_empty() {
        "video"
    } else {
        slug.trim()
    };
    let renders = project_dir.join("renders");
    let mut index = 1;
    loop {
        let filename = if index == 1 {
            format!("{base_slug}_{stamp}.mp4")
        } else {
            format!("{base_slug}_{stamp}-{index}.mp4")
        };
        let path = renders.join(&filename);
        if !path.exists() {
            let relative = format!("renders/{filename}");
            return (path, relative, filename);
        }
        index += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "framekit-exports-{label}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&dir).expect("temp");
        dir
    }

    #[test]
    fn export_history_appends_and_survives_reload() {
        let dir = temp_dir("append");
        let (empty, warning) = load_export_history(&dir);
        assert!(warning.is_none());
        assert!(empty.exports.is_empty());
        let record = ExportRecord {
            id: "e1".into(),
            path: "renders/film_2026-12-23_10-42-00.mp4".into(),
            filename: "film_2026-12-23_10-42-00.mp4".into(),
            created_at: "2026-12-23T10:42:00Z".into(),
            size_bytes: 1234,
            duration_seconds: 2.0,
            width: 640,
            height: 360,
            fps: 24,
            quality: ExportQuality::Looks,
            sha256: "abc".into(),
        };
        append_export_record(&dir, &record).expect("append");
        let (loaded, warning) = load_export_history(&dir);
        assert!(warning.is_none());
        assert_eq!(loaded.exports, vec![record]);
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn corrupt_history_is_ignored_with_warning() {
        let dir = temp_dir("corrupt");
        fs::create_dir_all(dir.join(".framekit")).expect("dir");
        fs::write(history_path(&dir), "{nope").expect("write");
        let (history, warning) = load_export_history(&dir);
        assert!(history.exports.is_empty());
        assert!(warning.is_some());
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn export_targets_are_unique_for_the_same_timestamp() {
        let dir = temp_dir("unique");
        fs::create_dir_all(dir.join("renders")).expect("renders");
        let now = time::OffsetDateTime::from_unix_timestamp(1_766_480_000).expect("time");
        let (path1, rel1, name1) = next_export_target(&dir, "film", now);
        assert_eq!(rel1, format!("renders/{name1}"));
        fs::write(&path1, b"x").expect("write");
        let (path2, _rel2, name2) = next_export_target(&dir, "film", now);
        assert_ne!(name1, name2);
        assert!(!path2.exists());
        assert!(name2.contains("-2"));
        fs::remove_dir_all(dir).ok();
    }
}
