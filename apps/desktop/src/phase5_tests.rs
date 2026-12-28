//! Phase 5 desktop tests: Templates gallery/filters/detail, use-template form validation,
//! media copy, clone → workspace → pre-filled agent prompt, keyboard handling and layout fit.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use framekit_core::settings::Screen;
use framekit_core::templates::load_template_record;
use rune::{Env, Key, KeyEvent, Mods, Runtime, TextEdit};

use crate::state::{self, AppState};
use crate::views;

struct TempRoot(PathBuf);

impl TempRoot {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "framekit-phase5-{label}-{}-{}",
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

fn resources_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources")
}

fn force_poll(_: &mut AppState, _: f64, _: &mut rune::Tx) -> bool {
    true
}

fn templates_state(root: &Path) -> AppState {
    let mut state = state::test_state(root);
    state.app_resources = Some(resources_dir());
    state.settings.onboarding_complete = true;
    state.onboarding = None;
    state.screen = Screen::Templates;
    state.refresh_templates();
    state.templates.clear_filters();
    state.templates.form = None;
    state.dialog = state::ActiveDialog::None;
    state.open_templates_screen();
    state
}

fn runtime(state: AppState, size: (f32, f32), dark: bool) -> Runtime<AppState> {
    let mut rt = Runtime::new(state, views::view, size, Env::new(dark, 1.0));
    rt.on_key = Some(views::workspace::handle_key);
    rt.poll = Some(force_poll);
    pump(&mut rt);
    rt
}

fn pump(rt: &mut Runtime<AppState>) {
    rt.frame(0.0);
    rt.settle_all();
    rt.frame(0.0);
    rt.settle_all();
    rt.frame(0.0);
}

fn has_key(rt: &Runtime<AppState>, key: &str) -> bool {
    rt.elements()
        .into_iter()
        .any(|element| !element.exiting && element.key.as_deref() == Some(key))
}

fn element_text(rt: &Runtime<AppState>, key: &str) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|element| !element.exiting && element.key.as_deref() == Some(key))
        .and_then(|element| element.text.clone())
}

fn has_text(rt: &Runtime<AppState>, needle: &str) -> bool {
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

fn rect(rt: &Runtime<AppState>, key: &str) -> [f32; 4] {
    rt.presented(key)
        .map(|(rect, _)| rect)
        .unwrap_or_else(|| panic!("missing layout rect for {key}"))
}

#[test]
fn p5_template_gallery_filter_detail_and_empty_states() {
    let root = TempRoot::new("gallery");
    let state = templates_state(root.path());
    let mut rt = runtime(state, (1440.0, 900.0), true);
    for id in [
        "kinetic-title",
        "launch-promo",
        "list-explainer",
        "social-reel",
    ] {
        assert!(has_key(&rt, &format!("template-card-{id}")), "card {id}");
    }
    assert_eq!(
        element_text(&rt, "template-detail-name").as_deref(),
        Some("Kinetic Title")
    );
    assert!(!has_key(&rt, "template-tts-note"));

    rt.click("template-card-launch-promo");
    pump(&mut rt);
    assert_eq!(
        element_text(&rt, "template-detail-name").as_deref(),
        Some("Launch Promo")
    );
    assert!(has_key(&rt, "template-use"));

    rt.click("template-card-list-explainer");
    pump(&mut rt);
    assert_eq!(
        element_text(&rt, "template-detail-name").as_deref(),
        Some("List Explainer")
    );
    assert!(has_key(&rt, "template-tts-note"));
    assert!(has_text(&rt, "Optional voiceover"));

    // Aspect filter + duration filter narrow to Social Reel only.
    rt.click("templates-aspect-9-16");
    pump(&mut rt);
    assert!(has_key(&rt, "template-card-social-reel"));
    assert!(!has_key(&rt, "template-card-launch-promo"));
    rt.click("templates-duration-11-20");
    pump(&mut rt);
    assert!(has_key(&rt, "template-card-social-reel"));
    assert_eq!(
        rt.state.templates.filtered_ids(),
        vec!["social-reel".to_string()]
    );
    rt.click("templates-filter-clear");
    pump(&mut rt);
    assert_eq!(rt.state.templates.filtered_ids().len(), 4);
    assert!(has_key(&rt, "template-card-launch-promo"));

    // Search with no matches shows the empty state and clears back.
    rt.state.templates.search = TextEdit::new("zzzz no match");
    pump(&mut rt);
    assert!(has_key(&rt, "templates-empty"));
    assert!(has_text(&rt, "No templates match"));
    rt.click("templates-empty-clear");
    pump(&mut rt);
    assert!(!has_key(&rt, "templates-empty"));
    assert_eq!(rt.state.templates.filtered_ids().len(), 4);

    // Failure scene shows failure entries; no crash with an empty catalogue.
    let root2 = TempRoot::new("error");
    let mut error_state = templates_state(root2.path());
    error_state.template_scene_fixture("error");
    let rt = runtime(error_state, (1120.0, 720.0), true);
    assert!(has_key(&rt, "templates-failures"));
    assert!(has_text(&rt, "broken-concept"));
    assert!(has_key(&rt, "templates-empty"));
    assert!(!has_key(&rt, "template-detail"));
}

#[test]
fn p5_use_template_form_validation_media_and_clone_to_workspace() {
    let root = TempRoot::new("form");
    let state = templates_state(root.path());
    let mut rt = runtime(state, (1440.0, 900.0), true);
    rt.click("template-card-launch-promo");
    pump(&mut rt);
    rt.click("template-use");
    pump(&mut rt);
    assert!(has_key(&rt, "template-dialog-dialog"));
    assert!(
        rt.state
            .templates
            .form
            .as_ref()
            .unwrap()
            .field("headline")
            .is_some()
    );
    assert_eq!(rt.state.store.list().unwrap().len(), 0);

    // Invalid name + headline + color: inline field errors, no project created.
    {
        let form = rt.state.templates.form.as_mut().expect("form");
        form.project_name = TextEdit::new("");
        form.field_mut("headline").unwrap().text = TextEdit::new("");
        form.field_mut("brand_color").unwrap().text = TextEdit::new("not-a-color");
    }
    pump(&mut rt);
    rt.click("template-form-create");
    pump(&mut rt);
    assert!(matches!(
        rt.state.dialog,
        state::ActiveDialog::UseTemplate(_)
    ));
    assert_eq!(rt.state.store.list().unwrap().len(), 0);
    let form = rt.state.templates.form.as_ref().expect("form");
    assert!(form.name_error.is_some());
    assert!(form.field("headline").unwrap().error.is_some());
    assert!(form.field("brand_color").unwrap().error.is_some());
    assert!(has_key(&rt, "template-form-name-error"));

    // Fix values and pick a custom screenshot: clone copies media, applies HTML escaping.
    let shot = root.path().join("my-shot.png");
    fs::write(&shot, vec![9u8; 4096]).unwrap();
    {
        let form = rt.state.templates.form.as_mut().expect("form");
        form.project_name = TextEdit::new("Acme \"Launch\" <1>");
        form.field_mut("headline").unwrap().text = TextEdit::new("Ship <fast> & safe");
        form.field_mut("brand_color").unwrap().text = TextEdit::new("#3366ff");
        form.field_mut("screenshot").unwrap().media = None;
    }
    rt.state.template_form_set_media("screenshot", shot.clone());
    pump(&mut rt);
    assert!(has_key(&rt, "template-media-clear-screenshot"));
    rt.click("template-form-create");
    pump(&mut rt);

    assert_eq!(rt.state.screen, Screen::Project);
    assert!(matches!(rt.state.dialog, state::ActiveDialog::None));
    assert!(rt.state.workspace.is_some());
    let summary = rt.state.selected.clone().expect("selected project");
    assert_eq!(summary.meta.name, "Acme \"Launch\" <1>");
    assert_eq!(
        summary.meta.template.as_ref().map(|t| t.id.as_str()),
        Some("launch-promo")
    );
    let dir = summary.dir.clone();
    let html = fs::read_to_string(dir.join("index.html")).unwrap();
    assert!(html.contains("Ship &lt;fast&gt; &amp; safe"));
    assert!(html.contains("\"default\":\"#3366FF\""));
    let record = load_template_record(&dir).expect("record");
    let shot_value = record.values_map()["screenshot"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(shot_value.starts_with("assets/template/screenshot-my-shot-"));
    assert!(dir.join(&shot_value).is_file());
    assert_eq!(fs::metadata(dir.join(&shot_value)).unwrap().len(), 4096);
    let agents = fs::read_to_string(dir.join("AGENTS.md")).unwrap();
    assert!(agents.contains("Launch Promo"));
    assert!(agents.contains("Ship <fast> & safe"));

    // Workspace has the agent dock expanded with the template prompt pre-filled (not sent).
    assert!(!rt.state.settings.agent_dock_collapsed);
    let dock = rt.state.agent_ui.dock.as_ref().expect("dock");
    assert!(dock.composer.text.contains("Launch Promo template"));
    assert!(dock.composer.text.contains("Keep the scene structure"));
    assert!(!dock.running);
    assert!(
        rt.state
            .agent_prompt_context()
            .map(|context| context
                .block
                .contains("Template: Launch Promo (launch-promo v1.0.0)"))
            .unwrap_or(false)
    );

    // Watcher refresh keeps template metadata/values and context intact.
    fs::write(
        dir.join("index.html"),
        html.replace(
            "Ship &lt;fast&gt; &amp; safe",
            "Ship &lt;fast&gt; &amp; safe today",
        ),
    )
    .unwrap();
    rt.state
        .handle_project_changed_paths(vec![dir.join("index.html")]);
    assert!(rt.state.workspace.as_ref().unwrap().timeline.is_some());
    let record_after = load_template_record(&dir).expect("record after watcher");
    assert_eq!(
        record_after
            .values_map()
            .get("headline")
            .and_then(|v| v.as_str()),
        Some("Ship <fast> & safe")
    );
    let context = rt.state.agent_prompt_context().expect("context");
    assert!(
        context
            .block
            .contains("- Headline (headline): Ship &lt;fast&gt; &amp; safe")
    );
}

#[test]
fn p5_form_keyboard_escape_enter_and_large_form_scroll_at_1120() {
    let root = TempRoot::new("keyboard");
    let state = templates_state(root.path());
    let mut rt = runtime(state, (1120.0, 720.0), false);
    rt.state.template_scene_fixture("form-large");
    pump(&mut rt);
    assert!(has_key(&rt, "template-dialog-dialog"));
    assert!(has_key(&rt, "template-field-title"));
    assert!(has_key(&rt, "template-form-create"));
    let scroll = rect(&rt, "template-form-scroll");
    assert!(
        scroll[3] <= 452.0,
        "large form scroll should be bounded, got {scroll:?}"
    );
    let dialog = rect(&rt, "template-dialog-dialog");
    assert!(dialog[0] >= 0.0 && dialog[0] + dialog[2] <= 1120.0);
    assert!(dialog[1] >= 0.0 && dialog[1] + dialog[3] <= 720.0);
    // Voiceover script field exists inside the scrollable body (may be scrolled out of view).
    assert!(
        rt.state
            .templates
            .form
            .as_ref()
            .unwrap()
            .field("voiceover_script")
            .is_some()
    );

    rt.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    pump(&mut rt);
    assert!(matches!(rt.state.dialog, state::ActiveDialog::None));
    assert!(rt.state.templates.form.is_none());
    assert!(!has_key(&rt, "template-dialog-dialog"));

    // Enter submits a valid default form.
    rt.state.template_open_use_dialog("kinetic-title");
    pump(&mut rt);
    assert!(has_key(&rt, "template-dialog-dialog"));
    rt.key(KeyEvent {
        key: Key::Enter,
        mods: Mods::default(),
    });
    pump(&mut rt);
    assert_eq!(rt.state.screen, Screen::Project);
    let summary = rt.state.selected.clone().expect("project");
    assert_eq!(summary.meta.template.as_ref().unwrap().id, "kinetic-title");
    assert!(summary.dir.join(".framekit/template.json").is_file());
}

#[test]
fn p5_template_scenes_render_at_both_window_sizes() {
    let cases: &[(&str, &str)] = &[
        ("templates", "template-detail"),
        ("templates-detail", "template-detail"),
        ("templates-social", "template-preview"),
        ("templates-filter", "template-card-social-reel"),
        ("templates-form", "template-dialog-dialog"),
        ("templates-form-errors", "template-form-error"),
        ("templates-form-media", "template-media-clear-logo"),
        ("templates-form-large", "template-form-scroll"),
        ("templates-empty", "templates-empty"),
        ("templates-error", "templates-failures"),
    ];
    for size in [(1440.0, 900.0), (1120.0, 720.0)] {
        for dark in [true, false] {
            for (scene, expected_key) in cases {
                let root = TempRoot::new("scene");
                let mut state = templates_state(root.path());
                state.template_scene_fixture(match *scene {
                    "templates" => "gallery",
                    "templates-detail" => "detail",
                    "templates-social" => "social",
                    "templates-filter" => "filter",
                    "templates-form" => "form",
                    "templates-form-errors" => "form-errors",
                    "templates-form-media" => "form-media",
                    "templates-form-large" => "form-large",
                    "templates-empty" => "empty",
                    _ => "error",
                });
                let rt = runtime(state, size, dark);
                assert!(
                    has_key(&rt, expected_key),
                    "{scene} at {size:?} dark={dark} missing {expected_key}"
                );
                // Primary anchors stay inside the window.
                if let Some((layout, _)) = rt.presented("templates-layout") {
                    assert!(layout[0] >= 0.0 && layout[2] > 0.0);
                }
                if size.0 < 1200.0 && *scene == "templates-form-large" {
                    let scroll = rect(&rt, "template-form-scroll");
                    assert!(scroll[3] <= 452.0);
                }
            }
        }
    }
}

#[test]
fn p5_template_form_media_picker_state_and_enum_bool_fields() {
    let root = TempRoot::new("fields");
    let state = templates_state(root.path());
    let mut rt = runtime(state, (1440.0, 900.0), true);
    rt.state.template_open_use_dialog("kinetic-title");
    pump(&mut rt);
    assert!(has_key(&rt, "template-field-motion_variant"));
    assert!(has_key(&rt, "template-enum-motion_variant-rise"));
    assert!(has_key(&rt, "template-enum-motion_variant-zoom"));
    rt.state.template_form_set_enum("motion_variant", "zoom");
    pump(&mut rt);
    assert_eq!(
        rt.state
            .templates
            .form
            .as_ref()
            .unwrap()
            .field("motion_variant")
            .unwrap()
            .enum_value,
        "zoom"
    );
    rt.state.template_form_set_color("brand_color", "#3366FF");
    pump(&mut rt);
    assert_eq!(
        rt.state
            .templates
            .form
            .as_ref()
            .unwrap()
            .field("brand_color")
            .unwrap()
            .text
            .text,
        "#3366FF"
    );
    // A bad enum value cannot be set through the UI; raw invalid state fails validation.
    rt.state
        .templates
        .form
        .as_mut()
        .unwrap()
        .field_mut("motion_variant")
        .unwrap()
        .enum_value = "spin".into();
    pump(&mut rt);
    rt.click("template-form-create");
    pump(&mut rt);
    assert!(has_key(&rt, "template-dialog-dialog"));
    assert!(
        rt.state
            .templates
            .form
            .as_ref()
            .unwrap()
            .field("motion_variant")
            .unwrap()
            .error
            .is_some()
    );
    assert_eq!(rt.state.store.list().unwrap().len(), 0);
}
