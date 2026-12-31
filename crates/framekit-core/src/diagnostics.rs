//! Copyable diagnostics summary for Settings and bug reports.

use std::path::Path;

use crate::logging::{collect_log_tails, redact};

/// One managed component status row included in diagnostics.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComponentDiagnostic {
    pub id: String,
    pub name: String,
    pub version: String,
    pub status: String,
    pub path: Option<String>,
    pub bytes: Option<u64>,
    pub detail: Option<String>,
}

/// One detected agent harness row included in diagnostics.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HarnessDiagnostic {
    pub id: String,
    pub name: String,
    pub state: String,
    pub version: Option<String>,
    pub path: Option<String>,
}

/// Inputs for the full diagnostics report (desktop passes live state).
#[derive(Clone, Debug)]
pub struct DiagnosticsInput<'a> {
    pub data_dir: &'a Path,
    pub project_count: usize,
    /// Private storage paths scrubbed from log tails before display.
    pub private_paths: Vec<String>,
    pub app_version: &'a str,
    pub node_version: Option<String>,
    pub components: Vec<ComponentDiagnostic>,
    pub harnesses: Vec<HarnessDiagnostic>,
}

impl Default for DiagnosticsInput<'static> {
    fn default() -> Self {
        Self {
            data_dir: Path::new(""),
            project_count: 0,
            private_paths: Vec::new(),
            app_version: crate::APP_VERSION,
            node_version: None,
            components: Vec::new(),
            harnesses: Vec::new(),
        }
    }
}

const MAX_LOG_LINES_PER_FILE: usize = 40;

/// Builds the full diagnostics block. All text is redacted before returning.
pub fn diagnostics_report(input: &DiagnosticsInput<'_>) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "Framekit {}\nOS: {} / {}\nRune rev: {}\nRuntime: {}\nRuntime bridge protocol: v{}\nProjects: {} (private library)\n",
        input.app_version,
        std::env::consts::OS,
        std::env::consts::ARCH,
        crate::RUNE_REV,
        input.node_version.as_deref().unwrap_or("not detected"),
        crate::BRIDGE_PROTOCOL_VERSION,
        input.project_count,
    ));
    if !input.components.is_empty() {
        out.push_str("Components:\n");
        for component in &input.components {
            let mut line = format!(
                "  - {} ({}) {}: {}",
                component.name, component.id, component.version, component.status
            );
            if let Some(bytes) = component.bytes {
                line.push_str(&format!(" · {} bytes", bytes));
            }
            if let Some(path) = &component.path {
                line.push_str(&format!(" · {}", path));
            }
            if let Some(detail) = &component.detail {
                line.push_str(&format!(" · {}", detail));
            }
            out.push_str(&redact(&line));
            out.push('\n');
        }
    }
    if !input.harnesses.is_empty() {
        out.push_str("Harnesses:\n");
        for harness in &input.harnesses {
            let mut line = format!("  - {} ({}) {}", harness.name, harness.id, harness.state);
            if let Some(version) = &harness.version {
                line.push_str(&format!(" · v{}", version));
            }
            if let Some(path) = &harness.path {
                line.push_str(&format!(" · {}", path));
            }
            out.push_str(&redact(&line));
            out.push('\n');
        }
    }
    let tails = collect_log_tails(&input.data_dir.join("logs"), MAX_LOG_LINES_PER_FILE);
    if !tails.is_empty() {
        out.push_str("Recent logs:\n");
        for (name, tail) in tails {
            out.push_str(&format!("  [{}]\n", name));
            for line in tail.lines() {
                out.push_str("    ");
                out.push_str(&redact(&scrub_private_paths(line, &input.private_paths)));
                out.push('\n');
            }
        }
    }
    scrub_private_paths(&redact(&out), &input.private_paths)
}

fn scrub_private_paths(text: &str, paths: &[String]) -> String {
    let mut ordered: Vec<String> = paths
        .iter()
        .map(|path| path.trim_end_matches(['/', '\\']).to_string())
        .filter(|path| !path.is_empty())
        .collect();
    ordered.sort_by_key(|path| std::cmp::Reverse(path.len()));
    let mut out = text.to_string();
    for path in ordered {
        out = out.replace(&path, "[private-library]");
    }
    out
}

/// Backwards-compatible basic diagnostics used where only a count is available.
pub fn diagnostics_text(data_dir: &Path, project_count: usize) -> String {
    diagnostics_report(&DiagnosticsInput {
        data_dir,
        project_count,
        ..DiagnosticsInput::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostics_contains_versions_paths_and_no_secrets() {
        let text = diagnostics_text(Path::new("/tmp/framekit-home"), 3);
        assert!(text.contains("Framekit 0.4.0"));
        assert!(text.contains("Rune rev: 080b6271e3f0d3e15b2d7c0a718265217a6a8084"));
        assert!(text.contains("Projects: 3 (private library)"));
        assert!(!text.contains("Data dir"));
        assert!(!text.contains("Projects dir"));
        assert!(!text.contains("/tmp/framekit-home"));
        assert!(text.contains("Runtime bridge protocol: v1"));
        assert!(!text.to_lowercase().contains("token"));
        assert!(!text.to_lowercase().contains("secret"));
    }

    #[test]
    fn full_report_includes_components_harnesses_and_redacted_logs() {
        let root = std::env::temp_dir().join(format!(
            "framekit-diag-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let logs = root.join("logs");
        std::fs::create_dir_all(&logs).unwrap();
        std::fs::write(
            logs.join("agent-host.log"),
            "sign-in for alice@example.com failed with token=sk-test-secret\n",
        )
        .unwrap();
        let input = DiagnosticsInput {
            data_dir: &root,
            private_paths: vec![root.join(".library").display().to_string()],
            project_count: 1,
            app_version: crate::APP_VERSION,
            node_version: Some("v24.11.0".into()),
            components: vec![ComponentDiagnostic {
                id: "chromium".into(),
                name: "Chrome headless shell".into(),
                version: "158.0.8127.107".into(),
                status: "installed".into(),
                path: Some("/tmp/chrome".into()),
                bytes: Some(1234),
                detail: None,
            }],
            harnesses: vec![HarnessDiagnostic {
                id: "opencode".into(),
                name: "OpenCode".into(),
                state: "ready".into(),
                version: Some("2.6.7".into()),
                path: Some("/usr/local/bin/opencode".into()),
            }],
        };
        let report = diagnostics_report(&input);
        assert!(report.contains("Runtime: v24.11.0"));
        assert!(report.contains("Chrome headless shell (chromium) 158.0.8127.107: installed"));
        assert!(report.contains("OpenCode (opencode) ready · v2.6.7"));
        assert!(report.contains("Recent logs:"));
        assert!(report.contains("[agent-host.log]"));
        assert!(!report.contains("alice@example.com"));
        assert!(!report.contains("sk-test-secret"));
        assert!(report.contains("[redacted-email]"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
