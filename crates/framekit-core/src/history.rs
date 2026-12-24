//! Durable lightweight undo/redo snapshots under `.framekit/history/`.
//!
//! Each direct edit records the before/after bytes of `index.html` and `.framekit/project.json`
//! with SHA-256 hashes. Undo/redo only writes when the current bytes match the expected state, so
//! concurrent agent edits are never silently overwritten.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::audio::sha256_hex;
use crate::error::{CoreError, CoreResult};
use crate::project::now_iso;
use crate::settings::write_atomic;

pub const HISTORY_SCHEMA_VERSION: u32 = 1;
pub const HISTORY_DIR: &str = ".framekit/history";
pub const HISTORY_INDEX: &str = ".framekit/history/index.json";
pub const MAX_HISTORY_ENTRIES: usize = 50;
pub const TRACKED_FILES: [&str; 2] = ["index.html", ".framekit/project.json"];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StoredFile {
    pub sha256: String,
    pub storage: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub id: String,
    pub label: String,
    pub operation: String,
    #[serde(default)]
    pub clip_id: Option<String>,
    pub created_at: String,
    pub before: BTreeMap<String, Option<StoredFile>>,
    pub after: BTreeMap<String, Option<StoredFile>>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HistoryIndex {
    #[serde(default = "default_schema")]
    pub schema_version: u32,
    #[serde(default)]
    pub cursor: usize,
    #[serde(default)]
    pub entries: Vec<HistoryEntry>,
}

fn default_schema() -> u32 {
    HISTORY_SCHEMA_VERSION
}

impl Default for HistoryIndex {
    fn default() -> Self {
        Self {
            schema_version: HISTORY_SCHEMA_VERSION,
            cursor: 0,
            entries: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct HistoryState {
    pub can_undo: bool,
    pub can_redo: bool,
    pub undo_label: Option<String>,
    pub redo_label: Option<String>,
    pub cursor: usize,
    pub depth: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HistoryOutcome {
    pub label: String,
    pub operation: String,
    pub clip_id: Option<String>,
    pub project_duration: f64,
}

#[derive(Clone, Debug)]
pub struct EditCapture {
    before: BTreeMap<String, Option<Vec<u8>>>,
}

pub fn history_root(project_dir: &Path) -> PathBuf {
    project_dir.join(HISTORY_DIR)
}

pub fn index_path(project_dir: &Path) -> PathBuf {
    project_dir.join(HISTORY_INDEX)
}

fn load_index(project_dir: &Path) -> HistoryIndex {
    let path = index_path(project_dir);
    let Ok(text) = fs::read_to_string(&path) else {
        return HistoryIndex::default();
    };
    let mut index = serde_json::from_str::<HistoryIndex>(&text).unwrap_or_default();
    index.schema_version = HISTORY_SCHEMA_VERSION;
    if index.cursor > index.entries.len() {
        index.cursor = index.entries.len();
    }
    index
}

fn save_index(project_dir: &Path, index: &HistoryIndex) -> CoreResult<()> {
    let path = index_path(project_dir);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| CoreError::io(parent, error))?;
    }
    let bytes = serde_json::to_vec_pretty(index).map_err(|error| CoreError::json(&path, error))?;
    write_atomic(&path, &bytes)
}

fn read_optional(path: &Path) -> CoreResult<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(CoreError::io(path, error)),
    }
}

fn capture_files(project_dir: &Path) -> CoreResult<BTreeMap<String, Option<Vec<u8>>>> {
    let mut out = BTreeMap::new();
    for relative in TRACKED_FILES {
        out.insert(
            relative.to_string(),
            read_optional(&project_dir.join(relative))?,
        );
    }
    Ok(out)
}

pub fn begin_capture(project_dir: &Path) -> CoreResult<EditCapture> {
    Ok(EditCapture {
        before: capture_files(project_dir)?,
    })
}

fn history_hash(relative: &str, content: &[u8]) -> String {
    if relative == ".framekit/project.json"
        && let Ok(mut value) = serde_json::from_slice::<serde_json::Value>(content)
        && let Some(object) = value.as_object_mut()
    {
        // Opening a project and editing clips updates these timestamps; they must not make
        // undo/redo look like a conflicting external edit.
        object.remove("updatedAt");
        object.remove("lastOpenedAt");
        if let Ok(bytes) = serde_json::to_vec(&value) {
            return sha256_hex(&bytes);
        }
    }
    sha256_hex(content)
}

fn snapshot_hashes(bytes: &BTreeMap<String, Option<Vec<u8>>>) -> BTreeMap<String, Option<String>> {
    bytes
        .iter()
        .map(|(relative, content)| {
            (
                relative.clone(),
                content
                    .as_ref()
                    .map(|content| history_hash(relative, content)),
            )
        })
        .collect()
}

type SnapshotFiles = BTreeMap<String, Option<StoredFile>>;

fn store_snapshot(
    project_dir: &Path,
    entry_id: &str,
    side: &str,
    bytes: &BTreeMap<String, Option<Vec<u8>>>,
) -> CoreResult<(SnapshotFiles, Vec<PathBuf>)> {
    let root = history_root(project_dir).join("files");
    fs::create_dir_all(&root).map_err(|error| CoreError::io(&root, error))?;
    let mut stored = BTreeMap::new();
    let mut written = Vec::new();
    for (index, (relative, content)) in bytes.iter().enumerate() {
        match content {
            Some(content) => {
                let file_name = format!("{entry_id}-{side}-{index}");
                let path = root.join(&file_name);
                write_atomic(&path, content)?;
                written.push(path);
                stored.insert(
                    relative.clone(),
                    Some(StoredFile {
                        sha256: history_hash(relative, content),
                        storage: format!("files/{file_name}"),
                    }),
                );
            }
            None => {
                stored.insert(relative.clone(), None);
            }
        }
    }
    Ok((stored, written))
}

fn remove_entry_files(project_dir: &Path, entry: &HistoryEntry) {
    let root = history_root(project_dir);
    for side in [&entry.before, &entry.after] {
        for stored in side.values().flatten() {
            let _ = fs::remove_file(root.join(&stored.storage));
        }
    }
}

fn remove_files(_project_dir: &Path, paths: Vec<PathBuf>) {
    for path in paths {
        let _ = fs::remove_file(path);
    }
}

/// Records the completed edit. Returns `Ok(false)` when nothing changed.
pub fn commit_capture(
    project_dir: &Path,
    capture: EditCapture,
    label: &str,
    operation: &str,
    clip_id: Option<&str>,
) -> CoreResult<bool> {
    let after = capture_files(project_dir)?;
    if capture.before == after {
        return Ok(false);
    }
    let mut index = load_index(project_dir);
    // Any new edit discards the redo branch.
    if index.cursor < index.entries.len() {
        let discarded: Vec<HistoryEntry> = index.entries.split_off(index.cursor);
        for entry in &discarded {
            remove_entry_files(project_dir, entry);
        }
    }
    let entry_id = Uuid::new_v4()
        .to_string()
        .replace('-', "")
        .chars()
        .take(10)
        .collect::<String>();
    let (before, mut written) = store_snapshot(project_dir, &entry_id, "before", &capture.before)?;
    let (after, after_written) = match store_snapshot(project_dir, &entry_id, "after", &after) {
        Ok(value) => value,
        Err(error) => {
            remove_files(project_dir, written);
            return Err(error);
        }
    };
    written.extend(after_written);
    let entry = HistoryEntry {
        id: entry_id,
        label: label.to_string(),
        operation: operation.to_string(),
        clip_id: clip_id.map(str::to_string),
        created_at: now_iso(),
        before,
        after,
    };
    index.entries.push(entry);
    index.cursor = index.entries.len();
    let mut pruned = Vec::new();
    while index.entries.len() > MAX_HISTORY_ENTRIES {
        let oldest = index.entries.remove(0);
        index.cursor = index.cursor.saturating_sub(1);
        pruned.push(oldest);
    }
    if let Err(error) = save_index(project_dir, &index) {
        remove_files(project_dir, written);
        return Err(error);
    }
    for entry in pruned {
        remove_entry_files(project_dir, &entry);
    }
    Ok(true)
}

pub fn state(project_dir: &Path) -> HistoryState {
    let index = load_index(project_dir);
    let undo = index
        .cursor
        .checked_sub(1)
        .and_then(|i| index.entries.get(i));
    let redo = index.entries.get(index.cursor);
    HistoryState {
        can_undo: undo.is_some(),
        can_redo: redo.is_some(),
        undo_label: undo.map(|entry| entry.label.clone()),
        redo_label: redo.map(|entry| entry.label.clone()),
        cursor: index.cursor,
        depth: index.entries.len(),
    }
}

fn current_hashes_match(
    project_dir: &Path,
    expected: &BTreeMap<String, Option<StoredFile>>,
) -> CoreResult<bool> {
    let current = capture_files(project_dir)?;
    let hashes = snapshot_hashes(&current);
    for relative in TRACKED_FILES {
        let current_hash = hashes.get(relative).cloned().flatten();
        let expected_hash = expected
            .get(relative)
            .cloned()
            .flatten()
            .map(|stored| stored.sha256);
        if current_hash != expected_hash {
            return Ok(false);
        }
    }
    Ok(true)
}

fn restore_side(project_dir: &Path, side: &BTreeMap<String, Option<StoredFile>>) -> CoreResult<()> {
    let root = history_root(project_dir);
    for relative in TRACKED_FILES {
        let target = project_dir.join(relative);
        match side.get(relative).cloned().flatten() {
            Some(stored) => {
                let source = root.join(&stored.storage);
                let bytes = fs::read(&source).map_err(|error| CoreError::io(&source, error))?;
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent).map_err(|error| CoreError::io(parent, error))?;
                }
                write_atomic(&target, &bytes)?;
            }
            None => {
                if target.exists() {
                    fs::remove_file(&target).map_err(|error| CoreError::io(&target, error))?;
                }
            }
        }
    }
    Ok(())
}

fn apply_history(project_dir: &Path, redo: bool) -> CoreResult<HistoryOutcome> {
    let mut index = load_index(project_dir);
    let position = if redo {
        index.cursor
    } else {
        match index.cursor.checked_sub(1) {
            Some(position) => position,
            None => {
                return Err(CoreError::Timeline("Nothing to undo.".into()));
            }
        }
    };
    let entry = index
        .entries
        .get(position)
        .cloned()
        .ok_or_else(|| CoreError::Timeline("Nothing to redo.".into()))?;
    let (expected, restore) = if redo {
        (&entry.before, &entry.after)
    } else {
        (&entry.after, &entry.before)
    };
    if !current_hashes_match(project_dir, expected)? {
        return Err(CoreError::Conflict(format!(
            "index.html or project metadata changed since that edit — reload the project before {}.",
            if redo { "redoing" } else { "undoing" }
        )));
    }
    restore_side(project_dir, restore)?;
    index.cursor = if redo { position + 1 } else { position };
    save_index(project_dir, &index)?;
    let project_duration = crate::project::ProjectMeta::load_from(project_dir)
        .map(|meta| meta.duration)
        .unwrap_or(0.0);
    Ok(HistoryOutcome {
        label: entry.label,
        operation: entry.operation,
        clip_id: entry.clip_id,
        project_duration,
    })
}

pub fn undo(project_dir: &Path) -> CoreResult<HistoryOutcome> {
    apply_history(project_dir, false)
}

pub fn redo(project_dir: &Path) -> CoreResult<HistoryOutcome> {
    apply_history(project_dir, true)
}

/// Returns every storage path owned by the history directory (used by tests/cleanup).
pub fn stored_files(project_dir: &Path) -> Vec<PathBuf> {
    let index = load_index(project_dir);
    let mut out = BTreeSet::new();
    for entry in &index.entries {
        for side in [&entry.before, &entry.after] {
            for stored in side.values().flatten() {
                out.insert(history_root(project_dir).join(&stored.storage));
            }
        }
    }
    out.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_project(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "framekit-history-{label}-{}-{}",
            std::process::id(),
            Uuid::new_v4()
        ));
        fs::create_dir_all(dir.join(".framekit")).unwrap();
        fs::write(
            dir.join("index.html"),
            "<div data-composition-id=\"main\"></div>",
        )
        .unwrap();
        fs::write(dir.join(".framekit/project.json"), "{\"duration\":5}").unwrap();
        dir
    }

    #[test]
    fn records_undo_redo_and_conflicts() {
        let dir = temp_project("undo");
        let cap = begin_capture(&dir).unwrap();
        fs::write(dir.join("index.html"), "v2").unwrap();
        assert!(commit_capture(&dir, cap, "Move clip", "move", Some("a")).unwrap());
        assert!(state(&dir).can_undo);
        // Undo blocked when an external edit changed the current state.
        fs::write(dir.join("index.html"), "agent edit").unwrap();
        assert!(matches!(undo(&dir), Err(CoreError::Conflict(_))));
        fs::write(dir.join("index.html"), "v2").unwrap();
        let outcome = undo(&dir).unwrap();
        assert_eq!(outcome.clip_id.as_deref(), Some("a"));
        assert_eq!(
            fs::read_to_string(dir.join("index.html")).unwrap(),
            "<div data-composition-id=\"main\"></div>"
        );
        assert!(state(&dir).can_redo);
        redo(&dir).unwrap();
        assert_eq!(fs::read_to_string(dir.join("index.html")).unwrap(), "v2");
        // New edit clears redo branch.
        undo(&dir).unwrap();
        let cap = begin_capture(&dir).unwrap();
        fs::write(dir.join("index.html"), "v3").unwrap();
        commit_capture(&dir, cap, "Other", "trim", None).unwrap();
        assert!(!state(&dir).can_redo);
        let _ = fs::remove_dir_all(dir);
    }
}
