//! Release-related desktop state: opt-in update checks, diagnostics and bundled licenses.

use std::sync::mpsc::{self, Receiver, Sender};

use framekit_core::components::{CHROMIUM_COMPONENT, FFMPEG_COMPONENT, KOKORO_COMPONENT};
use framekit_core::diagnostics::{
    ComponentDiagnostic, DiagnosticsInput, HarnessDiagnostic, diagnostics_report,
};
use framekit_core::update::{UpdateResult, check_for_update, update_url};

use crate::state::{AppState, ToastKind};

pub enum UpdateMessage {
    Result(Result<UpdateResult, String>, bool),
}

pub struct UpdateUi {
    pub checking: bool,
    pub result: Option<UpdateResult>,
    pub error: Option<String>,
    pub auto_attempted: bool,
    pub notified_version: Option<String>,
    tx: Sender<UpdateMessage>,
    rx: Receiver<UpdateMessage>,
}

impl Default for UpdateUi {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            checking: false,
            result: None,
            error: None,
            auto_attempted: false,
            notified_version: None,
            tx,
            rx,
        }
    }
}

impl AppState {
    pub fn maybe_auto_update_check(&mut self) {
        if !self.settings.check_for_updates || self.update.auto_attempted {
            return;
        }
        self.update.auto_attempted = true;
        self.start_update_check(false);
    }

    pub fn toggle_check_for_updates(&mut self) {
        self.settings.check_for_updates = !self.settings.check_for_updates;
        self.persist_settings();
        if self.settings.check_for_updates {
            self.update.auto_attempted = true;
            self.start_update_check(false);
        }
    }

    pub fn check_updates_now(&mut self) {
        self.start_update_check(true);
    }

    fn start_update_check(&mut self, manual: bool) {
        if self.update.checking {
            return;
        }
        self.update.checking = true;
        self.update.error = None;
        let tx = self.update.tx.clone();
        let url = update_url();
        let current = framekit_core::APP_VERSION.to_string();
        let _ = std::thread::Builder::new()
            .name("framekit-update-check".into())
            .spawn(move || {
                let result = check_for_update(&current, &url);
                let _ = tx.send(UpdateMessage::Result(result, manual));
            });
    }

    /// Drains update-check results. Returns true when UI state changed.
    pub fn poll_update(&mut self) -> bool {
        let mut changed = false;
        while let Ok(UpdateMessage::Result(result, manual)) = self.update.rx.try_recv() {
            self.update.checking = false;
            match result {
                Ok(update) => {
                    let available = update.available
                        && self.update.notified_version.as_deref()
                            != Some(update.latest.version.as_str());
                    self.update.result = Some(update.clone());
                    self.update.error = None;
                    if available {
                        self.update.notified_version = Some(update.latest.version.clone());
                        self.push_toast(
                            ToastKind::Info,
                            format!("Framekit {} available", update.latest.version),
                            Some("Open Settings → About to see the release link.".into()),
                        );
                    } else if manual {
                        self.push_toast(
                            ToastKind::Info,
                            "Framekit is up to date",
                            Some(format!("You have {}", update.current)),
                        );
                    }
                }
                Err(error) => {
                    if manual {
                        self.update.error = Some(error);
                    }
                    self.update.result = None;
                }
            }
            changed = true;
        }
        changed
    }

    pub fn reload_licenses(&mut self) {
        match framekit_core::licenses::load_notices(self.app_resources.as_deref()) {
            Ok(notices) => {
                self.licenses = Some(notices);
                self.licenses_error = None;
            }
            Err(error) => {
                self.licenses = None;
                self.licenses_error = Some(error);
            }
        }
    }

    pub fn open_diagnostics(&mut self) {
        self.dialog = crate::state::ActiveDialog::Diagnostics;
    }

    pub fn open_licenses(&mut self) {
        if self.licenses.is_none() {
            self.reload_licenses();
        }
        self.dialog = crate::state::ActiveDialog::Licenses;
    }

    /// Full diagnostics report with live component/harness/log state.
    pub fn diagnostics_report(&self) -> String {
        let node_bin =
            crate::runtime_paths::media_host_launch(self.app_resources.as_deref()).node_bin;
        let node_version = crate::runtime_paths::node_version(&node_bin);
        let mut components = Vec::new();
        for id in [CHROMIUM_COMPONENT, FFMPEG_COMPONENT, KOKORO_COMPONENT] {
            let (name, version) = self
                .components
                .component_def(id)
                .map(|def| (def.name.clone(), def.version.clone()))
                .unwrap_or_else(|_| (id.to_string(), String::new()));
            let status = self.component_status_for(id);
            let (state, path, bytes, detail) = match status {
                framekit_core::components::ComponentStatus::Installed(installed) => (
                    "installed".to_string(),
                    Some(installed.dir.display().to_string()),
                    Some(installed.total_bytes),
                    None,
                ),
                framekit_core::components::ComponentStatus::RepairNeeded { reason } => (
                    "repair needed".to_string(),
                    None,
                    None,
                    Some(reason.clone()),
                ),
                framekit_core::components::ComponentStatus::Missing => {
                    ("missing".to_string(), None, None, None)
                }
            };
            components.push(ComponentDiagnostic {
                id: id.to_string(),
                name,
                version,
                status: state,
                path,
                bytes,
                detail,
            });
        }
        let harnesses = self
            .agent_ui
            .cards
            .iter()
            .map(|card| HarnessDiagnostic {
                id: card.id.clone(),
                name: card.name.clone(),
                state: card.state.clone(),
                version: card.version.clone(),
                path: card.path.clone(),
            })
            .collect();
        diagnostics_report(&DiagnosticsInput {
            data_dir: self.paths.data_dir(),
            projects_dir: &self.projects_dir,
            project_count: self.projects.len(),
            app_version: framekit_core::APP_VERSION,
            node_version,
            components,
            harnesses,
        })
    }

    pub fn copy_diagnostics(&mut self, tx: &mut rune::Tx) {
        tx.copy(self.diagnostics_report());
        self.push_toast(
            ToastKind::Success,
            "Diagnostics copied",
            Some(
                "Versions, component states, paths and redacted logs are on your clipboard.".into(),
            ),
        );
    }
}

pub fn open_external_url(url: &str) -> Result<(), String> {
    if !url.starts_with("https://") {
        return Err("only HTTPS release links can be opened".into());
    }
    let (program, args): (&str, Vec<&str>) = if cfg!(target_os = "macos") {
        ("open", vec![url])
    } else if cfg!(target_os = "windows") {
        ("cmd", vec!["/C", "start", "", url])
    } else {
        ("xdg-open", vec![url])
    };
    std::process::Command::new(program)
        .args(args)
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("could not open release page: {error}"))
}

/// Builds a mocked update result for headless scenes and tests without network access.
pub fn install_fake_update(state: &mut AppState, version: &str, available: bool) {
    let latest = framekit_core::update::ReleaseInfo {
        version: version.to_string(),
        tag: format!("v{version}"),
        html_url: format!("https://github.com/framekit/framekit/releases/tag/v{version}"),
        name: Some(format!("Framekit {version}")),
        notes: None,
        published_at: None,
    };
    state.update.result = Some(UpdateResult {
        available,
        current: framekit_core::APP_VERSION.to_string(),
        latest,
    });
    state.update.checking = false;
}
