//! Integration check that a freshly created scaffold passes HyperFrames lint.

use std::path::PathBuf;
use std::process::Command;

use framekit_core::project::NewProject;
use framekit_core::store::ProjectStore;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates dir")
        .parent()
        .expect("repo root")
        .to_path_buf()
}

#[test]
fn created_project_passes_hyperframes_lint_when_cli_is_available() {
    let cli = repo_root().join("services/runtime/node_modules/hyperframes/bin/hyperframes.mjs");
    if !cli.is_file() {
        return; // Runtime deps not installed on this machine.
    }
    let node = Command::new("node").arg("--version").output();
    if node.is_err() {
        return; // Node runtime not installed; covered by runtime package tests.
    }

    let root = std::env::temp_dir().join(format!("framekit-lint-{}", std::process::id()));
    let store = ProjectStore::new(root.join("data"), root.join("data/projects"));
    let summary = store.create(NewProject::default()).expect("create project");
    let lint = Command::new("node")
        .arg(&cli)
        .args(["lint", summary.dir.to_str().expect("utf8 path"), "--json"])
        .output()
        .expect("run hyperframes lint");
    let stdout = String::from_utf8_lossy(&lint.stdout);
    assert!(
        lint.status.success(),
        "hyperframes lint failed:\nstdout: {stdout}\nstderr: {}",
        String::from_utf8_lossy(&lint.stderr)
    );
    let json: serde_json::Value = serde_json::from_str(&stdout).expect("lint json");
    assert_eq!(json["errorCount"], 0, "lint errors: {stdout}");
    assert_eq!(json["warningCount"], 0, "lint warnings: {stdout}");
    std::fs::remove_dir_all(root).ok();
}
