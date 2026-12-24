//! Bounded, redacted log files for desktop sidecar stderr output.
//!
//! Logs stay under `<dataDir>/logs/`. Every line is redacted before it touches disk, and each
//! file rotates at [`LOG_MAX_BYTES`] keeping [`LOG_BACKUPS`] previous files.

use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const LOG_MAX_BYTES: u64 = 1_048_576;
pub const LOG_BACKUPS: usize = 1;

/// Standard sidecar log names (relative to `<dataDir>/logs/`).
pub const SIDECAR_LOGS: [&str; 3] = ["media-host.log", "agent-host.log", "tts-host.log"];

/// Replaces email addresses and token-like secrets with neutral markers.
pub fn redact(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(|c: char| !c.is_whitespace()) {
        out.push_str(&rest[..start]);
        let after = &rest[start..];
        let end = after
            .find(|c: char| c.is_whitespace())
            .unwrap_or(after.len());
        let token = &after[..end];
        if is_email(token) {
            out.push_str("[redacted-email]");
        } else if is_secret(token) {
            out.push_str("[redacted]");
        } else {
            out.push_str(token);
        }
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}

fn is_email(token: &str) -> bool {
    let cleaned = token.trim_matches(|c: char| "()[]{}<>,;:\"'".contains(c));
    let Some(at) = cleaned.rfind('@') else {
        return false;
    };
    if at == 0 || at + 1 >= cleaned.len() {
        return false;
    }
    let local = &cleaned[..at];
    let domain = &cleaned[at + 1..];
    !local.is_empty()
        && !domain.is_empty()
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && local
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ".!#$%&'*+/=?^_`{|}~-".contains(c))
        && domain
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}

fn is_secret(token: &str) -> bool {
    let lower = token.to_ascii_lowercase();
    if lower.starts_with("sk-")
        || lower.starts_with("ghp_")
        || lower.starts_with("gho_")
        || lower.starts_with("github_pat_")
        || lower.starts_with("xoxb-")
        || lower.starts_with("xoxp-")
        || lower.starts_with("aiza")
        || lower.starts_with("api_key=")
        || lower.starts_with("apikey=")
        || lower.starts_with("access_token=")
        || lower.starts_with("token=")
        || lower.starts_with("secret=")
        || lower.starts_with("password=")
        || lower.starts_with("authorization:")
        || lower.starts_with("bearer")
    {
        return true;
    }
    if lower.contains("bearer=") || lower.contains("token=") || lower.contains("password=") {
        return true;
    }
    // URL user:pass@host credentials.
    if let Some(scheme) = lower.find("://")
        && let Some(at) = lower[scheme + 3..].find('@')
        && lower[scheme + 3..scheme + 3 + at].contains(':')
    {
        return true;
    }
    false
}

/// Appends one redacted line to a bounded log, rotating at [`LOG_MAX_BYTES`].
pub fn append_log_line(path: &Path, line: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let clean = redact(line);
    let incoming = clean.len() as u64 + 1;
    let current = fs::metadata(path).map(|meta| meta.len()).unwrap_or(0);
    if current > 0 && current + incoming > LOG_MAX_BYTES {
        rotate(path)?;
    }
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(file, "{clean}")
}

fn backup_path(path: &Path) -> PathBuf {
    let mut name = path
        .file_name()
        .map(|name| name.to_os_string())
        .unwrap_or_default();
    name.push(".1");
    path.with_file_name(name)
}

fn rotate(path: &Path) -> std::io::Result<()> {
    if LOG_BACKUPS > 0 {
        let backup = backup_path(path);
        let _ = fs::remove_file(&backup);
        if path.exists() {
            fs::rename(path, &backup)?;
        }
    } else {
        let _ = fs::remove_file(path);
    }
    Ok(())
}

/// Reads the most recent lines of a log (backup + current), redacting them again defensively.
pub fn read_log_tail(path: &Path, max_lines: usize) -> String {
    let mut lines: Vec<String> = Vec::new();
    let backup = backup_path(path);
    if LOG_BACKUPS > 0
        && backup.is_file()
        && let Ok(mut file) = fs::File::open(&backup)
    {
        let mut text = String::new();
        let _ = file.read_to_string(&mut text);
        lines.extend(text.lines().map(redact));
    }
    if let Ok(mut file) = fs::File::open(path) {
        let mut text = String::new();
        let _ = file.read_to_string(&mut text);
        lines.extend(text.lines().map(redact));
    }
    if lines.len() > max_lines {
        lines = lines.split_off(lines.len() - max_lines);
    }
    lines.join("\n")
}

/// Collects recent redacted tails for all logs under `logs_dir`, newest file names first.
pub fn collect_log_tails(logs_dir: &Path, max_lines_per_log: usize) -> Vec<(String, String)> {
    let mut names: Vec<String> = SIDECAR_LOGS.iter().map(|name| name.to_string()).collect();
    if let Ok(entries) = fs::read_dir(logs_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.ends_with(".log") && !names.contains(&name) {
                names.push(name);
            }
        }
    }
    let mut tails = Vec::new();
    for name in names {
        let tail = read_log_tail(&logs_dir.join(&name), max_lines_per_log);
        if !tail.is_empty() {
            tails.push((name, tail));
        }
    }
    tails
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_emails_tokens_and_url_credentials() {
        let line = "contact alice@example.com sk-live-secret123 Authorization: Bearer abc ghp_abcdefghijkl \
                    https://user:pass@example.com/path normal text";
        let cleaned = redact(line);
        assert!(!cleaned.contains("alice@example.com"));
        assert!(!cleaned.contains("sk-live-secret123"));
        assert!(!cleaned.contains("ghp_abcdefghijkl"));
        assert!(!cleaned.contains("user:pass@"));
        assert!(cleaned.contains("[redacted-email]"));
        assert!(cleaned.contains("[redacted]"));
        assert!(cleaned.contains("normal text"));
    }

    #[test]
    fn appends_redacted_lines_and_rotates_at_cap() {
        let root = std::env::temp_dir().join(format!("framekit-log-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let path = root.join("media-host.log");
        let line = "x".repeat(128 * 1024);
        for _ in 0..10 {
            append_log_line(&path, &line).unwrap();
        }
        let current = fs::metadata(&path).unwrap().len();
        assert!(
            current <= LOG_MAX_BYTES,
            "current log exceeded cap: {current}"
        );
        assert!(
            backup_path(&path).is_file(),
            "previous log should be rotated"
        );
        let backup = fs::metadata(backup_path(&path)).unwrap().len();
        assert!(backup <= LOG_MAX_BYTES);
        append_log_line(&path, "mail bob@example.com token=supersecret").unwrap();
        let tail = read_log_tail(&path, 5);
        assert!(!tail.contains("bob@example.com"));
        assert!(!tail.contains("supersecret"));
        assert!(tail.contains("[redacted-email]"));
        let _ = fs::remove_dir_all(&root);
    }
}
