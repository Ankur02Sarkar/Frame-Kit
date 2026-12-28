//! Export history (`.framekit/renders.json`), output naming and legacy export migration.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreResult};
use crate::settings::write_atomic;

pub const RENDERS_SCHEMA_VERSION: u32 = 2;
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
    /// Legacy schema-v1 project-relative path, e.g. `renders/film.mp4`. Empty for v2 records.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub path: String,
    /// Folder the user chose for exports (schema v2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_dir: Option<PathBuf>,
    /// Absolute path of the exported file (schema v2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_path: Option<PathBuf>,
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

impl ExportRecord {
    /// Returns the user-visible export location when it is outside the project.
    pub fn resolved_output_path(&self) -> Option<PathBuf> {
        if let Some(path) = &self.output_path {
            return Some(path.clone());
        }
        self.output_dir.as_ref().map(|dir| dir.join(&self.filename))
    }

    /// Returns the legacy project-relative export path for migration only.
    pub fn legacy_project_path(&self, project_dir: &Path) -> Option<PathBuf> {
        if self.resolved_output_path().is_some() || self.path.trim().is_empty() {
            return None;
        }
        Some(project_dir.join(&self.path))
    }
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

pub fn save_export_history(project_dir: &Path, history: &ExportHistory) -> CoreResult<()> {
    let path = history_path(project_dir);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| CoreError::io(parent, error))?;
    }
    let mut saved = history.clone();
    saved.schema_version = RENDERS_SCHEMA_VERSION;
    let bytes = serde_json::to_vec_pretty(&saved).map_err(|error| CoreError::json(&path, error))?;
    write_atomic(&path, &bytes)
}

pub fn append_export_record(project_dir: &Path, record: &ExportRecord) -> CoreResult<()> {
    let (mut history, _) = load_export_history(project_dir);
    history.exports.push(record.clone());
    save_export_history(project_dir, &history)
}

/// Produces a unique timestamped export path inside `export_dir` and its filename.
pub fn next_export_target_in(
    export_dir: &Path,
    slug: &str,
    now: time::OffsetDateTime,
) -> (PathBuf, String) {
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
    let mut index = 1;
    loop {
        let filename = if index == 1 {
            format!("{base_slug}_{stamp}.mp4")
        } else {
            format!("{base_slug}_{stamp}-{index}.mp4")
        };
        let path = export_dir.join(&filename);
        if !path.exists() {
            return (path, filename);
        }
        index += 1;
    }
}

/// Same as [`next_export_target_in`] using the current UTC time.
pub fn next_export_target_now_in(export_dir: &Path, slug: &str) -> (PathBuf, String) {
    next_export_target_in(export_dir, slug, time::OffsetDateTime::now_utc())
}

/// Result of moving a project's legacy `renders/` exports out of the project folder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExportMigration {
    pub moved: usize,
    pub warnings: Vec<String>,
}

fn unique_export_destination(export_dir: &Path, filename: &str) -> PathBuf {
    let direct = export_dir.join(filename);
    if !direct.exists() {
        return direct;
    }
    let source = Path::new(filename);
    let stem = source
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("video");
    let extension = source.extension().and_then(|value| value.to_str());
    let mut index = 2;
    loop {
        let candidate_name = match extension {
            Some(extension) => format!("{stem}-{index}.{extension}"),
            None => format!("{stem}-{index}"),
        };
        let candidate = export_dir.join(candidate_name);
        if !candidate.exists() {
            return candidate;
        }
        index += 1;
    }
}

fn move_export_file(source: &Path, destination: &Path) -> std::io::Result<()> {
    match fs::rename(source, destination) {
        Ok(()) => Ok(()),
        Err(rename_error) => {
            fs::copy(source, destination)?;
            if let Err(remove_error) = fs::remove_file(source) {
                let _ = fs::remove_file(destination);
                return Err(remove_error);
            }
            let _ = rename_error;
            Ok(())
        }
    }
}

/// Moves legacy exports from `<project>/renders/` into `export_dir`, updating schema-v1
/// history records to absolute output paths. Safe to call repeatedly; returns without creating
/// `export_dir` when there is nothing to migrate.
pub fn migrate_project_exports(project_dir: &Path, export_dir: &Path) -> ExportMigration {
    let mut outcome = ExportMigration::default();
    let (mut history, _) = load_export_history(project_dir);
    let renders = project_dir.join("renders");
    let mut sources: Vec<PathBuf> = Vec::new();
    if let Ok(entries) = fs::read_dir(&renders) {
        for entry in entries.flatten() {
            let path = entry.path();
            let is_mp4 = path
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| extension.eq_ignore_ascii_case("mp4"));
            if path.is_file() && is_mp4 {
                sources.push(path);
            }
        }
    }
    for record in &history.exports {
        if let Some(path) = record.legacy_project_path(project_dir)
            && path.is_file()
            && !sources.contains(&path)
        {
            sources.push(path);
        }
    }
    if sources.is_empty() {
        return outcome;
    }
    sources.sort();
    if let Err(error) = fs::create_dir_all(export_dir) {
        outcome
            .warnings
            .push(format!("Could not prepare the export folder: {error}"));
        return outcome;
    }
    let mut moved: Vec<(String, PathBuf, String)> = Vec::new();
    for source in sources {
        let relative = source
            .strip_prefix(project_dir)
            .map(|path| path.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| source.to_string_lossy().to_string());
        let Some(source_name) = source.file_name() else {
            continue;
        };
        let source_name = source_name.to_string_lossy().to_string();
        let destination = unique_export_destination(export_dir, &source_name);
        match move_export_file(&source, &destination) {
            Ok(()) => {
                let filename = destination
                    .file_name()
                    .map(|name| name.to_string_lossy().to_string())
                    .unwrap_or_else(|| source_name.clone());
                moved.push((relative, destination, filename));
                outcome.moved += 1;
            }
            Err(error) => outcome.warnings.push(format!(
                "Could not move {source_name} to the export folder: {error}"
            )),
        }
    }
    let mut changed = false;
    for record in &mut history.exports {
        if record.resolved_output_path().is_some() || record.path.is_empty() {
            continue;
        }
        let relative = record.path.replace('\\', "/");
        if let Some((_, destination, filename)) = moved
            .iter()
            .find(|(relative_path, _, _)| *relative_path == relative)
        {
            record.output_dir = Some(export_dir.to_path_buf());
            record.output_path = Some(destination.clone());
            record.filename = filename.clone();
            record.path.clear();
            changed = true;
        }
    }
    if changed && let Err(error) = save_export_history(project_dir, &history) {
        outcome
            .warnings
            .push(format!("Could not update export history: {error}"));
    }
    outcome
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

    fn sample_record(output_dir: Option<&Path>, output_path: Option<&Path>) -> ExportRecord {
        ExportRecord {
            id: "e1".into(),
            path: String::new(),
            output_dir: output_dir.map(Path::to_path_buf),
            output_path: output_path.map(Path::to_path_buf),
            filename: "film_2026-12-23_10-42-00.mp4".into(),
            created_at: "2026-12-23T10:42:00Z".into(),
            size_bytes: 1234,
            duration_seconds: 2.0,
            width: 640,
            height: 360,
            fps: 24,
            quality: ExportQuality::Looks,
            sha256: "abc".into(),
        }
    }

    #[test]
    fn export_history_appends_and_survives_reload() {
        let dir = temp_dir("append");
        let export_dir = temp_dir("append-out");
        let (empty, warning) = load_export_history(&dir);
        assert!(warning.is_none());
        assert!(empty.exports.is_empty());
        let output_path = export_dir.join("film_2026-12-23_10-42-00.mp4");
        let record = sample_record(Some(&export_dir), Some(&output_path));
        append_export_record(&dir, &record).expect("append");
        let (loaded, warning) = load_export_history(&dir);
        assert!(warning.is_none());
        assert_eq!(loaded.schema_version, RENDERS_SCHEMA_VERSION);
        assert_eq!(loaded.exports, vec![record]);
        fs::remove_dir_all(dir).ok();
        fs::remove_dir_all(export_dir).ok();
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
    fn legacy_history_records_deserialize_and_resolve_for_migration() {
        let dir = temp_dir("legacy");
        fs::create_dir_all(dir.join(".framekit")).expect("dir");
        fs::write(
            history_path(&dir),
            r#"{"schemaVersion":1,"exports":[{"id":"old","path":"renders/old.mp4","filename":"old.mp4","createdAt":"2026-12-20T10:00:00Z","sizeBytes":10,"durationSeconds":1.0,"width":640,"height":360,"fps":24,"quality":"looks","sha256":"x"}]}"#,
        )
        .expect("write");
        let (history, warning) = load_export_history(&dir);
        assert!(warning.is_none());
        assert_eq!(history.schema_version, RENDERS_SCHEMA_VERSION);
        let record = &history.exports[0];
        assert_eq!(record.output_path, None);
        assert_eq!(record.output_dir, None);
        assert_eq!(
            record.legacy_project_path(&dir),
            Some(dir.join("renders/old.mp4"))
        );
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn export_targets_are_unique_for_the_same_timestamp() {
        let dir = temp_dir("unique");
        let export_dir = dir.join("exports");
        fs::create_dir_all(&export_dir).expect("exports");
        let now = time::OffsetDateTime::from_unix_timestamp(1_766_480_000).expect("time");
        let (path1, name1) = next_export_target_in(&export_dir, "film", now);
        assert_eq!(path1, export_dir.join(&name1));
        assert_eq!(name1, "film_2025-12-23_08-53-20.mp4");
        fs::write(&path1, b"x").expect("write");
        let (path2, name2) = next_export_target_in(&export_dir, "film", now);
        assert_ne!(name1, name2);
        assert!(!path2.exists());
        assert!(name2.contains("-2"));
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn legacy_exports_move_out_of_project_and_history_is_idempotent() {
        let root = temp_dir("migrate");
        let project = root.join("project");
        let export_dir = root.join("exports");
        fs::create_dir_all(project.join("renders")).expect("renders");
        fs::create_dir_all(project.join(".framekit")).expect("meta");
        let source = project.join("renders/film_2026-12-23_10-42-00.mp4");
        fs::write(&source, b"video").expect("write");
        fs::write(
            history_path(&project),
            r#"{"schemaVersion":1,"exports":[{"id":"old","path":"renders/film_2026-12-23_10-42-00.mp4","filename":"film_2026-12-23_10-42-00.mp4","createdAt":"2026-12-20T10:00:00Z","sizeBytes":5,"durationSeconds":1.0,"width":640,"height":360,"fps":24,"quality":"looks","sha256":"x"}]}"#,
        )
        .expect("write history");

        let first = migrate_project_exports(&project, &export_dir);
        assert_eq!(first.moved, 1);
        assert!(first.warnings.is_empty());
        assert!(!source.exists());
        let destination = export_dir.join("film_2026-12-23_10-42-00.mp4");
        assert!(destination.is_file());
        let (history, warning) = load_export_history(&project);
        assert!(warning.is_none());
        let record = &history.exports[0];
        assert_eq!(record.output_path.as_deref(), Some(destination.as_path()));
        assert_eq!(record.output_dir.as_deref(), Some(export_dir.as_path()));
        assert!(record.path.is_empty());
        assert_eq!(
            record.resolved_output_path().as_deref(),
            Some(destination.as_path())
        );

        let second = migrate_project_exports(&project, &export_dir);
        assert_eq!(second.moved, 0);
        assert!(second.warnings.is_empty());
        fs::remove_dir_all(root).ok();
    }

    #[test]
    fn legacy_migration_avoids_overwriting_same_named_export() {
        let root = temp_dir("migrate-collision");
        let project = root.join("project");
        let export_dir = root.join("exports");
        fs::create_dir_all(project.join("renders")).expect("renders");
        fs::create_dir_all(&export_dir).expect("exports");
        fs::write(project.join("renders/film.mp4"), b"new").expect("write new");
        fs::write(export_dir.join("film.mp4"), b"old").expect("write old");
        let outcome = migrate_project_exports(&project, &export_dir);
        assert_eq!(outcome.moved, 1);
        assert!(outcome.warnings.is_empty());
        assert_eq!(fs::read(export_dir.join("film.mp4")).unwrap(), b"old");
        assert_eq!(fs::read(export_dir.join("film-2.mp4")).unwrap(), b"new");
        assert!(!project.join("renders/film.mp4").exists());
        fs::remove_dir_all(root).ok();
    }

    #[test]
    fn migration_does_not_create_export_folder_when_nothing_to_move() {
        let root = temp_dir("migrate-empty");
        let project = root.join("project");
        let export_dir = root.join("exports");
        fs::create_dir_all(project.join("renders")).expect("renders");
        let outcome = migrate_project_exports(&project, &export_dir);
        assert_eq!(outcome.moved, 0);
        assert!(!export_dir.exists());
        fs::remove_dir_all(root).ok();
    }
}
