//! Debounced project folder watcher.
//!
//! Watches `index.html`, compositions and assets while ignoring generated folders
//! (`preview/`, `renders/`, `.framekit/`, `.hyperframes/`, `node_modules/`, `.git/`) and editor
//! temp files. Rapid bursts are coalesced into one `Changed` event after the debounce window.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher as _};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProjectWatchEvent {
    Changed(Vec<PathBuf>),
    Error(String),
}

const IGNORED_DIRS: &[&str] = &[
    "preview",
    "renders",
    ".framekit",
    ".hyperframes",
    "node_modules",
    ".git",
    ".turbo",
];

/// Returns true when `path` inside `project_dir` should trigger a preview refresh.
pub fn is_relevant_change(project_dir: &Path, path: &Path) -> bool {
    let Ok(relative) = path.strip_prefix(project_dir) else {
        return false;
    };
    let mut components = relative.components();
    let Some(first) = components.next() else {
        return false;
    };
    let first_str = first.as_os_str().to_string_lossy();
    if IGNORED_DIRS.contains(&first_str.as_ref()) {
        return false;
    }
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default();
    if name.is_empty()
        || name.starts_with(".#")
        || name.starts_with(".DS_Store")
        || name.ends_with('~')
        || name.ends_with(".tmp")
        || name.contains(".tmp-")
        || name.ends_with(".swp")
        || name.starts_with(".tmp-")
    {
        return false;
    }
    true
}

pub struct ProjectWatcher {
    stop: Arc<AtomicBool>,
    events: Receiver<ProjectWatchEvent>,
    _watcher: RecommendedWatcher,
}

impl ProjectWatcher {
    /// Starts watching `project_dir` with a trailing debounce of `debounce_ms`.
    pub fn spawn(project_dir: &Path, debounce_ms: u64) -> Result<Self, String> {
        let (raw_tx, raw_rx) = mpsc::channel::<ProjectWatchEvent>();
        // macOS FSEvents reports canonical paths; canonicalize once so prefix filtering works
        // even when the caller passed a symlinked temp path such as /var -> /private/var.
        let project_dir =
            std::fs::canonicalize(project_dir).unwrap_or_else(|_| project_dir.to_path_buf());
        let filter_dir = project_dir.clone();
        let mut watcher =
            notify::recommended_watcher(move |result: Result<Event, notify::Error>| match result {
                Ok(event) => {
                    let relevant: Vec<PathBuf> = event
                        .paths
                        .into_iter()
                        .filter(|path| is_relevant_change(&filter_dir, path))
                        .collect();
                    if !relevant.is_empty() {
                        let _ = raw_tx.send(ProjectWatchEvent::Changed(relevant));
                    }
                }
                Err(error) => {
                    let _ = raw_tx.send(ProjectWatchEvent::Error(error.to_string()));
                }
            })
            .map_err(|error| format!("could not start the project watcher: {error}"))?;
        watcher
            .watch(&project_dir, RecursiveMode::Recursive)
            .map_err(|error| format!("could not watch {}: {error}", project_dir.display()))?;

        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = stop.clone();
        let (event_tx, event_rx) = mpsc::channel::<ProjectWatchEvent>();
        let debounce = Duration::from_millis(debounce_ms.max(50));
        thread::Builder::new()
            .name("framekit-project-watcher".into())
            .spawn(move || debounce_loop(raw_rx, event_tx, stop_thread, debounce))
            .map_err(|error| format!("could not start the watcher thread: {error}"))?;

        Ok(Self {
            stop,
            events: event_rx,
            _watcher: watcher,
        })
    }

    pub fn try_recv(&self) -> Option<ProjectWatchEvent> {
        self.events.try_recv().ok()
    }

    pub fn recv_timeout(&self, timeout: Duration) -> Option<ProjectWatchEvent> {
        self.events.recv_timeout(timeout).ok()
    }
}

impl Drop for ProjectWatcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

fn debounce_loop(
    raw: Receiver<ProjectWatchEvent>,
    out: Sender<ProjectWatchEvent>,
    stop: Arc<AtomicBool>,
    debounce: Duration,
) {
    let mut pending: Vec<PathBuf> = Vec::new();
    let mut deadline: Option<Instant> = None;
    let mut last_error: Option<String> = None;
    loop {
        if stop.load(Ordering::SeqCst) {
            break;
        }
        let timeout = match deadline {
            Some(deadline) => deadline.saturating_duration_since(Instant::now()),
            None => Duration::from_millis(100),
        };
        match raw.recv_timeout(timeout) {
            Ok(ProjectWatchEvent::Changed(paths)) => {
                for path in paths {
                    if !pending.contains(&path) {
                        pending.push(path);
                    }
                }
                deadline = Some(Instant::now() + debounce);
            }
            Ok(ProjectWatchEvent::Error(error)) => {
                last_error = Some(error);
                deadline = Some(Instant::now() + debounce);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        if let Some(due) = deadline
            && Instant::now() >= due
        {
            if let Some(error) = last_error.take() {
                let _ = out.send(ProjectWatchEvent::Error(error));
            } else if !pending.is_empty() {
                pending.sort();
                let paths = std::mem::take(&mut pending);
                if out.send(ProjectWatchEvent::Changed(paths)).is_err() {
                    break;
                }
            }
            deadline = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_generated_folders_and_temp_files() {
        let dir = Path::new("/tmp/project");
        assert!(is_relevant_change(dir, &dir.join("index.html")));
        assert!(is_relevant_change(
            dir,
            &dir.join("compositions/intro.html")
        ));
        assert!(is_relevant_change(dir, &dir.join("assets/logo.png")));
        assert!(!is_relevant_change(dir, &dir.join("preview/preview.mp4")));
        assert!(!is_relevant_change(dir, &dir.join("renders/out.mp4")));
        assert!(!is_relevant_change(
            dir,
            &dir.join(".framekit/cache/preview.json")
        ));
        assert!(!is_relevant_change(
            dir,
            &dir.join(".hyperframes/state.json")
        ));
        assert!(!is_relevant_change(dir, &dir.join("index.html.tmp")));
        assert!(!is_relevant_change(dir, &dir.join(".index.html.tmp-123")));
        assert!(!is_relevant_change(dir, &dir.join("index.html~")));
    }
}
