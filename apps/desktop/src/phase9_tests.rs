//! Phase 9 desktop tests: update check UI, diagnostics save/copy, full report,
//! component repair status, bundled licenses dialog and app icon assets.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use framekit_core::components::{CHROMIUM_COMPONENT, ComponentStatus};
use framekit_core::settings::Screen;
use rune::{Env, Key, KeyEvent, Mods, Runtime, Tx};

use crate::media::BackgroundEvent;
use crate::state::{self, ActiveDialog, AppState};
use crate::views;

struct TempRoot(PathBuf);

impl TempRoot {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "framekit-phase9-{label}-{}-{}",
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

fn force_poll(_: &mut AppState, _: f64, _: &mut Tx) -> bool {
    true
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

fn resources() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources")
}

fn base_state(root: &Path) -> AppState {
    let mut state = state::test_state(root);
    state.app_resources = Some(resources());
    state.reload_licenses();
    state
}

#[test]
fn p9_settings_update_card_toggle_and_available_banner() {
    let root = TempRoot::new("update-card");
    let mut state = base_state(root.path());
    assert!(!state.settings.check_for_updates);
    state.navigate(Screen::Settings);
    let mut rt = runtime(state, (1440.0, 900.0), true);
    assert!(has_key(&rt, "settings-updates"));
    assert!(has_key(&rt, "settings-update-check"));
    assert!(has_text(&rt, "Framekit 0.2.0"));

    // A mocked available update renders the version + release link without network.
    crate::release_state::install_fake_update(&mut rt.state, "9.9.0", true);
    pump(&mut rt);
    assert!(has_key(&rt, "settings-update-available"));
    assert!(has_key(&rt, "settings-update-open"));
    assert!(has_key(&rt, "settings-update-copy"));
    assert!(has_key(&rt, "settings-update-link"));
    assert!(has_text(&rt, "Version 9.9.0 available"));
    assert!(has_text(
        &rt,
        "https://github.com/Ankur02Sarkar/Frame-Kit/releases/tag/v9.9.0"
    ));

    crate::release_state::install_fake_update(&mut rt.state, "0.2.0", false);
    pump(&mut rt);
    assert!(has_key(&rt, "settings-update-latest"));
    assert!(!has_key(&rt, "settings-update-available"));
    assert!(has_text(&rt, "latest version"));

    rt.state.update.error = Some("simulated offline".into());
    pump(&mut rt);
    assert!(has_key(&rt, "settings-update-error"));
    assert!(has_text(&rt, "simulated offline"));
}

#[test]
fn p9_license_dialog_lists_bundled_and_rust_entries() {
    let root = TempRoot::new("licenses");
    let mut state = base_state(root.path());
    state.navigate(Screen::Settings);
    let mut rt = runtime(state, (1440.0, 900.0), true);
    rt.wheel(700.0, 500.0, -3000.0);
    pump(&mut rt);
    assert!(has_key(&rt, "settings-licenses"));
    rt.click("settings-licenses");
    pump(&mut rt);
    assert!(has_key(&rt, "licenses-dialog-dialog"));
    assert!(has_key(&rt, "licenses-body"));
    assert!(has_key(&rt, "licenses-close"));
    assert!(has_text(&rt, "Third-party licenses"));
    assert!(has_text(&rt, "Framekit applications and bundled artifacts"));
    assert!(has_text(&rt, "Bundled runtime packages"));
    assert!(has_text(&rt, "Rust crates"));
    assert!(has_text(&rt, "HyperFrames"));
    assert!(has_text(&rt, "Kokoro-82M"));
    assert!(has_text(&rt, "Apache-2.0"));
    rt.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    pump(&mut rt);
    assert_eq!(
        rt.state.dialog,
        ActiveDialog::None,
        "Escape should close the license dialog"
    );
}

#[test]
fn p9_diagnostics_report_includes_components_harnesses_logs_and_save_button() {
    let root = TempRoot::new("diagnostics");
    let mut state = base_state(root.path());
    let logs = state.paths.logs_dir();
    fs::create_dir_all(&logs).unwrap();
    fs::write(
        logs.join("agent-host.log"),
        "sign-in alice@example.com token=sk-secret-value\n",
    )
    .unwrap();
    state.chromium_status = crate::workspace::fake_installed(
        CHROMIUM_COMPONENT,
        "/Applications/Framekit/chrome-headless-shell",
    );
    let private_path = state.projects_dir.display().to_string();
    let log = state.paths.logs_dir().join("media-host.log");
    fs::write(
        &log,
        format!("project at {}/abcdef job finished\n", private_path),
    )
    .unwrap();
    let report = state.diagnostics_report();
    assert!(report.contains("Framekit 0.2.0"));
    assert!(!report.contains("Data dir:"));
    assert!(!report.contains("Projects dir:"));
    assert!(report.contains("Projects: 0 (private library)"));
    assert!(!report.contains(&private_path));
    assert!(report.contains("[private-library]/abcdef job finished"));
    assert!(report.contains("[private-library]"));
    assert!(report.contains("Components:"));
    assert!(report.contains("Chrome headless shell (chromium)"));
    assert!(report.contains("installed"));
    assert!(report.contains("Recent logs:"));
    assert!(report.contains("[agent-host.log]"));
    assert!(!report.contains("alice@example.com"));
    assert!(!report.contains("sk-secret-value"));
    assert!(report.contains("[redacted-email]"));

    state.navigate(Screen::Settings);
    let mut rt = runtime(state, (1440.0, 900.0), true);
    rt.wheel(700.0, 500.0, -1200.0);
    pump(&mut rt);
    assert!(has_key(&rt, "settings-save-diagnostics"));
    assert!(has_key(&rt, "settings-copy-diagnostics"));
    rt.click("settings-copy-diagnostics");
    pump(&mut rt);
    let request = rt.take_copy_request().expect("clipboard request");
    assert!(request.contains("Framekit 0.2.0"));
    assert!(request.contains("Chrome headless shell"));
    assert!(!request.contains("alice@example.com"));
    assert!(
        rt.state
            .toasts
            .iter()
            .any(|toast| toast.title == "Diagnostics copied")
    );
}

#[test]
fn p9_component_repair_needed_is_detected_and_rendered() {
    let root = TempRoot::new("repair");
    let mut state = base_state(root.path());
    let dir = state
        .components
        .install_dir(CHROMIUM_COMPONENT)
        .expect("component install dir");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(".framekit-component.json"), "{ not valid json").unwrap();
    state.refresh_component_statuses();
    match &state.chromium_status {
        ComponentStatus::RepairNeeded { reason } => {
            assert!(
                reason.to_lowercase().contains("receipt") || reason.to_lowercase().contains("json")
            );
        }
        other => panic!("expected RepairNeeded, got {other:?}"),
    }
    assert!(!state.engine_ready());
    state.verify_component(CHROMIUM_COMPONENT);
    assert!(state.component_verify_in_flight.is_some());
    state.handle_background_event(BackgroundEvent::ComponentVerifyDone {
        component: CHROMIUM_COMPONENT.to_string(),
        status: ComponentStatus::RepairNeeded {
            reason: "installation receipt is missing".into(),
        },
    });
    assert!(state.component_verify_in_flight.is_none());
    assert!(
        state
            .toasts
            .iter()
            .any(|toast| toast.title == "Component needs repair")
    );
    state.navigate(Screen::Settings);
    let mut rt = runtime(state, (1440.0, 900.0), true);
    rt.wheel(700.0, 500.0, -3000.0);
    pump(&mut rt);
    assert!(has_key(
        &rt,
        &format!("settings-component-{CHROMIUM_COMPONENT}")
    ));
    assert!(has_text(&rt, "Repair needed"));
    assert!(has_key(
        &rt,
        &format!("settings-{CHROMIUM_COMPONENT}-repair")
    ));
    assert!(has_key(
        &rt,
        &format!("settings-{CHROMIUM_COMPONENT}-remove")
    ));
}

#[test]
fn p9_app_icon_assets_are_committed_for_all_bundle_targets() {
    let icons = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("icons");
    for name in ["framekit.png", "framekit.icns", "framekit.ico"] {
        let path = icons.join(name);
        assert!(path.is_file(), "missing app icon {}", path.display());
        assert!(
            fs::metadata(&path).unwrap().len() > 2_000,
            "{name} too small"
        );
    }
    let png = fs::read(icons.join("framekit.png")).unwrap();
    assert_eq!(&png[1..4], b"PNG");
    let ico = fs::read(icons.join("framekit.ico")).unwrap();
    assert_eq!(ico[0], 0);
    assert_eq!(ico[1], 0);
    assert_eq!(ico[2], 1);
    assert_eq!(ico[3], 0);
    let toml =
        fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("rune.toml")).unwrap();
    assert!(toml.contains("icon = \"icons/framekit.png\""));
    assert!(toml.contains("min_macos = \"13.0\""));
    assert!(toml.contains("resources = [\"resources:resources\"]"));
}

#[test]
fn p9_release_manifest_and_runtime_pins_parse() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let nodes: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(root.join("packaging/node-runtime.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(nodes["version"], "24.24.0");
    for target in [
        "macos-x64",
        "macos-arm64",
        "windows-x64",
        "linux-x64",
        "linux-arm64",
    ] {
        let entry = &nodes["targets"][target];
        assert!(
            entry["archive"]
                .as_str()
                .unwrap()
                .starts_with("https://nodejs.org/dist/v24.24.0/")
        );
        assert_eq!(entry["sha256"].as_str().unwrap().len(), 64);
        assert!(entry["node"].as_str().is_some());
    }
    let notices =
        fs::read_to_string(root.join("apps/desktop/resources/licenses/notices.json")).unwrap();
    assert!(notices.contains("Rust crates"));
    assert!(notices.contains("Bundled runtime packages"));
    assert!(notices.contains("MIT"));
}
