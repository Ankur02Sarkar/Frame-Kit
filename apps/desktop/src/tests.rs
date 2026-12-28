//! Phase 1 app tests: layout bounds, navigation, dialogs, persistence and accessibility.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use framekit_core::paths::Paths;
use framekit_core::project::Aspect;
use framekit_core::settings::{AppSettings, Screen, SettingsStore, ThemePreference};
use rune::{Env, Key, KeyEvent, Mods, Runtime, TextEdit};

use crate::media::BackgroundEvent;
use crate::state::{self, ActiveDialog, AppState, Startup};
use crate::views;

#[cfg(test)]
use framekit_core::components::{CHROMIUM_COMPONENT, ComponentStatus};

struct TempRoot(PathBuf);

impl TempRoot {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "framekit-app-{label}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&root).expect("temp root");
        Self(root)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn runtime(state: AppState, size: (f32, f32), dark: bool) -> Runtime<AppState> {
    let mut rt = Runtime::new(state, views::view, size, Env::new(dark, 1.0));
    rt.on_key = Some(views::workspace::handle_key);
    rt.frame(0.0);
    rt.settle_all();
    rt.frame(0.0);
    rt
}

fn scene_state(root: &Path, scene: &str) -> AppState {
    let mut state = state::test_state(root);
    let (_, apply) = state::scenes()
        .iter()
        .find(|(name, _)| *name == scene)
        .unwrap_or_else(|| panic!("unknown scene {scene}"));
    apply(&mut state);
    state
}

fn rect(rt: &Runtime<AppState>, key: &str) -> [f32; 4] {
    rt.presented(key)
        .map(|(rect, _)| rect)
        .unwrap_or_else(|| panic!("missing layout rect for {key}"))
}

fn has_key(rt: &Runtime<AppState>, key: &str) -> bool {
    rt.elements()
        .into_iter()
        .any(|element| !element.exiting && element.key.as_deref() == Some(key))
}

fn text_of(rt: &Runtime<AppState>, key: &str) -> String {
    rt.elements()
        .into_iter()
        .filter(|element| !element.exiting)
        .find(|element| element.key.as_deref() == Some(key))
        .and_then(|element| {
            element
                .text
                .clone()
                .or_else(|| element.label.clone())
                .or_else(|| element.accessible_name.clone())
        })
        .unwrap_or_default()
}

fn assert_horizontally_inside(rt: &Runtime<AppState>, key: &str, width: f32) {
    let [x, _, w, _] = rect(rt, key);
    assert!(
        x >= -0.5 && x + w <= width + 0.5,
        "{key} overflows horizontally: x={x} w={w} viewport={width}"
    );
}

fn assert_vertically_inside(rt: &Runtime<AppState>, key: &str, height: f32) {
    let [_, y, _, h] = rect(rt, key);
    assert!(
        y >= -0.5 && y + h <= height + 0.5,
        "{key} overflows vertically: y={y} h={h} viewport={height}"
    );
}

#[test]
fn t1_ui_home_and_core_screens_fit_supported_windows() {
    for size in [(1440.0, 900.0), (1120.0, 720.0)] {
        for scene in [
            "home-empty",
            "home-projects",
            "project",
            "templates",
            "voices",
            "skills",
            "agents",
            "settings",
            "onboarding",
            "onboarding-step2",
            "onboarding-step3",
            "new-project",
            "rename",
            "confirm-delete",
            "toast",
        ] {
            let root = TempRoot::new(&format!("fit-{scene}-{}", size.0 as u32));
            let state = scene_state(root.path(), scene);
            let mut rt = runtime(state, size, true);
            if let Some(([x, y, w, h], _)) = rt.presented("root") {
                assert_eq!(
                    [w, h],
                    [size.0, size.1],
                    "root should fill window for {scene}"
                );
                assert_eq!(
                    [x, y],
                    [0.0, 0.0],
                    "root should start at origin for {scene}"
                );
            } else {
                panic!("root missing for {scene}");
            }
            for key in [
                "root",
                "titlebar",
                "rail-frame",
                "content-host",
                "page-scroll",
                "page-heading",
            ] {
                if rt.find(key).is_some() {
                    assert_horizontally_inside(&rt, key, size.0);
                }
            }
            for key in [
                "setup-strip",
                "empty-state",
                "project-workspace-placeholder",
            ] {
                if rt.find(key).is_some() {
                    assert_horizontally_inside(&rt, key, size.0);
                }
            }
            for element in rt.elements() {
                if let Some(key) = element.key.as_deref()
                    && (key.starts_with("project-card-")
                        || key.starts_with("project-open-")
                        || key.starts_with("project-title-"))
                {
                    assert_horizontally_inside(&rt, key, size.0);
                }
            }
            for key in [
                "home-new-project",
                "setup-run",
                "empty-create",
                "new-project-cancel",
                "new-project-create",
                "rename-cancel",
                "rename-save",
                "confirm-delete-cancel",
                "confirm-delete-confirm",
                "onboarding-skip",
                "onboarding-next",
                "onboarding-finish",
                "settings-copy-diagnostics",
            ] {
                if rt.find(key).is_some() {
                    assert_horizontally_inside(&rt, key, size.0);
                }
            }
            for key in [
                "onboarding-next",
                "new-project-create",
                "new-project-cancel",
            ] {
                if rt.find(key).is_some() {
                    assert_vertically_inside(&rt, key, size.1);
                }
            }
            // Deterministic frame time keeps layout checks repeatable.
            rt.frame(0.0);
        }
    }
}

#[test]
fn t1_ui_home_snapshots_cover_required_screens_and_rail_states() {
    let root = TempRoot::new("home-structure");
    let state = scene_state(root.path(), "home-projects");
    let mut rt = runtime(state, (1440.0, 900.0), true);
    for key in [
        "root",
        "titlebar",
        "brand-mark",
        "brand-title",
        "rail",
        "rail-toggle",
        "nav-projects",
        "nav-templates",
        "nav-voices",
        "nav-skills",
        "nav-agents",
        "nav-settings",
        "rail-divider",
        "page-scroll",
        "page-heading",
        "home-new-project",
        "setup-strip",
        "setup-video-label",
        "setup-agent-label",
        "setup-voice-label",
        "projects-count",
        "project-card-11111111-1111-4111-8111-111111111111",
        "project-open-11111111-1111-4111-8111-111111111111",
    ] {
        assert!(rt.find(key).is_some(), "missing home element {key}");
    }
    assert_eq!(rect(&rt, "titlebar")[3], 44.0);
    assert_eq!(rect(&rt, "rail")[2], 208.0);

    // Collapsed rail animates to 64 px wide and hides labels.
    rt.click("rail-toggle");
    for _ in 0..120 {
        rt.frame(0.016);
    }
    assert!(!rt.state.settings.rail_expanded);
    assert_eq!(rect(&rt, "rail")[2], 64.0);
    assert!(rt.find("nav-projects-label").is_none());

    // Light theme uses the same keyed structure.
    let light_root = TempRoot::new("home-light");
    let state = scene_state(light_root.path(), "home-projects");
    let light = runtime(state, (1440.0, 900.0), false);
    assert!(light.find("home-new-project").is_some());
    assert!(
        light
            .find("project-card-11111111-1111-4111-8111-111111111111")
            .is_some()
    );
}

#[test]
fn t1_ui_nav_script_clicks_through_every_rail_destination() {
    let root = TempRoot::new("nav");
    let state = state::test_state(root.path());
    let mut rt = runtime(state, (1440.0, 900.0), true);
    assert_eq!(rt.state.screen, Screen::Home);

    for (key, screen, expected_key) in [
        ("nav-templates", Screen::Templates, "templates-layout"),
        ("nav-voices", Screen::Voices, "voices-hero-title"),
        ("nav-skills", Screen::Skills, "skills-coming-soon"),
        ("nav-agents", Screen::Agents, "agents-auth-note"),
        ("nav-settings", Screen::Settings, "settings-diagnostics"),
        ("nav-projects", Screen::Home, "home-new-project"),
    ] {
        rt.click(key);
        rt.frame(0.016);
        rt.frame(0.016);
        assert_eq!(rt.state.screen, screen, "clicking {key}");
        assert!(
            rt.find(expected_key).is_some(),
            "{expected_key} missing after {key}"
        );
    }

    // Collapse / expand the rail from its toggle.
    rt.click("rail-toggle");
    rt.frame(0.016);
    rt.frame(0.016);
    assert!(!rt.state.settings.rail_expanded);
    assert!(rt.find("nav-settings-label").is_none());
    rt.click("rail-toggle");
    rt.frame(0.016);
    rt.frame(0.016);
    assert!(rt.state.settings.rail_expanded);
    assert!(rt.find("nav-settings-label").is_some());

    // Theme segmented control in Settings updates state and persists to disk.
    rt.click("nav-settings");
    rt.frame(0.016);
    rt.frame(0.016);
    rt.click("theme-dark");
    rt.frame(0.016);
    rt.frame(0.016);
    assert_eq!(rt.state.settings.theme, ThemePreference::Dark);
    let saved = SettingsStore::new(root.path().join("settings.json")).load();
    assert_eq!(saved.settings.theme, ThemePreference::Dark);
    rt.click("theme-light");
    rt.frame(0.016);
    rt.frame(0.016);
    assert_eq!(rt.state.settings.theme, ThemePreference::Light);
}

#[test]
fn t1_dialog_validation_creates_project_and_escape_closes() {
    let root = TempRoot::new("dialog");
    let state = state::test_state(root.path());
    let mut rt = runtime(state, (1440.0, 900.0), true);

    rt.click("home-new-project");
    rt.frame(0.016);
    rt.frame(0.016);
    assert!(matches!(rt.state.dialog, ActiveDialog::NewProject));
    assert!(rt.find("new-project-dialog-dialog").is_some());

    rt.state.new_project.name = TextEdit::new("   ");
    rt.click("new-project-create");
    rt.frame(0.016);
    rt.frame(0.016);
    assert!(matches!(rt.state.dialog, ActiveDialog::NewProject));
    assert!(rt.state.new_project.error.is_some());
    assert!(rt.find("new-project-error").is_some());

    rt.state.new_project.name = TextEdit::new("Launch / Cut 🎬");
    rt.state.new_project.duration = TextEdit::new("999");
    rt.click("new-project-create");
    rt.frame(0.016);
    rt.frame(0.016);
    assert!(matches!(rt.state.dialog, ActiveDialog::NewProject));
    assert!(rt.state.new_project.error.is_some());

    rt.state.new_project.duration = TextEdit::new("7.5");
    rt.click("new-fps-24");
    rt.frame(0.016);
    rt.click("new-aspect-9:16");
    rt.frame(0.016);
    rt.frame(0.016);
    assert_eq!(rt.state.new_project.fps, 24);
    assert_eq!(rt.state.new_project.aspect, Aspect::Portrait);

    rt.click("new-project-create");
    rt.frame(0.016);
    rt.frame(0.016);
    assert!(matches!(rt.state.dialog, ActiveDialog::None));
    assert_eq!(rt.state.screen, Screen::Project);
    assert_eq!(rt.state.projects.len(), 1);
    let project = rt.state.projects[0].clone();
    assert_eq!(project.meta.name, "Launch / Cut 🎬");
    assert_eq!(project.meta.fps, 24);
    assert_eq!(project.meta.aspect, Aspect::Portrait);
    assert_eq!(project.meta.duration, 7.5);
    assert!(project.dir.join("index.html").is_file());
    assert!(project.dir.join("design.md").is_file());
    assert!(project.dir.join("AGENTS.md").is_file());
    assert!(project.dir.join(".framekit/project.json").is_file());
    assert_eq!(
        rt.state.settings.last_project_id.as_deref(),
        Some(project.id())
    );

    // Rename dialog opens and Escape dismisses it.
    rt.click("project-rename");
    rt.frame(0.016);
    rt.frame(0.016);
    assert!(matches!(rt.state.dialog, ActiveDialog::RenameProject(_)));
    rt.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    rt.frame(0.016);
    rt.frame(0.016);
    assert!(matches!(rt.state.dialog, ActiveDialog::None));
}

#[test]
fn t1_enter_submits_new_project_dialog() {
    let root = TempRoot::new("dialog-enter");
    let state = state::test_state(root.path());
    let mut rt = runtime(state, (1440.0, 900.0), true);
    rt.click("home-new-project");
    rt.frame(0.016);
    rt.frame(0.016);
    assert!(matches!(rt.state.dialog, ActiveDialog::NewProject));
    rt.state.new_project.name = TextEdit::new("Enter Film");
    rt.state.new_project.duration = TextEdit::new("5");
    rt.key(KeyEvent {
        key: Key::Enter,
        mods: Mods::default(),
    });
    rt.frame(0.016);
    rt.frame(0.016);
    assert!(
        matches!(rt.state.dialog, ActiveDialog::None),
        "Enter should submit the New video dialog"
    );
    assert_eq!(rt.state.projects.len(), 1);
    assert_eq!(rt.state.projects[0].meta.name, "Enter Film");
}

#[test]
fn t1_empty_state_cta_opens_new_project() {
    let root = TempRoot::new("empty-cta");
    let state = scene_state(root.path(), "home-empty");
    let mut rt = runtime(state, (1440.0, 900.0), true);
    assert!(rt.find("empty-state").is_some());
    assert!(rt.find("empty-title").is_some());
    rt.click("empty-create");
    rt.frame(0.016);
    rt.frame(0.016);
    assert!(matches!(rt.state.dialog, ActiveDialog::NewProject));
    assert!(rt.find("new-project-dialog-dialog").is_some());
}

#[test]
fn t1_broken_entries_clear_to_trash_via_ui() {
    let root = TempRoot::new("broken");
    let mut state = state::test_state(root.path());
    let broken_dir = state.projects_dir.join("old-broken-12345678");
    fs::create_dir_all(broken_dir.join(".framekit")).expect("broken dir");
    fs::write(broken_dir.join(".framekit/project.json"), "{not-json").expect("broken meta");
    state.reload_projects();
    assert_eq!(state.broken.len(), 1);
    let mut rt = runtime(state, (1440.0, 900.0), true);
    assert!(rt.find("broken-list").is_some());
    assert!(rt.find("broken-old-broken-12345678").is_some());
    assert_eq!(
        text_of(&rt, "broken-title-old-broken-12345678"),
        "Unreadable video"
    );
    assert!(!has_key(&rt, "broken-reveal-old-broken-12345678"));
    rt.click("broken-trash-old-broken-12345678");
    rt.frame(0.016);
    rt.frame(0.016);
    assert!(matches!(
        rt.state.dialog,
        ActiveDialog::ConfirmDeleteBroken(_)
    ));
    rt.click("confirm-broken-confirm");
    rt.frame(0.016);
    rt.frame(0.016);
    assert!(rt.state.broken.is_empty());
    assert!(!broken_dir.exists());
    assert!(
        rt.state
            .store
            .trash_dir()
            .join("old-broken-12345678")
            .is_dir()
    );
    assert!(
        rt.state
            .toasts
            .iter()
            .any(|toast| toast.title == "Moved to trash")
    );
    assert!(rt.find("broken-list").is_none());
}

#[test]
fn t1_sidebar_resize_is_clamped_and_persisted() {
    let root = TempRoot::new("rail-resize");
    let state = state::test_state(root.path());
    let mut rt = runtime(state, (1440.0, 900.0), true);
    let (cx, cy) = rt.find("rail-resize").expect("expanded rail resize handle");
    rt.pointer_down(cx, cy);
    rt.frame(0.016);
    rt.pointer_move(cx + 28.0, cy);
    rt.frame(0.016);
    rt.pointer_up(cx + 28.0, cy);
    rt.frame(0.016);
    rt.frame(0.016);
    assert!(
        (rt.state.settings.rail_width - 236.0).abs() <= 1.0,
        "rail width should follow drag: {}",
        rt.state.settings.rail_width
    );
    let saved = SettingsStore::new(root.path().join("settings.json")).load();
    assert!((saved.settings.rail_width - 236.0).abs() <= 1.0);

    // Dragging far right clamps at the persisted maximum.
    let (cx, cy) = rt.find("rail-resize").expect("resize handle after drag");
    rt.pointer_down(cx, cy);
    rt.pointer_move(cx + 500.0, cy);
    rt.pointer_up(cx + 500.0, cy);
    rt.frame(0.016);
    rt.frame(0.016);
    assert_eq!(
        rt.state.settings.rail_width,
        framekit_core::tokens::layout::RAIL_WIDTH_MAX
    );
}

#[test]
fn t1_onboarding_persists_finish_and_skip() {
    // Finish path.
    let root = TempRoot::new("onboarding-finish");
    let startup = Startup {
        paths: Paths::at(root.path()),
        app_resources: None,
        settings: AppSettings::default(),
        warning: None,
    };
    let state = AppState::bootstrap(startup);
    assert!(state.onboarding.is_some());
    let mut rt = runtime(state, (1440.0, 900.0), true);
    assert_eq!(rt.state.onboarding.map(|o| o.step), Some(0));
    rt.click("onboarding-next");
    rt.frame(0.016);
    rt.frame(0.016);
    assert_eq!(rt.state.onboarding.map(|o| o.step), Some(1));
    rt.click("onboarding-next");
    rt.frame(0.016);
    rt.frame(0.016);
    assert_eq!(rt.state.onboarding.map(|o| o.step), Some(2));
    rt.click("onboarding-finish");
    rt.frame(0.016);
    rt.frame(0.016);
    assert!(rt.state.onboarding.is_none());
    assert!(rt.state.settings.onboarding_complete);
    let loaded = SettingsStore::new(root.path().join("settings.json")).load();
    assert!(loaded.settings.onboarding_complete);

    // Skip path persists as complete too.
    let skip_root = TempRoot::new("onboarding-skip");
    let state = AppState::bootstrap(Startup {
        paths: Paths::at(skip_root.path()),
        app_resources: None,
        settings: AppSettings::default(),
        warning: None,
    });
    let mut rt = runtime(state, (1440.0, 900.0), true);
    rt.click("onboarding-skip");
    rt.frame(0.016);
    rt.frame(0.016);
    assert!(rt.state.onboarding.is_none());
    assert!(rt.state.settings.onboarding_complete);
    let loaded = SettingsStore::new(skip_root.path().join("settings.json")).load();
    assert!(loaded.settings.onboarding_complete);
}

#[test]
fn t1_project_storage_privacy_surfaces_are_hidden() {
    let root = TempRoot::new("privacy-surfaces");

    // Home project menu has no reveal action.
    let state = scene_state(root.path(), "home-projects");
    let mut rt = runtime(state, (1440.0, 900.0), true);
    rt.click("project-more-11111111-1111-4111-8111-111111111111");
    rt.frame(0.016);
    rt.frame(0.016);
    assert!(has_key(&rt, "project-action-rename"));
    assert!(!has_key(&rt, "project-action-reveal"));
    assert!(!rendered_text_contains(&rt, "Reveal in Finder"));

    // Workspace toolbar has no reveal project folder control.
    let state = scene_state(root.path(), "workspace-preview");
    let rt = runtime(state, (1440.0, 900.0), true);
    assert!(!has_key(&rt, "project-reveal"));
    assert!(!rendered_text_contains(&rt, "Reveal project folder"));

    // Onboarding finish does not print the project library path.
    let state = scene_state(root.path(), "onboarding-step3");
    let rt = runtime(state, (1440.0, 900.0), true);
    assert!(has_key(&rt, "onboarding-finish-body"));
    assert!(!has_key(&rt, "onboarding-projects-path"));
    assert!(!rendered_text_contains(&rt, ".library/projects"));

    // Delete confirmation does not print the trash path.
    let state = scene_state(root.path(), "confirm-delete");
    let rt = runtime(state, (1440.0, 900.0), true);
    assert!(has_key(&rt, "confirm-delete-body"));
    assert!(!rendered_text_contains(&rt, ".library/trash"));
    assert!(!rendered_text_contains(&rt, "project folder moves"));
}

#[test]
fn t2_legacy_library_migrates_on_bootstrap_and_clears_projects_folder_setting() {
    let data = TempRoot::new("legacy-library-data");
    let custom_root = TempRoot::new("legacy-library-custom");
    let legacy_dir = custom_root.path().join("videos");
    let legacy_store =
        framekit_core::store::ProjectStore::new(data.path().to_path_buf(), &legacy_dir);
    let legacy_summary = legacy_store
        .create(framekit_core::project::NewProject {
            name: "Legacy Film".into(),
            aspect: Aspect::Landscape,
            fps: 30,
            duration: 5.0,
        })
        .expect("legacy project");
    let legacy_named_dir = legacy_dir.join("legacy-film-12345678");
    fs::rename(&legacy_summary.dir, &legacy_named_dir).expect("rename legacy folder");
    fs::write(
        data.path().join("settings.json"),
        serde_json::json!({
            "schemaVersion": 7,
            "projectsDir": legacy_dir.display().to_string(),
        })
        .to_string(),
    )
    .expect("write v7 settings");

    let state = AppState::bootstrap(Startup::from_paths(Paths::at(data.path()), None));
    let private_projects = data.path().join(".library/projects");
    let migrated_dir = private_projects.join(&legacy_summary.meta.id);
    assert_eq!(state.projects_dir, private_projects);
    assert!(migrated_dir.join("index.html").is_file());
    assert!(!legacy_named_dir.exists());
    assert!(!legacy_dir.exists());
    assert!(state.find_project(&legacy_summary.meta.id).is_some());
    assert!(
        state
            .toasts
            .iter()
            .any(|toast| toast.title == "Projects moved")
    );
    assert!(
        !state
            .toasts
            .iter()
            .any(|toast| toast.kind == state::ToastKind::Error)
    );
    assert!(
        state
            .paths
            .private_library_dir()
            .join("migration-v1.json")
            .is_file()
    );
    let saved = fs::read_to_string(data.path().join("settings.json")).expect("saved settings");
    assert!(!saved.contains("projectsDir"));
    let loaded = SettingsStore::new(data.path().join("settings.json")).load();
    assert_eq!(
        loaded.settings.schema_version,
        framekit_core::settings::SETTINGS_SCHEMA_VERSION
    );

    // A second bootstrap is idempotent: one project, no duplicate migration toast.
    drop(state);
    let state = AppState::bootstrap(Startup::from_paths(Paths::at(data.path()), None));
    assert_eq!(
        state
            .projects
            .iter()
            .filter(|project| project.meta.id == legacy_summary.meta.id)
            .count(),
        1
    );
    assert!(
        !state
            .toasts
            .iter()
            .any(|toast| toast.title == "Projects moved")
    );
}

#[test]
fn t1_settings_privacy_and_diagnostics() {
    let root = TempRoot::new("settings-paths");
    let state = state::test_state(root.path());
    let mut rt = runtime(state, (1440.0, 900.0), true);
    rt.click("nav-settings");
    rt.frame(0.016);
    rt.frame(0.016);

    // The project library is private: no projects-folder control or path is shown.
    assert!(has_key(&rt, "settings-export-dir"));
    assert!(!has_key(&rt, "settings-projects-dir"));
    assert!(!has_key(&rt, "settings-apply-folder"));
    assert_eq!(rt.state.projects_dir, root.path().join(".library/projects"));
    assert!(rt.state.projects_dir.starts_with(root.path()));
    // Path strings visible in the settings tree never include the project library.
    let private_path = rt.state.projects_dir.display().to_string();
    let visible_private = rt.elements().into_iter().any(|element| {
        !element.exiting
            && element
                .text
                .as_deref()
                .is_some_and(|text| text.contains(&private_path))
    });
    assert!(!visible_private, "settings must not show the project path");

    // Copy diagnostics button produces a clipboard request and toast.
    rt.wheel(700.0, 500.0, -1200.0);
    for _ in 0..3 {
        rt.frame(0.016);
    }
    rt.click("settings-copy-diagnostics");
    rt.frame(0.016);
    rt.frame(0.016);
    assert!(
        rt.state
            .toasts
            .iter()
            .any(|toast| toast.title == "Diagnostics copied"),
        "expected diagnostics toast"
    );
    let request = rt.take_copy_request();
    assert!(
        request.is_some(),
        "copy diagnostics should write to clipboard"
    );
    let copied = request.expect("clipboard request");
    assert!(!copied.contains("Data dir:"));
    assert!(!copied.contains("Projects dir:"));
    assert!(!copied.contains(&private_path));
}

#[test]
fn t1_settings_corrupt_file_warns_and_quarantines() {
    let root = TempRoot::new("corrupt");
    fs::create_dir_all(root.path()).expect("root");
    fs::write(root.path().join("settings.json"), "{broken").expect("write corrupt");
    let startup = Startup::from_paths(Paths::at(root.path()), None);
    assert!(startup.warning.is_some());
    assert_eq!(startup.settings, AppSettings::default());
    let state = AppState::bootstrap(startup);
    assert!(state.onboarding.is_some());
    assert!(
        state
            .toasts
            .iter()
            .any(|toast| toast.kind == state::ToastKind::Error),
        "corrupt settings should surface a warning toast"
    );
    assert!(!root.path().join("settings.json").exists());
    let backups = fs::read_dir(root.path())
        .expect("read root")
        .filter_map(|entry| entry.ok())
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("settings.json.corrupt-")
        })
        .count();
    assert_eq!(backups, 1);
}

#[test]
fn t1_project_restore_and_corrupt_notice_flow() {
    let root = TempRoot::new("restore");
    let paths = Paths::at(root.path());
    let mut state = AppState::bootstrap(Startup {
        paths: paths.clone(),
        app_resources: None,
        settings: AppSettings::default(),
        warning: None,
    });
    state.settings.onboarding_complete = true;
    let summary = state
        .store
        .create(framekit_core::project::NewProject {
            name: "Restored Film".into(),
            aspect: Aspect::Landscape,
            fps: 30,
            duration: 10.0,
        })
        .expect("create");
    state.settings.last_screen = Screen::Project;
    state.settings.last_project_id = Some(summary.meta.id.clone());
    state.persist_settings();

    // Fresh bootstrap restores the project screen and selection.
    let loaded = SettingsStore::new(paths.settings_path()).load();
    let restored = AppState::bootstrap(Startup {
        paths: paths.clone(),
        app_resources: None,
        settings: loaded.settings,
        warning: None,
    });
    assert_eq!(restored.screen, Screen::Project);
    assert_eq!(
        restored
            .selected
            .as_ref()
            .map(|project| project.meta.id.clone()),
        Some(summary.meta.id.clone())
    );
    assert!(restored.find_project(&summary.meta.id).is_some());

    // Removing the folder falls back to Home with a notice instead of crashing.
    fs::remove_dir_all(&summary.dir).expect("remove project");
    let loaded = SettingsStore::new(paths.settings_path()).load();
    let fallback = AppState::bootstrap(Startup {
        paths,
        app_resources: None,
        settings: loaded.settings,
        warning: None,
    });
    assert_eq!(fallback.screen, Screen::Home);
    assert!(fallback.selected.is_none());
    assert!(
        !fallback.toasts.is_empty(),
        "expected a visible warning toast"
    );
}

#[test]
fn t1_toasts_auto_dismiss_after_four_seconds() {
    let root = TempRoot::new("toast");
    let mut state = state::test_state(root.path());
    state.push_toast(state::ToastKind::Success, "Saved", Some("All good".into()));
    assert_eq!(state.toasts.len(), 1);
    assert!(!state::expire_toasts(&mut state, 3.9));
    assert_eq!(state.toasts.len(), 1, "toast still visible at 3.9s");
    assert!(state::expire_toasts(&mut state, 4.0));
    assert!(state.toasts.is_empty(), "toast dismissed at 4s");

    // The dismiss button also removes a toast immediately.
    let root2 = TempRoot::new("toast-dismiss");
    let state = scene_state(root2.path(), "toast");
    let mut rt = runtime(state, (1440.0, 900.0), true);
    assert_eq!(rt.state.toasts.len(), 1);
    let id = rt.state.toasts[0].id;
    rt.state.dismiss_toast(id);
    rt.frame(0.016);
    assert!(rt.state.toasts.is_empty());
}

#[test]
fn t1_accessibility_basics_roles_labels_and_focus() {
    let root = TempRoot::new("a11y");
    let state = scene_state(root.path(), "home-projects");
    let mut rt = runtime(state, (1440.0, 900.0), true);

    // Rails are labelled buttons; active Projects is announced as current.
    for key in [
        "nav-projects",
        "nav-templates",
        "nav-voices",
        "nav-skills",
        "nav-agents",
        "nav-settings",
        "rail-toggle",
    ] {
        let info = rt
            .elements()
            .into_iter()
            .find(|element| element.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("missing accessible element {key}"));
        assert!(info.focusable, "{key} should be focusable");
        assert!(
            info.label.as_deref().is_some_and(|label| !label.is_empty()),
            "{key} should expose an accessible label"
        );
    }
    assert!(rt.find_by_role("button", "Projects, current").is_ok());
    assert!(rt.find_by_role("button", "Templates").is_ok());
    assert!(rt.find_by_role("button", "New video").is_ok());

    // New Project dialog labels its controls and buttons.
    rt.click("home-new-project");
    rt.frame(0.016);
    rt.frame(0.016);
    assert!(rt.find_by_role("button", "Create video").is_ok());
    assert!(rt.find_by_role("button", "Cancel").is_ok());
    assert!(rt.find_by_role("textbox", "Video name").is_ok());
}

#[test]
fn t1_settings_scene_renders_all_cards() {
    let root = TempRoot::new("settings-cards");
    let state = scene_state(root.path(), "settings");
    let rt = runtime(state, (1440.0, 900.0), true);
    for key in [
        "settings-appearance",
        "settings-export-dir",
        "settings-onboarding",
        "settings-diagnostics",
        "settings-about",
        "diagnostics-text",
        "settings-run-setup",
    ] {
        assert!(rt.find(key).is_some(), "missing settings element {key}");
    }
}

// ---------------------------------------------------------------------------
// Phase 2 — video pipeline tests
// ---------------------------------------------------------------------------

fn phase2_scenes() -> &'static [&'static str] {
    &[
        "workspace-no-engine",
        "workspace-no-preview",
        "workspace-preview",
        "workspace-playing",
        "workspace-rendering",
        "workspace-stale",
        "workspace-error",
        "workspace-installing",
        "export-dialog",
        "export-progress",
        "settings-components",
        "settings-components-installed",
        "onboarding-engine",
    ]
}

#[test]
fn t2_player_snapshots_fit_supported_windows() {
    for size in [(1440.0, 900.0), (1120.0, 720.0)] {
        for scene in phase2_scenes() {
            let root = TempRoot::new(&format!("p2-fit-{scene}-{}", size.0 as u32));
            let state = scene_state(root.path(), scene);
            let rt = runtime(state, size, true);
            assert_eq!(rect(&rt, "root")[2..], [size.0, size.1]);
            for key in [
                "root",
                "workspace",
                "workspace-topbar",
                "workspace-stage",
                "workspace-transport",
                "workspace-timeline",
                "timeline-toolbar",
            ] {
                if rt.find(key).is_some() {
                    assert_horizontally_inside(&rt, key, size.0);
                }
            }
            for key in [
                "workspace-stage",
                "workspace-transport",
                "workspace-timeline",
            ] {
                if rt.find(key).is_some() {
                    assert_horizontally_inside(&rt, key, size.0);
                    assert_vertically_inside(&rt, key, size.1);
                }
            }
            for key in [
                "workspace-back",
                "workspace-status",
                "workspace-export",
                "workspace-setup-engine",
                "workspace-export",
                "transport-play",
                "transport-prev-frame",
                "transport-next-frame",
                "transport-start",
                "transport-end",
                "transport-mute",
                "transport-volume",
                "transport-loop",
                "transport-fullscreen",
                "transport-speed",
                "transport-fit",
                "timeline-collapse",
                "timeline-zoom-out",
                "timeline-zoom-in",
                "timeline-fit",
                "timeline-follow",
                "timeline-snap",
            ] {
                if rt.find(key).is_some() {
                    assert_horizontally_inside(&rt, key, size.0);
                    assert_vertically_inside(&rt, key, size.1);
                }
            }
        }
    }
}

#[test]
#[cfg_attr(
    target_os = "linux",
    ignore = "headless Linux CI runners have no working media playback backend"
)]
fn t2_player_controls_headless() {
    let root = TempRoot::new("player-controls");
    let state = scene_state(root.path(), "workspace-preview");
    let mut rt = runtime(state, (1440.0, 900.0), true);
    rt.poll = Some(state::poll);
    // Drive a few frames so the player loads and restores its seeded time.
    for step in 0..12 {
        rt.frame(step as f64 * 0.02);
    }
    for step in 0..20 {
        rt.frame(0.24 + step as f64 * 0.02);
    }
    let ws = rt.state.workspace.as_ref().expect("workspace");
    assert!(ws.player.is_some(), "fixture player should load");
    let initial_time = ws.time;
    assert!(
        (initial_time - 0.85).abs() < 0.15,
        "player restored seeded time: {initial_time}"
    );

    // Play/pause through the transport button and state.
    rt.click("transport-play");
    rt.frame(0.7);
    assert!(rt.state.workspace.as_ref().unwrap().playing);
    for step in 0..8 {
        rt.frame(0.75 + step as f64 * 0.05);
    }
    let advanced = rt.state.workspace.as_ref().unwrap().time;
    assert!(
        advanced > initial_time + 0.05,
        "playback advanced: {advanced} > {initial_time}"
    );
    rt.click("transport-play");
    for step in 0..6 {
        rt.frame(1.2 + step as f64 * 0.02);
    }
    let ws = rt.state.workspace.as_ref().unwrap();
    assert!(!ws.playing);
    assert!(!ws.player.as_ref().unwrap().is_playing());

    // Step ±1 frame around the paused position.
    rt.state.seek_exact(1.0);
    assert_eq!(rt.state.workspace.as_ref().unwrap().timecode(), "00:01.00");
    rt.click("transport-next-frame");
    rt.frame(1.3);
    for step in 0..6 {
        rt.frame(1.35 + step as f64 * 0.02);
    }
    let after_next = rt.state.workspace.as_ref().unwrap().time;
    assert!(after_next > 1.0 + 0.01, "stepped forward: {after_next}");
    let stepped_once = after_next;
    rt.click("transport-prev-frame");
    rt.frame(1.5);
    for step in 0..6 {
        rt.frame(1.55 + step as f64 * 0.02);
    }
    let after_prev = rt.state.workspace.as_ref().unwrap().time;
    assert!(
        after_prev < stepped_once - 0.01,
        "stepped back: {after_prev} < {stepped_once}"
    );

    // Jump start/end and timecode.
    rt.click("transport-end");
    rt.frame(1.7);
    assert_eq!(
        rt.state.workspace.as_ref().unwrap().timecode(),
        rt.state.workspace.as_ref().unwrap().duration_timecode()
    );
    rt.click("transport-start");
    rt.frame(1.8);
    assert_eq!(rt.state.workspace.as_ref().unwrap().timecode(), "00:00.00");

    // Speed cycle: 1× → 1.5× → 2× → 0.5× → 1×.
    let player_rate = |state: &AppState| {
        state
            .workspace
            .as_ref()
            .unwrap()
            .player
            .as_ref()
            .unwrap()
            .rate()
    };
    rt.click("transport-speed");
    rt.frame(1.9);
    assert!((rt.state.workspace.as_ref().unwrap().speed - 1.5).abs() < 1e-6);
    assert!((player_rate(&rt.state) - 1.5).abs() < 1e-6);
    rt.click("transport-speed");
    rt.frame(2.0);
    assert!((rt.state.workspace.as_ref().unwrap().speed - 2.0).abs() < 1e-6);
    assert!((player_rate(&rt.state) - 2.0).abs() < 1e-6);
    rt.click("transport-speed");
    rt.frame(2.1);
    rt.click("transport-speed");
    rt.frame(2.2);
    assert_eq!(rt.state.workspace.as_ref().unwrap().speed, 1.0);

    // Mute and volume.
    rt.click("transport-mute");
    rt.frame(2.3);
    assert!(rt.state.workspace.as_ref().unwrap().muted);
    assert!(
        rt.state
            .workspace
            .as_ref()
            .unwrap()
            .player
            .as_ref()
            .unwrap()
            .muted()
    );
    rt.click("transport-mute");
    rt.frame(2.4);
    assert!(!rt.state.workspace.as_ref().unwrap().muted);
    rt.state.set_volume(0.35);
    let ws = rt.state.workspace.as_ref().unwrap();
    assert!((ws.player.as_ref().unwrap().volume() - 0.35).abs() < 1e-4);

    // Loop toggle.
    assert!(!rt.state.workspace.as_ref().unwrap().looping);
    rt.click("transport-loop");
    rt.frame(2.5);
    assert!(rt.state.workspace.as_ref().unwrap().looping);
    assert!(
        rt.state
            .workspace
            .as_ref()
            .unwrap()
            .player
            .as_ref()
            .unwrap()
            .looping()
    );

    // Fit cycle: Fit → Fill → Stretch → Fit.
    rt.click("transport-fit");
    rt.frame(2.6);
    assert_eq!(rt.state.workspace.as_ref().unwrap().fit.label(), "Fill");
    rt.click("transport-fit");
    rt.frame(2.7);
    assert_eq!(rt.state.workspace.as_ref().unwrap().fit.label(), "Stretch");
    rt.click("transport-fit");
    rt.frame(2.8);
    assert_eq!(rt.state.workspace.as_ref().unwrap().fit.label(), "Fit");

    // End behavior without looping: playing near the end pauses at the end.
    rt.click("transport-loop");
    rt.frame(2.9);
    rt.state.seek_exact(1.85);
    rt.state.set_speed(2.0);
    rt.frame(3.0);
    rt.click("transport-play");
    for step in 0..40 {
        rt.frame(3.05 + step as f64 * 0.05);
        if !rt.state.workspace.as_ref().unwrap().playing {
            break;
        }
    }
    let ws = rt.state.workspace.as_ref().unwrap();
    assert!(!ws.playing, "playback ends without looping");
    let t = ws.time;
    assert!(t > 1.8, "ends near the duration: {t}");
}

#[test]
fn t2_keyboard_shortcuts_control_playback() {
    let root = TempRoot::new("workspace-keys");
    let state = scene_state(root.path(), "workspace-preview");
    let mut rt = runtime(state, (1440.0, 900.0), true);
    rt.key(KeyEvent {
        key: Key::Text(" ".into()),
        mods: Mods::default(),
    });
    rt.frame(0.016);
    assert!(rt.state.workspace.as_ref().unwrap().playing);
    rt.key(KeyEvent {
        key: Key::Text("k".into()),
        mods: Mods::default(),
    });
    rt.frame(0.016);
    assert!(!rt.state.workspace.as_ref().unwrap().playing);
    rt.state.seek_exact(0.5);
    rt.key(KeyEvent {
        key: Key::Right,
        mods: Mods::default(),
    });
    rt.frame(0.016);
    assert!(
        rt.state.workspace.as_ref().unwrap().last_seek_kind
            == Some(crate::workspace::SeekKind::Exact)
    );
    rt.key(KeyEvent {
        key: Key::Home,
        mods: Mods::default(),
    });
    rt.frame(0.016);
    assert_eq!(rt.state.workspace.as_ref().unwrap().time, 0.0);
    rt.key(KeyEvent {
        key: Key::Text("m".into()),
        mods: Mods::default(),
    });
    rt.frame(0.016);
    assert!(rt.state.workspace.as_ref().unwrap().muted);
}

#[test]
fn t2_timeline_scrub_sync_and_selection() {
    let root = TempRoot::new("timeline-scrub");
    let state = scene_state(root.path(), "workspace-preview");
    let mut rt = runtime(state, (1440.0, 900.0), true);
    let ws = rt.state.workspace.as_ref().unwrap();
    assert_eq!(ws.timeline.as_ref().unwrap().tracks.len(), 4);
    assert!(ws.strip.is_some());
    let strip = ws.strip.as_ref().unwrap();
    assert!(strip.signature.contains(":16:"));
    assert!(strip.strip.len() >= 8);

    let [rx, ry, rw, rh] = rect(&rt, "timeline-ruler");
    let y = ry + rh * 0.5;
    let x25 = rx + rw * 0.25;
    let x75 = rx + rw * 0.75;
    rt.pointer_down(x25, y);
    rt.frame(0.016);
    let ws = rt.state.workspace.as_ref().unwrap();
    assert_eq!(ws.last_seek_kind, Some(crate::workspace::SeekKind::Fast));
    assert!(ws.scrub_time.is_some());
    assert!(
        (ws.scrub_time.unwrap() - 0.5).abs() < 0.15,
        "scrub target ~0.5s: {:?}",
        ws.scrub_time
    );
    rt.pointer_move(x75, y);
    rt.frame(0.016);
    let ws = rt.state.workspace.as_ref().unwrap();
    assert_eq!(ws.last_seek_kind, Some(crate::workspace::SeekKind::Fast));
    assert!(
        (ws.scrub_time.unwrap() - 1.5).abs() < 0.3,
        "scrub target ~1.5s: {:?}",
        ws.scrub_time
    );
    rt.pointer_up(x75, y);
    rt.frame(0.016);
    let ws = rt.state.workspace.as_ref().unwrap();
    assert_eq!(ws.last_seek_kind, Some(crate::workspace::SeekKind::Exact));
    assert!(ws.scrub_time.is_none());
    assert!(
        (ws.time - 1.5).abs() < 0.3,
        "exact landing near 1.5s: {}",
        ws.time
    );

    // Selecting a clip updates the readout.
    rt.click("timeline-clip-intro");
    rt.frame(0.016);
    assert_eq!(
        rt.state
            .workspace
            .as_ref()
            .unwrap()
            .selected_clip
            .as_deref(),
        Some("intro")
    );
    assert!(rt.find("timeline-readout").is_some());

    // Zoom/fit changes thumbnail window and keeps strip geometry in sync.
    let (wx, wy) = {
        let [x, y, w, h] = rect(&rt, "timeline-zoom-slider");
        (x + w * 0.6, y + h * 0.5)
    };
    rt.pointer_down(wx, wy);
    rt.pointer_up(wx, wy);
    rt.frame(0.016);
    let ws = rt.state.workspace.as_ref().unwrap();
    assert!(ws.zoom > 1.0, "zoom slider changed zoom: {}", ws.zoom);
    let visible = ws.visible_duration();
    assert!((visible - ws.timeline_duration() / ws.zoom as f64).abs() < 1e-6);
    rt.click("timeline-fit");
    rt.frame(0.016);
    let ws = rt.state.workspace.as_ref().unwrap();
    assert_eq!(ws.zoom, 1.0);
    assert_eq!(ws.scroll, 0.0);
}

#[test]
fn t2_missing_engine_ux_offers_setup_and_cancel() {
    let root = TempRoot::new("missing-engine");
    let state = scene_state(root.path(), "workspace-no-engine");
    let rt = runtime(state, (1440.0, 900.0), true);
    assert!(rt.find("engine-missing-card").is_some());
    assert!(rt.find("engine-setup-start").is_some());
    assert!(rt.find("workspace-setup-engine").is_some());
    // Installing scene shows progress and cancel.
    let mut fake_state = scene_state(root.path(), "workspace-no-engine");
    fake_state.component_install = Some(crate::state::ComponentInstallUi {
        component: CHROMIUM_COMPONENT.into(),
        progress: Some(framekit_core::components::InstallProgress {
            component: CHROMIUM_COMPONENT.into(),
            phase: framekit_core::components::InstallPhase::Downloading,
            downloaded_bytes: 10,
            total_bytes: 100,
            percent: 10.0,
            artifact_index: 0,
            artifact_count: 1,
        }),
        cancelling: false,
    });
    fake_state.cancel_component_install();
    assert!(
        fake_state
            .component_install
            .as_ref()
            .is_some_and(|ui| ui.cancelling)
    );
    let root2 = TempRoot::new("installing-engine");
    let state2 = scene_state(root2.path(), "workspace-installing");
    let rt2 = runtime(state2, (1440.0, 900.0), true);
    assert!(rt2.find("engine-installing-card").is_some());
    assert!(rt2.find("engine-installing-cancel").is_some());
}

#[test]
fn t2_export_dialog_flow_and_shortcuts() {
    let root = TempRoot::new("export-dialog");
    let state = scene_state(root.path(), "workspace-preview");
    let mut rt = runtime(state, (1440.0, 900.0), true);
    rt.click("workspace-export");
    rt.frame(0.016);
    rt.frame(0.016);
    assert!(rt.state.workspace.as_ref().unwrap().export.dialog_open);
    assert!(rt.find("export-dialog-dialog").is_some());
    assert!(rt.find("export-start").is_some());
    assert!(rt.find("export-change-folder").is_some());
    assert!(
        text_of(&rt, "export-output-folder").contains("Movies/Framekit"),
        "export dialog should show the destination folder"
    );
    assert!(
        text_of(&rt, "export-output-filename").ends_with("_<timestamp>.mp4"),
        "export dialog should preview the output filename"
    );
    rt.click("export-quality-delivery");
    rt.frame(0.016);
    rt.click("export-fps-24");
    rt.frame(0.016);
    let ws = rt.state.workspace.as_ref().unwrap();
    assert_eq!(
        ws.export.quality,
        framekit_core::exports::ExportQuality::Delivery
    );
    assert_eq!(ws.export.fps, 24);
    rt.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    rt.frame(0.016);
    rt.frame(0.016);
    assert!(!rt.state.workspace.as_ref().unwrap().export.dialog_open);

    let root_progress = TempRoot::new("export-progress");
    let state = scene_state(root_progress.path(), "export-progress");
    let rt = runtime(state, (1440.0, 900.0), true);
    assert!(rt.find("export-progress").is_some());
    assert!(rt.find("export-cancel").is_some());
}

#[test]
fn t2_export_folder_selection_validation_and_missing_folder_error() {
    let root = TempRoot::new("export-select");
    let out_root = TempRoot::new("export-select-out");
    let mut state = state::test_state(root.path());
    assert_eq!(state.settings.export_dir, None);

    let valid = out_root.path().join("exports");
    assert!(state.choose_export_dir(&valid));
    let canonical = fs::canonicalize(&valid).expect("canonical export dir");
    assert_eq!(state.export_dir, canonical);
    assert_eq!(
        state.settings.export_dir.as_deref(),
        Some(canonical.as_path())
    );
    let saved = SettingsStore::new(root.path().join("settings.json")).load();
    assert_eq!(
        saved.settings.export_dir.as_deref(),
        Some(canonical.as_path())
    );

    // Invalid folder inside the app data directory is rejected and keeps the prior choice.
    assert!(!state.choose_export_dir(&root.path().join("bad-export")));
    assert!(state.export_dir_error.is_some());
    assert_eq!(state.export_dir, canonical);

    // The default destination is created on first use.
    let default_dir = out_root.path().join("default-export");
    state.export_dir = default_dir.clone();
    state.settings.export_dir = None;
    state.export_dir_error = None;
    assert!(state.ensure_export_dir_ready().is_ok());
    assert!(default_dir.is_dir());

    // A missing custom destination is reported instead of silently recreated.
    let missing = out_root.path().join("missing-export");
    state.export_dir = missing.clone();
    state.settings.export_dir = Some(missing.clone());
    assert!(state.ensure_export_dir_ready().is_err());
    assert!(!missing.exists());
    assert!(state.export_dir_error.is_some());

    // Exporting with a missing custom destination shows an inline dialog error.
    let mut state = scene_state(root.path(), "workspace-preview");
    state.export_dir = out_root.path().join("missing-dialog");
    state.settings.export_dir = Some(state.export_dir.clone());
    state.open_export_dialog();
    state.start_export();
    let ws = state.workspace.as_ref().expect("workspace");
    assert!(!ws.export.running);
    assert!(ws.export.error.is_none());
    assert!(
        state
            .export_dir_error
            .as_deref()
            .is_some_and(|error| error.contains("missing"))
    );
    let rt = runtime(state, (1440.0, 900.0), true);
    assert!(rt.find("export-folder-error").is_some());
    assert!(!has_key(&rt, "export-success"));
}

#[test]
fn t2_bootstrap_moves_legacy_project_exports_to_export_folder() {
    let data = TempRoot::new("legacy-export-data");
    let out_root = TempRoot::new("legacy-export-out");
    let out = out_root.path().join("exports");
    let mut state = state::test_state(data.path());
    let summary = state
        .store
        .create(framekit_core::project::NewProject {
            name: "Legacy Film".into(),
            aspect: Aspect::Landscape,
            fps: 30,
            duration: 5.0,
        })
        .expect("create project");
    fs::write(summary.dir.join("renders/old.mp4"), b"legacy-video").expect("write legacy export");
    fs::write(
        summary.dir.join(".framekit/renders.json"),
        r#"{"schemaVersion":1,"exports":[{"id":"old","path":"renders/old.mp4","filename":"old.mp4","createdAt":"2026-12-20T10:00:00Z","sizeBytes":12,"durationSeconds":1.0,"width":640,"height":360,"fps":24,"quality":"looks","sha256":"x"}]}"#,
    )
    .expect("write legacy history");
    state.settings.export_dir = Some(out.clone());
    state.persist_settings();
    drop(state);

    let state = AppState::bootstrap(Startup::from_paths(Paths::at(data.path()), None));
    let canonical_out = fs::canonicalize(&out).expect("canonical export dir");
    let migrated = canonical_out.join("old.mp4");
    assert!(migrated.is_file());
    assert!(!summary.dir.join("renders/old.mp4").exists());
    let (history, warning) = framekit_core::exports::load_export_history(&summary.dir);
    assert!(warning.is_none());
    let record = &history.exports[0];
    assert_eq!(record.output_path.as_deref(), Some(migrated.as_path()));
    assert_eq!(record.output_dir.as_deref(), Some(canonical_out.as_path()));
    assert!(record.path.is_empty());
    assert!(
        state
            .toasts
            .iter()
            .any(|toast| toast.title == "Exports moved")
    );
    drop(state);

    let state = AppState::bootstrap(Startup::from_paths(Paths::at(data.path()), None));
    assert!(
        !state
            .toasts
            .iter()
            .any(|toast| toast.title == "Exports moved")
    );
    let entries = fs::read_dir(&canonical_out)
        .expect("read export dir")
        .flatten()
        .count();
    assert_eq!(entries, 1, "migration must not duplicate exports");
}

#[test]
fn t2_workspace_rendering_states_render_expected_content() {
    let root = TempRoot::new("workspace-states");
    for (scene, expected_key) in [
        ("workspace-no-preview", "stage-no-preview-card"),
        ("workspace-preview", "workspace-video"),
        ("workspace-playing", "workspace-video"),
        ("workspace-rendering", "stage-render-progress"),
        ("workspace-stale", "stage-stale-badge"),
        ("workspace-error", "stage-error-card"),
        ("settings-components", "settings-components"),
        ("settings-components-installed", "settings-components"),
        ("onboarding-engine", "onboarding-engine-card"),
    ] {
        let state = scene_state(root.path(), scene);
        let rt = runtime(state, (1440.0, 900.0), true);
        assert!(
            rt.find(expected_key).is_some(),
            "{scene} should render {expected_key}"
        );
    }
}

/// Finds the installed Chrome/FFmpeg binaries for the opt-in real media roundtrip test.
fn find_real_media_tools() -> Option<(PathBuf, PathBuf, PathBuf)> {
    let name = |var: &str| {
        std::env::var(var)
            .ok()
            .map(PathBuf::from)
            .filter(|p| p.is_file())
    };
    let chrome = name("FRAMEKIT_TEST_CHROME").or_else(|| {
        let home = std::env::var("HOME").ok()?;
        [
            format!("{home}/.cache/hyperframes/chrome/chrome-headless-shell/mac-158.0.8127.107/chrome-headless-shell-mac-x64/chrome-headless-shell"),
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome".into(),
        ]
        .into_iter()
        .map(PathBuf::from)
        .find(|p| p.is_file())
    })?;
    let find_bin = |var: &str, fallback: &str| {
        name(var).or_else(|| {
            ["/usr/local/bin", "/opt/homebrew/bin", "/usr/bin"]
                .iter()
                .map(|dir| Path::new(dir).join(fallback))
                .find(|p| p.is_file())
        })
    };
    let ffmpeg = find_bin("FRAMEKIT_TEST_FFMPEG", "ffmpeg")?;
    let ffprobe = find_bin("FRAMEKIT_TEST_FFPROBE", "ffprobe")?;
    Some((chrome, ffmpeg, ffprobe))
}

fn installed_status(
    component: &str,
    version: &str,
    executables: &[(&str, &Path)],
) -> framekit_core::components::ComponentStatus {
    let mut map = std::collections::BTreeMap::new();
    for (name, path) in executables {
        map.insert((*name).to_string(), (*path).to_path_buf());
    }
    framekit_core::components::ComponentStatus::Installed(
        framekit_core::components::InstalledComponent {
            component: component.to_string(),
            version: version.to_string(),
            dir: std::path::PathBuf::from("/tmp/framekit-test-component"),
            executables: map,
            files: std::collections::BTreeMap::new(),
            total_bytes: 1,
        },
    )
}

#[test]
fn t2_desktop_media_roundtrip_preview_and_export() {
    let Some((chrome, ffmpeg, ffprobe)) = find_real_media_tools() else {
        eprintln!("skipping desktop media roundtrip: Chrome/FFmpeg not available");
        return;
    };
    let root = TempRoot::new("media-roundtrip");
    let export_root = TempRoot::new("media-roundtrip-export");
    let mut state = state::test_state(root.path());
    let export_dir = export_root.path().join("exports");
    fs::create_dir_all(&export_dir).expect("export dir");
    assert!(state.choose_export_dir(&export_dir));
    state.settings.auto_preview = false;
    let summary = state
        .store
        .create(framekit_core::project::NewProject {
            name: "Media Roundtrip".into(),
            aspect: Aspect::Landscape,
            fps: 24,
            duration: 2.0,
        })
        .expect("create project");
    // Use the valid 2-second render fixture composition inside the project.
    let fixture_project =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test-fixtures/projects/render");
    fs::copy(
        fixture_project.join("index.html"),
        summary.dir.join("index.html"),
    )
    .expect("copy fixture index.html");

    state.chromium_status = installed_status(
        CHROMIUM_COMPONENT,
        "158.0.8127.107",
        &[("chrome-headless-shell", &chrome)],
    );
    state.ffmpeg_status = installed_status(
        "ffmpeg",
        "6.1.1",
        &[("ffmpeg", &ffmpeg), ("ffprobe", &ffprobe)],
    );
    state.setup = framekit_core::setup::SetupStatus::from_video_engine(true);
    state.reload_projects();
    state.selected = state.find_project(summary.id()).cloned();
    state.screen = Screen::Project;
    state.enter_workspace();
    assert!(state.workspace.is_some());

    // The workspace render can use either real components (path override) or the supplied
    // statuses; request a preview and pump background events.
    state.request_preview_render();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(90);
    loop {
        if std::time::Instant::now() > deadline {
            panic!("preview render timed out");
        }
        if let Ok(event) = state
            .bg_rx
            .recv_timeout(std::time::Duration::from_millis(100))
        {
            state.handle_background_event(event);
        }
        let done = state
            .workspace
            .as_ref()
            .is_some_and(|ws| ws.preview.is_some() && !ws.rendering && ws.active_preview.is_none());
        if done {
            break;
        }
        if let Some(error) = state
            .workspace
            .as_ref()
            .and_then(|ws| ws.preview_error.clone())
        {
            panic!("preview render failed: {error}");
        }
    }
    let ws = state.workspace.as_ref().expect("workspace");
    let preview = ws.preview.as_ref().expect("preview installed");
    assert!(preview.player_path.is_file());
    assert!(preview.canonical_path.is_file());
    assert!(preview.duration_seconds > 1.7 && preview.duration_seconds < 2.4);
    assert!(preview.width > 0 && preview.height > 0);

    // Export to the chosen export folder and verify the history record.
    state.open_export_dialog();
    state.set_export_quality(framekit_core::exports::ExportQuality::Draft);
    state.set_export_fps(24);
    state.start_export();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(90);
    loop {
        if std::time::Instant::now() > deadline {
            panic!("export timed out");
        }
        if let Ok(event) = state
            .bg_rx
            .recv_timeout(std::time::Duration::from_millis(100))
        {
            state.handle_background_event(event);
        }
        let ws = state.workspace.as_ref().expect("workspace");
        if !ws.export.running && ws.export.error.is_none() && !ws.export_history.exports.is_empty()
        {
            break;
        }
        if let Some(error) = state
            .workspace
            .as_ref()
            .and_then(|ws| ws.export.error.clone())
        {
            panic!("export failed: {error}");
        }
    }
    let ws = state.workspace.as_ref().expect("workspace");
    assert_eq!(ws.export_history.exports.len(), 1);
    let record = &ws.export_history.exports[0];
    assert_eq!(record.fps, 24);
    assert_eq!(record.quality, framekit_core::exports::ExportQuality::Draft);
    let canonical_export_dir = fs::canonicalize(&export_dir).expect("canonical export dir");
    assert_eq!(
        record.output_dir.as_deref(),
        Some(canonical_export_dir.as_path())
    );
    let exported = record.resolved_output_path().expect("output path");
    assert!(
        exported.starts_with(&canonical_export_dir),
        "export should be written to the export folder: {}",
        exported.display()
    );
    assert!(
        exported.is_file(),
        "export path exists: {}",
        exported.display()
    );
    assert_eq!(
        fs::metadata(&exported).expect("metadata").len(),
        record.size_bytes
    );
    assert!(record.duration_seconds > 1.7);
    let project_renders = ws.project_dir.join("renders");
    let leftover_mp4 = fs::read_dir(&project_renders)
        .map(|entries| {
            entries
                .flatten()
                .any(|entry| entry.path().extension().and_then(|ext| ext.to_str()) == Some("mp4"))
        })
        .unwrap_or(false);
    assert!(
        !leftover_mp4,
        "exports must not be written inside the project"
    );
    let history_path = ws.project_dir.join(".framekit/renders.json");
    assert!(history_path.is_file());
    let (reloaded, warning) = framekit_core::exports::load_export_history(&ws.project_dir);
    assert!(warning.is_none());
    assert_eq!(reloaded.exports.len(), 1);
    let _ = ffprobe;
}

#[test]
fn t2_settings_components_and_auto_preview_toggle() {
    let root = TempRoot::new("settings-components");
    let state = scene_state(root.path(), "settings-components");
    let mut rt = runtime(state, (1440.0, 900.0), true);
    for key in [
        "settings-components",
        "settings-component-chromium",
        "settings-component-ffmpeg",
        "settings-chromium-install",
        "settings-ffmpeg-install",
        "settings-engine-setup",
    ] {
        assert!(rt.find(key).is_some(), "missing {key}");
    }
    assert!(rt.state.settings.auto_preview);
    assert!(rt.find("settings-auto-preview").is_some());
    rt.state.toggle_auto_preview();
    rt.frame(0.016);
    assert!(!rt.state.settings.auto_preview);
    let persisted = SettingsStore::new(rt.state.paths.settings_path())
        .load()
        .settings;
    assert!(!persisted.auto_preview);

    let root2 = TempRoot::new("settings-components-installed");
    let state2 = scene_state(root2.path(), "settings-components-installed");
    let rt2 = runtime(state2, (1440.0, 900.0), true);
    for key in [
        "settings-chromium-verify",
        "settings-chromium-repair",
        "settings-chromium-remove",
        "settings-ffmpeg-verify",
        "settings-ffmpeg-remove",
    ] {
        assert!(rt2.find(key).is_some(), "missing {key}");
    }
    assert!(rt2.find("setup-strip").is_none() || rt2.state.setup.video_engine.ready);

    // Rendering workspace exposes the cancel affordance.
    let root3 = TempRoot::new("render-cancel-ui");
    let state3 = scene_state(root3.path(), "workspace-rendering");
    let rt3 = runtime(state3, (1440.0, 900.0), true);
    assert!(rt3.find("workspace-cancel-preview").is_some());
    assert!(rt3.find("stage-render-progress").is_some());
}

#[test]
fn t2_onboarding_engine_step_shows_real_controls() {
    let root = TempRoot::new("onboarding-engine");
    let state = scene_state(root.path(), "onboarding-engine");
    let rt = runtime(state, (1440.0, 900.0), true);
    for key in [
        "onboarding-engine-card",
        "onboarding-component-chromium",
        "onboarding-component-ffmpeg",
        "onboarding-engine-setup",
        "onboarding-next",
    ] {
        assert!(rt.find(key).is_some(), "missing {key}");
    }
}

fn rendered_text_contains(rt: &Runtime<AppState>, needle: &str) -> bool {
    rt.elements()
        .into_iter()
        .filter(|element| !element.exiting)
        .any(|element| {
            element
                .text
                .as_deref()
                .is_some_and(|text| text.contains(needle))
                || element
                    .label
                    .as_deref()
                    .is_some_and(|text| text.contains(needle))
        })
}

#[test]
fn t1_settings_open_returns_before_background_component_audit_and_diagnostics() {
    let root = TempRoot::new("async-settings");
    let mut state = state::test_state(root.path());
    state.navigate(Screen::Settings);
    assert!(
        state.component_audit_in_flight,
        "audit should start in background"
    );
    assert!(
        state.diagnostics_loading,
        "diagnostics should start in background"
    );
    assert!(
        state.cached_diagnostics_report().is_none(),
        "diagnostics should not be computed synchronously on navigation"
    );

    // A second request coalesces into one follow-up audit after the first finishes.
    state.request_component_audit();
    assert!(state.component_audit_dirty);
    state.handle_background_event(BackgroundEvent::ComponentAudit {
        chromium: Box::new(ComponentStatus::RepairNeeded {
            reason: "Checksum mismatch in chrome-headless-shell".into(),
        }),
        ffmpeg: Box::new(ComponentStatus::Missing),
        kokoro: Box::new(ComponentStatus::Missing),
    });
    assert!(state.video_engine_needs_repair());
    assert!(
        state.component_audit_in_flight,
        "dirty audit should be restarted after the first completes"
    );
    state.handle_background_event(BackgroundEvent::ComponentAudit {
        chromium: Box::new(ComponentStatus::RepairNeeded {
            reason: "Checksum mismatch in chrome-headless-shell".into(),
        }),
        ffmpeg: Box::new(ComponentStatus::Missing),
        kokoro: Box::new(ComponentStatus::Missing),
    });
    assert!(!state.component_audit_in_flight);

    state.handle_background_event(BackgroundEvent::DiagnosticsReady {
        text: "diagnostics-cache-sentinel".into(),
    });
    assert_eq!(
        state.cached_diagnostics_report(),
        Some("diagnostics-cache-sentinel")
    );
    let rt = runtime(state, (1440.0, 900.0), true);
    assert!(rt.find("settings-repair-alert").is_some());
    assert!(rendered_text_contains(&rt, "diagnostics-cache-sentinel"));
}

#[test]
fn t1_onboarding_setup_checklist_has_no_phase_numbers() {
    let root = TempRoot::new("onboarding-no-phase");
    let state = scene_state(root.path(), "onboarding-step2");
    let rt = runtime(state, (1440.0, 900.0), true);
    assert!(rendered_text_contains(&rt, "Video engine"));
    assert!(rendered_text_contains(&rt, "Not set up"));
    assert!(!rendered_text_contains(&rt, "Phase 2"));
}

#[test]
fn t1_dock_error_wraps_instead_of_clipping() {
    for scene in ["dock-error-long", "dock-error-long-narrow"] {
        let root = TempRoot::new(scene);
        let state = scene_state(root.path(), scene);
        let rt = runtime(state, (1120.0, 720.0), true);
        assert!(rt.find("dock-composer-error").is_some());
        let [x, _, w, _] = rect(&rt, "dock-composer-error");
        assert!(x >= 0.0 && x + w <= 1120.5, "error row overflowed: {x} {w}");
        assert!(rendered_text_contains(
            &rt,
            "a-very-long-folder-name/example.mov"
        ));
    }
}
