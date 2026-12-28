//! Multi-project tabs: per-tab snapshots and switching.
//!
//! The active tab's state lives in the existing top-level `AppState` fields
//! (`selected`, `workspace`, `agent_ui.dock`, `timeline`, `audio`) so all views
//! and actions keep operating on the active project. Inactive tabs hold a
//! `TabState` snapshot here; switching packs the active fields into its tab and
//! unpacks the target tab. Opening, switching or navigating away never closes
//! another tab's agent session or watcher — only closing a tab cleans it up.

use framekit_core::project::ProjectSummary;
use framekit_core::settings::Screen;

use crate::agent_state::{AgentDock, PendingPrompt};
use crate::audio_state::AudioUi;
use crate::state::{ActiveDialog, AppState};
use crate::timeline_state::TimelineUi;
use crate::workspace::WorkspaceState;

pub struct TabState {
    pub summary: ProjectSummary,
    pub workspace: Option<WorkspaceState>,
    pub dock: Option<AgentDock>,
    pub pending_prompt: Option<PendingPrompt>,
    pub timeline: TimelineUi,
    pub audio: AudioUi,
}

pub struct ProjectTab {
    pub id: String,
    pub name: String,
    /// `None` both for the active tab (its state lives on `AppState`) and for
    /// restored dormant tabs that have not been opened in this run yet.
    pub state: Option<TabState>,
}

struct ActiveFields {
    selected: Option<ProjectSummary>,
    workspace: Option<WorkspaceState>,
    dock: Option<AgentDock>,
    pending_prompt: Option<PendingPrompt>,
    timeline: TimelineUi,
    audio: AudioUi,
}

impl AppState {
    pub fn active_tab_project_id(&self) -> Option<&str> {
        self.active_tab_id.as_deref()
    }

    pub fn sync_tab_settings(&mut self) {
        self.settings.open_tabs = self.tabs.iter().map(|tab| tab.id.clone()).collect();
        self.settings.active_tab_id = self.active_tab_id.clone();
    }

    pub fn persist_tab_settings(&mut self) {
        self.sync_tab_settings();
        self.persist_settings();
    }

    /// Rebuild the tab list from persisted settings after projects are loaded.
    pub fn restore_tabs_from_settings(&mut self) {
        let mut ids: Vec<String> = Vec::new();
        for id in self.settings.open_tabs.clone() {
            if self.find_project(&id).is_some() && !ids.contains(&id) {
                ids.push(id);
            }
        }
        if ids.is_empty()
            && let Some(last) = self.settings.last_project_id.clone()
            && self.find_project(&last).is_some()
        {
            ids.push(last);
        }
        self.tabs = ids
            .into_iter()
            .map(|id| {
                let name = self
                    .find_project(&id)
                    .map(|summary| summary.meta.name.clone())
                    .unwrap_or_else(|| "Project".into());
                ProjectTab {
                    id,
                    name,
                    state: None,
                }
            })
            .collect();
        self.active_tab_id = self
            .settings
            .active_tab_id
            .clone()
            .filter(|id| self.tabs.iter().any(|tab| tab.id == *id));
        self.sync_tab_settings();
    }

    /// Keeps tab labels and packed summaries fresh after a project reload/rename.
    pub fn refresh_tabs_from_projects(&mut self) {
        let projects = self.projects.clone();
        for tab in &mut self.tabs {
            if let Some(summary) = projects.iter().find(|summary| summary.id() == tab.id) {
                tab.name = summary.meta.name.clone();
                if let Some(state) = &mut tab.state {
                    state.summary = summary.clone();
                }
            }
        }
    }

    /// Ensures a project entered directly (scenes/tests) has an active tab entry.
    pub fn ensure_tab_for_active_project(&mut self) {
        let Some(summary) = self.selected.clone() else {
            return;
        };
        let id = summary.id().to_string();
        if self.active_tab_id.as_deref() == Some(id.as_str())
            && self.tabs.iter().any(|tab| tab.id == id)
        {
            self.sync_tab_settings();
            return;
        }
        if !self.tabs.iter().any(|tab| tab.id == id) {
            self.tabs.push(ProjectTab {
                id: id.clone(),
                name: summary.meta.name.clone(),
                state: None,
            });
        }
        self.active_tab_id = Some(id);
        self.sync_tab_settings();
    }

    /// Packs the active project's state into its tab without closing anything.
    pub fn pack_active_tab(&mut self) {
        let Some(active_id) = self.active_tab_id.clone() else {
            return;
        };
        let Some(index) = self.tabs.iter().position(|tab| tab.id == active_id) else {
            self.active_tab_id = None;
            self.settings.active_tab_id = None;
            return;
        };
        let Some(summary) = self.selected.take() else {
            self.active_tab_id = None;
            self.settings.active_tab_id = None;
            return;
        };
        self.suspend_for_tab_switch();
        let workspace = self.workspace.take();
        let dock = self.agent_ui.dock.take();
        let pending_prompt = self.agent_ui.pending_prompt.take();
        let timeline = std::mem::take(&mut self.timeline);
        let audio = std::mem::replace(
            &mut self.audio,
            AudioUi::from_resources(self.app_resources.as_deref()),
        );
        let name = summary.meta.name.clone();
        let tab = &mut self.tabs[index];
        tab.name = name;
        tab.state = Some(TabState {
            summary,
            workspace,
            dock,
            pending_prompt,
            timeline,
            audio,
        });
        self.active_tab_id = None;
        self.settings.active_tab_id = None;
    }

    fn unpack_tab(&mut self, index: usize) {
        let Some(state) = self.tabs[index].state.take() else {
            return;
        };
        self.tabs[index].name = state.summary.meta.name.clone();
        self.selected = Some(state.summary);
        self.workspace = state.workspace;
        self.agent_ui.dock = state.dock;
        self.agent_ui.pending_prompt = state.pending_prompt;
        self.timeline = state.timeline;
        self.audio = state.audio;
    }

    pub fn activate_tab(&mut self, id: &str) -> bool {
        let Some(index) = self.tabs.iter().position(|tab| tab.id == id) else {
            return false;
        };
        if self.active_tab_id.as_deref() == Some(id) && self.screen == Screen::Project {
            return true;
        }
        // Pack the currently active project first (if any) so its session and
        // workspace stay alive in the background.
        self.pack_active_tab();
        self.active_tab_id = Some(id.to_string());
        self.screen = Screen::Project;
        self.settings.last_screen = Screen::Project;
        self.settings.last_project_id = Some(id.to_string());
        self.dialog = ActiveDialog::None;
        if self.tabs[index].state.is_some() {
            self.unpack_tab(index);
            self.resume_after_tab_switch();
            self.persist_tab_settings();
            return true;
        }
        let Some(summary) = self.find_project(id).cloned() else {
            self.active_tab_id = None;
            self.screen = Screen::Home;
            self.settings.last_screen = Screen::Home;
            self.settings.last_project_id = None;
            self.sync_tab_settings();
            self.persist_settings();
            return false;
        };
        self.selected = Some(summary);
        self.workspace = None;
        self.agent_ui.dock = None;
        self.agent_ui.pending_prompt = None;
        self.timeline = TimelineUi::default();
        self.audio = AudioUi::from_resources(self.app_resources.as_deref());
        self.enter_workspace();
        self.persist_tab_settings();
        true
    }

    /// Opens (or focuses) a project in a tab without disturbing already open tabs.
    pub fn open_project_in_tab(&mut self, summary: ProjectSummary) {
        let id = summary.id().to_string();
        if self.active_tab_id.as_deref() == Some(id.as_str()) && self.screen == Screen::Project {
            return;
        }
        if self.tabs.iter().any(|tab| tab.id == id) {
            self.activate_tab(&id);
            return;
        }
        self.pack_active_tab();
        self.tabs.push(ProjectTab {
            id: id.clone(),
            name: summary.meta.name.clone(),
            state: None,
        });
        self.active_tab_id = Some(id.clone());
        self.screen = Screen::Project;
        self.settings.last_screen = Screen::Project;
        self.settings.last_project_id = Some(id);
        self.dialog = ActiveDialog::None;
        self.selected = Some(summary);
        self.workspace = None;
        self.agent_ui.dock = None;
        self.agent_ui.pending_prompt = None;
        self.timeline = TimelineUi::default();
        self.audio = AudioUi::from_resources(self.app_resources.as_deref());
        self.enter_workspace();
        self.persist_tab_settings();
    }

    /// Closes a tab and cleans up only that tab's session, watcher and jobs.
    pub fn close_tab(&mut self, id: &str) {
        self.close_tab_inner(id, true);
    }

    pub fn close_tab_inner(&mut self, id: &str, activate_neighbor: bool) {
        let Some(index) = self.tabs.iter().position(|tab| tab.id == id) else {
            return;
        };
        let was_active =
            self.active_tab_id.as_deref() == Some(id) && self.screen == Screen::Project;
        if was_active {
            self.leave_workspace();
            self.selected = None;
            self.workspace = None;
            self.agent_ui.dock = None;
            self.agent_ui.pending_prompt = None;
            self.timeline = TimelineUi::default();
            self.audio = AudioUi::from_resources(self.app_resources.as_deref());
            self.active_tab_id = None;
            self.settings.active_tab_id = None;
            self.tabs.remove(index);
            if activate_neighbor && !self.tabs.is_empty() {
                let next = index.min(self.tabs.len() - 1);
                let next_id = self.tabs[next].id.clone();
                self.activate_tab(&next_id);
            } else {
                self.screen = Screen::Home;
                self.settings.last_screen = Screen::Home;
                self.settings.last_project_id = None;
                self.sync_tab_settings();
                self.persist_settings();
            }
            return;
        }
        let tab = self.tabs.remove(index);
        if let Some(state) = tab.state {
            self.close_packed_tab_state(state);
        }
        self.sync_tab_settings();
        self.persist_settings();
    }

    fn close_packed_tab_state(&mut self, state: TabState) {
        let project_id = state.summary.meta.id.clone();
        let TabState {
            summary,
            workspace,
            dock,
            pending_prompt,
            timeline,
            audio,
        } = state;
        let _ = (summary, pending_prompt, timeline);
        // Close only this tab's live session; restored sessions have no host process.
        if let Some(dock) = dock
            && !dock.restored
            && let (Some(client), Some(session_id)) =
                (&self.agent_ui.client, dock.session_id.as_deref())
        {
            let _ = client.send(
                "close",
                "session.close",
                serde_json::json!({ "sessionId": session_id }),
            );
        }
        if let Some(ws) = workspace {
            let host_jobs: Vec<String> = [
                ws.active_preview
                    .as_ref()
                    .map(|job| job.host_job_id.clone()),
                ws.active_export.as_ref().map(|job| job.host_job_id.clone()),
            ]
            .into_iter()
            .flatten()
            .collect();
            if let Some(client) = &self.media {
                for host_job in host_jobs {
                    let _ = client.send(
                        "cancel-close-tab",
                        "render.cancel",
                        serde_json::json!({ "jobId": host_job }),
                    );
                }
                // A packed tab's live session is already suspended on switch.
            }
            let mut ws = ws;
            ws.watcher.take();
            if let Some(strip) = &mut ws.strip {
                strip.strip.cancel();
            }
            if let Some(player) = &ws.player {
                player.pause();
            }
        }
        if let Some(preview) = audio.preview {
            preview.player.pause();
        }
        // Drop queued/pending render work for this project and advance the shared queue.
        let mut next_actions = Vec::new();
        for action in self.queue.cancel_project(&project_id) {
            match action {
                framekit_core::render_queue::QueueAction::Cancel { job_id } => {
                    next_actions.extend(self.queue.on_cancelled(job_id));
                }
                other => next_actions.push(other),
            }
        }
        self.dispatch_queue_actions(next_actions);
    }

    fn take_active_fields(&mut self) -> ActiveFields {
        ActiveFields {
            selected: self.selected.take(),
            workspace: self.workspace.take(),
            dock: self.agent_ui.dock.take(),
            pending_prompt: self.agent_ui.pending_prompt.take(),
            timeline: std::mem::take(&mut self.timeline),
            audio: std::mem::replace(
                &mut self.audio,
                AudioUi::from_resources(self.app_resources.as_deref()),
            ),
        }
    }

    fn restore_active_fields(&mut self, fields: ActiveFields) {
        self.selected = fields.selected;
        self.workspace = fields.workspace;
        self.agent_ui.dock = fields.dock;
        self.agent_ui.pending_prompt = fields.pending_prompt;
        self.timeline = fields.timeline;
        self.audio = fields.audio;
    }

    fn install_tab_fields(&mut self, state: TabState) {
        self.selected = Some(state.summary);
        self.workspace = state.workspace;
        self.agent_ui.dock = state.dock;
        self.agent_ui.pending_prompt = state.pending_prompt;
        self.timeline = state.timeline;
        self.audio = state.audio;
    }

    fn extract_tab_fields(&mut self, fallback_summary: ProjectSummary) -> TabState {
        TabState {
            summary: self.selected.take().unwrap_or(fallback_summary),
            workspace: self.workspace.take(),
            dock: self.agent_ui.dock.take(),
            pending_prompt: self.agent_ui.pending_prompt.take(),
            timeline: std::mem::take(&mut self.timeline),
            audio: std::mem::replace(
                &mut self.audio,
                AudioUi::from_resources(self.app_resources.as_deref()),
            ),
        }
    }

    /// Temporarily makes a background tab the working context while an agent
    /// response, media result or background render continuation runs. The visible
    /// active tab — including its screen, live preview session and fields — is
    /// restored before returning.
    pub fn with_tab_context<R>(
        &mut self,
        project_id: &str,
        f: impl FnOnce(&mut AppState) -> R,
    ) -> Option<R> {
        if self.active_tab_id.as_deref() == Some(project_id) && self.selected.is_some() {
            return Some(f(self));
        }
        let index = self.tabs.iter().position(|tab| tab.id == project_id)?;
        self.tabs[index].state.as_ref()?;
        let original_active = self.active_tab_id.clone();
        let current = self.take_active_fields();
        let target = self.tabs[index].state.take().expect("checked above");
        let fallback_summary = target.summary.clone();
        self.install_tab_fields(target);
        self.active_tab_id = Some(project_id.to_string());
        let result = f(self);
        let updated = self.extract_tab_fields(fallback_summary);
        self.tabs[index].state = Some(updated);
        self.restore_active_fields(current);
        self.active_tab_id = original_active;
        Some(result)
    }

    /// Backwards-compatible alias for agent response/event continuations.
    pub fn with_agent_tab<R>(
        &mut self,
        project_id: &str,
        f: impl FnOnce(&mut AppState) -> R,
    ) -> Option<R> {
        self.with_tab_context(project_id, f)
    }

    /// True when closing this tab would interrupt a running agent turn or export.
    pub fn tab_has_running_work(&self, id: &str) -> bool {
        let (dock, workspace, pending) =
            if self.active_tab_id.as_deref() == Some(id) && self.screen == Screen::Project {
                (
                    self.agent_ui.dock.as_ref(),
                    self.workspace.as_ref(),
                    self.agent_ui.pending_prompt.is_some(),
                )
            } else {
                let state = self
                    .tabs
                    .iter()
                    .find(|tab| tab.id == id)
                    .and_then(|tab| tab.state.as_ref());
                (
                    state.and_then(|packed| packed.dock.as_ref()),
                    state.and_then(|packed| packed.workspace.as_ref()),
                    state.is_some_and(|packed| packed.pending_prompt.is_some()),
                )
            };
        let agent_busy = pending
            || dock.is_some_and(|dock| {
                dock.running
                    || dock.loading
                    || dock.stopping
                    || dock.responding_permission.is_some()
            });
        let export_busy = workspace.is_some_and(|ws| {
            ws.export.running
                || ws.active_export.is_some()
                || ws.pending_exports.values().next().is_some()
        });
        agent_busy || export_busy
    }

    /// Closes a tab directly, or asks for confirmation when work is still running.
    pub fn request_close_tab(&mut self, id: &str) {
        if self.tab_has_running_work(id) {
            self.dialog = ActiveDialog::ConfirmCloseTab(id.to_string());
        } else {
            self.close_tab(id);
        }
    }
}
