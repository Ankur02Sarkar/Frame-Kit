//! Draft preview cache keys, records and atomic preview installation.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::components::hex_encode;
use crate::error::{CoreError, CoreResult};
use crate::settings::write_atomic;

pub const PREVIEW_SCHEMA_VERSION: u32 = 1;
pub const PREVIEW_RECORD_FILE: &str = ".framekit/cache/preview.json";
pub const PREVIEW_FILE: &str = "preview/preview.mp4";
pub const PREVIEW_CACHE_DIR: &str = "preview/cache";

const CACHE_IGNORED_DIRS: &[&str] = &[
    "preview",
    "renders",
    ".framekit",
    ".hyperframes",
    "node_modules",
    ".git",
    ".turbo",
];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PreviewRecord {
    pub schema_version: u32,
    pub cache_key: String,
    /// Relative path to the immutable versioned preview used by the native player.
    pub versioned_path: String,
    /// Relative path to the atomically swapped canonical preview.
    pub path: String,
    pub bytes: u64,
    pub duration_seconds: f64,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub rendered_at: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RenderedPreview {
    pub cache_key: String,
    pub player_path: PathBuf,
    pub canonical_path: PathBuf,
    pub bytes: u64,
    pub duration_seconds: f64,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub rendered_at: String,
}

impl RenderedPreview {
    pub fn from_record(project_dir: &Path, record: &PreviewRecord) -> Option<Self> {
        let versioned = project_dir.join(&record.versioned_path);
        let canonical = project_dir.join(&record.path);
        let player_path = if versioned.is_file() {
            versioned
        } else if canonical.is_file() {
            canonical.clone()
        } else {
            return None;
        };
        Some(Self {
            cache_key: record.cache_key.clone(),
            player_path,
            canonical_path: canonical,
            bytes: record.bytes,
            duration_seconds: record.duration_seconds,
            width: record.width,
            height: record.height,
            fps: record.fps,
            rendered_at: record.rendered_at.clone(),
        })
    }
}

pub fn preview_record_path(project_dir: &Path) -> PathBuf {
    project_dir.join(PREVIEW_RECORD_FILE)
}

pub fn preview_canonical_path(project_dir: &Path) -> PathBuf {
    project_dir.join(PREVIEW_FILE)
}

/// Computes a deterministic cache key from project inputs and render settings.
///
/// Includes `index.html` content, every non-generated project file's relative path, size and
/// modification time, the render fps and any tool versions supplied by the caller.
pub fn compute_cache_key(
    project_dir: &Path,
    fps: u32,
    quality: &str,
    tool_versions: &[(&str, &str)],
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"framekit-preview-v1\0");
    hasher.update(fps.to_string().as_bytes());
    hasher.update(b"\0");
    hasher.update(quality.as_bytes());
    hasher.update(b"\0");
    for (name, version) in tool_versions {
        hasher.update(name.as_bytes());
        hasher.update(b"=");
        hasher.update(version.as_bytes());
        hasher.update(b"\0");
    }
    if let Ok(index_html) = fs::read(project_dir.join("index.html")) {
        hasher.update(b"index.html-content\0");
        hasher.update(&index_html[..index_html.len().min(4 * 1024 * 1024)]);
    }
    let mut files: BTreeMap<String, (u64, u128)> = BTreeMap::new();
    collect_inputs(project_dir, project_dir, &mut files);
    for (relative, (size, modified)) in files {
        hasher.update(relative.as_bytes());
        hasher.update(b"\0");
        hasher.update(size.to_string().as_bytes());
        hasher.update(b"\0");
        hasher.update(modified.to_string().as_bytes());
        hasher.update(b"\0");
    }
    hex_encode(&hasher.finalize())
}

fn collect_inputs(root: &Path, dir: &Path, out: &mut BTreeMap<String, (u64, u128)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if file_type.is_dir() {
            if dir == root && CACHE_IGNORED_DIRS.contains(&name) {
                continue;
            }
            collect_inputs(root, &path, out);
        } else if file_type.is_file() {
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            let modified = metadata
                .modified()
                .ok()
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map(|duration| duration.as_nanos())
                .unwrap_or(0);
            let relative = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            out.insert(relative, (metadata.len(), modified));
        }
    }
}

pub fn load_preview_record(project_dir: &Path) -> (Option<PreviewRecord>, Option<String>) {
    let path = preview_record_path(project_dir);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return (None, None),
        Err(error) => {
            return (
                None,
                Some(format!("Could not read preview cache record: {error}")),
            );
        }
    };
    match serde_json::from_str::<PreviewRecord>(&text) {
        Ok(record) => (Some(record), None),
        Err(error) => (
            None,
            Some(format!("Preview cache record was unreadable: {error}")),
        ),
    }
}

/// Returns the current rendered preview only when its cache key matches `cache_key`.
pub fn current_preview(project_dir: &Path, cache_key: &str) -> Option<RenderedPreview> {
    let (record, _) = load_preview_record(project_dir);
    let record = record?;
    if record.cache_key != cache_key {
        return None;
    }
    RenderedPreview::from_record(project_dir, &record)
}

pub fn load_any_preview(project_dir: &Path) -> Option<RenderedPreview> {
    let (record, _) = load_preview_record(project_dir);
    record.and_then(|record| RenderedPreview::from_record(project_dir, &record))
}

/// Installs a freshly rendered preview atomically: the source file becomes the immutable
/// versioned cache file, a copy is atomically swapped into `preview/preview.mp4`, and the cache
/// record is written.
pub struct PreviewMedia {
    pub bytes: u64,
    pub duration_seconds: f64,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
}

pub fn install_preview(
    project_dir: &Path,
    cache_key: &str,
    rendered_file: &Path,
    media: &PreviewMedia,
    rendered_at: &str,
) -> CoreResult<RenderedPreview> {
    let cache_dir = project_dir.join(PREVIEW_CACHE_DIR);
    fs::create_dir_all(&cache_dir).map_err(|error| CoreError::io(&cache_dir, error))?;
    let canonical_dir = project_dir.join("preview");
    fs::create_dir_all(&canonical_dir).map_err(|error| CoreError::io(&canonical_dir, error))?;

    let versioned = cache_dir.join(format!("{cache_key}.mp4"));
    let versioned_temp = cache_dir.join(format!(".{cache_key}.tmp-{}", std::process::id()));
    fs::copy(rendered_file, &versioned_temp)
        .map_err(|error| CoreError::io(&versioned_temp, error))?;
    fs::rename(&versioned_temp, &versioned).map_err(|error| CoreError::io(&versioned, error))?;

    let canonical_temp = canonical_dir.join(format!(".preview.tmp-{}", std::process::id()));
    {
        let mut source =
            fs::File::open(&versioned).map_err(|error| CoreError::io(&versioned, error))?;
        let mut target = fs::File::create(&canonical_temp)
            .map_err(|error| CoreError::io(&canonical_temp, error))?;
        std::io::copy(&mut source, &mut target)
            .map_err(|error| CoreError::io(&canonical_temp, error))?;
        target
            .flush()
            .map_err(|error| CoreError::io(&canonical_temp, error))?;
    }
    let canonical = preview_canonical_path(project_dir);
    if let Err(error) = fs::rename(&canonical_temp, &canonical) {
        let _ = fs::remove_file(&canonical_temp);
        return Err(CoreError::io(&canonical, error));
    }

    let record = PreviewRecord {
        schema_version: PREVIEW_SCHEMA_VERSION,
        cache_key: cache_key.to_string(),
        versioned_path: format!("{PREVIEW_CACHE_DIR}/{cache_key}.mp4"),
        path: PREVIEW_FILE.to_string(),
        bytes: media.bytes,
        duration_seconds: media.duration_seconds,
        width: media.width,
        height: media.height,
        fps: media.fps,
        rendered_at: rendered_at.to_string(),
    };
    let record_path = preview_record_path(project_dir);
    if let Some(parent) = record_path.parent() {
        fs::create_dir_all(parent).map_err(|error| CoreError::io(parent, error))?;
    }
    let record_bytes =
        serde_json::to_vec_pretty(&record).map_err(|error| CoreError::json(&record_path, error))?;
    write_atomic(&record_path, &record_bytes)?;

    // Keep only the newest few versioned previews.
    prune_preview_cache(&cache_dir, cache_key);
    let _ = fs::remove_file(rendered_file);

    Ok(RenderedPreview {
        cache_key: record.cache_key,
        player_path: versioned,
        canonical_path: canonical,
        bytes: record.bytes,
        duration_seconds: record.duration_seconds,
        width: record.width,
        height: record.height,
        fps: record.fps,
        rendered_at: record.rendered_at,
    })
}

fn prune_preview_cache(cache_dir: &Path, keep: &str) {
    let Ok(entries) = fs::read_dir(cache_dir) else {
        return;
    };
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let name = path.file_name()?.to_str()?;
            if !name.ends_with(".mp4") || name == format!("{keep}.mp4") {
                return None;
            }
            let modified = entry.metadata().ok()?.modified().ok()?;
            Some((modified, path))
        })
        .collect();
    files.sort_by_key(|left| std::cmp::Reverse(left.0));
    for (_, path) in files.into_iter().skip(3) {
        let _ = fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_project(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "framekit-preview-{label}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(dir.join("compositions")).expect("dirs");
        fs::write(
            dir.join("index.html"),
            "<div data-composition-id='main'></div>",
        )
        .expect("index");
        dir
    }

    #[test]
    fn cache_key_is_stable_until_project_content_changes() {
        let dir = temp_project("key");
        let key1 = compute_cache_key(&dir, 30, "draft", &[("hyperframes", "0.10.63")]);
        let key2 = compute_cache_key(&dir, 30, "draft", &[("hyperframes", "0.10.63")]);
        assert_eq!(key1, key2);

        // Generated folders do not affect the key.
        fs::create_dir_all(dir.join("preview")).expect("preview");
        fs::write(dir.join("preview/preview.mp4"), b"video").expect("write");
        let key3 = compute_cache_key(&dir, 30, "draft", &[("hyperframes", "0.10.63")]);
        assert_eq!(key1, key3);

        // Editing index.html changes the key.
        fs::write(
            dir.join("index.html"),
            "<div data-composition-id='main'>edited</div>",
        )
        .expect("edit");
        let key4 = compute_cache_key(&dir, 30, "draft", &[("hyperframes", "0.10.63")]);
        assert_ne!(key1, key4);

        // Tool versions and settings contribute.
        let key5 = compute_cache_key(&dir, 24, "draft", &[("hyperframes", "0.10.63")]);
        assert_ne!(key4, key5);
        let key6 = compute_cache_key(&dir, 24, "draft", &[("hyperframes", "0.11.0")]);
        assert_ne!(key5, key6);
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn install_preview_swaps_atomically_and_records_current() {
        let dir = temp_project("install");
        let source = dir.join("rendered.tmp.mp4");
        fs::write(&source, b"fake mp4 bytes").expect("source");
        let rendered = install_preview(
            &dir,
            "abc123",
            &source,
            &PreviewMedia {
                bytes: 14,
                duration_seconds: 2.0,
                width: 640,
                height: 360,
                fps: 24,
            },
            "2026-12-23T00:00:00Z",
        )
        .expect("install");
        assert!(rendered.player_path.is_file());
        assert!(rendered.canonical_path.is_file());
        assert_eq!(
            fs::read(preview_canonical_path(&dir)).expect("read"),
            b"fake mp4 bytes"
        );
        assert!(!source.exists());
        let current = current_preview(&dir, "abc123").expect("current");
        assert_eq!(current, rendered);
        assert!(current_preview(&dir, "other").is_none());
        let (record, warning) = load_preview_record(&dir);
        assert!(warning.is_none());
        let record = record.expect("record");
        assert_eq!(record.width, 640);
        assert_eq!(record.fps, 24);

        // Reinstalling a new key swaps canonical and keeps the latest player path.
        let source2 = dir.join("rendered2.tmp.mp4");
        fs::write(&source2, b"second mp4 bytes!").expect("source2");
        let rendered2 = install_preview(
            &dir,
            "def456",
            &source2,
            &PreviewMedia {
                bytes: 18,
                duration_seconds: 3.0,
                width: 640,
                height: 360,
                fps: 30,
            },
            "2026-12-23T00:01:00Z",
        )
        .expect("install2");
        assert_eq!(
            fs::read(preview_canonical_path(&dir)).expect("read"),
            b"second mp4 bytes!"
        );
        assert_ne!(rendered2.player_path, rendered.player_path);
        assert!(current_preview(&dir, "abc123").is_none());
        assert!(current_preview(&dir, "def456").is_some());
        fs::remove_dir_all(dir).ok();
    }
}
