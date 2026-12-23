//! Copyable diagnostics summary for Settings.

use std::path::Path;

/// Builds the plain-text diagnostics block shown in Settings and copied to the clipboard.
pub fn diagnostics_text(data_dir: &Path, projects_dir: &Path, project_count: usize) -> String {
    format!(
        "Framekit {version}\n\
OS: {os} / {arch}\n\
Rune rev: {rune_rev}\n\
Data dir: {data_dir}\n\
Projects dir: {projects_dir}\n\
Projects: {project_count}\n\
Runtime bridge protocol: v{protocol}\n",
        version = crate::APP_VERSION,
        os = std::env::consts::OS,
        arch = std::env::consts::ARCH,
        rune_rev = crate::RUNE_REV,
        data_dir = data_dir.display(),
        projects_dir = projects_dir.display(),
        protocol = crate::BRIDGE_PROTOCOL_VERSION,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostics_contains_versions_paths_and_no_secrets() {
        let text = diagnostics_text(
            Path::new("/tmp/framekit-home"),
            Path::new("/tmp/framekit-home/projects"),
            3,
        );
        assert!(text.contains("Framekit 0.1.0"));
        assert!(text.contains("Rune rev: 080b6271e3f0d3e15b2d7c0a718265217a6a8084"));
        assert!(text.contains("Projects: 3"));
        assert!(text.contains("Data dir: /tmp/framekit-home"));
        assert!(text.contains("Runtime bridge protocol: v1"));
        assert!(!text.to_lowercase().contains("token"));
        assert!(!text.to_lowercase().contains("secret"));
    }
}
