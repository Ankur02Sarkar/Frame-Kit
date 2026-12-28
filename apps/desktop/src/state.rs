//! Application state, bootstrapping, headless scenes and the poll loop.

use std::collections::VecDeque;
use std::env;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{self, Receiver, Sender};

use framekit_core::components::{
    CHROMIUM_COMPONENT, ComponentManager, ComponentStatus, ComponentsManifest, FFMPEG_COMPONENT,
    InstallProgress, KOKORO_COMPONENT,
};
use framekit_core::exports::migrate_project_exports;
use framekit_core::paths::Paths;
use framekit_core::project::Aspect;
use framekit_core::project::{BrokenProject, ProjectListEntry, ProjectMeta, ProjectSummary};
use framekit_core::render_queue::RenderQueue;
use framekit_core::settings::{
    AppSettings, Screen, SettingsStore, default_export_dir, display_user_path, validate_export_dir,
};
use framekit_core::setup::SetupStatus;
use framekit_core::store::ProjectStore;
use rune::{AppHandle, TextEdit, Tx};

use crate::agent::AgentBackgroundEvent;
use crate::agent_state::AgentUiState;
use crate::media::{BackgroundEvent, MediaClient};
use crate::workspace::WorkspaceState;

/// Startup inputs resolved before the Rune app is created.
#[derive(Clone, Debug)]
pub struct Startup {
    pub paths: Paths,
    pub app_resources: Option<PathBuf>,
    pub settings: AppSettings,
    pub warning: Option<String>,
}

impl Startup {
    pub fn resolve() -> Self {
        let mut warnings = Vec::new();
        let paths = match Paths::resolve() {
            Ok(paths) => paths,
            Err(error) => {
                warnings.push(format!(
                    "{error}. Using a temporary data folder for this session."
                ));
                Paths::at(env::temp_dir().join("framekit-fallback"))
            }
        };
        let mut startup = Self::from_paths(paths, app_resources_dir());
        if !warnings.is_empty() {
            let extra = warnings.join(" ");
            startup.warning = Some(match startup.warning.take() {
                Some(existing) => format!("{extra} {existing}"),
                None => extra,
            });
        }
        startup
    }

    /// Loads settings for an explicit data directory (tests and portable setups).
    pub fn from_paths(paths: Paths, app_resources: Option<PathBuf>) -> Self {
        let loaded = SettingsStore::new(paths.settings_path()).load();
        Self {
            paths,
            app_resources,
            settings: loaded.settings,
            warning: loaded.warning,
        }
    }
}

/// Best-effort discovery of the app bundle resources folder.
pub fn app_resources_dir() -> Option<PathBuf> {
    if let Ok(raw) = env::var("FRAMEKIT_APP_RESOURCES")
        && !raw.trim().is_empty()
    {
        return Some(PathBuf::from(raw));
    }
    let exe = env::current_exe().ok()?;
    framekit_core::paths::app_resources_dir_for(&exe)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Error,
}

#[derive(Clone, Debug)]
pub struct ToastState {
    pub id: u64,
    pub kind: ToastKind,
    pub title: String,
    pub detail: Option<String>,
    pub expires_at: f64,
}

pub const TOAST_SECONDS: f64 = 4.0;

#[derive(Clone, Debug, PartialEq)]
pub enum ActiveDialog {
    None,
    NewProject,
    RenameProject(String),
    ConfirmDeleteProject(String),
    ConfirmDeleteBroken(PathBuf),
    ConfirmCloseTab(String),
    AddReference,
    UseTemplate(String),
    ConfirmRemoveKokoro,
    Voiceover,
    MusicLibrary,
    ConfirmRemoveAudio(String),
    ConfirmDeleteClip(String),
    Licenses,
    Diagnostics,
}

pub struct NewProjectForm {
    pub name: TextEdit,
    pub aspect: Aspect,
    pub fps: u32,
    pub duration: TextEdit,
    pub error: Option<String>,
}

impl NewProjectForm {
    pub fn fresh() -> Self {
        Self {
            name: TextEdit::new("Untitled video"),
            aspect: Aspect::Landscape,
            fps: 30,
            duration: TextEdit::new("10"),
            error: None,
        }
    }
}

pub struct RenameForm {
    pub project_id: String,
    pub name: TextEdit,
    pub error: Option<String>,
}

impl RenameForm {
    pub fn empty() -> Self {
        Self {
            project_id: String::new(),
            name: TextEdit::new(""),
            error: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OnboardingState {
    pub step: u8,
}

impl OnboardingState {
    pub fn new() -> Self {
        Self { step: 0 }
    }
}

impl Default for OnboardingState {
    fn default() -> Self {
        Self::new()
    }
}

pub const ONBOARDING_STEPS: u8 = 3;

pub struct ComponentInstallUi {
    pub component: String,
    pub progress: Option<InstallProgress>,
    pub cancelling: bool,
}

pub struct AppState {
    pub paths: Paths,
    pub app_resources: Option<PathBuf>,
    pub settings_store: SettingsStore,
    pub settings: AppSettings,
    pub projects_dir: PathBuf,
    pub export_dir: PathBuf,
    pub export_dir_error: Option<String>,
    pub store: ProjectStore,
    pub projects: Vec<ProjectSummary>,
    pub broken: Vec<BrokenProject>,
    pub screen: Screen,
    pub tabs: Vec<crate::tabs::ProjectTab>,
    pub active_tab_id: Option<String>,
    pub selected: Option<ProjectSummary>,
    pub onboarding: Option<OnboardingState>,
    pub dialog: ActiveDialog,
    pub new_project: NewProjectForm,
    pub rename: RenameForm,
    pub setup: SetupStatus,
    pub toasts: Vec<ToastState>,
    pub next_toast_id: u64,
    pub clock: f64,
    pub app_handle: Option<AppHandle<AppState>>,
    pub rail_drag_start: Option<f32>,
    pub hovered: Option<String>,
    pub project_menu: Option<String>,
    pub startup_projects_error: Option<String>,
    pub components: ComponentManager,
    pub chromium_status: ComponentStatus,
    pub ffmpeg_status: ComponentStatus,
    pub kokoro_status: ComponentStatus,
    pub component_install: Option<ComponentInstallUi>,
    pub component_cancel: Option<Arc<AtomicBool>>,
    pub component_audit_in_flight: bool,
    pub component_audit_dirty: bool,
    pub component_verify_in_flight: Option<String>,
    pub startup_audit_attempted: bool,
    pub diagnostics_text: Option<String>,
    pub diagnostics_loading: bool,
    pub diagnostics_dirty: bool,
    pub engine_setup_queue: VecDeque<String>,
    pub bg_tx: Sender<BackgroundEvent>,
    pub bg_rx: Receiver<BackgroundEvent>,
    pub media: Option<MediaClient>,
    pub queue: RenderQueue,
    pub workspace: Option<WorkspaceState>,
    pub timeline_resize_start: Option<f32>,
    pub agent_bg_tx: Sender<AgentBackgroundEvent>,
    pub agent_bg_rx: Receiver<AgentBackgroundEvent>,
    pub tts_bg_tx: Sender<crate::tts::TtsBackgroundEvent>,
    pub tts_bg_rx: Receiver<crate::tts::TtsBackgroundEvent>,
    pub tts: crate::tts_state::TtsUi,
    pub audio: crate::audio_state::AudioUi,
    pub timeline: crate::timeline_state::TimelineUi,
    pub agent_ui: AgentUiState,
    pub templates: crate::templates_state::TemplatesUi,
    pub live_cache: Option<rune::ImageCache>,
    pub update: crate::release_state::UpdateUi,
    pub licenses: Option<framekit_core::licenses::LicenseNotices>,
    pub licenses_error: Option<String>,
}

impl AppState {
    pub fn bootstrap(startup: Startup) -> Self {
        let Startup {
            paths,
            app_resources,
            mut settings,
            warning,
        } = startup;
        let settings_store = SettingsStore::new(paths.settings_path());
        let mut warnings = Vec::new();
        if let Some(warning) = warning {
            warnings.push(warning);
        }

        let default_export =
            default_export_dir().unwrap_or_else(|_| paths.data_dir().join("exports"));
        let export_dir = if let Some(custom) = settings.export_dir.clone() {
            match validate_export_dir(&custom, paths.data_dir(), app_resources.as_deref()) {
                Ok(valid) => {
                    settings.export_dir = Some(valid.clone());
                    valid
                }
                Err(error) => {
                    warnings.push(format!(
                        "Saved export folder could not be used ({error}). Using the default export folder."
                    ));
                    settings.export_dir = None;
                    default_export
                }
            }
        } else {
            default_export
        };

        let projects_dir = paths.private_projects_dir();
        let store = ProjectStore::new(paths.data_dir().to_path_buf(), &projects_dir);
        if let Err(_error) = store.ensure_dirs() {
            warnings.push("Could not prepare the private project library.".into());
        }

        // One-time move of projects and project trash from legacy user-visible folders.
        let legacy_custom = settings_store.legacy_projects_dir();
        let mut legacy_dirs = vec![paths.legacy_default_projects_dir()];
        if let Some(custom) = legacy_custom.clone()
            && custom != legacy_dirs[0]
        {
            legacy_dirs.push(custom);
        }
        let library_migration = store.migrate_legacy_library(&legacy_dirs);
        warnings.extend(library_migration.warnings.iter().cloned());
        if library_migration.warnings.is_empty()
            && legacy_custom.is_some()
            && let Err(_error) = settings_store.save(&settings)
        {
            warnings.push("Could not save settings after moving projects.".into());
        }
        let manifest = ComponentsManifest::bundled().unwrap_or(ComponentsManifest {
            schema_version: 1,
            allowed_hosts: Vec::new(),
            components: Vec::new(),
        });
        let components = ComponentManager::new(manifest, paths.runtime_dir().join("components"));
        let chromium_status = components.status(CHROMIUM_COMPONENT);
        let ffmpeg_status = components.status(FFMPEG_COMPONENT);
        let kokoro_status = components.status(KOKORO_COMPONENT);
        let (bg_tx, bg_rx) = mpsc::channel();
        let (agent_bg_tx, agent_bg_rx) = mpsc::channel();
        let (tts_bg_tx, tts_bg_rx) = mpsc::channel();
        let templates =
            crate::templates_state::TemplatesUi::from_resources(app_resources.as_deref());
        let mut tts = crate::tts_state::TtsUi::from_resources(app_resources.as_deref());
        tts.selected_voice = settings.default_voice.clone();
        tts.speed = settings.tts_speed;
        let audio = crate::audio_state::AudioUi::from_resources(app_resources.as_deref());
        let timeline = crate::timeline_state::TimelineUi::default();
        let mut state = Self {
            paths,
            app_resources,
            settings_store,
            settings,
            projects_dir,
            export_dir,
            export_dir_error: None,
            store,
            projects: Vec::new(),
            broken: Vec::new(),
            screen: Screen::Home,
            tabs: Vec::new(),
            active_tab_id: None,
            selected: None,
            onboarding: None,
            dialog: ActiveDialog::None,
            new_project: NewProjectForm::fresh(),
            rename: RenameForm::empty(),
            setup: SetupStatus::phase1_stub(),
            toasts: Vec::new(),
            next_toast_id: 1,
            clock: 0.0,
            app_handle: None,
            rail_drag_start: None,
            hovered: None,
            project_menu: None,
            startup_projects_error: None,
            components,
            chromium_status,
            ffmpeg_status,
            kokoro_status,
            component_install: None,
            component_cancel: None,
            component_audit_in_flight: false,
            component_audit_dirty: false,
            component_verify_in_flight: None,
            startup_audit_attempted: false,
            diagnostics_text: None,
            diagnostics_loading: false,
            diagnostics_dirty: false,
            engine_setup_queue: VecDeque::new(),
            bg_tx,
            bg_rx,
            media: None,
            queue: RenderQueue::new(),
            workspace: None,
            timeline_resize_start: None,
            agent_bg_tx,
            agent_bg_rx,
            tts_bg_tx,
            tts_bg_rx,
            tts,
            audio,
            timeline,
            agent_ui: AgentUiState::default(),
            templates,
            live_cache: None,
            update: crate::release_state::UpdateUi::default(),
            licenses: None,
            licenses_error: None,
        };
        state.reload_licenses();
        state.sync_tts_status();
        state.refresh_setup();

        if library_migration.moved_projects > 0 {
            state.push_toast(
                ToastKind::Info,
                "Projects moved",
                Some("Existing projects are now in Framekit's private library.".into()),
            );
        }

        // Move legacy in-project exports to the user's export folder before showing projects.
        let mut migrated_exports = 0usize;
        if let Ok(entries) = state.store.list() {
            for entry in entries {
                if let ProjectListEntry::Ok(summary) = entry {
                    let outcome = migrate_project_exports(&summary.dir, &state.export_dir);
                    migrated_exports += outcome.moved;
                    for warning in outcome.warnings {
                        warnings.push(format!("{}: {warning}", summary.meta.name));
                    }
                }
            }
        }
        if migrated_exports > 0 {
            state.push_toast(
                ToastKind::Info,
                "Exports moved",
                Some(format!(
                    "Moved {} existing export{} to {}.",
                    migrated_exports,
                    if migrated_exports == 1 { "" } else { "s" },
                    display_user_path(&state.export_dir)
                )),
            );
        }

        state.reload_projects();
        if let Some(saved_warning) = state.startup_projects_error.take() {
            warnings.push(saved_warning);
        }

        // Restore open project tabs and the last screen / active tab.
        state.restore_tabs_from_settings();
        let last_screen = state.settings.last_screen;
        if last_screen == Screen::Project {
            let candidate = state
                .active_tab_id
                .clone()
                .or_else(|| state.settings.last_project_id.clone())
                .filter(|id| state.find_project(id).is_some())
                .or_else(|| state.tabs.first().map(|tab| tab.id.clone()));
            match candidate.and_then(|id| {
                let summary = state.find_project(&id).cloned()?;
                Some((id, summary))
            }) {
                Some((id, summary)) => {
                    if !state.tabs.iter().any(|tab| tab.id == id) {
                        state.tabs.push(crate::tabs::ProjectTab {
                            id: id.clone(),
                            name: summary.meta.name.clone(),
                            state: None,
                        });
                    }
                    state.active_tab_id = Some(id.clone());
                    state.settings.active_tab_id = Some(id.clone());
                    state.settings.last_project_id = Some(id);
                    state.selected = Some(summary);
                    state.screen = Screen::Project;
                }
                None => {
                    if state.settings.last_project_id.is_some() {
                        warnings.push("The last opened project is no longer available.".into());
                    }
                    state.screen = Screen::Home;
                    state.active_tab_id = None;
                    state.settings.active_tab_id = None;
                    state.settings.last_screen = Screen::Home;
                    state.settings.last_project_id = None;
                }
            }
        } else {
            state.screen = last_screen;
            state.active_tab_id = None;
            state.settings.active_tab_id = None;
        }
        state.sync_tab_settings();

        if !state.settings.onboarding_complete {
            state.onboarding = Some(OnboardingState::new());
        }

        for warning in warnings {
            state.push_toast(ToastKind::Error, "Framekit", Some(warning));
        }
        if state.screen == Screen::Templates {
            state.open_templates_screen();
        }
        if state.screen == Screen::Project && state.selected.is_some() {
            crate::workspace::enter_workspace_public(&mut state);
        }
        state
    }

    /// Drains project watcher events for the active tab and every background tab.
    /// Background file changes update that tab's timeline/preview state in place.
    pub fn poll_project_watchers(&mut self) -> bool {
        let mut changed = false;
        let mut watch_batches: Vec<(
            Option<String>,
            Vec<framekit_core::watcher::ProjectWatchEvent>,
        )> = Vec::new();
        if let Some(watcher) = self.workspace.as_ref().and_then(|ws| ws.watcher.as_ref()) {
            let mut events = Vec::new();
            while let Some(event) = watcher.try_recv() {
                events.push(event);
            }
            if !events.is_empty() {
                watch_batches.push((None, events));
            }
        }
        for tab in &self.tabs {
            if let Some(watcher) = tab
                .state
                .as_ref()
                .and_then(|state| state.workspace.as_ref())
                .and_then(|ws| ws.watcher.as_ref())
            {
                let mut events = Vec::new();
                while let Some(event) = watcher.try_recv() {
                    events.push(event);
                }
                if !events.is_empty() {
                    watch_batches.push((Some(tab.id.clone()), events));
                }
            }
        }
        for (tab_id, events) in watch_batches {
            if let Some(tab_id) = tab_id {
                for event in events {
                    let handled = self.with_tab_context(&tab_id, move |state| match event {
                        framekit_core::watcher::ProjectWatchEvent::Changed(paths) => {
                            state.handle_project_changed_paths(paths);
                        }
                        framekit_core::watcher::ProjectWatchEvent::Error(error) => {
                            state.push_toast(ToastKind::Error, "Project watcher", Some(error));
                        }
                    });
                    if handled.is_some() {
                        changed = true;
                    }
                }
            } else {
                for event in events {
                    match event {
                        framekit_core::watcher::ProjectWatchEvent::Changed(paths) => {
                            self.handle_project_changed_paths(paths);
                            changed = true;
                        }
                        framekit_core::watcher::ProjectWatchEvent::Error(error) => {
                            self.push_toast(ToastKind::Error, "Project watcher", Some(error));
                            changed = true;
                        }
                    }
                }
            }
        }
        changed
    }

    pub fn find_project(&self, id: &str) -> Option<&ProjectSummary> {
        self.projects.iter().find(|summary| summary.id() == id)
    }

    pub fn display_theme(&self, system_dark: bool) -> bool {
        crate::theme::effective_dark(self.settings.theme, system_dark)
    }

    pub fn push_toast(
        &mut self,
        kind: ToastKind,
        title: impl Into<String>,
        detail: Option<String>,
    ) {
        let id = self.next_toast_id;
        self.next_toast_id += 1;
        self.toasts.push(ToastState {
            id,
            kind,
            title: title.into(),
            detail,
            expires_at: self.clock + TOAST_SECONDS,
        });
        // Keep the stack bounded.
        if self.toasts.len() > 4 {
            let overflow = self.toasts.len() - 4;
            self.toasts.drain(0..overflow);
        }
    }

    pub fn dismiss_toast(&mut self, id: u64) {
        self.toasts.retain(|toast| toast.id != id);
    }

    /// Creates a canonical project summary for headless scenes without touching disk.
    fn demo_summary(
        &self,
        id: &str,
        name: &str,
        aspect: Aspect,
        fps: u32,
        duration: f64,
        updated_at: &str,
    ) -> ProjectSummary {
        let mut meta = ProjectMeta::new(id.into(), name.into(), aspect, fps, duration)
            .expect("valid demo project");
        meta.slug = framekit_core::project::slugify(name);
        meta.created_at = "2026-12-18T10:00:00Z".into();
        meta.updated_at = updated_at.into();
        meta.last_opened_at = Some(updated_at.into());
        let dir = self.projects_dir.join(&meta.id);
        ProjectSummary::new(meta, dir)
    }

    pub fn demo_projects(&self) -> Vec<ProjectSummary> {
        vec![
            self.demo_summary(
                "11111111-1111-4111-8111-111111111111",
                "Summer Launch Film",
                Aspect::Landscape,
                30,
                15.0,
                "2026-12-23T10:42:00Z",
            ),
            self.demo_summary(
                "22222222-2222-4222-8222-222222222222",
                "Product Teaser — Vertical",
                Aspect::Portrait,
                24,
                8.5,
                "2026-12-22T16:15:00Z",
            ),
            self.demo_summary(
                "33333333-3333-4333-8333-333333333333",
                "Studio Reel 01",
                Aspect::Square,
                30,
                12.0,
                "2026-12-20T09:30:00Z",
            ),
        ]
    }

    /// Seeds the app state with demo projects for headless snapshots (never writes to disk).
    pub fn seed_demo_projects(&mut self) {
        self.projects = self.demo_projects();
        self.broken.clear();
        self.settings.onboarding_complete = true;
        self.onboarding = None;
        self.dialog = ActiveDialog::None;
        self.toasts.clear();
        self.tabs.clear();
        self.active_tab_id = None;
        self.settings.open_tabs.clear();
        self.settings.active_tab_id = None;
    }

    pub fn seed_demo_project_selected(&mut self) {
        self.seed_demo_projects();
        self.selected = self.projects.first().cloned();
        self.screen = Screen::Project;
        self.settings.last_screen = Screen::Project;
        self.settings.last_project_id = self.projects.first().map(|p| p.meta.id.clone());
        if let Some(summary) = self.selected.clone() {
            let id = summary.id().to_string();
            self.tabs.push(crate::tabs::ProjectTab {
                id: id.clone(),
                name: summary.meta.name.clone(),
                state: None,
            });
            self.active_tab_id = Some(id);
            self.sync_tab_settings();
        }
        self.rename = RenameForm {
            project_id: self
                .selected
                .as_ref()
                .map(|p| p.meta.id.clone())
                .unwrap_or_default(),
            name: TextEdit::new(
                self.selected
                    .as_ref()
                    .map(|p| p.meta.name.as_str())
                    .unwrap_or(""),
            ),
            error: None,
        };
    }
}

/// Drops toasts whose deadline has been reached at `t`.
pub fn expire_toasts(state: &mut AppState, t: f64) -> bool {
    let before = state.toasts.len();
    state.toasts.retain(|toast| toast.expires_at > t);
    state.toasts.len() != before
}

/// Poll callback: virtual clock, toasts, background events, project watcher, player clock.
pub fn poll(state: &mut AppState, t: f64, tx: &mut Tx) -> bool {
    state.clock = t;
    let mut changed = expire_toasts(state, t);

    // Background workers (media-host, component installs).
    loop {
        match state.bg_rx.try_recv() {
            Ok(event) => {
                if state.handle_background_event(event) {
                    changed = true;
                }
            }
            Err(mpsc::TryRecvError::Empty) => break,
            Err(mpsc::TryRecvError::Disconnected) => break,
        }
    }

    // Agent host background events and lazy harness discovery for agent-aware screens.
    loop {
        match state.agent_bg_rx.try_recv() {
            Ok(event) => {
                if state.handle_agent_background_event(event) {
                    changed = true;
                }
            }
            Err(mpsc::TryRecvError::Empty) => break,
            Err(mpsc::TryRecvError::Disconnected) => break,
        }
    }
    // TTS host events (preview/synthesis/status) and audio playback clocks.
    loop {
        match state.tts_bg_rx.try_recv() {
            Ok(event) => {
                if state.handle_tts_background_event(event) {
                    changed = true;
                }
            }
            Err(mpsc::TryRecvError::Empty) => break,
            Err(mpsc::TryRecvError::Disconnected) => break,
        }
    }
    if state.poll_tts() {
        changed = true;
    }
    if state.poll_audio() {
        changed = true;
    }
    if state.poll_update() {
        changed = true;
    }
    if state.clock > 0.5 && state.settings.check_for_updates && !state.update.auto_attempted {
        state.maybe_auto_update_check();
        changed = true;
    }
    if state.clock > 0.2
        && !state.startup_audit_attempted
        && matches!(state.screen, Screen::Home | Screen::Settings)
    {
        state.startup_audit_attempted = true;
        state.request_component_audit();
        state.request_diagnostics_report();
        changed = true;
    }
    let agent_screen = state.screen == Screen::Agents
        || state.screen == Screen::Home
        || state.onboarding.as_ref().is_some_and(|flow| flow.step == 1)
        || (state.screen == Screen::Project && state.agent_ui.dock.is_some());
    if agent_screen && !state.agent_ui.scan_attempted && !state.agent_ui.scanning {
        state.agent_scan();
        changed = true;
    }

    if state.poll_project_watchers() {
        changed = true;
    }

    if let Some(ws) = &mut state.workspace
        && ws.poll_player()
    {
        changed = true;
    }
    let clock = state.clock;
    if state.poll_live(clock) {
        changed = true;
    }
    if state.poll_templates() {
        changed = true;
    }

    // Wake while playback, rendering, installs, thumbnails, waveforms or file watching need it.
    enum PollPace {
        Idle,
        Fast,
        Slow,
    }
    let background_agent_active = state.tabs.iter().any(|tab| {
        tab.state
            .as_ref()
            .and_then(|state| state.dock.as_ref())
            .is_some_and(|dock| {
                dock.running
                    || dock.loading
                    || dock.stopping
                    || dock.responding_permission.is_some()
            })
    });
    let background_workspace_busy = state.tabs.iter().any(|tab| {
        tab.state
            .as_ref()
            .and_then(|state| state.workspace.as_ref())
            .is_some_and(|ws| {
                ws.rendering
                    || ws.export.running
                    || ws.active_preview.is_some()
                    || ws.active_export.is_some()
                    || ws.live_busy()
            })
    });
    let background_watchers = state.tabs.iter().any(|tab| {
        tab.state
            .as_ref()
            .and_then(|state| state.workspace.as_ref())
            .is_some_and(|ws| ws.watcher.is_some())
    });
    let agent_fast = state.agent_ui.scanning
        || state.agent_ui.catalog_loading
        || state.agent_ui.dock.as_ref().is_some_and(|dock| {
            dock.running || dock.loading || dock.stopping || dock.responding_permission.is_some()
        })
        || background_agent_active;
    let agent_slow = state.agent_ui.pending_requests > 0
        || state.agent_ui.cards.iter().any(|card| card.sign_in_active)
        || (state.agent_ui.catalog_loading && state.agent_ui.catalog_harness.is_some())
        || background_agent_active;
    let template_preview = state.screen == Screen::Templates && state.templates.preview_active();
    let tts_fast = state.tts_busy() || state.tts.preview_loading;
    let audio_fast = state
        .audio
        .preview
        .as_ref()
        .is_some_and(|preview| preview.playing);
    let background_busy = state.component_audit_in_flight
        || state.diagnostics_loading
        || state.component_verify_in_flight.is_some()
        || background_workspace_busy
        || background_watchers;
    let pace = if template_preview || tts_fast || audio_fast || background_agent_active {
        PollPace::Fast
    } else if let Some(ws) = &state.workspace {
        if ws.playing
            || ws.pending_restore.is_some()
            || ws.rendering
            || ws.export.running
            || ws.strip_incomplete()
            || ws.live_busy()
            || agent_fast
        {
            PollPace::Fast
        } else if background_busy
            || ws.watcher.is_some()
            || ws.waveform_requested.len() > ws.waveforms.len()
            || agent_slow
        {
            PollPace::Slow
        } else {
            PollPace::Idle
        }
    } else if state.component_install.is_some() || agent_fast {
        PollPace::Fast
    } else if background_busy || agent_slow {
        PollPace::Slow
    } else {
        PollPace::Idle
    };
    match pace {
        PollPace::Fast => tx.wake_at(t + 1.0 / 30.0),
        PollPace::Slow => tx.wake_at(t + 0.1),
        PollPace::Idle => {}
    }
    if let Some(next) = state
        .toasts
        .iter()
        .map(|toast| toast.expires_at)
        .fold(None, |acc: Option<f64>, due| {
            Some(acc.map_or(due, |current| current.min(due)))
        })
    {
        tx.wake_at(next.max(t));
    }
    changed
}

// ---------------------------------------------------------------------------
// Headless scenes
// ---------------------------------------------------------------------------

pub type Scene = (&'static str, fn(&mut AppState));

pub fn scenes() -> &'static [Scene] {
    &[
        ("home-empty", scene_home_empty),
        ("home-projects", scene_home_projects),
        ("project", scene_project),
        ("templates", |s| s.template_scene_fixture("gallery")),
        ("templates-detail", |s| s.template_scene_fixture("detail")),
        ("templates-social", |s| s.template_scene_fixture("social")),
        ("templates-filter", |s| s.template_scene_fixture("filter")),
        ("templates-list-detail", |s| {
            s.template_scene_fixture("list-detail")
        }),
        ("templates-form", |s| s.template_scene_fixture("form")),
        ("templates-form-errors", |s| {
            s.template_scene_fixture("form-errors")
        }),
        ("templates-form-media", |s| {
            s.template_scene_fixture("form-media")
        }),
        ("templates-form-large", |s| {
            s.template_scene_fixture("form-large")
        }),
        ("templates-empty", |s| s.template_scene_fixture("empty")),
        ("templates-error", |s| s.template_scene_fixture("error")),
        ("voices", |s| s.voice_scene_fixture("installed")),
        ("voices-missing", |s| s.voice_scene_fixture("missing")),
        ("voices-installing", |s| s.voice_scene_fixture("installing")),
        ("voices-repair", |s| s.voice_scene_fixture("repair")),
        ("voices-preview", |s| s.voice_scene_fixture("preview")),
        ("voices-generating", |s| s.voice_scene_fixture("generating")),
        ("voices-result", |s| s.voice_scene_fixture("result")),
        ("voices-error", |s| s.voice_scene_fixture("error")),
        ("voices-remove-confirm", |s| {
            s.voice_scene_fixture("remove-confirm")
        }),
        ("voiceover-dialog", |s| {
            s.voice_scene_fixture("voiceover-dialog")
        }),
        ("voiceover-result", |s| {
            s.voice_scene_fixture("voiceover-result")
        }),
        ("voiceover-unavailable", |s| {
            s.voice_scene_fixture("voiceover-unavailable")
        }),
        ("home-setup-voice", |s| s.voice_scene_fixture("home-setup")),
        ("music-library", |s| s.music_scene_fixture("library")),
        ("music-library-empty", |s| s.music_scene_fixture("empty")),
        ("music-library-no-engine", |s| {
            s.music_scene_fixture("no-engine")
        }),
        ("music-import-error", |s| {
            s.music_scene_fixture("import-error")
        }),
        ("music-remove-confirm", |s| {
            s.music_scene_fixture("remove-confirm")
        }),
        ("timeline-music", |s| s.music_scene_fixture("timeline")),
        ("timeline-music-muted", |s| s.music_scene_fixture("muted")),
        ("timeline-music-trimmed", |s| {
            s.music_scene_fixture("trimmed")
        }),
        ("timeline-voice-inspector", |s| {
            s.music_scene_fixture("voice-inspector")
        }),
        ("live-stage", |s| crate::workspace::scene_live(s, "stage")),
        ("live-info", |s| crate::workspace::scene_live(s, "info")),
        ("live-loading", |s| {
            crate::workspace::scene_live(s, "loading")
        }),
        ("live-fallback", |s| {
            crate::workspace::scene_live(s, "fallback")
        }),
        ("live-docked", |s| {
            crate::workspace::scene_live(s, "stage");
            crate::agent_state::attach_demo_dock(s, "empty");
        }),
        ("timeline-clip-selected", |s| {
            crate::workspace::scene_workspace(s, crate::workspace::WorkspaceScene::Preview);
            if let Some(ws) = &mut s.workspace {
                ws.selected_clip = Some("intro".into());
            }
        }),
        ("timeline-edit-error", |s| {
            crate::workspace::scene_workspace(s, crate::workspace::WorkspaceScene::Preview);
            if let Some(ws) = &mut s.workspace {
                ws.selected_clip = Some("intro".into());
            }
            s.timeline.edit_error =
                Some("clips 'intro' and 'overlay' would overlap on track 1".into());
        }),
        ("timeline-drag", |s| {
            crate::workspace::scene_workspace(s, crate::workspace::WorkspaceScene::Preview);
            if let Some(ws) = &mut s.workspace {
                ws.selected_clip = Some("intro".into());
            }
            s.timeline.drag = Some(crate::timeline_state::ClipDrag {
                clip_id: "intro".into(),
                kind: crate::timeline_state::ClipDragKind::Move,
                origin_sha: String::new(),
                origin_html: String::new(),
                origin_start: 0.0,
                origin_duration: 1.25,
                origin_source_in: 0.0,
                origin_track: 0,
                origin_track_position: 0,
                media_kind: false,
                media_duration: None,
                draft_start: 0.25,
                draft_duration: 1.25,
                draft_source_in: 0.0,
                draft_track: 0,
                valid: true,
                error: None,
                detached: Vec::new(),
                snap_time: Some(0.25),
                moved: true,
            });
        }),
        ("timeline-delete-confirm", |s| {
            crate::workspace::scene_workspace(s, crate::workspace::WorkspaceScene::Preview);
            if let Some(ws) = &mut s.workspace {
                ws.selected_clip = Some("intro".into());
            }
            s.dialog = ActiveDialog::ConfirmDeleteClip("intro".into());
        }),
        ("timeline-music-docked", |s| {
            s.music_scene_fixture("timeline");
            crate::agent_state::attach_demo_dock(s, "empty");
        }),
        ("timeline-selection-chip", |s| {
            crate::workspace::scene_workspace(s, crate::workspace::WorkspaceScene::Preview);
            crate::agent_state::attach_demo_dock(s, "empty");
            if let Some(ws) = &mut s.workspace {
                ws.selected_clip = Some("intro".into());
            }
        }),
        ("timeline-timecode-selected", |s| {
            crate::workspace::scene_workspace(s, crate::workspace::WorkspaceScene::Preview);
            crate::agent_state::attach_demo_dock(s, "empty");
            s.timeline.selection_timecode = true;
        }),
        ("tabs-many", |s| {
            crate::workspace::scene_workspace(s, crate::workspace::WorkspaceScene::Preview);
            crate::agent_state::attach_demo_dock(s, "empty");
            let names = [
                "Launch Film — Final Cut",
                "Product Teaser — Vertical",
                "Studio Reel 01",
                "Client Review — Cut B",
                "Holiday Promo Short",
                "Founder Story (Draft)",
                "Music Video Loop",
                "Feature Walkthrough",
                "Year in Review",
            ];
            for (index, name) in names.iter().enumerate() {
                s.tabs.push(crate::tabs::ProjectTab {
                    id: format!("demo-tab-{index}"),
                    name: (*name).into(),
                    state: None,
                });
            }
        }),
        ("confirm-close-tab", |s| {
            crate::workspace::scene_workspace(s, crate::workspace::WorkspaceScene::Preview);
            crate::agent_state::attach_demo_dock(s, "empty");
            if let Some(id) = s.active_tab_id.clone() {
                s.dialog = ActiveDialog::ConfirmCloseTab(id);
            }
        }),
        ("tabs-home", |s| {
            s.seed_demo_projects();
            s.screen = Screen::Home;
            s.settings.last_screen = Screen::Home;
            s.settings.last_project_id = None;
            s.selected = None;
            for summary in s.projects.clone() {
                s.tabs.push(crate::tabs::ProjectTab {
                    id: summary.meta.id.clone(),
                    name: summary.meta.name.clone(),
                    state: None,
                });
            }
            s.sync_tab_settings();
        }),
        ("skills", scene_skills),
        ("agents", |s| crate::agent_state::scene_agents(s, "mix")),
        ("agents-signing-in", |s| {
            crate::agent_state::scene_agents(s, "signing-in")
        }),
        ("agents-diagnostics", |s| {
            crate::agent_state::scene_agents(s, "diagnostics")
        }),
        ("agents-error", |s| {
            crate::agent_state::scene_agents(s, "error")
        }),
        ("dock-empty", |s| {
            crate::workspace::scene_workspace(s, crate::workspace::WorkspaceScene::Preview);
            crate::agent_state::attach_demo_dock(s, "empty");
        }),
        ("dock-chat", |s| {
            crate::workspace::scene_workspace(s, crate::workspace::WorkspaceScene::Preview);
            crate::agent_state::attach_demo_dock(s, "chat");
        }),
        ("dock-mode-plan", |s| {
            crate::workspace::scene_workspace(s, crate::workspace::WorkspaceScene::Preview);
            crate::agent_state::attach_demo_dock(s, "empty");
        }),
        ("dock-mode-build", |s| {
            crate::workspace::scene_workspace(s, crate::workspace::WorkspaceScene::Preview);
            crate::agent_state::attach_demo_dock(s, "empty");
            if let Some(dock) = &mut s.agent_ui.dock {
                dock.open_code_mode = "build".into();
            }
        }),
        ("dock-mode-running", |s| {
            crate::workspace::scene_workspace(s, crate::workspace::WorkspaceScene::Preview);
            crate::agent_state::attach_demo_dock(s, "streaming");
        }),
        ("dock-mode-narrow", |s| {
            crate::workspace::scene_workspace(s, crate::workspace::WorkspaceScene::Preview);
            crate::agent_state::attach_demo_dock(s, "empty");
            s.settings.agent_dock_width = 300.0;
        }),
        ("dock-restored", |s| {
            crate::workspace::scene_workspace(s, crate::workspace::WorkspaceScene::Preview);
            crate::agent_state::attach_demo_dock(s, "chat");
            if let Some(dock) = &mut s.agent_ui.dock {
                dock.restored = true;
                dock.session_id = Some("sess_restored".into());
            }
        }),
        ("dock-restored-narrow", |s| {
            crate::workspace::scene_workspace(s, crate::workspace::WorkspaceScene::Preview);
            crate::agent_state::attach_demo_dock(s, "chat");
            if let Some(dock) = &mut s.agent_ui.dock {
                dock.restored = true;
                dock.session_id = Some("sess_restored".into());
            }
            s.settings.agent_dock_width = 300.0;
        }),
        ("dock-long-model", |s| {
            crate::workspace::scene_workspace(s, crate::workspace::WorkspaceScene::Preview);
            crate::agent_state::attach_demo_dock(s, "empty");
            if let Some(dock) = &mut s.agent_ui.dock
                && let Some(option) = dock.config_options.iter_mut().find(|option| {
                    option.category.as_deref() == Some("model") || option.id == "model"
                })
            {
                let current = option.current_string();
                for choice in &mut option.options {
                    if choice.value == current {
                        choice.name = "OpenCode Go / DeepSeek V4.1 Flash 1214".into();
                    }
                }
            }
            s.settings.agent_dock_width = 300.0;
        }),
        ("dock-streaming", |s| {
            crate::workspace::scene_workspace(s, crate::workspace::WorkspaceScene::Preview);
            crate::agent_state::attach_demo_dock(s, "streaming");
        }),
        ("dock-permission", |s| {
            crate::workspace::scene_workspace(s, crate::workspace::WorkspaceScene::Preview);
            crate::agent_state::attach_demo_dock(s, "permission");
        }),
        ("dock-model-picker", |s| {
            crate::workspace::scene_workspace(s, crate::workspace::WorkspaceScene::Preview);
            crate::agent_state::attach_demo_dock(s, "model-picker");
        }),
        ("dock-signed-out", |s| {
            crate::workspace::scene_workspace(s, crate::workspace::WorkspaceScene::Preview);
            crate::agent_state::attach_demo_dock(s, "signed-out");
        }),
        ("dock-missing", |s| {
            crate::workspace::scene_workspace(s, crate::workspace::WorkspaceScene::Preview);
            crate::agent_state::attach_demo_dock(s, "missing");
        }),
        ("dock-project-updated", |s| {
            crate::workspace::scene_workspace(s, crate::workspace::WorkspaceScene::Preview);
            crate::agent_state::attach_demo_dock(s, "chat");
            if let Some(ws) = &mut s.workspace {
                ws.changed_files = vec!["index.html".into(), "compositions/intro.html".into()];
            }
        }),
        ("issues-dialog", |s| {
            crate::workspace::scene_workspace(s, crate::workspace::WorkspaceScene::Preview);
            crate::agent_state::attach_demo_dock(s, "chat");
            if let Some(ws) = &mut s.workspace {
                ws.issues.status = crate::workspace::IssueStatus::Ready;
                ws.issues.findings = vec![
                    crate::workspace::IssueFinding {
                        code: "missing_timeline_registry".into(),
                        severity: "error".into(),
                        message: "Missing `window.__timelines` registration.".into(),
                        fix_hint: Some(
                            "Register each composition timeline on `window.__timelines[compositionId]`."
                                .into(),
                        ),
                        file: Some("index.html".into()),
                        line: Some(24),
                        column: None,
                        snippet: None,
                    },
                    crate::workspace::IssueFinding {
                        code: "studio_missing_editable_id".into(),
                        severity: "warning".into(),
                        message: "A timed element has no id, so Studio cannot use a stable edit target.".into(),
                        fix_hint: Some("Add a stable, human-readable id such as id=\"hero-title\".".into()),
                        file: Some("compositions/intro.html".into()),
                        line: Some(11),
                        column: Some(7),
                        snippet: Some("<section class=\"clip\" data-track-index=\"1\">".into()),
                    },
                ];
                ws.issues.check.running = false;
                ws.issues.check.ok = Some(false);
                ws.issues.check.summary = Some("1 errors · 1 warnings".into());
                ws.issues_dialog_open = true;
            }
        }),
        ("issues-unavailable", |s| {
            crate::workspace::scene_workspace(s, crate::workspace::WorkspaceScene::Preview);
            crate::agent_state::attach_demo_dock(s, "chat");
            if let Some(ws) = &mut s.workspace {
                ws.issues.status = crate::workspace::IssueStatus::Unavailable;
                ws.issues.error = Some("Install the video engine to check the project.".into());
                ws.issues_dialog_open = true;
            }
        }),
        ("dock-outdated", |s| {
            crate::workspace::scene_workspace(s, crate::workspace::WorkspaceScene::Preview);
            crate::agent_state::attach_demo_dock(s, "outdated");
        }),
        ("dock-error", |s| {
            crate::workspace::scene_workspace(s, crate::workspace::WorkspaceScene::Preview);
            crate::agent_state::attach_demo_dock(s, "error");
        }),
        ("dock-error-long", |s| {
            crate::workspace::scene_workspace(s, crate::workspace::WorkspaceScene::Preview);
            crate::agent_state::attach_demo_dock(s, "empty");
            if let Some(dock) = &mut s.agent_ui.dock {
                dock.error = Some("Could not open file picker: permission denied while reading /Users/ankur/Library/Application Support/Framekit/references/a-very-long-folder-name/example.mov".into());
            }
        }),
        ("dock-error-long-narrow", |s| {
            crate::workspace::scene_workspace(s, crate::workspace::WorkspaceScene::Preview);
            crate::agent_state::attach_demo_dock(s, "empty");
            s.settings.agent_dock_width = 300.0;
            if let Some(dock) = &mut s.agent_ui.dock {
                dock.error = Some("Could not open file picker: permission denied while reading /Users/ankur/Library/Application Support/Framekit/references/a-very-long-folder-name/example.mov".into());
            }
        }),
        ("dock-crash", |s| {
            crate::workspace::scene_workspace(s, crate::workspace::WorkspaceScene::Preview);
            crate::agent_state::attach_demo_dock(s, "crash");
        }),
        ("settings", scene_settings),
        ("settings-update", |s| {
            scene_settings(s);
            crate::release_state::install_fake_update(s, "0.2.0", true);
        }),
        ("settings-update-current", |s| {
            scene_settings(s);
            crate::release_state::install_fake_update(s, framekit_core::APP_VERSION, false);
        }),
        ("settings-update-error", |s| {
            scene_settings(s);
            s.update.error =
                Some("Could not reach the release server (offline or blocked).".into());
        }),
        ("settings-repair", |s| {
            scene_settings(s);
            s.chromium_status = ComponentStatus::RepairNeeded {
                reason: "Checksum mismatch in chrome-headless-shell".into(),
            };
            s.refresh_setup();
            s.cache_diagnostics_now();
        }),
        ("home-repair", |s| {
            scene_settings(s);
            s.screen = Screen::Home;
            s.settings.last_screen = Screen::Home;
            s.chromium_status = ComponentStatus::RepairNeeded {
                reason: "Checksum mismatch in chrome-headless-shell".into(),
            };
            s.refresh_setup();
        }),
        ("licenses-dialog", |s| {
            scene_settings(s);
            s.reload_licenses();
            s.dialog = ActiveDialog::Licenses;
        }),
        ("diagnostics-dialog", |s| {
            scene_settings(s);
            s.seed_demo_projects();
            s.chromium_status = crate::workspace::fake_installed(
                CHROMIUM_COMPONENT,
                "/Applications/Framekit/runtime/components/chromium/158.0.8127.107",
            );
            s.ffmpeg_status = crate::workspace::fake_installed(
                FFMPEG_COMPONENT,
                "/Applications/Framekit/runtime/components/ffmpeg/6.1.1",
            );
            s.refresh_setup();
            s.cache_diagnostics_now();
            s.dialog = ActiveDialog::Diagnostics;
        }),
        ("onboarding", scene_onboarding),
        ("onboarding-step2", |s| scene_onboarding_step(s, 1)),
        ("onboarding-agent", |s| {
            scene_onboarding_step(s, 1);
            crate::agent_state::scene_onboarding_agent(s);
        }),
        ("onboarding-step3", |s| scene_onboarding_step(s, 2)),
        ("new-project", scene_new_project),
        ("rename", scene_rename),
        ("confirm-delete", scene_confirm_delete),
        ("toast", scene_toast),
        ("home-broken", scene_home_broken),
        ("workspace-no-engine", |s| {
            crate::workspace::scene_workspace(s, crate::workspace::WorkspaceScene::NoEngine)
        }),
        ("workspace-no-preview", |s| {
            crate::workspace::scene_workspace(s, crate::workspace::WorkspaceScene::NoPreview)
        }),
        ("workspace-preview", |s| {
            crate::workspace::scene_workspace(s, crate::workspace::WorkspaceScene::Preview)
        }),
        ("workspace-playing", |s| {
            crate::workspace::scene_workspace(s, crate::workspace::WorkspaceScene::Playing)
        }),
        ("workspace-rendering", |s| {
            crate::workspace::scene_workspace(s, crate::workspace::WorkspaceScene::Rendering)
        }),
        ("workspace-stale", |s| {
            crate::workspace::scene_workspace(s, crate::workspace::WorkspaceScene::Stale)
        }),
        ("workspace-error", |s| {
            crate::workspace::scene_workspace(s, crate::workspace::WorkspaceScene::Error)
        }),
        ("workspace-installing", |s| {
            crate::workspace::scene_workspace(s, crate::workspace::WorkspaceScene::Installing)
        }),
        ("export-dialog", |s| {
            crate::workspace::scene_workspace(s, crate::workspace::WorkspaceScene::ExportDialog)
        }),
        ("export-progress", |s| {
            crate::workspace::scene_workspace(s, crate::workspace::WorkspaceScene::ExportProgress)
        }),
        ("settings-agents", |s| {
            scene_settings(s);
            crate::agent_state::scene_settings_agents(s);
        }),
        ("settings-components", |s| {
            crate::workspace::scene_workspace(
                s,
                crate::workspace::WorkspaceScene::SettingsComponents,
            )
        }),
        ("settings-components-installed", |s| {
            crate::workspace::scene_workspace(
                s,
                crate::workspace::WorkspaceScene::SettingsComponentsInstalled,
            )
        }),
        ("onboarding-engine", |s| {
            crate::workspace::scene_workspace(s, crate::workspace::WorkspaceScene::OnboardingEngine)
        }),
    ]
}

fn scene_home_empty(state: &mut AppState) {
    state.settings.onboarding_complete = true;
    state.onboarding = None;
    state.dialog = ActiveDialog::None;
    state.projects.clear();
    state.broken.clear();
    state.selected = None;
    state.screen = Screen::Home;
    state.settings.last_screen = Screen::Home;
    state.settings.last_project_id = None;
    state.toasts.clear();
}

fn scene_home_projects(state: &mut AppState) {
    state.seed_demo_projects();
    state.screen = Screen::Home;
    state.settings.last_screen = Screen::Home;
    state.settings.last_project_id = None;
    state.selected = None;
}

fn scene_project(state: &mut AppState) {
    state.seed_demo_project_selected();
    state.onboarding = None;
    state.dialog = ActiveDialog::None;
    crate::workspace::scene_workspace(state, crate::workspace::WorkspaceScene::Preview);
}

fn scene_skills(state: &mut AppState) {
    state.seed_demo_projects();
    state.screen = Screen::Skills;
    state.settings.last_screen = Screen::Skills;
    state.selected = None;
    state.dialog = ActiveDialog::None;
}

fn scene_settings(state: &mut AppState) {
    state.seed_demo_projects();
    state.screen = Screen::Settings;
    state.settings.last_screen = Screen::Settings;
    state.settings.last_project_id = None;
    state.selected = None;
    state.dialog = ActiveDialog::None;
    state.cache_diagnostics_now();
}

fn scene_onboarding(state: &mut AppState) {
    state.seed_demo_projects();
    state.settings.onboarding_complete = false;
    state.onboarding = Some(OnboardingState::new());
    state.screen = Screen::Home;
    state.dialog = ActiveDialog::None;
}

fn scene_onboarding_step(state: &mut AppState, step: u8) {
    scene_onboarding(state);
    state.onboarding = Some(OnboardingState { step });
}

fn scene_new_project(state: &mut AppState) {
    scene_home_empty(state);
    state.new_project = NewProjectForm::fresh();
    state.dialog = ActiveDialog::NewProject;
}

fn scene_rename(state: &mut AppState) {
    state.seed_demo_project_selected();
    let id = state
        .selected
        .as_ref()
        .map(|p| p.meta.id.clone())
        .unwrap_or_default();
    let name = state
        .selected
        .as_ref()
        .map(|p| p.meta.name.clone())
        .unwrap_or_default();
    state.rename = RenameForm {
        project_id: id,
        name: TextEdit::new(name),
        error: None,
    };
    state.dialog = ActiveDialog::RenameProject(
        state
            .selected
            .as_ref()
            .map(|p| p.meta.id.clone())
            .unwrap_or_default(),
    );
}

fn scene_confirm_delete(state: &mut AppState) {
    state.seed_demo_project_selected();
    let id = state
        .selected
        .as_ref()
        .map(|p| p.meta.id.clone())
        .unwrap_or_default();
    state.dialog = ActiveDialog::ConfirmDeleteProject(id);
}

fn scene_home_broken(state: &mut AppState) {
    state.seed_demo_projects();
    state.screen = Screen::Home;
    state.settings.last_screen = Screen::Home;
    state.selected = None;
    state.broken = vec![BrokenProject {
        dir: state.projects_dir.join("old-broken-12345678"),
        folder_name: "old-broken-12345678".into(),
        reason: "missing .framekit/project.json".into(),
    }];
}

fn scene_toast(state: &mut AppState) {
    state.seed_demo_projects();
    state.screen = Screen::Home;
    state.settings.last_screen = Screen::Home;
    state.selected = None;
    state.push_toast(
        ToastKind::Success,
        "Project created",
        Some("Summer Launch Film is ready.".into()),
    );
}

/// Helper used by tests to make a clean state in a temp data dir.
#[cfg(test)]
pub fn test_state(data_dir: &std::path::Path) -> AppState {
    let paths = Paths::at(data_dir);
    let startup = Startup {
        paths: paths.clone(),
        app_resources: None,
        settings: AppSettings::default(),
        warning: None,
    };
    let mut state = AppState::bootstrap(startup);
    state.settings.onboarding_complete = true;
    state.onboarding = None;
    state.reload_projects();
    state
}
