//! Skills screen state: loads the core catalogue, selects skills for detail preview and performs
//! install / enable / remove actions through framekit-core::skills.

use std::path::Path;

use framekit_core::skills::{
    SkillCatalogue, install_skill_folder, list_skill_files, load_catalogue, read_skill_markdown,
    remove_user_skill, set_skill_enabled,
};

use crate::state::{AppState, ToastKind};

#[derive(Clone, Debug, Default)]
pub struct SkillsUi {
    pub catalogue: SkillCatalogue,
    pub selected_uid: Option<String>,
    pub markdown: Option<String>,
    pub files: Vec<String>,
    pub error: Option<String>,
    pub loading_error: Option<String>,
}

impl AppState {
    pub fn skills_project_dir(&self) -> Option<std::path::PathBuf> {
        self.selected
            .as_ref()
            .map(|summary| summary.dir.clone())
            .or_else(|| {
                if self.screen == framekit_core::settings::Screen::Skills {
                    self.settings
                        .last_project_id
                        .as_deref()
                        .and_then(|id| self.projects.iter().find(|p| p.id() == id))
                        .map(|summary| summary.dir.clone())
                } else {
                    None
                }
            })
    }

    pub fn refresh_skills(&mut self) {
        let resources = self.agent_resources_dir();
        let project_dir = self.skills_project_dir();
        self.skills.catalogue = load_catalogue(
            self.paths.data_dir(),
            Some(&resources),
            project_dir.as_deref(),
        );
        let selected_exists = self
            .skills
            .selected_uid
            .as_deref()
            .is_some_and(|uid| self.skills.catalogue.by_uid(uid).is_some());
        if !selected_exists {
            let preferred = self
                .skills
                .catalogue
                .entries
                .iter()
                .find(|entry| entry.uid == "framekit/core")
                .or_else(|| self.skills.catalogue.entries.first())
                .map(|entry| entry.uid.clone());
            self.skills.selected_uid = preferred;
        }
        self.load_selected_skill();
    }

    pub fn load_selected_skill(&mut self) {
        self.skills.markdown = None;
        self.skills.files.clear();
        self.skills.loading_error = None;
        let Some(uid) = self.skills.selected_uid.clone() else {
            return;
        };
        let Some(entry) = self.skills.catalogue.by_uid(&uid).cloned() else {
            return;
        };
        let folder = std::path::PathBuf::from(&entry.folder);
        match read_skill_markdown(&folder) {
            Ok(text) => self.skills.markdown = Some(text),
            Err(error) => self.skills.loading_error = Some(error.to_string()),
        }
        self.skills.files = list_skill_files(&folder).unwrap_or_default();
    }

    pub fn select_skill(&mut self, uid: &str) {
        if self.skills.catalogue.by_uid(uid).is_none() {
            return;
        }
        self.skills.selected_uid = Some(uid.to_string());
        self.skills.error = None;
        self.load_selected_skill();
    }

    pub fn toggle_skill(&mut self, uid: &str) {
        let Some(entry) = self.skills.catalogue.by_uid(uid).cloned() else {
            return;
        };
        let resources = self.agent_resources_dir();
        let project_dir = self.skills_project_dir();
        match set_skill_enabled(
            uid,
            !entry.enabled,
            self.paths.data_dir(),
            Some(&resources),
            project_dir.as_deref(),
        ) {
            Ok(updated) => {
                self.skills.error = None;
                self.push_toast(
                    ToastKind::Success,
                    if updated.enabled {
                        format!("{} enabled", updated.title)
                    } else {
                        format!("{} disabled", updated.title)
                    },
                    Some("Active skills update in agent context on the next prompt.".into()),
                );
                self.refresh_skills();
            }
            Err(error) => self.skills.error = Some(error.to_string()),
        }
    }

    pub fn remove_skill(&mut self, uid: &str) {
        let resources = self.agent_resources_dir();
        match remove_user_skill(uid, self.paths.data_dir(), Some(&resources)) {
            Ok(destination) => {
                self.skills.error = None;
                self.push_toast(
                    ToastKind::Success,
                    "Skill removed",
                    Some(format!("Moved to {}", destination.display())),
                );
                self.refresh_skills();
            }
            Err(error) => self.skills.error = Some(error.to_string()),
        }
    }

    pub fn install_skill_folder(&mut self, folder: &Path) {
        let resources = self.agent_resources_dir();
        match install_skill_folder(folder, self.paths.data_dir(), Some(&resources)) {
            Ok(result) => {
                self.skills.error = None;
                self.skills.selected_uid = Some(result.entry.uid.clone());
                self.push_toast(
                    ToastKind::Success,
                    format!("{} installed", result.entry.title),
                    Some("The skill is enabled and joins the agent catalogue.".into()),
                );
                self.refresh_skills();
            }
            Err(error) => {
                self.skills.error = Some(error.to_string());
            }
        }
    }
}
