//! Safe copying of composer attachments into a project's `references/` folder.

use std::fs::{self, OpenOptions};
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreResult};

pub const MAX_REFERENCE_BYTES: u64 = 25 * 1024 * 1024;
pub const MAX_REFERENCES_PER_PROMPT: usize = 10;
const MAX_NAME_CHARS: usize = 80;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReferenceFile {
    /// `image` or `file`.
    pub kind: String,
    /// Path relative to the project folder (`references/<name>`).
    pub relative_path: String,
    pub name: String,
    pub mime_type: String,
    pub size_bytes: u64,
}

pub fn is_image_name(name: &str) -> bool {
    matches!(
        Path::new(name)
            .extension()
            .and_then(|ext| ext.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref(),
        Some("png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "tif" | "tiff")
    )
}

pub fn guess_mime_type(name: &str) -> &'static str {
    match Path::new(name)
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("svg") => "image/svg+xml",
        Some("mp4") => "video/mp4",
        Some("mov") => "video/quicktime",
        Some("webm") => "video/webm",
        Some("mp3") => "audio/mpeg",
        Some("wav") => "audio/wav",
        Some("ogg") => "audio/ogg",
        Some("m4a") => "audio/mp4",
        Some("md") => "text/markdown",
        Some("txt") => "text/plain",
        Some("json") => "application/json",
        Some("html") => "text/html",
        Some("css") => "text/css",
        Some("js") => "text/javascript",
        Some("ts") => "text/typescript",
        _ => "application/octet-stream",
    }
}

/// Sanitizes a display filename into a safe single path component.
pub fn sanitize_reference_name(raw: &str) -> String {
    let trimmed = raw.trim();
    let base = Path::new(trimmed)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("reference");
    let mut out = String::new();
    let mut last_dash = false;
    for ch in base.chars() {
        if ch.is_ascii_alphanumeric() || ch == '.' || ch == '_' || ch == '-' {
            out.push(ch);
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    while out.contains("-.") {
        out = out.replace("-.", ".");
    }
    let trimmed = out.trim_matches(|ch| ch == '.' || ch == '-' || ch == '_');
    if trimmed.is_empty() {
        return "reference".to_string();
    }
    if trimmed.chars().count() <= MAX_NAME_CHARS {
        return trimmed.to_string();
    }
    // Preserve the extension when truncating long names.
    let path = Path::new(trimmed);
    let ext = path
        .extension()
        .and_then(|ext| ext.to_str())
        .filter(|ext| ext.len() <= 10)
        .map(|ext| format!(".{ext}"))
        .unwrap_or_default();
    let stem_limit = MAX_NAME_CHARS.saturating_sub(ext.chars().count());
    let stem: String = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("reference")
        .chars()
        .take(stem_limit)
        .collect();
    format!("{stem}{ext}")
}

fn name_with_suffix(base: &str, suffix: usize) -> String {
    if suffix <= 1 {
        return base.to_string();
    }
    let path = Path::new(base);
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("reference");
    let ext = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| format!(".{ext}"))
        .unwrap_or_default();
    format!("{stem}-{suffix}{ext}")
}

fn valid_project(project_dir: &Path) -> CoreResult<()> {
    if !project_dir.is_dir() || !project_dir.join(".framekit/project.json").is_file() {
        return Err(CoreError::NotFound(format!(
            "not a Framekit project: {}",
            project_dir.display()
        )));
    }
    Ok(())
}

/// Copies `source` into `<project>/references/` without overwriting existing files.
/// Sources already inside `references/` are reused in place instead of duplicated.
pub fn copy_to_references(project_dir: &Path, source: &Path) -> CoreResult<ReferenceFile> {
    valid_project(project_dir)?;
    let metadata = fs::metadata(source).map_err(|error| CoreError::io(source, error))?;
    if !metadata.is_file() {
        return Err(CoreError::InvalidName(format!(
            "Reference is not a file: {}",
            source.display()
        )));
    }
    if metadata.len() > MAX_REFERENCE_BYTES {
        return Err(CoreError::InvalidName(format!(
            "Reference is larger than {} MB: {}",
            MAX_REFERENCE_BYTES / (1024 * 1024),
            source.display()
        )));
    }
    let references_dir = project_dir.join("references");
    fs::create_dir_all(&references_dir).map_err(|error| CoreError::io(&references_dir, error))?;
    let canonical_references =
        fs::canonicalize(&references_dir).map_err(|error| CoreError::io(&references_dir, error))?;
    let canonical_source = fs::canonicalize(source).unwrap_or_else(|_| source.to_path_buf());

    let reference = |name: String| -> ReferenceFile {
        let kind = if is_image_name(&name) {
            "image"
        } else {
            "file"
        }
        .to_string();
        ReferenceFile {
            kind,
            relative_path: format!("references/{name}"),
            mime_type: guess_mime_type(&name).to_string(),
            size_bytes: metadata.len(),
            name,
        }
    };
    if let Ok(relative) = canonical_source.strip_prefix(&canonical_references)
        && let Some(name) = relative.file_name().and_then(|name| name.to_str())
    {
        return Ok(reference(name.to_string()));
    }
    // Files already inside the project are copied into references/ as well so agent paths
    // stay predictable.

    let raw_name = source
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("reference");
    let base = sanitize_reference_name(raw_name);
    for suffix in 1..=9999 {
        let name = name_with_suffix(&base, suffix);
        let destination = references_dir.join(&name);
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        match options.open(&destination) {
            Ok(mut output) => {
                let mut input =
                    fs::File::open(source).map_err(|error| CoreError::io(source, error))?;
                let mut buffer = Vec::with_capacity(metadata.len() as usize);
                input
                    .read_to_end(&mut buffer)
                    .map_err(|error| CoreError::io(source, error))?;
                output
                    .write_all(&buffer)
                    .and_then(|()| output.sync_all())
                    .map_err(|error| CoreError::io(&destination, error))?;
                return Ok(reference(name));
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(CoreError::io(&destination, error)),
        }
    }
    Err(CoreError::InvalidName(format!(
        "Could not choose a unique name for {}",
        source.display()
    )))
}

/// Validates an http(s) reference URL (used by the composer's Add link action).
pub fn validate_reference_url(raw: &str) -> CoreResult<String> {
    let trimmed = raw.trim();
    let parsed = url::Url::parse(trimmed)
        .map_err(|_| CoreError::InvalidName(format!("Invalid URL: {trimmed}")))?;
    match parsed.scheme() {
        "http" | "https" if parsed.host_str().is_some() => Ok(parsed.to_string()),
        _ => Err(CoreError::InvalidName(
            "Only http(s) links can be added as references".into(),
        )),
    }
}

/// Convenience for preserving the source name in tests and callers.
pub fn reference_path(project_dir: &Path, name: &str) -> PathBuf {
    project_dir.join("references").join(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_project(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "framekit-refs-{label}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(dir.join(".framekit")).expect("dir");
        fs::write(dir.join(".framekit/project.json"), "{}").expect("meta");
        dir
    }

    #[test]
    fn copies_sanitized_names_collision_safe_and_reuses_existing() {
        let root = std::env::temp_dir().join(format!("framekit-ref-source-{}", std::process::id()));
        fs::create_dir_all(&root).expect("source dir");
        let source = root.join("My Cover (final).PNG");
        fs::write(&source, b"png-bytes").expect("write");
        let project = temp_project("copy");
        let first = copy_to_references(&project, &source).expect("copy");
        assert_eq!(first.relative_path, "references/My-Cover-final.PNG");
        assert_eq!(first.kind, "image");
        assert_eq!(first.mime_type, "image/png");
        assert_eq!(first.size_bytes, 9);
        let second = copy_to_references(&project, &source).expect("copy again");
        assert_eq!(second.relative_path, "references/My-Cover-final-2.PNG");
        assert!(project.join(&first.relative_path).is_file());
        assert!(project.join(&second.relative_path).is_file());

        // Reusing a file already in references/ does not duplicate it.
        let existing = project.join(&first.relative_path);
        let reused = copy_to_references(&project, &existing).expect("reuse");
        assert_eq!(reused.relative_path, first.relative_path);
        let count = fs::read_dir(project.join("references"))
            .expect("read")
            .count();
        assert_eq!(count, 2);
        fs::remove_dir_all(project).ok();
        fs::remove_dir_all(root).ok();
    }

    #[test]
    fn rejects_missing_files_oversized_files_traversal_names_and_bad_urls() {
        let project = temp_project("reject");
        let missing = std::env::temp_dir().join("framekit-does-not-exist-xyz");
        assert!(copy_to_references(&project, &missing).is_err());

        let big = std::env::temp_dir().join(format!("framekit-big-{}.bin", std::process::id()));
        let file = fs::File::create(&big).expect("big");
        file.set_len(MAX_REFERENCE_BYTES + 1).expect("len");
        let error = copy_to_references(&project, &big).expect_err("too large");
        assert!(error.to_string().contains("larger than"));
        fs::remove_file(big).ok();

        assert_eq!(sanitize_reference_name("../../etc/passwd"), "passwd");
        assert_eq!(sanitize_reference_name("   "), "reference");
        let long = format!("{}.png", "a".repeat(200));
        let shortened = sanitize_reference_name(&long);
        assert!(shortened.chars().count() <= MAX_NAME_CHARS);
        assert!(shortened.ends_with(".png"));

        assert_eq!(
            validate_reference_url("https://example.com/a?b=1").expect("url"),
            "https://example.com/a?b=1"
        );
        assert!(validate_reference_url("javascript:alert(1)").is_err());
        assert!(validate_reference_url("file:///etc/passwd").is_err());
        assert!(validate_reference_url("not a url").is_err());

        // Non-project directory is rejected.
        let non_project =
            std::env::temp_dir().join(format!("framekit-nonproject-{}", std::process::id()));
        fs::create_dir_all(&non_project).ok();
        let source = project.join(".framekit/project.json");
        assert!(copy_to_references(&non_project, &source).is_err());
        fs::remove_dir_all(non_project).ok();
        fs::remove_dir_all(project).ok();
    }
}
