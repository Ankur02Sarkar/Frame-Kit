//! On-disk project store: create, list, open, rename, duplicate and move to trash.
//!
//! Projects live in the app-private library under `<dataDir>/.library/projects/<opaque-id>/`
//! with owner-only directory permissions. Legacy libraries are migrated once by
//! [`ProjectStore::migrate_legacy_library`].

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use uuid::Uuid;

use crate::error::{CoreError, CoreResult};
use crate::paths::{Paths, set_private_dir_permissions};
use crate::project::{
    BrokenProject, NewProject, ProjectListEntry, ProjectMeta, ProjectSummary,
    normalize_display_name, now_iso, slugify,
};
use crate::scaffold::write_scaffold;
use crate::settings::write_atomic;

const SKIPPED_DUPLICATE_DIRS: [&str; 3] =
    [".framekit/cache", ".framekit/sessions", ".framekit/history"];
const LIBRARY_MIGRATION_FILE: &str = "migration-v1.json";

#[derive(Clone, Debug)]
pub struct ProjectStore {
    data_dir: PathBuf,
    projects_dir: PathBuf,
}

/// Result of moving legacy projects and trash into the private library.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LibraryMigration {
    pub moved_projects: usize,
    pub moved_broken: usize,
    pub moved_trash: usize,
    pub warnings: Vec<String>,
}

impl ProjectStore {
    pub fn new(data_dir: impl Into<PathBuf>, projects_dir: impl Into<PathBuf>) -> Self {
        Self {
            data_dir: data_dir.into(),
            projects_dir: projects_dir.into(),
        }
    }

    pub fn from_paths(paths: &Paths) -> Self {
        Self::new(paths.data_dir().to_path_buf(), paths.private_projects_dir())
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn projects_dir(&self) -> &Path {
        &self.projects_dir
    }

    /// Project trash lives beside the private projects folder (`.library/trash`).
    pub fn trash_dir(&self) -> PathBuf {
        self.projects_dir
            .parent()
            .map(|parent| parent.join("trash"))
            .unwrap_or_else(|| self.data_dir.join("trash"))
    }

    pub fn private_library_dir(&self) -> PathBuf {
        self.data_dir.join(".library")
    }

    pub fn migration_marker_path(&self) -> PathBuf {
        self.private_library_dir().join(LIBRARY_MIGRATION_FILE)
    }

    pub fn is_library_migrated(&self) -> bool {
        self.migration_marker_path().is_file()
    }

    pub fn ensure_dirs(&self) -> CoreResult<()> {
        for dir in [&self.data_dir, &self.projects_dir] {
            fs::create_dir_all(dir).map_err(|error| CoreError::io(dir, error))?;
        }
        if let Some(parent) = self.projects_dir.parent() {
            set_private_dir_permissions(parent);
        }
        set_private_dir_permissions(&self.projects_dir);
        Ok(())
    }

    /// Creates a blank project and returns its summary.
    pub fn create(&self, request: NewProject) -> CoreResult<ProjectSummary> {
        self.ensure_dirs()?;
        let request = request.validate()?;
        let slug = slugify(&request.name);
        let id = Uuid::new_v4().to_string();
        let dir = self.reserve_project_dir(&id)?;
        let mut meta = ProjectMeta::new(
            id,
            request.name,
            request.aspect,
            request.fps,
            request.duration,
        )?;
        meta.slug = slug;
        if let Err(error) = write_scaffold(&dir, &meta) {
            let _ = fs::remove_dir_all(&dir);
            return Err(error);
        }
        set_private_dir_permissions(&dir);
        Ok(ProjectSummary::new(meta, dir))
    }

    pub(crate) fn reserve_project_dir(&self, id: &str) -> CoreResult<PathBuf> {
        let folder = opaque_folder_for_id(id);
        let dir = self.projects_dir.join(folder);
        fs::create_dir(&dir).map_err(|error| CoreError::io(&dir, error))?;
        set_private_dir_permissions(&dir);
        Ok(dir)
    }

    /// Scans the projects directory, sorted by updated desc; corrupt projects are reported.
    pub fn list(&self) -> CoreResult<Vec<ProjectListEntry>> {
        let mut valid = Vec::new();
        let mut broken = Vec::new();
        let entries = match fs::read_dir(&self.projects_dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(CoreError::io(&self.projects_dir, error)),
        };
        for entry in entries {
            let entry = entry.map_err(|error| CoreError::io(&self.projects_dir, error))?;
            let path = entry.path();
            let Some(folder_name) = path
                .file_name()
                .and_then(|name| name.to_str())
                .map(str::to_string)
            else {
                continue;
            };
            if folder_name.starts_with('.') {
                continue;
            }
            let file_type = entry
                .file_type()
                .map_err(|error| CoreError::io(&path, error))?;
            if !file_type.is_dir() {
                continue;
            }
            let metadata_path = ProjectMeta::metadata_path(&path);
            if metadata_path.is_file() {
                match ProjectMeta::load_from(&path) {
                    Ok(meta) => valid.push(ProjectSummary::new(meta, path)),
                    Err(reason) => broken.push(BrokenProject {
                        dir: path,
                        folder_name: folder_name.clone(),
                        reason,
                    }),
                }
            } else if path.join(".framekit").is_dir() || path.join("index.html").is_file() {
                broken.push(BrokenProject {
                    dir: path,
                    folder_name: folder_name.clone(),
                    reason: "missing .framekit/project.json".to_string(),
                });
            }
        }
        valid.sort_by(|left, right| {
            right
                .meta
                .updated_sort_key()
                .cmp(&left.meta.updated_sort_key())
                .then_with(|| left.meta.name.cmp(&right.meta.name))
        });
        broken.sort_by(|left, right| left.folder_name.cmp(&right.folder_name));
        let mut out = Vec::with_capacity(valid.len() + broken.len());
        out.extend(
            valid
                .into_iter()
                .map(|summary| ProjectListEntry::Ok(Box::new(summary))),
        );
        out.extend(broken.into_iter().map(ProjectListEntry::Broken));
        Ok(out)
    }

    pub fn find(&self, id: &str) -> CoreResult<Option<ProjectSummary>> {
        let entries = self.list()?;
        Ok(entries
            .into_iter()
            .filter_map(|entry| match entry {
                ProjectListEntry::Ok(summary) => Some(*summary),
                ProjectListEntry::Broken(_) => None,
            })
            .find(|summary| summary.meta.id == id))
    }

    /// Marks a project as opened and returns its updated summary.
    pub fn open(&self, id: &str) -> CoreResult<Option<ProjectSummary>> {
        let Some(mut summary) = self.find(id)? else {
            return Ok(None);
        };
        summary.meta.last_opened_at = Some(now_iso());
        summary.meta.save_in(&summary.dir)?;
        Ok(Some(summary))
    }

    /// Renames a project's display name; the opaque storage folder never changes.
    pub fn rename(&self, id: &str, new_name: &str) -> CoreResult<ProjectSummary> {
        let summary = self
            .find(id)?
            .ok_or_else(|| CoreError::NotFound(id.to_string()))?;
        let name = normalize_display_name(new_name)?;
        let new_slug = slugify(&name);
        let mut updated = summary.meta.clone();
        updated.name = name;
        updated.slug = new_slug;
        updated.updated_at = now_iso();
        updated.validate().map_err(CoreError::InvalidName)?;
        updated.save_in(&summary.dir)?;
        Ok(ProjectSummary::new(updated, summary.dir))
    }

    /// Duplicates a project into a new opaque folder with a new id and " copy" name.
    pub fn duplicate(&self, id: &str) -> CoreResult<ProjectSummary> {
        self.ensure_dirs()?;
        let source = self
            .find(id)?
            .ok_or_else(|| CoreError::NotFound(id.to_string()))?;
        let base: String = source.meta.name.chars().take(75).collect();
        let name = normalize_display_name(&format!("{base} copy"))?;
        let slug = slugify(&name);
        let new_id = Uuid::new_v4().to_string();
        let dir = self.reserve_project_dir(&new_id)?;
        let now = now_iso();
        let mut meta = source.meta.clone();
        meta.id = new_id;
        meta.schema_version = crate::project::PROJECT_SCHEMA_VERSION;
        meta.name = name;
        meta.slug = slug;
        meta.created_at = now.clone();
        meta.updated_at = now;
        meta.last_opened_at = None;

        let copy_result =
            copy_dir_filtered(&source.dir, &dir, Path::new("")).and_then(|()| meta.save_in(&dir));
        if let Err(error) = copy_result {
            let _ = fs::remove_dir_all(&dir);
            return Err(error);
        }
        set_private_dir_permissions(&dir);
        Ok(ProjectSummary::new(meta, dir))
    }

    /// Sets or clears a project's default TTS voice override.
    pub fn set_default_voice(&self, id: &str, voice: Option<&str>) -> CoreResult<ProjectSummary> {
        let mut summary = self
            .find(id)?
            .ok_or_else(|| CoreError::NotFound(id.to_string()))?;
        match voice.map(str::trim).filter(|value| !value.is_empty()) {
            Some(value) => {
                if !crate::tts::VoiceCatalog::bundled().is_valid(value) {
                    return Err(CoreError::Voice(format!(
                        "unknown voice '{value}'. {}",
                        crate::tts::VoiceCatalog::bundled().valid_ids_message()
                    )));
                }
                summary.meta.default_voice = Some(value.to_string());
            }
            None => summary.meta.default_voice = None,
        }
        summary.meta.updated_at = now_iso();
        summary.meta.save_in(&summary.dir)?;
        Ok(summary)
    }

    /// Moves a project to the app-managed trash under the private library.
    pub fn delete(&self, id: &str) -> CoreResult<ProjectSummary> {
        let summary = self
            .find(id)?
            .ok_or_else(|| CoreError::NotFound(id.to_string()))?;
        self.move_dir_to_trash(&summary.dir)?;
        Ok(summary)
    }

    /// Moves a corrupt/missing-metadata project folder to the app-managed trash.
    pub fn delete_broken(&self, broken: &BrokenProject) -> CoreResult<()> {
        self.move_dir_to_trash(&broken.dir).map(|_| ())
    }

    fn move_dir_to_trash(&self, dir: &Path) -> CoreResult<PathBuf> {
        let trash = self.trash_dir();
        fs::create_dir_all(&trash).map_err(|error| CoreError::io(&trash, error))?;
        set_private_dir_permissions(&trash);
        let folder_name = dir
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("project");
        let mut destination = trash.join(folder_name);
        if destination.exists() {
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|duration| duration.as_secs())
                .unwrap_or(0);
            destination = trash.join(format!("{folder_name}-{stamp}"));
            let mut index = 2;
            while destination.exists() {
                destination = trash.join(format!("{folder_name}-{stamp}-{index}"));
                index += 1;
            }
        }
        match fs::rename(dir, &destination) {
            Ok(()) => {
                set_private_dir_permissions(&destination);
                Ok(destination)
            }
            Err(rename_error) => {
                // Different volume (legacy custom projects dir): copy then remove the source.
                copy_dir_complete(dir, &destination).map_err(|error| {
                    let _ = fs::remove_dir_all(&destination);
                    CoreError::io(
                        &destination,
                        std::io::Error::other(format!(
                            "move failed ({rename_error}); copy failed: {error}"
                        )),
                    )
                })?;
                fs::remove_dir_all(dir).map_err(|error| CoreError::io(dir, error))?;
                set_private_dir_permissions(&destination);
                Ok(destination)
            }
        }
    }

    /// Moves projects, broken entries and project trash from legacy folders into the private
    /// library. Idempotent and guarded by a one-time marker file.
    pub fn migrate_legacy_library(&self, legacy_dirs: &[PathBuf]) -> LibraryMigration {
        let mut outcome = LibraryMigration::default();
        if self.is_library_migrated() {
            return outcome;
        }
        let legacy_trash = self.data_dir.join("trash");
        let has_legacy_root = legacy_dirs.iter().any(|dir| dir.is_dir()) || legacy_trash.is_dir();
        if !has_legacy_root {
            return outcome;
        }
        if let Err(error) = self.ensure_dirs() {
            outcome.warnings.push(format!(
                "Could not prepare the private project library: {error}"
            ));
            return outcome;
        }
        let mut seen = Vec::new();
        for legacy_dir in legacy_dirs {
            let key = fs::canonicalize(legacy_dir).unwrap_or_else(|_| legacy_dir.clone());
            if seen.contains(&key) || key == self.projects_dir || !legacy_dir.is_dir() {
                continue;
            }
            seen.push(key);
            let mut entries: Vec<PathBuf> = match fs::read_dir(legacy_dir) {
                Ok(entries) => entries
                    .flatten()
                    .map(|entry| entry.path())
                    .filter(|path| {
                        !path
                            .file_name()
                            .and_then(|name| name.to_str())
                            .is_some_and(|name| name.starts_with('.'))
                    })
                    .collect(),
                Err(_) => continue,
            };
            entries.sort();
            for source in entries {
                let is_dir = fs::symlink_metadata(&source)
                    .map(|meta| meta.file_type().is_dir())
                    .unwrap_or(false);
                if !is_dir {
                    continue;
                }
                let meta = ProjectMeta::load_from(&source).ok();
                let destination_name = match &meta {
                    Some(meta) => opaque_folder_for_id(&meta.id),
                    None => Uuid::new_v4().to_string(),
                };
                let destination = self.projects_dir.join(destination_name);
                if destination.exists() {
                    let label = meta
                        .as_ref()
                        .map(|meta| format!("“{}”", meta.name))
                        .unwrap_or_else(|| "an unreadable project".into());
                    outcome.warnings.push(format!(
                        "Could not migrate {label}: a project with the same id already exists."
                    ));
                    continue;
                }
                match move_dir_private(&source, &destination) {
                    Ok(()) => {
                        set_private_dir_permissions(&destination);
                        if meta.is_some() {
                            outcome.moved_projects += 1;
                        } else {
                            outcome.moved_broken += 1;
                        }
                    }
                    Err(_) => {
                        let label = meta
                            .as_ref()
                            .map(|meta| format!("“{}”", meta.name))
                            .unwrap_or_else(|| "a project".into());
                        outcome.warnings.push(format!(
                            "Could not migrate {label} into the private library."
                        ));
                    }
                }
            }
            let empty = fs::read_dir(legacy_dir)
                .map(|mut entries| entries.next().is_none())
                .unwrap_or(false);
            if empty {
                let _ = fs::remove_dir(legacy_dir);
            }
        }
        if legacy_trash.is_dir() {
            let trash = self.trash_dir();
            if fs::create_dir_all(&trash).is_ok() {
                set_private_dir_permissions(&trash);
                if let Ok(entries) = fs::read_dir(&legacy_trash) {
                    let mut trashed: Vec<PathBuf> = entries
                        .flatten()
                        .map(|entry| entry.path())
                        .filter(|path| {
                            path.file_name()
                                .and_then(|name| name.to_str())
                                .is_some_and(|name| name != "skills" && !name.starts_with('.'))
                        })
                        .collect();
                    trashed.sort();
                    for source in trashed {
                        let is_dir = fs::symlink_metadata(&source)
                            .map(|meta| meta.file_type().is_dir())
                            .unwrap_or(false);
                        if !is_dir {
                            continue;
                        }
                        let destination = trash.join(Uuid::new_v4().to_string());
                        match move_dir_private(&source, &destination) {
                            Ok(()) => {
                                set_private_dir_permissions(&destination);
                                outcome.moved_trash += 1;
                            }
                            Err(_) => outcome
                                .warnings
                                .push("Could not migrate a trashed project.".into()),
                        }
                    }
                }
            }
        }
        if outcome.warnings.is_empty() {
            let marker = serde_json::json!({
                "schemaVersion": 1,
                "migratedAt": now_iso(),
            });
            if let Ok(bytes) = serde_json::to_vec_pretty(&marker) {
                let _ = write_atomic(&self.migration_marker_path(), &bytes);
            }
        }
        outcome
    }
}

fn opaque_folder_for_id(id: &str) -> String {
    match Uuid::parse_str(id) {
        Ok(uuid) => uuid.to_string(),
        Err(_) => Uuid::new_v4().to_string(),
    }
}

fn move_dir_private(source: &Path, destination: &Path) -> CoreResult<()> {
    match fs::rename(source, destination) {
        Ok(()) => Ok(()),
        Err(rename_error) => {
            if let Err(error) = copy_dir_complete(source, destination) {
                let _ = fs::remove_dir_all(destination);
                return Err(error);
            }
            if let Err(error) = verify_copied_tree(source, destination) {
                let _ = fs::remove_dir_all(destination);
                return Err(error);
            }
            if let Err(error) = fs::remove_dir_all(source) {
                let _ = fs::remove_dir_all(destination);
                return Err(CoreError::io(source, error));
            }
            let _ = rename_error;
            Ok(())
        }
    }
}

/// Confirms every copied file exists with identical bytes before the legacy source is removed.
fn verify_copied_tree(source: &Path, dest: &Path) -> CoreResult<()> {
    let entries = fs::read_dir(source).map_err(|error| CoreError::io(source, error))?;
    for entry in entries {
        let entry = entry.map_err(|error| CoreError::io(source, error))?;
        let from = entry.path();
        let to = dest.join(entry.file_name());
        let file_type = entry
            .file_type()
            .map_err(|error| CoreError::io(&from, error))?;
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            verify_copied_tree(&from, &to)?;
        } else if file_type.is_file() {
            let source_meta = fs::metadata(&from).map_err(|error| CoreError::io(&from, error))?;
            let dest_meta = fs::metadata(&to).map_err(|error| CoreError::io(&to, error))?;
            if source_meta.len() != dest_meta.len() {
                return Err(CoreError::io(
                    &to,
                    std::io::Error::other("copied file size mismatch"),
                ));
            }
            if !files_equal(&from, &to)? {
                return Err(CoreError::io(
                    &to,
                    std::io::Error::other("copied file content mismatch"),
                ));
            }
        }
    }
    Ok(())
}

fn files_equal(left: &Path, right: &Path) -> CoreResult<bool> {
    use std::io::Read;
    let mut left_file = fs::File::open(left).map_err(|error| CoreError::io(left, error))?;
    let mut right_file = fs::File::open(right).map_err(|error| CoreError::io(right, error))?;
    let mut left_buf = [0u8; 64 * 1024];
    let mut right_buf = [0u8; 64 * 1024];
    loop {
        let left_read = left_file
            .read(&mut left_buf)
            .map_err(|error| CoreError::io(left, error))?;
        let right_read = right_file
            .read(&mut right_buf)
            .map_err(|error| CoreError::io(right, error))?;
        if left_read != right_read || left_buf[..left_read] != right_buf[..right_read] {
            return Ok(false);
        }
        if left_read == 0 {
            return Ok(true);
        }
    }
}

fn copy_dir_complete(source: &Path, dest: &Path) -> CoreResult<()> {
    fs::create_dir_all(dest).map_err(|error| CoreError::io(dest, error))?;
    let entries = fs::read_dir(source).map_err(|error| CoreError::io(source, error))?;
    for entry in entries {
        let entry = entry.map_err(|error| CoreError::io(source, error))?;
        let from = entry.path();
        let to = dest.join(entry.file_name());
        let file_type = entry
            .file_type()
            .map_err(|error| CoreError::io(&from, error))?;
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            copy_dir_complete(&from, &to)?;
        } else if file_type.is_file() {
            fs::copy(&from, &to).map_err(|error| CoreError::io(&to, error))?;
        }
    }
    Ok(())
}

fn copy_dir_filtered(source: &Path, dest: &Path, relative: &Path) -> CoreResult<()> {
    fs::create_dir_all(dest).map_err(|error| CoreError::io(dest, error))?;
    let entries = fs::read_dir(source).map_err(|error| CoreError::io(source, error))?;
    for entry in entries {
        let entry = entry.map_err(|error| CoreError::io(source, error))?;
        let name = entry.file_name();
        let rel = relative.join(&name);
        if SKIPPED_DUPLICATE_DIRS
            .iter()
            .any(|skipped| rel == Path::new(skipped))
        {
            continue;
        }
        let from = entry.path();
        let to = dest.join(&name);
        let file_type = entry
            .file_type()
            .map_err(|error| CoreError::io(&from, error))?;
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            copy_dir_filtered(&from, &to, &rel)?;
        } else if file_type.is_file() {
            fs::copy(&from, &to).map_err(|error| CoreError::io(&to, error))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::Aspect;

    fn temp_root(label: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "framekit-store-{label}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&root).expect("temp root");
        root
    }

    fn temp_store(label: &str) -> (PathBuf, ProjectStore) {
        let root = temp_root(label);
        let store = ProjectStore::new(root.join("data"), root.join("data/.library/projects"));
        store.ensure_dirs().expect("dirs");
        (root, store)
    }

    #[test]
    fn create_sanitizes_names_and_uses_opaque_folders() {
        let (root, store) = temp_store("create");
        for input in ["../../etc/passwd", "summer/launch 🎬", "...", "   "] {
            let summary = store
                .create(NewProject {
                    name: input.into(),
                    aspect: Aspect::Landscape,
                    fps: 30,
                    duration: 10.0,
                })
                .expect("create");
            let folder = summary
                .dir
                .file_name()
                .unwrap()
                .to_string_lossy()
                .to_string();
            assert!(Uuid::parse_str(&folder).is_ok(), "opaque folder: {folder}");
            assert_eq!(folder, summary.meta.id);
            assert!(!summary.meta.slug.contains('/'));
            assert!(summary.dir.starts_with(store.projects_dir()));
            assert!(summary.dir.join("index.html").is_file());
            assert!(summary.dir.join("design.md").is_file());
            assert!(summary.dir.join("AGENTS.md").is_file());
            assert!(summary.dir.join("assets/vendor/gsap.min.js").is_file());
            assert!(summary.dir.join(".framekit/project.json").is_file());
            for folder in [
                "compositions",
                "assets",
                "references",
                "renders",
                "preview",
                ".framekit/cache",
                ".framekit/sessions",
            ] {
                assert!(summary.dir.join(folder).is_dir(), "missing {folder}");
            }
            assert!(Uuid::parse_str(&summary.meta.id).is_ok());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(store.projects_dir())
                .expect("metadata")
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o700);
        }
        fs::remove_dir_all(root).ok();
    }

    #[test]
    fn crud_roundtrip_persists_across_store_reload() {
        let (root, store) = temp_store("crud");
        let created = store
            .create(NewProject {
                name: "Launch Film".into(),
                aspect: Aspect::Portrait,
                fps: 24,
                duration: 12.5,
            })
            .expect("create");
        let id = created.meta.id.clone();

        // Fresh store instance simulates an app restart.
        let reloaded = ProjectStore::new(store.data_dir(), store.projects_dir());
        let listed = reloaded.list().expect("list");
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].summary().unwrap().meta.name, "Launch Film");

        let opened = reloaded.open(&id).expect("open").expect("exists");
        assert!(opened.meta.last_opened_at.is_some());

        let renamed = reloaded.rename(&id, "Renamed / Cut 🎬").expect("rename");
        assert_eq!(renamed.meta.name, "Renamed / Cut 🎬");
        assert_eq!(renamed.meta.slug, "renamed-cut");
        assert_eq!(renamed.dir, created.dir, "rename keeps opaque folder");
        assert!(renamed.dir.join("index.html").is_file());
        assert!(ProjectMeta::load_from(&renamed.dir).expect("meta").name == "Renamed / Cut 🎬");

        let duplicated = reloaded.duplicate(&id).expect("duplicate");
        assert_ne!(duplicated.meta.id, id);
        assert_ne!(duplicated.dir, created.dir);
        assert_eq!(duplicated.meta.name, "Renamed / Cut 🎬 copy");
        assert!(duplicated.dir.join("index.html").is_file());
        assert!(duplicated.dir.join("assets/vendor/gsap.min.js").is_file());
        assert!(!duplicated.dir.join(".framekit/cache/.keep").exists());
        // Duplicating did not mutate the source.
        assert_eq!(
            ProjectMeta::load_from(&renamed.dir)
                .expect("source meta")
                .id,
            id
        );

        let deleted = reloaded.delete(&id).expect("delete");
        assert!(!deleted.dir.exists());
        let trashed = reloaded.trash_dir().join(deleted.dir.file_name().unwrap());
        assert!(trashed.is_dir());
        assert!(trashed.starts_with(reloaded.trash_dir()));
        let after = reloaded.list().expect("list after delete");
        assert_eq!(after.len(), 1);
        assert_eq!(after[0].summary().unwrap().meta.id, duplicated.meta.id);
        assert!(reloaded.find(&id).expect("find").is_none());

        fs::remove_dir_all(root).ok();
    }

    #[test]
    fn list_sorts_updated_desc_and_reports_broken_projects() {
        let (root, store) = temp_store("list");
        let first = store
            .create(NewProject {
                name: "First".into(),
                ..NewProject::default()
            })
            .expect("first");
        std::thread::sleep(std::time::Duration::from_millis(15));
        let second = store
            .create(NewProject {
                name: "Second".into(),
                ..NewProject::default()
            })
            .expect("second");
        let entries = store.list().expect("list");
        let ids: Vec<&str> = entries
            .iter()
            .filter_map(|entry| entry.summary().map(|summary| summary.meta.id.as_str()))
            .collect();
        assert_eq!(ids, vec![second.meta.id.as_str(), first.meta.id.as_str()]);

        // Corrupt metadata is reported, not hidden.
        let corrupt_dir = store.projects_dir().join("broken-12345678");
        fs::create_dir_all(corrupt_dir.join(".framekit")).expect("corrupt dir");
        fs::write(corrupt_dir.join(".framekit/project.json"), "{broken").expect("corrupt file");
        // Folder with index.html but no metadata is also reported.
        let missing_dir = store.projects_dir().join("missing-87654321");
        fs::create_dir_all(&missing_dir).expect("missing dir");
        fs::write(missing_dir.join("index.html"), "<!doctype html>").expect("index");
        let entries = store.list().expect("list broken");
        assert_eq!(
            entries
                .iter()
                .filter(|entry| entry.broken().is_some())
                .count(),
            2
        );
        let broken = entries
            .iter()
            .filter_map(ProjectListEntry::broken)
            .find(|broken| broken.folder_name == "broken-12345678")
            .expect("broken entry");
        store.delete_broken(broken).expect("trash broken");
        assert!(!corrupt_dir.exists());

        fs::remove_dir_all(root).ok();
    }

    #[test]
    fn legacy_library_migrates_projects_broken_entries_and_trash_once() {
        let root = temp_root("migrate");
        let data = root.join("data");
        let legacy_dir = data.join("projects");
        let legacy = ProjectStore::new(data.clone(), legacy_dir.clone());
        legacy.ensure_dirs().expect("legacy dirs");
        let project = legacy
            .create(NewProject {
                name: "Old Film".into(),
                aspect: Aspect::Landscape,
                fps: 30,
                duration: 10.0,
            })
            .expect("legacy project");
        // Add data that must survive migration.
        fs::write(project.dir.join(".framekit/renders.json"), "{}").expect("history");
        fs::write(project.dir.join(".framekit/sessions/s1.jsonl"), "{}\n").expect("session");
        let broken_dir = legacy_dir.join("broken-old-name-12345678");
        fs::create_dir_all(&broken_dir).expect("broken");
        fs::write(broken_dir.join("index.html"), "<!doctype html>").expect("broken html");
        let old_trash = data.join("trash/old-film-12345678");
        fs::create_dir_all(&old_trash).expect("old trash");
        fs::create_dir_all(data.join("trash/skills/acme-style")).expect("skill trash");

        let private = ProjectStore::new(data.clone(), data.join(".library/projects"));
        let outcome = private.migrate_legacy_library(std::slice::from_ref(&legacy_dir));
        assert_eq!(outcome.moved_projects, 1);
        assert_eq!(outcome.moved_broken, 1);
        assert_eq!(outcome.moved_trash, 1);
        assert!(outcome.warnings.is_empty(), "{:?}", outcome.warnings);
        assert!(!legacy_dir.exists(), "empty legacy projects folder removed");
        assert!(private.is_library_migrated());
        assert!(!old_trash.exists());
        assert!(data.join("trash/skills/acme-style").is_dir());

        let migrated_dir = private.projects_dir().join(&project.meta.id);
        assert!(migrated_dir.join("index.html").is_file());
        assert!(migrated_dir.join(".framekit/sessions/s1.jsonl").is_file());
        assert!(migrated_dir.join(".framekit/renders.json").is_file());
        let listed = private.list().expect("list");
        assert_eq!(
            listed
                .iter()
                .filter_map(|entry| entry.summary().map(|summary| summary.meta.name.as_str()))
                .collect::<Vec<_>>(),
            vec!["Old Film"]
        );
        let broken = listed
            .iter()
            .filter_map(ProjectListEntry::broken)
            .collect::<Vec<_>>();
        assert_eq!(broken.len(), 1);
        assert!(Uuid::parse_str(&broken[0].folder_name).is_ok());
        let trash_entries: Vec<_> = fs::read_dir(private.trash_dir())
            .expect("trash")
            .flatten()
            .collect();
        assert_eq!(trash_entries.len(), 1);
        assert!(Uuid::parse_str(&trash_entries[0].file_name().to_string_lossy()).is_ok());

        let again = private.migrate_legacy_library(std::slice::from_ref(&legacy_dir));
        assert_eq!(again, LibraryMigration::default());
        fs::remove_dir_all(root).ok();
    }
}
