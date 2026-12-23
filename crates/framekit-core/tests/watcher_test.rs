//! Debounced project watcher integration tests.

use std::fs;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use framekit_core::watcher::{ProjectWatchEvent, ProjectWatcher};

fn temp_project(label: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "framekit-watcher-{label}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0)
    ));
    fs::create_dir_all(dir.join("preview")).expect("preview dir");
    fs::write(dir.join("index.html"), "<div></div>").expect("index");
    dir
}

#[test]
fn rapid_edits_coalesce_and_generated_folders_are_ignored() {
    let dir = temp_project("debounce");
    let watcher = ProjectWatcher::spawn(&dir, 150).expect("watcher");
    // Give the OS watcher a moment to register before writing.
    std::thread::sleep(Duration::from_millis(120));

    for index in 0..5 {
        fs::write(dir.join("index.html"), format!("<div>{index}</div>")).expect("write");
        std::thread::sleep(Duration::from_millis(15));
    }
    fs::create_dir_all(dir.join("preview")).expect("preview");
    fs::write(dir.join("preview/preview.mp4"), b"ignored").expect("write ignored");

    let event = watcher
        .recv_timeout(Duration::from_secs(3))
        .expect("debounced change event");
    match event {
        ProjectWatchEvent::Changed(paths) => {
            assert!(
                paths.iter().any(|path| path.ends_with("index.html")),
                "paths: {paths:?}"
            );
            assert!(paths.iter().all(|path| !path.ends_with("preview.mp4")));
        }
        other => panic!("unexpected event: {other:?}"),
    }
    // No second event for the burst; preview writes stay ignored.
    assert!(watcher.recv_timeout(Duration::from_millis(500)).is_none());
    drop(watcher);
    fs::remove_dir_all(dir).ok();
}
