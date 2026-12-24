//! Resolution of packaged runtime resources and Node sidecar entry points.
//!
//! Dev builds keep using `services/runtime/src/*.ts` via Node's type stripping. Packaged
//! builds launch `<app_resources>/runtime/dist/*.js` with the bundled Node binary; environment
//! overrides (`FRAMEKIT_NODE`, `FRAMEKIT_*_HOST_ENTRY`) always win for tests and advanced users.

use std::env;
use std::path::{Path, PathBuf};

use framekit_core::paths::bundled_node_candidates;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SidecarLaunch {
    pub node_bin: String,
    pub entry: PathBuf,
    pub runtime_root: PathBuf,
}

fn runtime_root_for(entry: &Path) -> PathBuf {
    entry
        .parent()
        .and_then(|parent| {
            let name = parent.file_name().and_then(|name| name.to_str());
            if name == Some("src") || name == Some("dist") {
                parent.parent().map(Path::to_path_buf)
            } else {
                Some(parent.to_path_buf())
            }
        })
        .unwrap_or_else(|| entry.to_path_buf())
}

/// Resolves node/entry/runtime root from explicit overrides and resource discovery.
pub fn resolve_sidecar(
    resources: Option<&Path>,
    env_node: Option<&str>,
    env_entry: Option<&str>,
    host_file: &str,
    dev_source: &Path,
) -> SidecarLaunch {
    let packaged_entry = resources.map(|root| root.join("runtime").join("dist").join(host_file));
    let entry = if let Some(raw) = env_entry.map(str::trim).filter(|value| !value.is_empty()) {
        PathBuf::from(raw)
    } else if let Some(candidate) = packaged_entry.as_ref().filter(|path| path.is_file()) {
        candidate.clone()
    } else {
        std::fs::canonicalize(dev_source).unwrap_or_else(|_| dev_source.to_path_buf())
    };
    let bundled_node = resources.and_then(|root| {
        bundled_node_candidates(root)
            .into_iter()
            .find(|candidate| candidate.is_file())
    });
    let node_bin = env_node
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .or_else(|| bundled_node.map(|path| path.display().to_string()))
        .unwrap_or_else(|| "node".to_string());
    let runtime_root = runtime_root_for(&entry);
    SidecarLaunch {
        node_bin,
        entry,
        runtime_root,
    }
}

fn dev_source(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

pub fn media_host_launch(resources: Option<&Path>) -> SidecarLaunch {
    let env_node = env::var("FRAMEKIT_NODE").ok();
    let env_entry = env::var("FRAMEKIT_MEDIA_HOST_ENTRY").ok();
    resolve_sidecar(
        resources,
        env_node.as_deref(),
        env_entry.as_deref(),
        "media-host.js",
        &dev_source("services/runtime/src/media-host.ts"),
    )
}

pub fn agent_host_launch(resources: Option<&Path>) -> SidecarLaunch {
    let env_node = env::var("FRAMEKIT_NODE").ok();
    let env_entry = env::var("FRAMEKIT_AGENT_HOST_ENTRY").ok();
    resolve_sidecar(
        resources,
        env_node.as_deref(),
        env_entry.as_deref(),
        "agent-host.js",
        &dev_source("services/runtime/src/agent-host.ts"),
    )
}

pub fn tts_host_launch(resources: Option<&Path>) -> SidecarLaunch {
    let env_node = env::var("FRAMEKIT_NODE").ok();
    let env_entry = env::var("FRAMEKIT_TTS_HOST_ENTRY").ok();
    resolve_sidecar(
        resources,
        env_node.as_deref(),
        env_entry.as_deref(),
        "tts-host.js",
        &dev_source("services/runtime/src/tts-host.ts"),
    )
}

/// Detects `node --version` for diagnostics; returns `None` when no node is available.
pub fn node_version(node_bin: &str) -> Option<String> {
    let output = std::process::Command::new(node_bin)
        .arg("--version")
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if text.is_empty() { None } else { Some(text) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_packaged_entries_before_dev_fallback() {
        let root = std::env::temp_dir().join(format!(
            "framekit-runtime-paths-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let dist = root.join("runtime").join("dist");
        let node_dir = root.join("runtime").join("node").join("bin");
        std::fs::create_dir_all(&dist).unwrap();
        std::fs::create_dir_all(&node_dir).unwrap();
        std::fs::write(dist.join("media-host.js"), "// stub").unwrap();
        std::fs::write(node_dir.join("node"), "stub").unwrap();
        let launch = resolve_sidecar(
            Some(&root),
            None,
            None,
            "media-host.js",
            Path::new("/nonexistent/dev/media-host.ts"),
        );
        assert_eq!(launch.entry, dist.join("media-host.js"));
        assert_eq!(launch.runtime_root, root.join("runtime"));
        assert_eq!(launch.node_bin, node_dir.join("node").display().to_string());

        let explicit = resolve_sidecar(
            Some(&root),
            Some("node-custom"),
            Some("/tmp/custom-host.js"),
            "media-host.js",
            Path::new("/nonexistent/dev/media-host.ts"),
        );
        assert_eq!(explicit.node_bin, "node-custom");
        assert_eq!(explicit.entry, PathBuf::from("/tmp/custom-host.js"));
        assert_eq!(explicit.runtime_root, PathBuf::from("/tmp"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
