//! On-disk project store: create, list, open, rename, duplicate and move to trash.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use uuid::Uuid;

use crate::error::{CoreError, CoreResult};
use crate::paths::Paths;
use crate::project::{
    BrokenProject, NewProject, ProjectListEntry, ProjectMeta, ProjectSummary,
    normalize_display_name, now_iso, short_id, slugify,
};
use crate::scaffold::write_scaffold;

const SKIPPED_DUPLICATE_DIRS: [&str; 3] =
    [".framekit/cache", ".framekit/sessions", ".framekit/history"];

#[derive(Clone, Debug)]
pub struct ProjectStore {
    data_dir: PathBuf,
    projects_dir: PathBuf,
}

impl ProjectStore {
    pub fn new(data_dir: impl Into<PathBuf>, projects_dir: impl Into<PathBuf>) -> Self {
        Self {
            data_dir: data_dir.into(),
            projects_dir: projects_dir.into(),
        }
    }

    pub fn from_paths(paths: &Paths) -> Self {
        Self::new(paths.data_dir().to_path_buf(), paths.default_projects_dir())
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn projects_dir(&self) -> &Path {
        &self.projects_dir
    }

    pub fn trash_dir(&self) -> PathBuf {
        self.data_dir.join("trash")
    }

    pub fn ensure_dirs(&self) -> CoreResult<()> {
        for dir in [&self.data_dir, &self.projects_dir] {
            fs::create_dir_all(dir).map_err(|error| CoreError::io(dir, error))?;
        }
        Ok(())
    }

    /// Creates a blank project and returns its summary.
    pub fn create(&self, request: NewProject) -> CoreResult<ProjectSummary> {
        self.ensure_dirs()?;
        let request = request.validate()?;
        let slug = slugify(&request.name);
        let dir = self.reserve_project_dir(&slug)?;
        let id = Uuid::new_v4().to_string();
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
        Ok(ProjectSummary::new(meta, dir))
    }

    pub(crate) fn reserve_project_dir(&self, slug: &str) -> CoreResult<PathBuf> {
        for _ in 0..8 {
            let candidate_id = Uuid::new_v4().to_string();
            let folder = format!("{slug}-{}", short_id(&candidate_id));
            let dir = self.projects_dir.join(folder);
            match fs::create_dir(&dir) {
                Ok(()) => return Ok(dir),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(CoreError::io(&dir, error)),
            }
        }
        Err(CoreError::ProjectExists(
            self.projects_dir.join(slug).display().to_string(),
        ))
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

    /// Renames a project's display name and atomically renames its folder slug.
    pub fn rename(&self, id: &str, new_name: &str) -> CoreResult<ProjectSummary> {
        let summary = self
            .find(id)?
            .ok_or_else(|| CoreError::NotFound(id.to_string()))?;
        let name = normalize_display_name(new_name)?;
        let new_slug = slugify(&name);
        let short = short_id(&summary.meta.id);
        let old_dir = summary.dir.clone();

        let (final_slug, new_dir) = if new_slug == summary.meta.slug {
            (new_slug, old_dir.clone())
        } else {
            self.unique_folder(&new_slug, &short)?
        };

        let mut updated = summary.meta.clone();
        updated.name = name;
        updated.slug = final_slug;
        updated.updated_at = now_iso();
        updated.validate().map_err(CoreError::InvalidName)?;

        let moved = new_dir != old_dir;
        if moved {
            fs::rename(&old_dir, &new_dir).map_err(|error| CoreError::io(&new_dir, error))?;
        }
        if let Err(error) = updated.save_in(&new_dir) {
            if moved {
                let _ = fs::rename(&new_dir, &old_dir);
            }
            return Err(error);
        }
        Ok(ProjectSummary::new(updated, new_dir))
    }

    fn unique_folder(&self, slug: &str, short: &str) -> CoreResult<(String, PathBuf)> {
        let base = format!("{slug}-{short}");
        let candidate = self.projects_dir.join(&base);
        if !candidate.exists() {
            return Ok((slug.to_string(), candidate));
        }
        for index in 2..100 {
            let candidate_slug = format!("{slug}-{index}");
            let candidate = self.projects_dir.join(format!("{candidate_slug}-{short}"));
            if !candidate.exists() {
                return Ok((candidate_slug, candidate));
            }
        }
        Err(CoreError::ProjectExists(
            self.projects_dir.join(base).display().to_string(),
        ))
    }

    /// Duplicates a project into a new folder with a new id and " copy" name.
    pub fn duplicate(&self, id: &str) -> CoreResult<ProjectSummary> {
        self.ensure_dirs()?;
        let source = self
            .find(id)?
            .ok_or_else(|| CoreError::NotFound(id.to_string()))?;
        let base: String = source.meta.name.chars().take(75).collect();
        let name = normalize_display_name(&format!("{base} copy"))?;
        let slug = slugify(&name);
        let dir = self.reserve_project_dir(&slug)?;

        let new_id = Uuid::new_v4().to_string();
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

    /// Moves a project to the app-managed trash (`<dataDir>/trash/`).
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
            Ok(()) => Ok(destination),
            Err(rename_error) => {
                // Different volume (custom projects dir): copy then remove the source.
                copy_dir_filtered(dir, &destination, Path::new("")).map_err(
                    |error| match error {
                        CoreError::Io { source, .. } => CoreError::io(&destination, source),
                        other => {
                            let _ = fs::remove_dir_all(&destination);
                            CoreError::io(
                                &destination,
                                std::io::Error::other(format!(
                                    "move failed ({rename_error}); copy failed: {other}"
                                )),
                            )
                        }
                    },
                )?;
                fs::remove_dir_all(dir).map_err(|error| CoreError::io(dir, error))?;
                Ok(destination)
            }
        }
    }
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

    fn temp_store(label: &str) -> (PathBuf, ProjectStore) {
        let root = std::env::temp_dir().join(format!(
            "framekit-store-{label}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        ));
        let store = ProjectStore::new(root.join("data"), root.join("data/projects"));
        store.ensure_dirs().expect("dirs");
        (root, store)
    }

    #[test]
    fn create_sanitizes_names_and_writes_scaffold() {
        let (root, store) = temp_store("create");
        for (input, expected_prefix) in [
            ("../../etc/passwd", "etc-passwd-"),
            ("summer/launch 🎬", "summer-launch-"),
            ("...", "video-"),
            ("   ", "untitled-video-"),
        ] {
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
            assert!(folder.starts_with(expected_prefix), "{folder} for {input}");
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
        let old_dir = created.dir.clone();
        assert_eq!(renamed.meta.name, "Renamed / Cut 🎬");
        assert_eq!(renamed.meta.slug, "renamed-cut");
        assert!(!old_dir.exists());
        assert!(renamed.dir.is_dir());
        assert!(renamed.dir.join("index.html").is_file());
        assert!(ProjectMeta::load_from(&renamed.dir).expect("meta").name == "Renamed / Cut 🎬");

        let duplicated = reloaded.duplicate(&id).expect("duplicate");
        assert_ne!(duplicated.meta.id, id);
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
}
