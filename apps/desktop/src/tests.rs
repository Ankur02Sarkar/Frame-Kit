//! Phase 1 app tests: layout bounds, navigation, dialogs, persistence and accessibility.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use framekit_core::paths::Paths;
use framekit_core::project::Aspect;
use framekit_core::settings::{AppSettings, Screen, SettingsStore, ThemePreference};
use rune::{Env, Key, KeyEvent, Mods, Runtime, TextEdit};

use crate::state::{self, ActiveDialog, AppState, Startup};
use crate::views;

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
                "settings-apply-folder",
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
        ("nav-templates", Screen::Templates, "placeholder-title"),
        ("nav-voices", Screen::Voices, "placeholder-title"),
        ("nav-skills", Screen::Skills, "placeholder-title"),
        ("nav-agents", Screen::Agents, "placeholder-title"),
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
fn t1_settings_paths_validation_and_diagnostics() {
    let root = TempRoot::new("settings-paths");
    let custom_root = TempRoot::new("settings-custom");
    let state = state::test_state(root.path());
    let mut rt = runtime(state, (1440.0, 900.0), true);
    rt.click("nav-settings");
    rt.frame(0.016);
    rt.frame(0.016);

    // Invalid: the app data directory itself.
    rt.state.settings_input = TextEdit::new(root.path().display().to_string());
    rt.click("settings-apply-folder");
    rt.frame(0.016);
    rt.frame(0.016);
    assert!(rt.state.settings_error.is_some());
    assert!(rt.find("settings-dir-error").is_some());
    assert_eq!(rt.state.settings.projects_dir, None);
    assert_eq!(rt.state.projects_dir, root.path().join("projects"));

    // Valid custom folder outside the app data directory.
    let custom = custom_root.path().join("custom-videos");
    let canonical_custom = fs::canonicalize(custom_root.path())
        .expect("canonical custom root")
        .join("custom-videos");
    rt.state.settings_input = TextEdit::new(custom.display().to_string());
    rt.click("settings-apply-folder");
    rt.frame(0.016);
    rt.frame(0.016);
    assert!(rt.state.settings_error.is_none());
    assert!(rt.find("settings-dir-error").is_none());
    assert!(custom.is_dir());
    assert_eq!(
        rt.state.settings.projects_dir.as_deref(),
        Some(canonical_custom.as_path())
    );
    assert_eq!(rt.state.store.projects_dir(), canonical_custom.as_path());
    let saved = SettingsStore::new(root.path().join("settings.json")).load();
    assert_eq!(
        saved.settings.projects_dir.as_deref(),
        Some(canonical_custom.as_path())
    );

    // Copy diagnostics button produces a clipboard request and toast.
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
        "settings-projects-dir",
        "settings-onboarding",
        "settings-diagnostics",
        "settings-about",
        "diagnostics-text",
        "settings-run-setup",
    ] {
        assert!(rt.find(key).is_some(), "missing settings element {key}");
    }
}
