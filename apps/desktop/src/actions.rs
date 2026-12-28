//! State transitions shared by buttons, dialogs, menus and headless tests.

use std::path::Path;

use framekit_core::project::{
    NewProject, ProjectListEntry, normalize_display_name, validate_duration,
};
use framekit_core::settings::{
    Screen, ThemePreference, default_export_dir, display_user_path, expand_user_path,
    validate_export_dir, validate_projects_dir,
};
use framekit_core::store::ProjectStore;
use rune::{ColorScheme, TextEdit, Tx};

use crate::state::{
    ActiveDialog, AppState, NewProjectForm, ONBOARDING_STEPS, OnboardingState, RenameForm,
    ToastKind,
};

impl AppState {
    pub fn persist_settings(&mut self) {
        if let Err(error) = self.settings_store.save(&self.settings) {
            self.push_toast(
                ToastKind::Error,
                "Could not save settings",
                Some(error.to_string()),
            );
        }
    }

    pub fn reload_projects(&mut self) {
        match self.store.list() {
            Ok(entries) => {
                let mut projects = Vec::new();
                let mut broken = Vec::new();
                for entry in entries {
                    match entry {
                        ProjectListEntry::Ok(summary) => projects.push(*summary),
                        ProjectListEntry::Broken(problem) => broken.push(problem),
                    }
                }
                self.projects = projects;
                self.broken = broken;
                // Keep the selected summary fresh when it still exists.
                if let Some(selected_id) = self.selected.as_ref().map(|p| p.meta.id.clone()) {
                    self.selected = self
                        .projects
                        .iter()
                        .find(|summary| summary.id() == selected_id)
                        .cloned();
                }
            }
            Err(error) => {
                self.push_toast(
                    ToastKind::Error,
                    "Could not read projects",
                    Some(error.to_string()),
                );
            }
        }
    }

    pub fn navigate(&mut self, screen: Screen) {
        if screen != Screen::Project && self.workspace.is_some() {
            self.leave_workspace();
        }
        if screen != Screen::Templates {
            self.leave_templates_preview();
        }
        if screen == Screen::Project && self.selected.is_none() {
            self.screen = Screen::Home;
            self.settings.last_screen = Screen::Home;
            self.persist_settings();
            return;
        }
        self.screen = screen;
        self.settings.last_screen = screen;
        if screen == Screen::Home {
            self.selected = None;
            self.settings.last_project_id = None;
        }
        if screen == Screen::Settings {
            self.settings_error = None;
            self.refresh_settings_input();
            self.refresh_component_statuses();
            self.request_component_audit();
            self.request_diagnostics_report();
        }
        self.dialog = ActiveDialog::None;
        self.templates.form = None;
        if screen == Screen::Templates {
            self.open_templates_screen();
        }
        self.audio_stop_preview();
        if screen == Screen::Voices {
            self.open_voices_screen();
        } else if self.screen != Screen::Voices {
            // Leaving Voices stops preview/result audio playback but keeps generated results.
            self.voices_stop_audio();
        }
        self.persist_settings();
        if screen == Screen::Project && self.workspace.is_none() {
            self.enter_workspace();
        }
    }

    pub fn open_project(&mut self, id: &str) {
        match self.store.open(id) {
            Ok(Some(summary)) => {
                self.reload_projects();
                self.selected = self.find_project(id).cloned().or(Some(summary));
                self.screen = Screen::Project;
                self.settings.last_screen = Screen::Project;
                self.settings.last_project_id = Some(id.to_string());
                self.dialog = ActiveDialog::None;
                self.persist_settings();
                self.enter_workspace();
            }
            Ok(None) => {
                self.push_toast(
                    ToastKind::Error,
                    "Project not found",
                    Some("It may have been moved or deleted.".into()),
                );
                self.reload_projects();
            }
            Err(error) => {
                self.push_toast(
                    ToastKind::Error,
                    "Could not open project",
                    Some(error.to_string()),
                );
            }
        }
    }

    pub fn open_new_project_dialog(&mut self) {
        self.new_project = NewProjectForm::fresh();
        self.dialog = ActiveDialog::NewProject;
    }

    pub fn close_dialog(&mut self) {
        self.dialog = ActiveDialog::None;
    }

    pub fn submit_new_project(&mut self) {
        let raw_name = self.new_project.name.text.clone();
        let trimmed = raw_name.trim();
        if trimmed.is_empty() {
            self.new_project.error = Some("Give your video a name.".into());
            return;
        }
        if trimmed.chars().count() > 80 {
            self.new_project.error = Some("Keep the name to 80 characters or fewer.".into());
            return;
        }
        let duration = match self.new_project.duration.text.trim().parse::<f64>() {
            Ok(value) => match validate_duration(value) {
                Ok(value) => value,
                Err(error) => {
                    self.new_project.error = Some(error.to_string());
                    return;
                }
            },
            Err(_) => {
                self.new_project.error = Some("Enter a duration in seconds (1–600).".into());
                return;
            }
        };
        let request = NewProject {
            name: trimmed.to_string(),
            aspect: self.new_project.aspect,
            fps: self.new_project.fps,
            duration,
        };
        match self.store.create(request) {
            Ok(summary) => {
                let name = summary.meta.name.clone();
                let id = summary.meta.id.clone();
                self.reload_projects();
                self.selected = self.find_project(&id).cloned().or(Some(summary));
                self.screen = Screen::Project;
                self.settings.last_screen = Screen::Project;
                self.settings.last_project_id = Some(id);
                self.dialog = ActiveDialog::None;
                self.persist_settings();
                self.push_toast(ToastKind::Success, "Project created", Some(name));
                self.enter_workspace();
            }
            Err(error) => {
                self.new_project.error = Some(error.to_string());
            }
        }
    }

    pub fn open_rename_dialog(&mut self, id: &str) {
        let Some(project) = self.find_project(id).cloned() else {
            self.push_toast(ToastKind::Error, "Project not found", None);
            return;
        };
        self.rename = RenameForm {
            project_id: id.to_string(),
            name: TextEdit::new(project.meta.name.clone()),
            error: None,
        };
        self.dialog = ActiveDialog::RenameProject(id.to_string());
    }

    pub fn submit_rename(&mut self) {
        let id = self.rename.project_id.clone();
        let raw = self.rename.name.text.clone();
        if raw.trim().is_empty() {
            self.rename.error = Some("Give your project a name.".into());
            return;
        }
        match normalize_display_name(&raw) {
            Ok(name) => match self.store.rename(&id, &name) {
                Ok(summary) => {
                    let new_name = summary.meta.name.clone();
                    self.reload_projects();
                    self.selected = self.find_project(&id).cloned().or(Some(summary));
                    self.dialog = ActiveDialog::None;
                    self.persist_settings();
                    self.push_toast(ToastKind::Success, "Project renamed", Some(new_name));
                }
                Err(error) => self.rename.error = Some(error.to_string()),
            },
            Err(error) => self.rename.error = Some(error.to_string()),
        }
    }

    pub fn duplicate_project(&mut self, id: &str) {
        match self.store.duplicate(id) {
            Ok(summary) => {
                let name = summary.meta.name.clone();
                self.reload_projects();
                self.push_toast(ToastKind::Success, "Project duplicated", Some(name));
            }
            Err(error) => self.push_toast(
                ToastKind::Error,
                "Could not duplicate project",
                Some(error.to_string()),
            ),
        }
    }

    pub fn prompt_delete_project(&mut self, id: &str) {
        self.dialog = ActiveDialog::ConfirmDeleteProject(id.to_string());
    }

    pub fn prompt_delete_broken(&mut self, dir: &Path) {
        self.dialog = ActiveDialog::ConfirmDeleteBroken(dir.to_path_buf());
    }

    pub fn confirm_dialog(&mut self) {
        match self.dialog.clone() {
            ActiveDialog::ConfirmDeleteProject(id) => {
                let name = self
                    .find_project(&id)
                    .map(|project| project.meta.name.clone())
                    .unwrap_or_else(|| "Project".into());
                match self.store.delete(&id) {
                    Ok(_) => {
                        let was_selected = self
                            .selected
                            .as_ref()
                            .is_some_and(|project| project.id() == id);
                        let was_last =
                            self.settings.last_project_id.as_deref() == Some(id.as_str());
                        self.dialog = ActiveDialog::None;
                        if was_selected || was_last {
                            self.leave_workspace();
                            self.selected = None;
                            self.screen = Screen::Home;
                            self.settings.last_screen = Screen::Home;
                            self.settings.last_project_id = None;
                        }
                        self.reload_projects();
                        self.persist_settings();
                        self.push_toast(
                            ToastKind::Success,
                            "Moved to trash",
                            Some(format!("{name} was moved to Framekit's trash folder.")),
                        );
                    }
                    Err(error) => {
                        self.dialog = ActiveDialog::None;
                        self.push_toast(
                            ToastKind::Error,
                            "Could not delete project",
                            Some(error.to_string()),
                        );
                    }
                }
            }
            ActiveDialog::ConfirmDeleteBroken(dir) => {
                let broken = self.broken.iter().find(|item| item.dir == dir).cloned();
                if let Some(broken) = broken {
                    match self.store.delete_broken(&broken) {
                        Ok(()) => {
                            self.dialog = ActiveDialog::None;
                            self.reload_projects();
                            self.push_toast(
                                ToastKind::Success,
                                "Moved to trash",
                                Some(format!(
                                    "{} was moved to Framekit's trash folder.",
                                    broken.folder_name
                                )),
                            );
                        }
                        Err(error) => {
                            self.dialog = ActiveDialog::None;
                            self.push_toast(
                                ToastKind::Error,
                                "Could not remove broken project",
                                Some(error.to_string()),
                            );
                        }
                    }
                } else {
                    self.dialog = ActiveDialog::None;
                    self.reload_projects();
                }
            }
            ActiveDialog::ConfirmDeleteClip(clip_id) => {
                self.confirm_delete_clip(&clip_id);
            }
            _ => {
                self.dialog = ActiveDialog::None;
            }
        }
    }

    pub fn toggle_rail(&mut self) {
        self.settings.rail_expanded = !self.settings.rail_expanded;
        self.persist_settings();
    }

    pub fn set_theme(&mut self, preference: ThemePreference) {
        self.settings.theme = preference;
        if let Some(handle) = &self.app_handle {
            handle.set_color_scheme(match preference {
                ThemePreference::System => ColorScheme::System,
                ThemePreference::Light => ColorScheme::Light,
                ThemePreference::Dark => ColorScheme::Dark,
            });
        }
        self.persist_settings();
    }

    /// Validates the typed projects folder and applies it if valid.
    pub fn apply_projects_dir(&mut self) -> bool {
        let raw = self.settings_input.text.clone();
        let candidate = match expand_user_path(&raw) {
            Ok(path) => path,
            Err(error) => {
                self.settings_error = Some(error.to_string());
                return false;
            }
        };
        let valid = match validate_projects_dir(
            &candidate,
            self.paths.data_dir(),
            self.app_resources.as_deref(),
        ) {
            Ok(path) => path,
            Err(error) => {
                self.settings_error = Some(error.to_string());
                return false;
            }
        };

        let new_store = ProjectStore::new(self.paths.data_dir().to_path_buf(), &valid);
        if let Err(error) = new_store.ensure_dirs() {
            self.settings_error = Some(error.to_string());
            return false;
        }
        self.projects_dir = valid.clone();
        self.store = new_store;
        self.settings.projects_dir = Some(valid.clone());
        self.settings_error = None;
        self.settings_input = TextEdit::new(valid.display().to_string());

        let selected_id = self
            .selected
            .as_ref()
            .map(|project| project.id().to_string());
        self.projects.clear();
        self.broken.clear();
        self.selected = None;
        self.reload_projects();
        if let Some(id) = selected_id
            && self.screen == Screen::Project
            && self.find_project(&id).is_none()
        {
            self.screen = Screen::Home;
            self.settings.last_screen = Screen::Home;
            self.settings.last_project_id = None;
        }
        self.persist_settings();
        self.push_toast(
            ToastKind::Success,
            "Projects folder updated",
            Some(format!("Now showing {}", valid.display())),
        );
        true
    }

    pub fn choose_projects_dir(&mut self, path: &Path) {
        self.settings_input = TextEdit::new(path.display().to_string());
        self.apply_projects_dir();
    }

    /// Validates and saves the user's export destination folder.
    pub fn choose_export_dir(&mut self, path: &Path) -> bool {
        match validate_export_dir(path, self.paths.data_dir(), self.app_resources.as_deref()) {
            Ok(valid) => {
                self.export_dir = valid.clone();
                self.settings.export_dir = Some(valid);
                self.export_dir_error = None;
                if let Some(ws) = &mut self.workspace
                    && ws.export.error.is_some()
                {
                    ws.export.error = None;
                }
                self.persist_settings();
                self.push_toast(
                    ToastKind::Success,
                    "Export folder updated",
                    Some(format!(
                        "Exports will be saved to {}",
                        display_user_path(&self.export_dir)
                    )),
                );
                true
            }
            Err(error) => {
                self.export_dir_error = Some(error.to_string());
                false
            }
        }
    }

    /// Resets the export destination to the platform default folder.
    pub fn use_default_export_dir(&mut self) -> bool {
        match default_export_dir() {
            Ok(default) => {
                self.export_dir = default;
                self.settings.export_dir = None;
                self.export_dir_error = None;
                if let Some(ws) = &mut self.workspace
                    && ws.export.error.is_some()
                {
                    ws.export.error = None;
                }
                self.persist_settings();
                self.push_toast(
                    ToastKind::Success,
                    "Export folder updated",
                    Some(format!(
                        "Exports will be saved to {}",
                        display_user_path(&self.export_dir)
                    )),
                );
                true
            }
            Err(error) => {
                self.export_dir_error = Some(error.to_string());
                false
            }
        }
    }

    /// Ensures the current export folder exists and is writable before rendering.
    ///
    /// A missing custom folder is reported instead of silently recreated; the default folder is
    /// created on first use.
    pub fn ensure_export_dir_ready(&mut self) -> Result<(), String> {
        let export_dir = self.export_dir.clone();
        let custom = self.settings.export_dir.is_some();
        if custom && !export_dir.is_dir() {
            let message =
                "The export folder is missing. Choose a folder before exporting.".to_string();
            self.export_dir_error = Some(message.clone());
            return Err(message);
        }
        match validate_export_dir(
            &export_dir,
            self.paths.data_dir(),
            self.app_resources.as_deref(),
        ) {
            Ok(valid) => {
                if valid != self.export_dir {
                    self.export_dir = valid.clone();
                    if custom {
                        self.settings.export_dir = Some(valid);
                        self.persist_settings();
                    }
                }
                self.export_dir_error = None;
                Ok(())
            }
            Err(error) => {
                let message = format!("{error}. Choose another export folder.");
                self.export_dir_error = Some(message.clone());
                Err(message)
            }
        }
    }

    pub fn open_voices_from_onboarding(&mut self) {
        self.onboarding = None;
        self.settings.onboarding_complete = true;
        self.persist_settings();
        self.navigate(Screen::Voices);
    }

    pub fn open_onboarding(&mut self) {
        self.dialog = ActiveDialog::None;
        self.onboarding = Some(OnboardingState::new());
    }

    pub fn onboarding_next(&mut self) {
        let Some(onboarding) = self.onboarding else {
            return;
        };
        if onboarding.step + 1 >= ONBOARDING_STEPS {
            self.finish_onboarding();
        } else {
            self.onboarding = Some(OnboardingState {
                step: onboarding.step + 1,
            });
        }
    }

    pub fn onboarding_back(&mut self) {
        if let Some(onboarding) = self.onboarding
            && onboarding.step > 0
        {
            self.onboarding = Some(OnboardingState {
                step: onboarding.step - 1,
            });
        }
    }

    pub fn finish_onboarding(&mut self) {
        self.settings.onboarding_complete = true;
        self.settings.last_screen = Screen::Home;
        self.settings.last_project_id = None;
        self.onboarding = None;
        self.screen = Screen::Home;
        self.selected = None;
        self.dialog = ActiveDialog::None;
        self.persist_settings();
        self.push_toast(
            ToastKind::Success,
            "You're all set",
            Some("You can rerun setup any time from Settings.".into()),
        );
    }

    pub fn skip_onboarding(&mut self) {
        self.settings.onboarding_complete = true;
        self.settings.last_screen = Screen::Home;
        self.settings.last_project_id = None;
        self.onboarding = None;
        self.screen = Screen::Home;
        self.selected = None;
        self.persist_settings();
        self.push_toast(
            ToastKind::Info,
            "Setup skipped",
            Some("Run setup again from Settings when you're ready.".into()),
        );
    }

    pub fn toggle_auto_preview(&mut self) {
        self.settings.auto_preview = !self.settings.auto_preview;
        self.persist_settings();
    }

    pub fn open_engine_onboarding(&mut self) {
        self.dialog = ActiveDialog::None;
        self.onboarding = Some(OnboardingState { step: 1 });
        self.refresh_component_statuses();
        self.request_component_audit();
    }

    pub fn cancel_preview_render(&mut self) {
        let Some(project_id) = self
            .workspace
            .as_ref()
            .map(|workspace| workspace.project_id.clone())
        else {
            return;
        };
        let actions = self.queue.cancel_preview(&project_id);
        self.dispatch_queue_actions(actions);
    }

    pub fn save_diagnostics(&mut self, tx: &mut Tx) {
        let report = self.diagnostics_report();
        let options = rune::FileDialogOptions {
            title: "Save diagnostics".into(),
            file_name: Some("framekit-diagnostics.txt".into()),
            confirm_label: Some("Save".into()),
            ..rune::FileDialogOptions::default()
        };
        tx.save_file(options, move |s: &mut AppState, result, _tx| match result {
            Ok(Some(path)) => match std::fs::write(&path, &report) {
                Ok(()) => s.push_toast(
                    ToastKind::Success,
                    "Diagnostics saved",
                    Some(path.display().to_string()),
                ),
                Err(error) => s.push_toast(
                    ToastKind::Error,
                    "Could not save diagnostics",
                    Some(error.to_string()),
                ),
            },
            Ok(None) => {}
            Err(error) => s.push_toast(
                ToastKind::Error,
                "Could not open the save dialog",
                Some(error.to_string()),
            ),
        });
    }
}
