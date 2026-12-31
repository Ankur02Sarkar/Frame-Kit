//! Phase 3 desktop tests: Agents screen, onboarding/settings wiring, workspace agent dock,
//! model picker, permission cards, transcript restore and a real desktop→agent-host roundtrip
//! against the fake ACP harness.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use framekit_core::bridge::RpcError;
use framekit_core::project::{Aspect, NewProject};
use framekit_core::settings::{Screen, SettingsStore};
use rune::{Env, Key, KeyEvent, Mods, Runtime, TextEdit};
use serde_json::json;

use crate::agent::{AgentBackgroundEvent, AgentClient, AgentCommand};
use crate::agent_state::{self, ChatItem};
use crate::state::{self, AppState};
use crate::views;

struct TempRoot(PathBuf);

impl TempRoot {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "framekit-agent-app-{label}-{}-{}",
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

fn force_poll(_: &mut AppState, _: f64, _: &mut rune::Tx) -> bool {
    // Headless tests mutate state directly; force a rebuild on the next frame.
    true
}

fn runtime(state: AppState, size: (f32, f32), dark: bool) -> Runtime<AppState> {
    let mut rt = Runtime::new(state, views::view, size, Env::new(dark, 1.0));
    rt.on_key = Some(views::workspace::handle_key);
    rt.poll = Some(force_poll);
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
                || element
                    .accessible_name
                    .as_deref()
                    .is_some_and(|text| text.contains(needle))
        })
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

fn key_count_prefix(rt: &Runtime<AppState>, prefix: &str) -> usize {
    rt.elements()
        .into_iter()
        .filter(|element| {
            !element.exiting
                && element
                    .key
                    .as_deref()
                    .is_some_and(|key| key.starts_with(prefix))
        })
        .count()
}

fn frames(rt: &mut Runtime<AppState>, count: usize) {
    for _ in 0..count {
        rt.frame(0.02);
    }
}

fn pump<F: Fn(&AppState) -> bool>(rt: &mut Runtime<AppState>, timeout_ms: u64, check: F) -> bool {
    let started = Instant::now();
    loop {
        rt.frame(1.0 / 30.0);
        if check(&rt.state) {
            return true;
        }
        if started.elapsed() >= Duration::from_millis(timeout_ms) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn p3_new_scenes_fit_supported_windows_without_horizontal_overflow() {
    for size in [(1440.0, 900.0), (1120.0, 720.0)] {
        for scene in [
            "agents",
            "agents-signing-in",
            "agents-diagnostics",
            "agents-error",
            "dock-empty",
            "dock-chat",
            "dock-mode-plan",
            "dock-mode-build",
            "dock-mode-running",
            "dock-mode-narrow",
            "dock-restored",
            "dock-restored-narrow",
            "dock-long-model",
            "dock-streaming",
            "dock-permission",
            "dock-model-picker",
            "dock-signed-out",
            "dock-missing",
            "dock-outdated",
            "dock-error",
            "dock-crash",
            "onboarding-agent",
            "settings-agents",
        ] {
            let root = TempRoot::new(&format!("fit-{scene}-{}", size.0 as u32));
            let state = scene_state(root.path(), scene);
            let rt = runtime(state, size, true);
            let [_, _, w, h] = rect(&rt, "root");
            assert_eq!([w, h], [size.0, size.1], "root size for {scene}");
            for key in ["workspace-topbar", "page-heading", "agent-card-opencode"] {
                if has_key(&rt, key) {
                    let [x, _, width, _] = rect(&rt, key);
                    assert!(
                        x >= -0.5 && x + width <= size.0 + 0.5,
                        "{scene}: {key} overflows horizontally: x={x} w={width}"
                    );
                }
            }
            if has_key(&rt, "agent-dock") {
                let [x, y, width, height] = rect(&rt, "agent-dock");
                assert!(
                    x >= 0.0 && x + width <= size.0 + 0.5,
                    "{scene}: dock overflows horizontally: x={x} width={width}"
                );
                assert!(
                    y >= 0.0 && y + height <= size.1 + 0.5,
                    "{scene}: dock overflows vertically: y={y} height={height}"
                );
                let [dx, _, dw, _] = rect(&rt, "dock-composer");
                assert!(
                    dx >= 0.0 && dx + dw <= size.0 + 0.5,
                    "{scene}: composer overflows horizontally"
                );
                let [dock_left, _, _, _] = rect(&rt, "agent-dock");
                if has_key(&rt, "workspace-transport") {
                    let [x, _, width, _] = rect(&rt, "workspace-transport");
                    assert!(
                        x + width <= dock_left + 0.5,
                        "{scene}: transport overlaps dock (width={width}, dockLeft={dock_left})"
                    );
                }
                if has_key(&rt, "transport-fullscreen") {
                    let [x, _, width, _] = rect(&rt, "transport-fullscreen");
                    assert!(
                        x >= 0.0 && x + width <= dock_left + 0.5,
                        "{scene}: transport controls overflow into dock (x={x} w={width}, dockLeft={dock_left})"
                    );
                }
            }
            if has_key(&rt, "model-picker-dialog-dialog") {
                let [x, y, width, height] = rect(&rt, "model-picker-dialog-dialog");
                assert!(
                    x >= -0.5
                        && y >= -0.5
                        && x + width <= size.0 + 0.5
                        && y + height <= size.1 + 0.5,
                    "{scene}: model picker overflows window: {x},{y} {width}x{height}"
                );
            }
            if has_key(&rt, "onboarding-dialog-dialog") {
                let [x, y, width, height] = rect(&rt, "onboarding-dialog-dialog");
                assert!(
                    x >= -0.5
                        && y >= -0.5
                        && x + width <= size.0 + 0.5
                        && y + height <= size.1 + 0.5,
                    "{scene}: onboarding dialog overflows window: {x},{y} {width}x{height}"
                );
            }
        }
    }
}

#[test]
fn p3_dock_composer_footer_fits_narrow_and_restored_docks() {
    for scene in ["dock-mode-plan", "dock-restored"] {
        for width in [300.0, 320.0, 340.0, 360.0, 400.0, 440.0, 520.0] {
            let root = TempRoot::new(&format!("footer-fit-{scene}-{}", width as u32));
            let mut state = scene_state(root.path(), scene);
            state.settings.agent_dock_width = width;
            let rt = runtime(state, (1440.0, 900.0), true);
            let [bx, by, bw, bh] = rect(&rt, "dock-composer-box");
            let inner_left = bx + 10.0 - 0.5;
            let inner_right = bx + bw - 10.0 + 0.5;
            for key in ["dock-attach", "dock-add-link", "dock-send"] {
                let [x, y, w, h] = rect(&rt, key);
                assert!(
                    x >= inner_left && x + w <= inner_right,
                    "{scene} at {width}px: {key} overflows composer box: x={x} w={w}, inner={inner_left}..{inner_right}"
                );
                assert!(
                    y >= by && y + h <= by + bh,
                    "{scene} at {width}px: {key} overflows composer vertically"
                );
            }
            if has_key(&rt, "dock-composer-hint") {
                let [x, _, w, _] = rect(&rt, "dock-composer-hint");
                assert!(
                    x >= inner_left && x + w <= inner_right,
                    "{scene} at {width}px: hint overflows: x={x} w={w}, inner={inner_left}..{inner_right}"
                );
            }
            let [ox, _, ow, _] = rect(&rt, "dock-options");
            let [mx, _, mw, _] = rect(&rt, "dock-model-picker");
            assert!(
                mx >= ox + 10.0 - 0.5 && mx + mw <= ox + ow - 10.0 + 0.5,
                "{scene} at {width}px: model button overflows options row: x={mx} w={mw}"
            );

            let hint =
                has_key(&rt, "dock-composer-hint").then(|| text_of(&rt, "dock-composer-hint"));
            if scene == "dock-restored" && width == 300.0 {
                assert_eq!(hint.as_deref(), Some("⌘↵ send"));
            }
            if scene == "dock-restored" && width == 400.0 {
                assert_eq!(hint.as_deref(), Some("⌘↵ send · Enter for a new line"));
            }
            if scene == "dock-mode-plan" && width == 300.0 {
                assert_eq!(hint.as_deref(), Some("⌘↵ send"));
            }
            if scene == "dock-mode-plan" && width == 360.0 {
                assert_eq!(hint.as_deref(), Some("⌘↵ send · Enter for a new line"));
            }
            if width == 520.0 {
                assert_eq!(hint.as_deref(), Some("⌘↵ send · Enter for a new line"));
            }
        }
    }
}

#[test]
fn p3_dock_long_model_label_fits_narrow_options_row() {
    for width in [300.0, 360.0, 520.0] {
        let root = TempRoot::new(&format!("long-model-{}", width as u32));
        let mut state = scene_state(root.path(), "dock-long-model");
        state.settings.agent_dock_width = width;
        let rt = runtime(state, (1120.0, 720.0), true);
        let [ox, _, ow, _] = rect(&rt, "dock-options");
        let [mx, _, mw, _] = rect(&rt, "dock-model-picker");
        assert!(
            mx >= ox + 10.0 - 0.5 && mx + mw <= ox + ow - 10.0 + 0.5,
            "long model label overflows at {width}px: x={mx} w={mw}, options content={}..{}",
            ox + 10.0,
            ox + ow - 10.0
        );
        if width == 520.0 {
            assert!(has_text(
                &rt,
                "Model · OpenCode Go / DeepSeek V4.1 Flash 1214"
            ));
        } else {
            assert!(
                !has_text(&rt, "Model · OpenCode Go / DeepSeek V4.1 Flash 1214"),
                "long label should be truncated at {width}px"
            );
        }
    }
}

#[test]
fn p3_agents_screen_shows_real_states_and_copy_diagnostics() {
    let root = TempRoot::new("agents-ui");
    let state = scene_state(root.path(), "agents");
    let mut rt = runtime(state, (1440.0, 900.0), true);

    for id in ["opencode", "claude", "antigravity", "codex"] {
        assert!(has_key(&rt, &format!("agent-card-{id}")), "card {id}");
    }
    assert!(has_text(&rt, "105 models · current: Claude Sonnet 4.5"));
    assert!(has_text(&rt, "Ready"));
    assert!(has_text(&rt, "Sign-in needed"));
    assert!(has_text(&rt, "Outdated"));
    assert!(has_text(&rt, "Not installed"));
    assert!(has_text(&rt, "Sign-in always happens in your Terminal"));
    assert!(has_key(&rt, "agent-refresh-models-opencode"));
    assert!(has_key(&rt, "agent-signin-claude"));
    assert!(has_key(&rt, "agent-copy-update-antigravity"));
    assert!(has_key(&rt, "agent-copy-install-codex"));
    assert!(has_key(&rt, "agent-logout-opencode"));

    // Diagnostics expander and copy request contain no credentials.
    assert!(!has_key(&rt, "agent-diagnostics-opencode"));
    rt.click("agent-diagnostics-toggle-opencode");
    frames(&mut rt, 2);
    assert!(has_key(&rt, "agent-diagnostics-opencode"));
    assert!(has_key(&rt, "agent-copy-diagnostics-opencode"));
    let diagnostics_text = text_of(&rt, "agent-diagnostics-opencode");
    assert!(diagnostics_text.contains("OpenCode") || has_text(&rt, "/opt/homebrew/bin"));
    rt.click("agent-copy-diagnostics-opencode");
    frames(&mut rt, 2);
    let copied = rt.take_copy_request().expect("diagnostics copied");
    assert!(copied.contains("Framekit agent diagnostics — OpenCode"));
    assert!(copied.contains("searched 8 locations"));
    assert!(copied.contains("/opt/homebrew/bin"));
    assert!(!copied.contains('@'));
    assert!(
        rt.state
            .toasts
            .iter()
            .any(|toast| toast.title == "Diagnostics copied")
    );

    // Copy update / install / sign-in commands write the harness's own commands.
    // Collapse diagnostics and scroll the page so the lower cards are clickable.
    rt.click("agent-diagnostics-toggle-opencode");
    frames(&mut rt, 2);
    rt.wheel(700.0, 600.0, -900.0);
    frames(&mut rt, 4);
    rt.click("agent-copy-update-antigravity");
    frames(&mut rt, 1);
    assert_eq!(
        rt.take_copy_request().as_deref(),
        Some("Update Antigravity CLI to 1.5.1 or newer")
    );
    rt.click("agent-copy-install-codex");
    frames(&mut rt, 1);
    assert_eq!(
        rt.take_copy_request().as_deref(),
        Some("npm install -g @openai/codex")
    );
    rt.click("agent-copy-signin-claude");
    frames(&mut rt, 1);
    assert_eq!(rt.take_copy_request().as_deref(), Some("claude auth login"));

    // Codex guidance-only signed-out card shows "How to sign in" rather than Terminal CTA.
    rt.state.agent_ui.cards = {
        let mut cards = agent_state::demo_cards();
        let codex = cards.iter_mut().find(|card| card.id == "codex").unwrap();
        codex.installed = true;
        codex.state = "signed_out".into();
        codex.version = Some("0.132.0".into());
        codex.path = Some("/opt/homebrew/bin/codex".into());
        codex.status_message = "Sign in with the Codex app or run codex login".into();
        codex.can_sign_in = false;
        cards
    };
    frames(&mut rt, 1);
    assert!(has_key(&rt, "agent-signin-codex"));
    assert!(has_text(&rt, "How to sign in"));
    assert!(has_text(&rt, "Connected · 105 models") || has_key(&rt, "agent-card-opencode"));

    // Error state card displays retry/backoff info and diagnostics error line.
    let root = TempRoot::new("agents-error-ui");
    let state = scene_state(root.path(), "agents-error");
    let mut rt = runtime(state, (1440.0, 900.0), true);
    assert!(has_text(&rt, "temporary probe failure"));
    assert!(has_text(&rt, "next retry 2026-12-23T14:36:00Z"));
    rt.click("agent-diagnostics-toggle-opencode");
    frames(&mut rt, 2);
    assert!(has_text(&rt, "catalog error: temporary probe failure"));
}

#[test]
fn p3_settings_and_onboarding_agent_surfaces_are_live() {
    // Settings embeds the Agents section and links to the Agents screen.
    let root = TempRoot::new("settings-agents");
    let state = scene_state(root.path(), "settings-agents");
    let mut rt = runtime(state, (1440.0, 900.0), true);
    assert!(has_key(&rt, "settings-agents-card"));
    for id in ["opencode", "claude", "antigravity", "codex"] {
        assert!(
            has_key(&rt, &format!("settings-agent-cancel-{id}"))
                || has_key(&rt, &format!("settings-agent-signin-{id}"))
                || has_text(&rt, &format!("agent-{id}"))
                || rt.state.agent_ui.cards.iter().any(|card| card.id == id)
        );
    }
    assert!(has_key(&rt, "settings-manage-agents"));
    rt.click("settings-manage-agents");
    frames(&mut rt, 2);
    assert_eq!(rt.state.screen, Screen::Agents);
    assert!(has_key(&rt, "agent-card-opencode"));

    // Onboarding step 2 shows engine + agent setup cards with real statuses and selected model.
    let root = TempRoot::new("onboarding-agent");
    let state = scene_state(root.path(), "onboarding-agent");
    let mut rt = runtime(state, (1440.0, 900.0), true);
    assert!(has_key(&rt, "onboarding-dialog-dialog"));
    assert!(has_key(&rt, "onboarding-engine-card"));
    assert!(has_key(&rt, "onboarding-agent-card"));
    for id in ["opencode", "claude", "antigravity", "codex"] {
        assert!(has_key(&rt, &format!("onboarding-agent-{id}")), "row {id}");
    }
    assert_eq!(rt.state.settings.agent_harness.as_deref(), Some("opencode"));
    assert!(has_key(&rt, "onboarding-agent-use-opencode"));
    assert!(has_key(&rt, "onboarding-agent-signin-claude"));
    assert!(has_key(&rt, "onboarding-agent-copy-update-antigravity"));
    assert!(has_key(&rt, "onboarding-agent-copy-install-codex"));
    assert!(has_text(
        &rt,
        "105 models available · default: Claude Sonnet 4.5"
    ));

    // Copy install from onboarding works after scrolling the checklist.
    rt.wheel(700.0, 500.0, -500.0);
    frames(&mut rt, 4);
    rt.click("onboarding-agent-copy-install-codex");
    frames(&mut rt, 1);
    assert_eq!(
        rt.take_copy_request().as_deref(),
        Some("npm install -g @openai/codex")
    );
    let setup = SettingsStore::new(root.path().join("settings.json"))
        .load()
        .settings;
    assert_eq!(
        setup.schema_version,
        framekit_core::settings::SETTINGS_SCHEMA_VERSION
    );

    // Make Claude ready and pick it; selection persists without spawning a host in headless tests.
    rt.state.agent_ui.cards = agent_state::demo_cards();
    rt.state
        .agent_ui
        .cards
        .iter_mut()
        .find(|card| card.id == "claude")
        .unwrap()
        .state = "ready".into();
    rt.state
        .agent_ui
        .cards
        .iter_mut()
        .find(|card| card.id == "claude")
        .unwrap()
        .status_message = "Connected".into();
    frames(&mut rt, 1);
    rt.wheel(700.0, 500.0, 900.0);
    frames(&mut rt, 4);
    rt.click("onboarding-agent-use-claude");
    frames(&mut rt, 2);
    assert_eq!(rt.state.settings.agent_harness.as_deref(), Some("claude"));
    let saved = SettingsStore::new(root.path().join("settings.json"))
        .load()
        .settings;
    assert_eq!(saved.agent_harness.as_deref(), Some("claude"));
}

#[test]
fn p3_dock_layout_collapse_resize_and_shortcut_persist() {
    let root = TempRoot::new("dock-layout");
    let state = scene_state(root.path(), "dock-chat");
    let mut rt = runtime(state, (1440.0, 900.0), true);
    assert!(has_key(&rt, "agent-dock"));
    let [main_x, _, main_w, _] = rect(&rt, "workspace-main");
    let [dock_x, _, dock_w, _] = rect(&rt, "agent-dock");
    assert!((dock_w - 360.0).abs() < 1.0, "default dock width {dock_w}");
    assert!((dock_x + dock_w - 1440.0).abs() < 1.0, "dock right aligned");
    assert!(
        (850.0..=866.0).contains(&main_w),
        "main width with dock {main_w}, x={main_x}"
    );
    assert!(has_key(&rt, "workspace-agent-toggle"));

    // Drag the divider left to widen the dock, then persist.
    let (hx, hy) = rt.find("agent-dock-resize").expect("dock resize handle");
    rt.pointer_down(hx, hy);
    frames(&mut rt, 1);
    rt.pointer_move(hx - 60.0, hy);
    frames(&mut rt, 1);
    rt.pointer_up(hx - 60.0, hy);
    frames(&mut rt, 2);
    assert!(
        (rt.state.settings.agent_dock_width - 420.0).abs() <= 1.0,
        "dock width follows drag: {}",
        rt.state.settings.agent_dock_width
    );
    let saved = SettingsStore::new(root.path().join("settings.json")).load();
    assert!((saved.settings.agent_dock_width - 420.0).abs() <= 1.0);

    // Clamp at max when dragged far left; clamp at min when dragged far right.
    let (hx, hy) = rt.find("agent-dock-resize").expect("resize handle");
    rt.pointer_down(hx, hy);
    rt.pointer_move(hx - 500.0, hy);
    rt.pointer_up(hx - 500.0, hy);
    frames(&mut rt, 2);
    assert_eq!(
        rt.state.settings.agent_dock_width,
        framekit_core::tokens::layout::AGENT_DOCK_WIDTH_MAX
    );
    let (hx, hy) = rt.find("agent-dock-resize").expect("resize handle");
    rt.pointer_down(hx, hy);
    rt.pointer_move(hx + 900.0, hy);
    rt.pointer_up(hx + 900.0, hy);
    frames(&mut rt, 2);
    assert_eq!(
        rt.state.settings.agent_dock_width,
        framekit_core::tokens::layout::AGENT_DOCK_WIDTH_MIN
    );

    // Collapse via the header button; main column expands to the full content area.
    rt.click("dock-collapse");
    frames(&mut rt, 3);
    assert!(rt.state.settings.agent_dock_collapsed);
    assert!(!has_key(&rt, "agent-dock"));
    let [_, _, collapsed_w, _] = rect(&rt, "workspace-main");
    assert!(
        collapsed_w > main_w + 200.0,
        "main expands after collapse: {collapsed_w}"
    );
    let saved = SettingsStore::new(root.path().join("settings.json")).load();
    assert!(saved.settings.agent_dock_collapsed);

    // Toggle back from the workspace topbar.
    rt.click("workspace-agent-toggle");
    frames(&mut rt, 3);
    assert!(!rt.state.settings.agent_dock_collapsed);
    assert!(has_key(&rt, "agent-dock"));

    // Cmd+J toggles the dock.
    rt.key(KeyEvent {
        key: Key::Text("j".into()),
        mods: Mods {
            cmd: true,
            ..Mods::default()
        },
    });
    frames(&mut rt, 2);
    assert!(rt.state.settings.agent_dock_collapsed);
    rt.key(KeyEvent {
        key: Key::Text("j".into()),
        mods: Mods {
            cmd: true,
            ..Mods::default()
        },
    });
    frames(&mut rt, 2);
    assert!(!rt.state.settings.agent_dock_collapsed);
}

#[test]
fn p3_model_picker_search_select_escape_and_option_menu() {
    let root = TempRoot::new("model-picker");
    let state = scene_state(root.path(), "dock-model-picker");
    let mut rt = runtime(state, (1440.0, 900.0), true);
    assert!(has_key(&rt, "model-picker-dialog-dialog"));
    assert!(has_key(&rt, "model-option-claude-sonnet-4-5"));
    assert_eq!(
        key_count_prefix(&rt, "model-option-"),
        105,
        "all models available"
    );
    assert!(has_text(&rt, "105 of 105 models"));
    assert!(has_text(&rt, "Claude Sonnet 4.5  · current"));

    // Search narrows the list (case-insensitive, name/id/group).
    rt.state.agent_ui.dock.as_mut().unwrap().model_query = TextEdit::new("gemini");
    frames(&mut rt, 2);
    assert_eq!(key_count_prefix(&rt, "model-option-"), 2);
    assert!(has_key(&rt, "model-option-gemini-3-pro"));
    assert!(has_key(&rt, "model-option-gemini-3-flash"));
    assert!(has_text(&rt, "2 of 105 models matching “gemini”"));

    // No matches shows empty state.
    rt.state.agent_ui.dock.as_mut().unwrap().model_query = TextEdit::new("zzzz");
    frames(&mut rt, 2);
    assert!(has_key(&rt, "model-picker-empty"));
    assert_eq!(key_count_prefix(&rt, "model-option-"), 0);

    // Select a model: closes dialog, updates dock + persisted agent_models.
    rt.state.agent_ui.dock.as_mut().unwrap().model_query = TextEdit::new("pro");
    frames(&mut rt, 2);
    assert!(has_key(&rt, "model-option-gemini-3-pro"));
    rt.click("model-option-gemini-3-pro");
    frames(&mut rt, 3);
    assert!(!has_key(&rt, "model-picker-dialog-dialog"));
    let dock = rt.state.agent_ui.dock.as_ref().unwrap();
    assert_eq!(dock.model.as_deref(), Some("gemini-3-pro"));
    assert!(
        dock.config_options
            .iter()
            .any(|option| option.id == "model" && option.current_string() == "gemini-3-pro")
    );
    assert!(has_text(&rt, "Model · Gemini 3 Pro"));
    let saved = SettingsStore::new(root.path().join("settings.json")).load();
    assert_eq!(
        saved
            .settings
            .agent_models
            .get("opencode")
            .map(String::as_str),
        Some("gemini-3-pro")
    );
    assert_eq!(saved.settings.agent_harness.as_deref(), Some("opencode"));

    // Escape closes the picker.
    rt.click("dock-model-picker");
    frames(&mut rt, 2);
    assert!(has_key(&rt, "model-picker-dialog-dialog"));
    rt.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    frames(&mut rt, 2);
    assert!(!has_key(&rt, "model-picker-dialog-dialog"));

    // OpenCode's mode is a dedicated Plan/Build selector, not a generic menu.
    assert!(has_key(&rt, "dock-mode-selector"));
    assert!(has_key(&rt, "dock-mode-plan"));
    assert!(has_key(&rt, "dock-mode-build"));
    assert!(!has_key(&rt, "dock-option-trigger-mode"));
    assert_eq!(
        rt.state
            .agent_ui
            .dock
            .as_ref()
            .unwrap()
            .selected_open_code_mode(),
        "plan"
    );
    rt.click("dock-mode-build");
    frames(&mut rt, 2);
    assert_eq!(
        rt.state
            .agent_ui
            .dock
            .as_ref()
            .unwrap()
            .selected_open_code_mode(),
        "build"
    );
    rt.click("dock-mode-plan");
    frames(&mut rt, 2);
    assert_eq!(
        rt.state
            .agent_ui
            .dock
            .as_ref()
            .unwrap()
            .selected_open_code_mode(),
        "plan"
    );

    // Dependent option menu opens and closes with Escape; no session yet -> choosing shows notice.
    rt.click("dock-option-trigger-thought_level");
    frames(&mut rt, 2);
    assert!(has_key(&rt, "dock-option-thought_level-choice-high"));
    rt.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    frames(&mut rt, 2);
    assert!(
        rt.state
            .agent_ui
            .dock
            .as_ref()
            .unwrap()
            .option_menu_open
            .is_none()
    );
    rt.click("dock-option-trigger-thought_level");
    frames(&mut rt, 2);
    rt.click("dock-option-thought_level-choice-high");
    frames(&mut rt, 2);
    assert!(
        rt.state
            .toasts
            .iter()
            .any(|toast| toast.title == "Start a chat first")
    );
}

#[test]
fn p3_opencode_mode_defaults_plan_and_applies_before_send() {
    let root = TempRoot::new("opencode-mode-open");
    let mut state = scene_state(root.path(), "dock-empty");
    let (client, rx) = AgentClient::test_channel();
    state.agent_ui.client = Some(client);
    {
        let dock = state.agent_ui.dock.as_ref().unwrap();
        assert_eq!(dock.selected_open_code_mode(), "plan");
        assert!(dock.has_open_code_mode_selector());
    }
    state.agent_ui.dock.as_mut().unwrap().composer = TextEdit::new("Start in plan");
    state.agent_send_prompt();
    let sent = rx.try_recv().expect("session.open request");
    let AgentCommand::Request {
        tag,
        method,
        params,
    } = sent;
    assert!(tag.ends_with(":open"), "tab-scoped open tag: {tag}");
    assert_eq!(method, "session.open");
    assert_eq!(params["configOptions"]["mode"], json!("plan"));

    // Selecting Build before the first prompt is sent as the desired mode.
    let mut state = scene_state(root.path(), "dock-empty");
    let (client, rx) = AgentClient::test_channel();
    state.agent_ui.client = Some(client);
    state.agent_set_open_code_mode("build");
    assert_eq!(
        state
            .agent_ui
            .dock
            .as_ref()
            .unwrap()
            .selected_open_code_mode(),
        "build"
    );
    state.agent_ui.dock.as_mut().unwrap().composer = TextEdit::new("Start in build");
    state.agent_send_prompt();
    let AgentCommand::Request { params, .. } = rx.try_recv().expect("session.open request");
    assert_eq!(params["configOptions"]["mode"], json!("build"));

    // A restored transcript cannot send yet, but selecting Build is applied when resumed.
    let mut state = scene_state(root.path(), "dock-empty");
    let (client, rx) = AgentClient::test_channel();
    state.agent_ui.client = Some(client);
    if let Some(dock) = &mut state.agent_ui.dock {
        dock.session_id = Some("sess_restored".into());
        dock.restored = true;
        dock.open_code_mode = "plan".into();
    }
    state.agent_set_open_code_mode("build");
    assert!(
        rx.try_recv().is_err(),
        "restored mode change must not call the host"
    );
    state.agent_ui.dock.as_mut().unwrap().composer = TextEdit::new("Resume in build");
    state.agent_send_prompt();
    let AgentCommand::Request { params, .. } = rx.try_recv().expect("resume open request");
    assert_eq!(params["resumeSessionId"], "sess_restored");
    assert_eq!(params["configOptions"]["mode"], json!("build"));
}

#[test]
fn p3_opencode_mode_live_switch_reverts_on_error_and_tracks_mode_update() {
    let root = TempRoot::new("opencode-mode-live");
    let mut state = scene_state(root.path(), "dock-empty");
    let (client, rx) = AgentClient::test_channel();
    state.agent_ui.client = Some(client);
    if let Some(dock) = &mut state.agent_ui.dock {
        dock.session_id = Some("sess_live".into());
        dock.restored = false;
    }
    state.agent_set_open_code_mode("build");
    assert_eq!(
        state
            .agent_ui
            .dock
            .as_ref()
            .unwrap()
            .selected_open_code_mode(),
        "build"
    );
    assert!(state.agent_ui.dock.as_ref().unwrap().mode_changing);
    let AgentCommand::Request {
        tag,
        method,
        params,
    } = rx.try_recv().expect("mode request");
    assert!(tag.ends_with(":mode"), "tab-scoped mode tag: {tag}");
    assert_eq!(method, "session.set_config_option");
    assert_eq!(params["sessionId"], "sess_live");
    assert_eq!(params["configId"], "mode");
    assert_eq!(params["value"], "build");

    let project_id = state.active_tab_id.clone().expect("active tab");
    state.handle_agent_background_event(AgentBackgroundEvent::Response {
        tag: format!("tab:{project_id}:mode"),
        result: Err(RpcError {
            code: -32033,
            message: "mode rejected".into(),
            data: None,
        }),
    });
    let dock = state.agent_ui.dock.as_ref().unwrap();
    assert_eq!(dock.selected_open_code_mode(), "plan");
    assert!(!dock.mode_changing);
    assert!(
        state
            .toasts
            .iter()
            .any(|toast| toast.title == "Could not switch agent mode")
    );

    state.agent_set_open_code_mode("build");
    let _ = rx.try_recv().expect("mode request");
    let mut options = state.agent_ui.dock.as_ref().unwrap().config_options.clone();
    for option in &mut options {
        if option.category.as_deref() == Some("mode") || option.id == "mode" {
            option.current_value = json!("build");
        }
    }
    state.handle_agent_background_event(AgentBackgroundEvent::Response {
        tag: format!("tab:{project_id}:mode"),
        result: Ok(json!({ "configOptions": options })),
    });
    let dock = state.agent_ui.dock.as_ref().unwrap();
    assert_eq!(dock.selected_open_code_mode(), "build");
    assert!(!dock.mode_changing);
    assert!(dock.config_options.iter().any(|option| {
        (option.category.as_deref() == Some("mode") || option.id == "mode")
            && option.current_string() == "build"
    }));

    state.handle_agent_background_event(AgentBackgroundEvent::Notification {
        method: "session.event".into(),
        params: json!({
            "sessionId": "sess_live",
            "event": { "type": "mode_update", "currentModeId": "plan" }
        }),
    });
    assert_eq!(
        state
            .agent_ui
            .dock
            .as_ref()
            .unwrap()
            .selected_open_code_mode(),
        "plan"
    );
}

#[test]
fn p3_opencode_mode_tabs_hydrate_restored_project_from_cached_catalog() {
    let root = TempRoot::new("opencode-restored-catalog");
    let mut state = state::test_state(root.path());
    let summary = state
        .store
        .create(NewProject {
            name: "Restored Mode Film".into(),
            aspect: Aspect::Landscape,
            fps: 30,
            duration: 8.0,
        })
        .expect("create project");
    fs::write(
        summary.dir.join(".framekit/agent.json"),
        serde_json::to_string_pretty(&json!({
            "schemaVersion": 1,
            "harness": "opencode",
            "model": "claude-opus-4-1",
            "sessionId": "sess_mode_restore",
            "updatedAt": "2026-12-27T10:00:00Z"
        }))
        .unwrap(),
    )
    .expect("agent meta");
    fs::create_dir_all(summary.dir.join(".framekit/sessions")).expect("sessions dir");
    let transcript = [
        r#"{"type":"user_prompt","text":"Plan the edit","attachments":[]}"#,
        r#"{"type":"message_chunk","text":"Here is the plan."}"#,
        r#"{"type":"turn_complete","stopReason":"end_turn"}"#,
    ]
    .join("\n");
    fs::write(
        summary
            .dir
            .join(".framekit/sessions/sess_mode_restore.jsonl"),
        transcript,
    )
    .expect("transcript");
    state.agent_ui.cards = agent_state::demo_cards();
    state.agent_ui.scanned = true;
    state.agent_ui.scanning = false;
    state.agent_ui.scan_attempted = true;
    state.agent_ui.agents_error = None;
    state.agent_ui.catalog = Some(agent_state::demo_catalog("opencode", 12));
    state.agent_ui.catalog_harness = Some("opencode".into());
    state.agent_ui.catalog_loading = false;
    let (client, rx) = AgentClient::test_channel();
    state.agent_ui.client = Some(client);
    state.reload_projects();
    state.open_project(summary.id());
    {
        let dock = state.agent_ui.dock.as_ref().expect("restored dock");
        assert!(dock.restored);
        assert_eq!(dock.harness.as_deref(), Some("opencode"));
        assert_eq!(dock.model.as_deref(), Some("claude-opus-4-1"));
        assert_eq!(dock.selected_open_code_mode(), "plan");
        assert!(
            dock.has_open_code_mode_selector(),
            "restored dock must hydrate mode options from the cached catalog"
        );
        assert!(dock.config_options.iter().any(|option| {
            (option.category.as_deref() == Some("mode") || option.id == "mode")
                && option.current_string() == "plan"
        }));
        assert!(dock.config_options.iter().any(|option| {
            (option.category.as_deref() == Some("model") || option.id == "model")
                && option.current_string() == "claude-opus-4-1"
        }));
    }
    assert!(
        rx.try_recv().is_err(),
        "a cached catalog hydrates the restored dock without refetching models"
    );

    let mut rt = runtime(state, (1440.0, 900.0), true);
    assert!(has_key(&rt, "dock-mode-selector"));
    assert!(has_key(&rt, "dock-mode-plan"));
    assert!(has_key(&rt, "dock-mode-build"));
    assert!(!has_key(&rt, "dock-option-trigger-mode"));
    assert!(has_text(&rt, "Model · Claude Opus 4.1"));

    // Build selected before resuming must be sent with the hydrated model and mode.
    rt.click("dock-mode-build");
    frames(&mut rt, 2);
    assert_eq!(
        rt.state
            .agent_ui
            .dock
            .as_ref()
            .unwrap()
            .selected_open_code_mode(),
        "build"
    );
    rt.state.agent_ui.dock.as_mut().unwrap().composer = TextEdit::new("Resume in build");
    frames(&mut rt, 1);
    rt.click("dock-send");
    let AgentCommand::Request {
        tag,
        method,
        params,
    } = rx.try_recv().expect("session.open request");
    assert!(tag.ends_with(":open"), "tab-scoped open tag: {tag}");
    assert_eq!(method, "session.open");
    assert_eq!(params["resumeSessionId"], json!("sess_mode_restore"));
    assert_eq!(params["configOptions"]["mode"], json!("build"));
    assert_eq!(params["configOptions"]["model"], json!("claude-opus-4-1"));
}

#[test]
fn p3_opencode_mode_tabs_hydrate_after_new_session_and_project_reopen() {
    let root = TempRoot::new("opencode-catalog-reopen");
    let mut state = scene_state(root.path(), "dock-mode-plan");
    let (client, rx) = AgentClient::test_channel();
    state.agent_ui.client = Some(client);
    {
        let dock = state.agent_ui.dock.as_mut().expect("demo dock");
        dock.session_id = Some("sess_live".into());
        dock.restored = false;
    }

    // A new session clears session config options; the cached catalog must restore them.
    state.agent_new_session();
    let AgentCommand::Request { method, .. } = rx.try_recv().expect("session.close request");
    assert_eq!(method, "session.close");
    {
        let dock = state.agent_ui.dock.as_ref().expect("dock");
        assert!(dock.session_id.is_none());
        assert!(dock.has_open_code_mode_selector());
        assert_eq!(dock.selected_open_code_mode(), "plan");
        assert!(
            dock.config_options.iter().any(|option| option.id == "mode"),
            "new session must rehydrate config options from the cached catalog"
        );
    }
    let mut rt = runtime(state, (1440.0, 900.0), true);
    assert!(has_key(&rt, "dock-mode-selector"));
    assert!(has_key(&rt, "dock-mode-plan"));
    assert!(has_key(&rt, "dock-mode-build"));
    assert!(has_text(&rt, "Model · Claude Sonnet 4.5"));

    // Leaving and re-entering the project with the catalog still cached must not lose options.
    rt.state.agent_leave_project();
    assert!(rt.state.agent_ui.dock.is_none());
    rt.state.agent_enter_project();
    frames(&mut rt, 2);
    let dock = rt.state.agent_ui.dock.as_ref().expect("reopened dock");
    assert_eq!(dock.harness.as_deref(), Some("opencode"));
    assert!(dock.has_open_code_mode_selector());
    assert_eq!(dock.selected_open_code_mode(), "plan");
    assert!(dock.config_options.iter().any(|option| option.id == "mode"));
    assert!(
        rx.try_recv().is_err(),
        "cached catalog should hydrate on reopen without refetching models"
    );
    assert!(has_key(&rt, "dock-mode-selector"));
    assert!(has_key(&rt, "dock-mode-plan"));
    assert!(has_key(&rt, "dock-mode-build"));
    assert!(has_text(&rt, "Model · Claude Sonnet 4.5"));
}

#[test]
fn p3_opencode_mode_selector_disabled_while_running() {
    let root = TempRoot::new("opencode-mode-running");
    let state = scene_state(root.path(), "dock-mode-running");
    let mut rt = runtime(state, (1440.0, 900.0), true);
    assert!(has_key(&rt, "dock-mode-selector"));
    assert_eq!(
        rt.state
            .agent_ui
            .dock
            .as_ref()
            .unwrap()
            .selected_open_code_mode(),
        "plan"
    );
    rt.click("dock-mode-build");
    frames(&mut rt, 2);
    assert_eq!(
        rt.state
            .agent_ui
            .dock
            .as_ref()
            .unwrap()
            .selected_open_code_mode(),
        "plan"
    );
}

#[test]
fn p3_chat_items_thought_tool_plan_permission_and_recovery_views() {
    let root = TempRoot::new("chat-items");
    let state = scene_state(root.path(), "dock-chat");
    let rt = runtime(state, (1440.0, 900.0), true);
    assert!(!has_key(&rt, "dock-empty"));
    assert_eq!(
        text_of(&rt, "chat-user-text-0"),
        "Make the opening scene feel like a product launch. Keep the headline bold and add a subtle mint accent."
    );
    assert!(has_text(&rt, "I'll update the headline in"));
    assert!(has_text(&rt, "Bold launch headline") || has_text(&rt, "launch headline"));
    assert!(has_key(&rt, "chat-thought-1"));
    assert_eq!(key_count_prefix(&rt, "chat-tool-"), 0);
    assert!(!has_text(&rt, "Set headline"));
    assert!(!has_text(&rt, "Edit index.html"));

    // Thinking is a plain non-expandable marker; raw reasoning text is never shown.
    assert!(!has_key(&rt, "chat-thought-toggle-1"));
    assert!(!has_key(&rt, "chat-thought-text-1"));
    assert!(!has_text(&rt, "paused GSAP timeline"));
    assert!(!has_text(&rt, "window.__timelines"));
    assert!(has_text(&rt, "Thinking"));
    // Internal filenames in assistant replies are scrubbed for display.
    assert!(!has_text(&rt, "index.html"));
    assert!(has_text(&rt, "the project files"));

    assert!(has_key(&rt, "chat-plan"));
    assert!(has_text(&rt, "Validate timings and render a draft preview"));
    assert!(has_text(&rt, "1840 / 128000 tokens"));
    assert!(has_key(&rt, "dock-send"));
    assert!(!has_key(&rt, "dock-stop"));

    // Permission card in a working turn.
    let root = TempRoot::new("permission-view");
    let state = scene_state(root.path(), "dock-permission");
    let rt = runtime(state, (1440.0, 900.0), true);
    assert!(has_key(&rt, "permission-card"));
    assert_eq!(
        text_of(&rt, "permission-message"),
        "Allow the agent to continue?"
    );
    assert!(!has_key(&rt, "permission-title"));
    assert!(!has_key(&rt, "permission-input"));
    assert!(!has_text(&rt, "Edit index.html"));
    assert!(!has_text(&rt, "Replace the headline"));
    assert!(has_key(&rt, "permission-allow-once"));
    assert!(has_key(&rt, "permission-allow-always"));
    assert!(has_key(&rt, "permission-deny"));
    assert!(has_key(&rt, "permission-dismiss"));
    assert!(has_text(
        &rt,
        "Always allow applies to this agent session only"
    ));
    assert!(has_key(&rt, "dock-stop"));

    // Streaming state shows the working mascot row with a rotating verb and Stop.
    let root = TempRoot::new("streaming-view");
    let state = scene_state(root.path(), "dock-streaming");
    let rt = runtime(state, (1440.0, 900.0), true);
    assert!(has_key(&rt, "dock-working"));
    assert!(has_key(&rt, "dock-working-mascot"));
    assert!(has_key(&rt, "dock-working-verb"));
    assert!(has_key(&rt, "dock-stop"));
    assert!(!has_text(&rt, "Agent is working…"));
    assert_eq!(text_of(&rt, "dock-working-verb"), "Accomplishing…");

    // Crash card redacts tokens/emails and offers Restart session.
    let root = TempRoot::new("crash-view");
    let state = scene_state(root.path(), "dock-crash");
    let mut rt = runtime(state, (1440.0, 900.0), true);
    assert!(has_text(&rt, "Agent error"));
    assert!(has_text(&rt, "Agent process exited unexpectedly (code 7)"));
    assert!(!has_text(&rt, "token [redacted]"));
    assert!(!has_text(&rt, "[redacted-email]"));
    assert!(!has_text(&rt, "fake harness crashed"));
    assert!(!has_text(&rt, "sk-secret"));
    assert!(!has_text(&rt, "test@example.com"));
    assert!(has_key(&rt, "dock-restart"));
    rt.click("dock-restart");
    frames(&mut rt, 3);
    assert!(rt.state.agent_ui.dock.as_ref().unwrap().items.is_empty());
    assert!(has_key(&rt, "dock-empty"));
}

#[test]
fn p3_dock_blocked_states_explain_next_actions() {
    for (scene, expected_button, expected_text) in [
        (
            "dock-signed-out",
            "dock-blocked-signin",
            "Sign in with claude auth login",
        ),
        ("dock-missing", "dock-blocked-copy-install", "Not installed"),
        (
            "dock-outdated",
            "dock-blocked-copy-update",
            "Update to 1.5.1+ (found 1.4.10)",
        ),
        (
            "dock-error",
            "dock-blocked-recheck",
            "temporary probe failure",
        ),
    ] {
        let root = TempRoot::new(&format!("blocked-{scene}"));
        let state = scene_state(root.path(), scene);
        let mut rt = runtime(state, (1440.0, 900.0), true);
        assert!(has_key(&rt, "dock-blocked"), "{scene}: blocked card");
        assert!(has_key(&rt, expected_button), "{scene}: {expected_button}");
        assert!(has_text(&rt, expected_text), "{scene}: {expected_text}");
        assert!(has_key(&rt, "dock-open-agents"));
        assert!(!has_text(&rt, "Phase 4"));
        assert!(!has_text(&rt, "HyperFrames"));
        if matches!(scene, "dock-missing" | "dock-outdated") {
            rt.click(expected_button);
            frames(&mut rt, 1);
            assert!(rt.take_copy_request().is_some(), "{scene}: copied command");
        }
    }

    // Signed-out guidance-only Codex card asks to sign in through the harness app.
    let root = TempRoot::new("blocked-codex");
    let mut state = scene_state(root.path(), "dock-signed-out");
    state.agent_ui.dock.as_mut().unwrap().harness = Some("codex".into());
    state.agent_ui.cards = agent_state::demo_cards();
    let codex = state
        .agent_ui
        .cards
        .iter_mut()
        .find(|card| card.id == "codex")
        .unwrap();
    codex.installed = true;
    codex.state = "signed_out".into();
    codex.version = Some("0.132.0".into());
    codex.path = Some("/opt/homebrew/bin/codex".into());
    codex.status_message = "Sign in with the Codex app or run codex login".into();
    codex.can_sign_in = false;
    let mut rt = runtime(state, (1440.0, 900.0), true);
    assert!(has_key(&rt, "dock-blocked-signin"));
    assert!(has_text(&rt, "How to sign in"));
    assert!(has_key(&rt, "dock-blocked-copy-signin"));
    rt.click("dock-blocked-copy-signin");
    frames(&mut rt, 1);
    assert_eq!(rt.take_copy_request().as_deref(), Some("codex login"));
}

#[test]
fn p3_transcript_restores_into_dock_without_a_live_host() {
    let root = TempRoot::new("transcript-restore");
    let mut state = state::test_state(root.path());
    let summary = state
        .store
        .create(NewProject {
            name: "Restored Film".into(),
            aspect: Aspect::Landscape,
            fps: 30,
            duration: 8.0,
        })
        .expect("create project");
    fs::write(
        summary.dir.join(".framekit/agent.json"),
        serde_json::to_string_pretty(&json!({
            "schemaVersion": 1,
            "harness": "opencode",
            "model": "model-pro",
            "sessionId": "sess_restore_1",
            "updatedAt": "2026-12-23T10:00:00Z"
        }))
        .unwrap(),
    )
    .expect("agent meta");
    fs::create_dir_all(summary.dir.join(".framekit/sessions")).expect("sessions dir");
    let lines = [
        r#"{"type":"user_prompt","text":"Restore this chat","attachments":[]}"#.to_string(),
        r#"{"type":"thought_chunk","text":"Looking at the restored files with GSAP."}"#.to_string(),
        r#"{"type":"message_chunk","text":"Restored **assistant** reply rendered with HyperFrames in `index.html`."}"#.to_string(),
        r#"{"type":"tool_call","toolCallId":"call_1","title":"Edit index.html","kind":"edit","status":"pending","rawInput":{"file":"index.html"}}"#.to_string(),
        r#"{"type":"tool_call_update","toolCallId":"call_1","status":"completed","rawOutput":{"ok":true}}"#.to_string(),
        r#"{"type":"permission_request","permissionId":"perm-1","toolCall":{"toolCallId":"call_1","title":"Edit index.html"},"options":[{"optionId":"allow-once","name":"Allow once","kind":"allow_once"}]}"#.to_string(),
        r#"{"type":"permission_resolved","permissionId":"perm-1","optionId":"allow-once","outcome":"selected"}"#.to_string(),
        r#"{"type":"plan","entries":[{"content":"Check timings","priority":"high","status":"completed"}]}"#.to_string(),
        r#"{"type":"usage","used":42,"size":1000}"#.to_string(),
        r#"{"type":"turn_complete","stopReason":"end_turn"}"#.to_string(),
        "not-valid-json".to_string(),
        String::new(),
    ];
    fs::write(
        summary.dir.join(".framekit/sessions/sess_restore_1.jsonl"),
        lines.join("\n"),
    )
    .expect("transcript");
    state.reload_projects();
    state.open_project(summary.id());
    let rt = runtime(state, (1440.0, 900.0), true);
    let dock = rt.state.agent_ui.dock.as_ref().expect("dock");
    assert_eq!(dock.session_id.as_deref(), Some("sess_restore_1"));
    assert_eq!(dock.model.as_deref(), Some("model-pro"));
    assert!(dock.restored);
    assert!(
        dock.pending_permissions.is_empty(),
        "old permissions do not resurface"
    );
    assert_eq!(dock.events.len(), 8);
    assert!(has_key(&rt, "chat-user-text-0"));
    assert_eq!(text_of(&rt, "chat-user-text-0"), "Restore this chat");
    assert!(has_text(&rt, "Restored **assistant** reply.") || has_text(&rt, "Restored"));
    assert!(has_text(&rt, "rendered with Framekit"));
    assert!(has_text(&rt, "the project files"));
    assert!(!has_text(&rt, "HyperFrames"));
    assert!(!has_text(&rt, "index.html"));
    assert!(!has_text(&rt, "GSAP"));
    assert!(has_key(&rt, "chat-thought-1"));
    // Restored thinking keeps only a plain marker, never its legacy text.
    assert!(!has_key(&rt, "chat-thought-toggle-1"));
    assert!(!has_key(&rt, "chat-thought-text-1"));
    assert!(!has_text(&rt, "Looking at the restored files"));
    assert!(
        dock.events
            .iter()
            .all(|event| !event.text_str().contains("Looking at the restored files")),
        "legacy thought text is stripped from in-memory events"
    );
    assert_eq!(key_count_prefix(&rt, "chat-tool-"), 0);
    assert!(!has_text(&rt, "Edit index.html"));
    assert!(has_key(&rt, "chat-plan"));
    assert!(has_text(&rt, "42 / 1000 tokens"));
    assert!(has_text(&rt, "Permission allowed"));
    assert!(has_key(&rt, "dock-notice"));
    assert!(has_text(&rt, "Restored transcript with 1 skipped line(s)."));
    assert!(has_key(&rt, "dock-composer"));
    assert!(has_text(&rt, "Resume & send"));
}

#[test]
fn p3_agent_response_mapping_updates_cards_notices_and_errors() {
    let root = TempRoot::new("responses");
    let mut state = state::test_state(root.path());
    state.agent_ui.cards = agent_state::demo_cards();

    // Successful terminal sign-in response.
    assert!(
        state.handle_agent_background_event(AgentBackgroundEvent::Response {
            tag: "signin:claude".into(),
            result: Ok(json!({
                "started": true,
                "mode": "terminal",
                "displayCommand": "claude auth login"
            })),
        })
    );
    assert!(
        state
            .toasts
            .iter()
            .any(|toast| toast.title == "Terminal opened for sign-in")
    );

    // Guidance-only sign-in (Codex) sets a persistent notice.
    state.handle_agent_background_event(AgentBackgroundEvent::Response {
        tag: "signin:codex".into(),
        result: Ok(json!({
            "started": false,
            "mode": "guidance",
            "displayCommand": "codex login"
        })),
    });
    assert!(
        state
            .agent_ui
            .notice
            .as_deref()
            .is_some_and(|notice| notice.contains("codex login"))
    );

    // Locate errors surface the reason from error.data.message.
    state.handle_agent_background_event(AgentBackgroundEvent::Response {
        tag: "locate:codex".into(),
        result: Err(RpcError {
            code: -32602,
            message: "invalid params".into(),
            data: Some(json!({ "message": "Not a valid Codex executable: /tmp/nope" })),
        }),
    });
    assert_eq!(
        state.agent_ui.agents_error.as_deref(),
        Some("Not a valid Codex executable: /tmp/nope")
    );

    // harness.updated notification replaces the matching card and recomputes setup.
    let mut updated = agent_state::demo_cards()
        .into_iter()
        .find(|card| card.id == "claude")
        .unwrap();
    updated.state = "ready".into();
    updated.status_message = "Connected · 12 models".into();
    updated.model_count = 12;
    state.handle_agent_background_event(AgentBackgroundEvent::Notification {
        method: "harness.updated".into(),
        params: json!({ "card": updated }),
    });
    assert_eq!(state.agent_card("claude").unwrap().state, "ready");
    assert!(state.setup.agent.ready);

    // Models response applies catalog options to the selected dock without a live session.
    state.agent_ui.dock = Some(agent_state::AgentDock::new(
        "p1".into(),
        root.path().join("p1"),
    ));
    state.agent_ui.dock.as_mut().unwrap().harness = Some("opencode".into());
    state.handle_agent_background_event(AgentBackgroundEvent::Response {
        tag: "models:opencode".into(),
        result: Ok(serde_json::to_value(agent_state::demo_catalog("opencode", 7)).unwrap()),
    });
    let dock = state.agent_ui.dock.as_ref().unwrap();
    assert_eq!(dock.model.as_deref(), Some("claude-sonnet-4-5"));
    assert!(
        dock.config_options
            .iter()
            .any(|option| option.id == "model" && option.options.len() == 7)
    );
    assert_eq!(state.agent_card("opencode").unwrap().model_count, 7);

    // Auth-required model failure flips the card to signed-out.
    state.handle_agent_background_event(AgentBackgroundEvent::Response {
        tag: "models:claude".into(),
        result: Err(RpcError {
            code: crate::agent::AGENT_AUTH_REQUIRED,
            message: "Sign in with Claude Code first.".into(),
            data: None,
        }),
    });
    assert_eq!(state.agent_card("claude").unwrap().state, "signed_out");
}

// ---------------------------------------------------------------------------
// Real desktop → agent-host roundtrip using the fake ACP harness
// ---------------------------------------------------------------------------

fn find_node() -> Option<String> {
    let output = std::process::Command::new("which")
        .arg("node")
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if path.is_empty() { None } else { Some(path) }
}

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

#[cfg(unix)]
fn make_fake_harness(root: &Path, node: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;

    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../services/runtime/test/fixtures/fake-harness.mjs");
    let fixture = fs::canonicalize(&fixture).expect("fake harness fixture");
    let auth_file = root.join("fake-opencode-auth.txt");
    fs::write(&auth_file, "authenticated").expect("auth file");
    let wrapper = root.join("fake-opencode");
    let received_file = root.join("received.jsonl");
    let script = format!(
        "#!/bin/sh\nexport FAKE_HARNESS_VERSION='2.6.7'\nexport FAKE_AUTH_STATE_FILE={}\nexport FAKE_RECEIVED_FILE={}\nexec {} {} \"$@\"\n",
        shell_quote(&auth_file.display().to_string()),
        shell_quote(&received_file.display().to_string()),
        shell_quote(node),
        shell_quote(&fixture.display().to_string()),
    );
    fs::write(&wrapper, script).expect("wrapper script");
    let mut permissions = fs::metadata(&wrapper).expect("metadata").permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(&wrapper, permissions).expect("chmod wrapper");
    wrapper
}

#[cfg(unix)]
#[test]
fn p3_desktop_agent_host_roundtrip_streams_permissions_catalog_switch_and_restart() {
    let Some(node) = find_node() else {
        eprintln!("skipping desktop agent-host roundtrip: node not on PATH");
        return;
    };
    let root = TempRoot::new("roundtrip");
    let wrapper = make_fake_harness(root.path(), &node);

    let mut state = state::test_state(root.path());
    let summary = state
        .store
        .create(NewProject {
            name: "Agent Film".into(),
            aspect: Aspect::Landscape,
            fps: 30,
            duration: 6.0,
        })
        .expect("create project");
    state
        .settings
        .harness_overrides
        .insert("opencode".into(), wrapper.display().to_string());
    state.persist_settings();
    state.reload_projects();
    state.open_project(summary.id());
    let mut rt = runtime(state, (1440.0, 900.0), true);
    rt.poll = Some(state::poll);

    // Scan detects the fake harness via the manual override and loads its models.
    let ready = pump(&mut rt, 45_000, |state| {
        state
            .agent_card("opencode")
            .is_some_and(|card| card.is_ready())
            && state.agent_ui.catalog.is_some()
            && state
                .agent_ui
                .dock
                .as_ref()
                .is_some_and(|dock| dock.harness.as_deref() == Some("opencode"))
    });
    assert!(
        ready,
        "opencode should become ready: cards={:?} catalog={:?} dock={:?} err={:?}",
        rt.state
            .agent_ui
            .cards
            .iter()
            .map(|c| (&c.id, &c.state, &c.status_message))
            .collect::<Vec<_>>(),
        rt.state.agent_ui.catalog,
        rt.state.agent_ui.dock.as_ref().map(|d| (
            d.harness.clone(),
            d.model.clone(),
            d.error.clone()
        )),
        rt.state.agent_ui.agents_error,
    );
    let card = rt.state.agent_card("opencode").cloned().unwrap();
    assert_eq!(card.version.as_deref(), Some("2.6.7"));
    assert_eq!(card.model_count, 2);
    assert_eq!(card.current_model.as_deref(), Some("model-fast"));
    assert!(has_key(&rt, "agent-dock"));
    assert!(has_key(&rt, "dock-model-picker"));
    assert!(has_key(&rt, "dock-send"));
    assert!(has_text(&rt, "Chat with OpenCode"));
    assert!(has_key(&rt, "dock-mode-selector"));
    assert!(has_key(&rt, "dock-mode-plan"));
    assert!(has_key(&rt, "dock-mode-build"));
    assert!(!has_key(&rt, "dock-option-trigger-mode"));
    let dock = rt.state.agent_ui.dock.as_ref().unwrap();
    assert_eq!(
        dock.selected_open_code_mode(),
        "plan",
        "new OpenCode sessions default to plan even when the catalog reports another mode"
    );
    assert!(has_text(
        &rt,
        "The agent edits your project files directly; Framekit watches for changes and refreshes the preview."
    ));
    // Turn 1: send a prompt; fake harness asks for permission; allow once.
    rt.state.agent_ui.dock.as_mut().unwrap().composer = TextEdit::new("Make a title");
    frames(&mut rt, 1);
    rt.click("dock-send");
    let got_permission = pump(&mut rt, 30_000, |state| {
        state
            .agent_ui
            .dock
            .as_ref()
            .is_some_and(|dock| dock.current_permission().is_some())
    });
    assert!(
        got_permission,
        "permission request should arrive; dock={:?}",
        rt.state
            .agent_ui
            .dock
            .as_ref()
            .map(|d| (&d.running, &d.error, &d.items))
    );
    frames(&mut rt, 1);
    assert!(has_key(&rt, "permission-card"));
    assert!(has_text(&rt, "Allow the agent to continue?"));
    assert!(!has_key(&rt, "permission-title"));
    assert!(!has_key(&rt, "permission-input"));
    assert!(!has_text(&rt, "Edit index.html"));
    assert!(has_text(&rt, "Allow once"));
    assert!(has_key(&rt, "dock-stop"));
    let dock = rt.state.agent_ui.dock.as_ref().unwrap();
    assert!(dock.running);
    rt.click("permission-allow-once");
    let turn_done = pump(&mut rt, 30_000, |state| {
        state
            .agent_ui
            .dock
            .as_ref()
            .is_some_and(|dock| !dock.running && !dock.stopping)
    });
    assert!(
        turn_done,
        "turn should complete after allow: {:?}",
        rt.state
            .agent_ui
            .dock
            .as_ref()
            .map(|d| (&d.error, &d.items))
    );
    frames(&mut rt, 2);
    let dock = rt.state.agent_ui.dock.as_ref().unwrap();
    assert!(dock.error.is_none(), "unexpected error: {:?}", dock.error);
    assert!(dock.current_permission().is_none());
    assert!(dock.items.iter().any(
        |item| matches!(item, ChatItem::Assistant { text } if text.contains("Updated the headline"))
    ));
    assert!(
        dock.items
            .iter()
            .any(|item| matches!(item, ChatItem::Plan { .. }))
    );
    assert!(
        dock.items
            .iter()
            .any(|item| matches!(item, ChatItem::Usage { .. }))
    );
    assert!(dock.events.iter().any(|event| event.event_type == "usage"
        && event.used == Some(120)
        && event.size == Some(128_000)));
    assert!(has_text(&rt, "Updated the headline"));
    assert_eq!(key_count_prefix(&rt, "chat-tool-"), 0);
    assert!(has_key(&rt, "dock-send"));
    let received_file = root.path().join("received.jsonl");
    let prompt_modes = |path: &Path| -> Vec<String> {
        fs::read_to_string(path)
            .unwrap_or_default()
            .lines()
            .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
            .filter(|entry| entry["method"] == "prompt")
            .filter_map(|entry| entry["mode"].as_str().map(str::to_string))
            .collect()
    };
    assert_eq!(
        prompt_modes(&received_file).first().map(String::as_str),
        Some("plan"),
        "first OpenCode prompt must run in plan mode"
    );
    assert_eq!(
        rt.state
            .agent_ui
            .dock
            .as_ref()
            .unwrap()
            .selected_open_code_mode(),
        "plan"
    );
    // Transcript and project metadata are on disk.
    let journal = summary.dir.join(".framekit/agent.json");
    let journal_text = fs::read_to_string(&journal).expect("agent.json");
    let meta: serde_json::Value = serde_json::from_str(&journal_text).unwrap();
    assert_eq!(meta["harness"], "opencode");
    let session_id = meta["sessionId"].as_str().expect("session id").to_string();
    let transcript_path = summary
        .dir
        .join(".framekit/sessions")
        .join(format!("{session_id}.jsonl"));
    let transcript_text = fs::read_to_string(&transcript_path).expect("transcript");
    assert!(transcript_text.contains("\"type\":\"permission_resolved\""));
    assert!(transcript_text.contains("\"type\":\"user_prompt\""));
    assert!(transcript_text.contains("Make a title"));
    assert!(!transcript_text.contains("ghp_fakeSecretToken1234567890"));
    // Turn 2: switch model via the searchable picker; dependent options update live.
    rt.click("dock-model-picker");
    frames(&mut rt, 2);
    assert!(has_key(&rt, "model-picker-dialog-dialog"));
    rt.click("model-option-model-pro");
    let switched = pump(&mut rt, 5_000, |state| {
        state.agent_ui.dock.as_ref().is_some_and(|dock| {
            dock.model.as_deref() == Some("model-pro")
                && dock.config_options.iter().any(|option| {
                    option.category.as_deref() == Some("model")
                        && option.current_string() == "model-pro"
                })
                && dock.config_options.iter().any(|option| {
                    option.category.as_deref() == Some("thought_level")
                        && option.options.iter().any(|choice| choice.value == "high")
                })
        })
    });
    assert!(
        switched,
        "model switch should apply and update dependent options: {:?}",
        rt.state
            .agent_ui
            .dock
            .as_ref()
            .map(|d| (&d.model, &d.config_options, &d.error))
    );
    assert!(has_text(&rt, "Model · Fake Pro"));
    let saved = SettingsStore::new(root.path().join("settings.json")).load();
    assert_eq!(
        saved
            .settings
            .agent_models
            .get("opencode")
            .map(String::as_str),
        Some("model-pro")
    );

    // Dependent option (Thinking: high) applies to the live session.
    rt.click("dock-option-trigger-thought_level");
    frames(&mut rt, 2);
    rt.click("dock-option-thought_level-choice-high");
    let thought_switched = pump(&mut rt, 5_000, |state| {
        state.agent_ui.dock.as_ref().is_some_and(|dock| {
            dock.config_options.iter().any(|option| {
                option.category.as_deref() == Some("thought_level")
                    && option.current_string() == "high"
            })
        })
    });
    assert!(
        thought_switched,
        "thinking option should switch: {:?}",
        rt.state
            .agent_ui
            .dock
            .as_ref()
            .map(|d| (&d.config_options, &d.error))
    );

    // Switch to Build through the composer selector; applies to the live session.
    rt.click("dock-mode-build");
    let mode_switched = pump(&mut rt, 5_000, |state| {
        state.agent_ui.dock.as_ref().is_some_and(|dock| {
            dock.selected_open_code_mode() == "build"
                && !dock.mode_changing
                && dock.config_options.iter().any(|option| {
                    (option.category.as_deref() == Some("mode") || option.id == "mode")
                        && option.current_string() == "build"
                })
        })
    });
    assert!(
        mode_switched,
        "mode selector should switch the live session: {:?}",
        rt.state.agent_ui.dock.as_ref().map(|d| (
            &d.open_code_mode,
            &d.mode_changing,
            &d.config_options,
            &d.error
        ))
    );

    // Turn 3: dismiss a permission with Escape (cancelled outcome).
    rt.state.agent_ui.dock.as_mut().unwrap().composer = TextEdit::new("Second turn");
    frames(&mut rt, 1);
    rt.click("dock-send");
    assert!(pump(&mut rt, 10_000, |state| {
        state
            .agent_ui
            .dock
            .as_ref()
            .is_some_and(|dock| dock.current_permission().is_some())
    }));
    frames(&mut rt, 1);
    rt.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    let declined = pump(&mut rt, 10_000, |state| {
        state.agent_ui.dock.as_ref().is_some_and(|dock| {
            !dock.running
                && dock.items.iter().any(|item| {
                    matches!(item, ChatItem::Assistant { text } if text.contains("Permission was declined"))
                })
        })
    });
    assert!(
        declined,
        "dismissed permission should decline and finish the turn: {:?}",
        rt.state
            .agent_ui
            .dock
            .as_ref()
            .map(|d| (&d.error, &d.items))
    );
    assert_eq!(
        prompt_modes(&received_file).last().map(String::as_str),
        Some("build"),
        "prompt after selecting build must run in build mode"
    );
    // Turn 4: crash the harness; error card + redacted stderr; restart clears the session.
    rt.state.agent_ui.dock.as_mut().unwrap().composer = TextEdit::new("Please [crash] now");
    frames(&mut rt, 1);
    rt.click("dock-send");
    let crashed = pump(&mut rt, 10_000, |state| {
        state
            .agent_ui
            .dock
            .as_ref()
            .is_some_and(|dock| dock.error.is_some() && !dock.running)
    });
    assert!(
        crashed,
        "crash should surface as an error: {:?}",
        rt.state
            .agent_ui
            .dock
            .as_ref()
            .map(|d| (&d.error, &d.items))
    );
    frames(&mut rt, 2);
    assert!(has_text(&rt, "Agent error"));
    assert!(!has_text(&rt, "token [redacted]"));
    assert!(!has_text(&rt, "fake harness crashed"));
    assert!(!has_text(&rt, "sk-secret1234567890"));
    assert!(!has_text(&rt, "test@example.com"));
    assert!(has_key(&rt, "dock-restart"));
    rt.click("dock-restart");
    frames(&mut rt, 3);
    let dock = rt.state.agent_ui.dock.as_ref().unwrap();
    assert!(dock.session_id.is_none());
    assert!(dock.items.is_empty());
    assert!(!dock.running);
    assert_eq!(dock.selected_open_code_mode(), "plan");
    assert!(has_key(&rt, "dock-empty"));
    // Going back keeps the project tab open; closing that tab and reopening
    // from the library restores the transcript and resumes the persisted session.
    rt.click("workspace-back");
    frames(&mut rt, 4);
    assert_eq!(rt.state.screen, Screen::Home);
    assert!(rt.state.agent_ui.dock.is_none());
    assert!(
        rt.state.tabs.iter().any(|tab| tab.id == summary.id()),
        "back keeps the project tab open"
    );
    rt.click(&format!("tab-close-{}", summary.id()));
    frames(&mut rt, 4);
    assert!(rt.state.tabs.is_empty());
    let open_key = format!("project-open-{}", summary.id());
    rt.click(&open_key);
    frames(&mut rt, 4);
    assert!(rt.state.agent_ui.dock.is_some());
    assert_eq!(rt.state.screen, Screen::Project);
    let dock = rt.state.agent_ui.dock.as_ref().unwrap();
    assert!(dock.restored, "dock should restore the transcript");
    assert_eq!(dock.session_id.as_deref(), Some(session_id.as_str()));
    assert!(!dock.items.is_empty());
    assert!(
        dock.items.iter().any(
            |item| matches!(item, ChatItem::User { text, .. } if text.contains("Make a title"))
        )
    );
    assert!(dock.items.iter().any(
        |item| matches!(item, ChatItem::Assistant { text } if text.contains("Updated the headline"))
    ));
    assert!(has_text(&rt, "Agent error"));
    rt.state.agent_ui.dock.as_mut().unwrap().composer = TextEdit::new("Resume and continue");
    frames(&mut rt, 1);
    rt.click("dock-send");
    assert!(pump(&mut rt, 10_000, |state| {
        state
            .agent_ui
            .dock
            .as_ref()
            .is_some_and(|dock| dock.current_permission().is_some())
    }));
    frames(&mut rt, 1);
    rt.click("permission-deny");
    let resumed_done = pump(&mut rt, 10_000, |state| {
        state.agent_ui.dock.as_ref().is_some_and(|dock| {
            !dock.running
                && dock
                    .events
                    .iter()
                    .filter(|event| event.event_type == "user_prompt")
                    .count()
                    >= 3
        })
    });
    assert!(
        resumed_done,
        "resumed session should accept a new turn: {:?}",
        rt.state
            .agent_ui
            .dock
            .as_ref()
            .map(|d| (&d.error, &d.items, &d.session_id))
    );
    let dock = rt.state.agent_ui.dock.as_ref().unwrap();
    assert!(!dock.restored);
    assert_eq!(dock.session_id.as_deref(), Some(session_id.as_str()));
    assert_eq!(dock.selected_open_code_mode(), "plan");
    assert!(has_text(&rt, "Permission was declined"));
    assert_eq!(
        prompt_modes(&received_file).last().map(String::as_str),
        Some("plan"),
        "resumed transcript must default back to plan"
    );
}

#[test]
fn p3_dock_working_scenes_show_pinned_mascot_and_verb_at_both_sizes_and_narrow_dock() {
    for size in [(1440.0, 900.0), (1120.0, 720.0)] {
        for scene in ["dock-working", "dock-working-narrow"] {
            let root = TempRoot::new(&format!("{scene}-{}", size.0 as u32));
            let state = scene_state(root.path(), scene);
            let rt = runtime(state, size, true);
            assert!(has_key(&rt, "dock-working"), "{scene}: working row");
            assert!(has_key(&rt, "dock-working-mascot"), "{scene}: mascot");
            assert!(has_key(&rt, "dock-working-verb"), "{scene}: verb");
            assert_eq!(
                text_of(&rt, "dock-working-verb"),
                "Beaming…",
                "{scene}: pinned clock verb"
            );
            assert!(!has_text(&rt, "Agent is working…"));
            let [x, y, w, h] = rect(&rt, "dock-working");
            assert!(
                x >= 0.0 && y >= 0.0 && x + w <= size.0 + 0.5 && y + h <= size.1 + 0.5,
                "{scene}: working row overflows: {x},{y} {w}x{h}"
            );
            let [mx, my, mw, mh] = rect(&rt, "dock-working-mascot");
            assert!(
                mx >= x - 0.5 && my >= y - 0.5 && mx + mw <= x + w + 0.5 && my + mh <= y + h + 0.5,
                "{scene}: mascot escapes working row: {mx},{my} {mw}x{mh}"
            );
            let [dx, _, dw, _] = rect(&rt, "agent-dock");
            if scene == "dock-working-narrow" {
                assert_eq!(dw, 300.0, "narrow scene uses the 300 px dock");
            } else {
                assert_eq!(dw, 360.0, "default scene uses the 360 px dock");
            }
            assert!(dx >= 0.0 && dx + dw <= size.0 + 0.5);
        }
    }
}

#[test]
fn p3_working_row_stopping_state_and_animation_poll() {
    let root = TempRoot::new("working-poll");
    let mut state = scene_state(root.path(), "dock-working");
    crate::agent_mascot::note_system_reduced_motion(false);
    assert_eq!(
        state.working_clock(),
        crate::agent_mascot::WORKING_SCENE_CLOCK
    );
    assert!(state.poll_working_animation());
    // Pinned clock keeps the same frame; poll does not churn the scene.
    assert!(!state.poll_working_animation());

    state.working_clock_override = None;
    state.clock = 0.252;
    assert!(state.poll_working_animation());
    let first = state.working_sample.expect("sample");
    assert_eq!(first.cell, 11, "hop apex uses the sparkle reaction");
    assert!(first.dy_tenths < -40, "hop is airborne: {first:?}");
    assert!(!state.poll_working_animation(), "same clock = same frame");
    state.clock = 0.75;
    assert!(state.poll_working_animation());
    let landed = state.working_sample.expect("sample");
    assert_ne!(landed, first);
    assert_eq!(landed.cell, 3, "grounded look-left after the first hop");
    assert!(landed.sy_percent < 100, "landing squash");

    // Collapsing the dock hides the row and stops animation updates.
    state.settings.agent_dock_collapsed = true;
    assert!(
        state.poll_working_animation(),
        "clearing the sample is a change"
    );
    assert!(state.working_sample.is_none());
    state.clock = 2.0;
    assert!(!state.poll_working_animation());
    state.settings.agent_dock_collapsed = false;

    // Only the visible Project screen animates.
    state.screen = Screen::Home;
    assert!(!state.poll_working_animation());
    state.screen = Screen::Project;
    assert!(
        state.poll_working_animation(),
        "sample re-created after return"
    );

    // Stopping freezes on the calm center frame and swaps the label.
    state.agent_ui.dock.as_mut().unwrap().stopping = true;
    assert!(state.poll_working_animation());
    let stopping = state.working_sample.expect("stopping sample");
    assert_eq!(stopping.cell, crate::agent_mascot::LOOK_CENTER);
    assert_eq!(stopping.transform(), [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);

    // A stopped / idle dock does not keep animating.
    state.agent_ui.dock.as_mut().unwrap().running = false;
    state.agent_ui.dock.as_mut().unwrap().stopping = false;
    assert!(state.poll_working_animation(), "clears sample when idle");
    state.clock = 3.0;
    assert!(!state.poll_working_animation());

    // View test for Stopping… label on the calm frame.
    let root = TempRoot::new("working-stopping");
    let mut state = scene_state(root.path(), "dock-working");
    state.agent_ui.dock.as_mut().unwrap().stopping = true;
    let rt = runtime(state, (1440.0, 900.0), true);
    assert!(has_key(&rt, "dock-working-mascot"));
    assert_eq!(text_of(&rt, "dock-working-verb"), "Stopping…");
}
