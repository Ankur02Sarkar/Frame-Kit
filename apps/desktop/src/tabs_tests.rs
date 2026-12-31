//! Multi-project tab strip tests: per-tab state, switching, persistence, closing and scrolling.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use framekit_core::paths::Paths;
use framekit_core::project::{Aspect, NewProject, ProjectSummary};
use framekit_core::settings::{Screen, SettingsStore};
use rune::{Env, Runtime, TextEdit};
use serde_json::json;

use crate::agent::{AgentBackgroundEvent, AgentClient, AgentCommand, HarnessCard};
use crate::media::{BackgroundEvent, MediaClient, MediaCommand};
use crate::state::{self, AppState, Startup};
use crate::views;
use crate::workspace::install_fake_engine;

struct TempRoot(PathBuf);

impl TempRoot {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "framekit-tabs-{label}-{}-{}",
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

fn frames(rt: &mut Runtime<AppState>, count: usize) {
    for _ in 0..count {
        rt.frame(1.0 / 30.0);
    }
}

fn has_key(rt: &Runtime<AppState>, key: &str) -> bool {
    rt.elements()
        .into_iter()
        .any(|element| !element.exiting && element.key.as_deref() == Some(key))
}

fn rect(rt: &Runtime<AppState>, key: &str) -> [f32; 4] {
    rt.presented(key)
        .map(|(rect, _)| rect)
        .unwrap_or_else(|| panic!("missing layout rect for {key}"))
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

fn create_project(state: &mut AppState, name: &str) -> ProjectSummary {
    let summary = state
        .store
        .create(NewProject {
            name: name.into(),
            aspect: Aspect::Landscape,
            fps: 30,
            duration: 8.0,
        })
        .expect("create project");
    state.reload_projects();
    state.find_project(summary.id()).cloned().unwrap_or(summary)
}

fn drain_agent(rx: &std::sync::mpsc::Receiver<AgentCommand>) -> Vec<(String, String)> {
    let mut out = Vec::new();
    while let Ok(AgentCommand::Request { tag, method, .. }) = rx.try_recv() {
        out.push((tag, method));
    }
    out
}

#[test]
fn tabs_open_switch_preserves_state_and_keeps_background_session_alive() {
    let root = TempRoot::new("preserve");
    let mut state = state::test_state(root.path());
    let (client, rx) = AgentClient::test_channel();
    state.agent_ui.client = Some(client);

    let first = create_project(&mut state, "First Film");
    let second = create_project(&mut state, "Second Film");
    let first_id = first.id().to_string();
    let second_id = second.id().to_string();

    state.open_project(&first_id);
    assert_eq!(state.active_tab_id.as_deref(), Some(first_id.as_str()));
    assert_eq!(state.tabs.len(), 1);
    assert_eq!(
        state.workspace.as_ref().map(|ws| ws.project_id.as_str()),
        Some(first_id.as_str())
    );
    {
        let dock = state.agent_ui.dock.as_mut().expect("dock");
        dock.composer = TextEdit::new("draft for first");
        dock.session_id = Some("sess_first".into());
        dock.restored = false;
    }
    state.timeline.selection_timecode = true;
    if let Some(ws) = state.workspace.as_mut() {
        ws.time = 3.25;
    }
    assert!(drain_agent(&rx).is_empty());

    // Opening a second project packs the first tab without closing its session.
    state.open_project(&second_id);
    assert_eq!(state.active_tab_id.as_deref(), Some(second_id.as_str()));
    assert_eq!(state.tabs.len(), 2);
    assert_eq!(
        state.tabs[0]
            .state
            .as_ref()
            .and_then(|tab| tab.dock.as_ref())
            .map(|dock| dock.composer.text.as_str()),
        Some("draft for first")
    );
    assert!(
        !drain_agent(&rx)
            .iter()
            .any(|(_, method)| method == "session.close"),
        "switching tabs must not close the background session"
    );
    {
        let dock = state.agent_ui.dock.as_mut().expect("dock");
        dock.composer = TextEdit::new("draft for second");
        dock.session_id = Some("sess_second".into());
        dock.restored = false;
    }
    state.timeline.selection_timecode = false;

    // Switching back restores everything.
    assert!(state.activate_tab(&first_id));
    assert_eq!(state.active_tab_id.as_deref(), Some(first_id.as_str()));
    let dock = state.agent_ui.dock.as_ref().expect("dock restored");
    assert_eq!(dock.composer.text, "draft for first");
    assert_eq!(dock.session_id.as_deref(), Some("sess_first"));
    assert!(state.timeline.selection_timecode);
    assert_eq!(state.workspace.as_ref().unwrap().time, 3.25);
    assert!(
        !drain_agent(&rx)
            .iter()
            .any(|(_, method)| method == "session.close"),
        "switching back must not close the active session"
    );

    // Navigating Home packs the active tab and keeps every tab alive.
    state.navigate(Screen::Home);
    assert_eq!(state.screen, Screen::Home);
    assert!(state.active_tab_id.is_none());
    assert!(state.agent_ui.dock.is_none());
    assert_eq!(state.tabs.len(), 2);
    assert!(state.tabs.iter().all(|tab| tab.state.is_some()));
    assert!(drain_agent(&rx).is_empty());

    // Activating a background tab from Home resumes its project screen.
    assert!(state.activate_tab(&second_id));
    assert_eq!(state.screen, Screen::Project);
    assert_eq!(
        state.agent_ui.dock.as_ref().unwrap().composer.text,
        "draft for second"
    );
    assert_eq!(
        state.workspace.as_ref().map(|ws| ws.project_id.as_str()),
        Some(second_id.as_str())
    );

    // Opening an already-open project focuses its tab instead of duplicating it.
    state.reload_projects();
    state.open_project(&first_id);
    assert_eq!(state.tabs.len(), 2);
    assert_eq!(state.active_tab_id.as_deref(), Some(first_id.as_str()));
    assert_eq!(
        state.agent_ui.dock.as_ref().unwrap().composer.text,
        "draft for first"
    );

    // Closing an inactive tab sends session.close for that tab's live session only.
    drain_agent(&rx);
    state.close_tab(&second_id);
    assert_eq!(state.tabs.len(), 1);
    assert!(state.tabs.iter().all(|tab| tab.id == first_id));
    let closed = drain_agent(&rx);
    assert!(
        closed.iter().any(|(_, method)| method == "session.close"),
        "closing the packed tab closes its live session: {closed:?}"
    );

    // Closing the active (last) tab returns Home and leaves no tabs.
    state.close_tab(&first_id);
    assert!(state.tabs.is_empty());
    assert_eq!(state.screen, Screen::Home);
    assert!(state.agent_ui.dock.is_none());
    assert!(state.workspace.is_none());
}

#[test]
fn tabs_persist_open_list_and_active_tab_across_restart() {
    let root = TempRoot::new("persist");
    let paths = Paths::at(root.path());
    let settings_store = SettingsStore::new(paths.settings_path());
    let mut state = state::test_state(root.path());
    let first = create_project(&mut state, "Saved First");
    let second = create_project(&mut state, "Saved Second");
    let first_id = first.id().to_string();
    let second_id = second.id().to_string();
    state.open_project(&first_id);
    state.open_project(&second_id);
    state.agent_ui.dock.as_mut().unwrap().composer = TextEdit::new("unsent draft");

    let saved = settings_store.load().settings;
    assert_eq!(saved.open_tabs, vec![first_id.clone(), second_id.clone()]);
    assert_eq!(saved.active_tab_id.as_deref(), Some(second_id.as_str()));

    // Home screen with open tabs keeps the tab list but no active tab.
    state.navigate(Screen::Home);
    let saved = settings_store.load().settings;
    assert_eq!(saved.open_tabs, vec![first_id.clone(), second_id.clone()]);
    assert_eq!(saved.active_tab_id, None);
    assert_eq!(saved.last_screen, Screen::Home);

    // Restart on Home restores the tabs dormant.
    let restored = AppState::bootstrap(Startup {
        paths: paths.clone(),
        app_resources: None,
        settings: saved,
        warning: None,
    });
    assert_eq!(restored.screen, Screen::Home);
    assert_eq!(
        restored
            .tabs
            .iter()
            .map(|tab| tab.id.clone())
            .collect::<Vec<_>>(),
        vec![first_id.clone(), second_id.clone()]
    );
    assert!(restored.active_tab_id.is_none());
    assert!(restored.tabs.iter().all(|tab| tab.state.is_none()));

    // Restart while a project tab is active restores that tab's workspace.
    let mut state = restored;
    state.activate_tab(&second_id);
    state.persist_tab_settings();
    let saved = settings_store.load().settings;
    assert_eq!(saved.active_tab_id.as_deref(), Some(second_id.as_str()));
    let restored = AppState::bootstrap(Startup {
        paths,
        app_resources: None,
        settings: saved,
        warning: None,
    });
    assert_eq!(restored.screen, Screen::Project);
    assert_eq!(restored.active_tab_id.as_deref(), Some(second_id.as_str()));
    assert_eq!(
        restored.selected.as_ref().map(|p| p.id().to_string()),
        Some(second_id.clone())
    );
    assert!(restored.workspace.is_some());
    assert!(restored.agent_ui.dock.is_some());
    assert_eq!(
        restored.workspace.as_ref().map(|ws| ws.project_id.as_str()),
        Some(second_id.as_str())
    );
    assert_eq!(restored.tabs.len(), 2);
}

#[test]
fn tabs_strip_renders_clicks_switches_closes_and_scrolls() {
    let root = TempRoot::new("strip");
    let mut state = state::test_state(root.path());
    let first = create_project(&mut state, "Alpha Cut");
    let second = create_project(&mut state, "Beta Cut");
    let first_id = first.id().to_string();
    let second_id = second.id().to_string();
    state.open_project(&first_id);
    state.open_project(&second_id);

    let mut rt = runtime(state, (1120.0, 720.0), true);
    assert!(has_key(&rt, "tab-strip"));
    assert!(has_key(&rt, &format!("tab-{first_id}")));
    assert!(has_key(&rt, &format!("tab-{second_id}")));
    let [root_x, _, root_w, _] = rect(&rt, "root");
    let [sx, sy, sw, sh] = rect(&rt, "tab-strip");
    assert!(sx >= root_x - 0.5 && sx + sw <= root_x + root_w + 0.5);
    assert!(sy >= 44.0, "tab strip sits below the titlebar");
    assert!(sh <= 44.0);

    // Clicking an inactive tab makes it active.
    rt.click(&format!("tab-{first_id}"));
    frames(&mut rt, 2);
    assert_eq!(rt.state.active_tab_id.as_deref(), Some(first_id.as_str()));
    assert!(has_key(&rt, "workspace"));

    // Closing the inactive second tab removes it; closing the last returns Home.
    rt.click(&format!("tab-close-{second_id}"));
    frames(&mut rt, 2);
    assert_eq!(rt.state.tabs.len(), 1);
    assert_eq!(rt.state.active_tab_id.as_deref(), Some(first_id.as_str()));
    rt.click(&format!("tab-close-{first_id}"));
    frames(&mut rt, 4);
    assert!(rt.state.tabs.is_empty());
    assert_eq!(rt.state.screen, Screen::Home);
    assert!(!has_key(&rt, "tab-strip"));
}

#[test]
fn tabs_many_scene_scrolls_horizontally_without_overflowing_chrome() {
    for size in [(1440.0, 900.0), (1120.0, 720.0)] {
        let root = TempRoot::new("many");
        let state = scene_state(root.path(), "tabs-many");
        assert!(state.tabs.len() >= 10);
        let mut rt = runtime(state, size, true);
        assert!(has_key(&rt, "tab-strip"));
        let [rx, _, rw, _] = rect(&rt, "root");
        let [sx, _, sw, sh] = rect(&rt, "tab-strip");
        assert!(sx >= rx - 0.5 && sx + sw <= rx + rw + 0.5);
        assert!(sh > 0.0 && sh <= 44.0);
        assert!(has_key(&rt, "tab-strip-scroll"));
        // Content is wider than the viewport: the last tab starts past the strip's right edge.
        let last_id = rt.state.tabs.last().unwrap().id.clone();
        let [lx, _, _, _] = rect(&rt, &format!("tab-item-{last_id}"));
        assert!(
            lx > sx + sw,
            "many tabs should overflow the horizontal scroll viewport"
        );
        // Programmatic horizontal scroll moves the strip content left.
        let first_id = rt.state.tabs.first().unwrap().id.clone();
        let [before_x, _, _, _] = rect(&rt, &format!("tab-item-{first_id}"));
        rt.update(|_, tx| tx.scroll_to_x("tab-strip-scroll", 420.0));
        frames(&mut rt, 3);
        let [after_x, _, _, _] = rect(&rt, &format!("tab-item-{first_id}"));
        assert!(
            after_x < before_x - 100.0,
            "scroll strip should move tabs: before={before_x} after={after_x}"
        );
    }

    // The strip is also visible on non-project screens when tabs exist.
    let root = TempRoot::new("home-tabs");
    let state = scene_state(root.path(), "tabs-home");
    let rt = runtime(state, (1120.0, 720.0), false);
    assert!(has_key(&rt, "tab-strip"));
    assert_eq!(rt.state.screen, Screen::Home);
    let [rx, _, rw, _] = rect(&rt, "root");
    let [sx, _, sw, _] = rect(&rt, "tab-strip");
    assert!(sx >= rx - 0.5 && sx + sw <= rx + rw + 0.5);
}

#[test]
fn tabs_scene_workspaces_show_exactly_one_tab_for_the_open_project() {
    let root = TempRoot::new("scene");
    let state = scene_state(root.path(), "dock-empty");
    assert_eq!(state.tabs.len(), 1);
    assert_eq!(
        state.active_tab_id.as_deref(),
        state.selected.as_ref().map(|p| p.id())
    );
    let tab_id = state.tabs[0].id.clone();
    let rt = runtime(state, (1440.0, 900.0), true);
    assert!(has_key(&rt, "tab-strip"));
    assert!(has_key(&rt, &format!("tab-dot-{tab_id}")));
}

fn packed_dock<'a>(state: &'a AppState, id: &str) -> &'a crate::agent_state::AgentDock {
    state
        .tabs
        .iter()
        .find(|tab| tab.id == id)
        .and_then(|tab| tab.state.as_ref())
        .and_then(|packed| packed.dock.as_ref())
        .expect("packed tab dock")
}

fn expect_request(
    rx: &std::sync::mpsc::Receiver<AgentCommand>,
    expected_method: &str,
) -> (String, serde_json::Value) {
    loop {
        let AgentCommand::Request {
            tag,
            method,
            params,
        } = rx.try_recv().expect("agent request");
        if method == expected_method {
            return (tag, params);
        }
    }
}

fn expect_media(
    rx: &std::sync::mpsc::Receiver<MediaCommand>,
    expected_method: &str,
) -> (String, serde_json::Value) {
    loop {
        let MediaCommand::Request {
            tag,
            method,
            params,
        } = rx.try_recv().expect("media request");
        if method == expected_method {
            return (tag, params);
        }
    }
}

fn drain_media(rx: &std::sync::mpsc::Receiver<MediaCommand>) {
    while rx.try_recv().is_ok() {}
}

fn label_of(rt: &Runtime<AppState>, key: &str) -> String {
    rt.elements()
        .into_iter()
        .filter(|element| !element.exiting)
        .find(|element| element.key.as_deref() == Some(key))
        .map(|element| {
            element
                .label
                .clone()
                .or(element.accessible_name.clone())
                .or(element.text.clone())
                .unwrap_or_default()
        })
        .unwrap_or_default()
}

#[test]
fn tabs_background_agent_turns_continue_route_events_and_update_tab_status() {
    let root = TempRoot::new("bg-agent");
    let mut state = state::test_state(root.path());
    let (client, rx) = AgentClient::test_channel();
    state.agent_ui.client = Some(client);
    state.agent_ui.scanned = true;
    state.agent_ui.cards.push(HarnessCard {
        id: "opencode".into(),
        name: "OpenCode".into(),
        state: "ready".into(),
        installed: true,
        model_count: 1,
        current_model: Some("fast".into()),
        ..HarnessCard::default()
    });
    state.settings.agent_harness = Some("opencode".into());
    state
        .settings
        .agent_models
        .insert("opencode".into(), "fast".into());

    let first = create_project(&mut state, "Agent One");
    let second = create_project(&mut state, "Agent Two");
    let first_id = first.id().to_string();
    let second_id = second.id().to_string();

    state.open_project(&first_id);
    state.agent_ui.dock.as_mut().unwrap().composer = TextEdit::new("First prompt");
    state.agent_send_prompt();
    let (open_a, open_a_params) = expect_request(&rx, "session.open");
    assert_eq!(open_a, format!("tab:{first_id}:open"));
    assert_eq!(open_a_params["cwd"], first.dir.display().to_string());
    assert!(state.agent_ui.dock.as_ref().unwrap().loading);

    // Switch tabs while tab A's session.open is still in flight.
    state.open_project(&second_id);
    assert_eq!(state.active_tab_id.as_deref(), Some(second_id.as_str()));
    assert_eq!(
        state
            .tabs
            .iter()
            .find(|tab| tab.id == first_id)
            .and_then(|tab| tab.state.as_ref())
            .and_then(|state| state.dock.as_ref())
            .map(|dock| dock.loading),
        Some(true)
    );

    // The open response routes back to tab A and sends the pending prompt in the background.
    state.handle_agent_background_event(AgentBackgroundEvent::Response {
        tag: open_a,
        result: Ok(json!({
            "sessionId": "sess_a",
            "harness": "opencode",
            "model": "fast",
            "configOptions": [],
            "resumed": false,
            "displayCommand": "opencode acp"
        })),
    });
    // Tab B remains the visible active project with its own empty dock.
    let active_b = state.agent_ui.dock.as_ref().unwrap();
    assert_eq!(active_b.project_id, second_id);
    assert!(active_b.session_id.is_none());
    let (prompt_a, prompt_a_params) = expect_request(&rx, "session.prompt");
    assert_eq!(prompt_a, format!("tab:{first_id}:prompt"));
    assert_eq!(prompt_a_params["sessionId"], "sess_a");
    assert_eq!(prompt_a_params["text"], "First prompt");
    assert!(packed_dock(&state, &first_id).running);
    assert_eq!(
        packed_dock(&state, &first_id).session_id.as_deref(),
        Some("sess_a")
    );

    // Events for the background session land in tab A's dock, not tab B's.
    state.handle_agent_background_event(AgentBackgroundEvent::Notification {
        method: "session.event".into(),
        params: json!({
            "sessionId": "sess_a",
            "event": { "type": "message_chunk", "text": "Background reply for A" }
        }),
    });
    assert!(packed_dock(&state, &first_id).items.iter().any(
        |item| matches!(item, crate::agent_state::ChatItem::Assistant { text } if text.contains("Background reply for A"))
    ));
    assert!(state.agent_ui.dock.as_ref().unwrap().items.is_empty());

    // While A is still running, start a concurrent turn in the visible tab B.
    state.agent_ui.dock.as_mut().unwrap().composer = TextEdit::new("Second prompt");
    state.agent_send_prompt();
    let (open_b, _) = expect_request(&rx, "session.open");
    assert_eq!(open_b, format!("tab:{second_id}:open"));
    state.handle_agent_background_event(AgentBackgroundEvent::Response {
        tag: open_b,
        result: Ok(json!({
            "sessionId": "sess_b",
            "harness": "opencode",
            "model": "fast",
            "configOptions": [],
            "resumed": false,
            "displayCommand": "opencode acp"
        })),
    });
    let (prompt_b, _) = expect_request(&rx, "session.prompt");
    assert_eq!(prompt_b, format!("tab:{second_id}:prompt"));
    assert!(state.agent_ui.dock.as_ref().unwrap().running);
    assert!(
        packed_dock(&state, &first_id).running,
        "tab A keeps running concurrently"
    );

    // Tab strip exposes background agent status while B is active.
    let rt = runtime(state, (1120.0, 720.0), true);
    let label_a = label_of(&rt, &format!("tab-{first_id}"));
    assert!(
        label_a.contains("working"),
        "background running tab should be marked: {label_a}"
    );
    let mut state = rt.state;

    // Permission requests route to the owning background tab and show attention.
    state.handle_agent_background_event(AgentBackgroundEvent::Notification {
        method: "session.event".into(),
        params: json!({
            "sessionId": "sess_a",
            "event": {
                "type": "permission_request",
                "permissionId": "perm-bg",
                "options": [
                    { "optionId": "allow-once", "name": "Allow once", "kind": "allow_once" },
                    { "optionId": "reject-once", "name": "Reject", "kind": "reject_once" }
                ]
            }
        }),
    });
    assert_eq!(
        packed_dock(&state, &first_id)
            .current_permission()
            .map(|p| p.permission_id.as_str()),
        Some("perm-bg")
    );
    assert!(
        state
            .agent_ui
            .dock
            .as_ref()
            .unwrap()
            .current_permission()
            .is_none()
    );
    let rt = runtime(state, (1120.0, 720.0), true);
    let label_a = label_of(&rt, &format!("tab-{first_id}"));
    assert!(
        label_a.contains("permission needed"),
        "permission waiting in a background tab should be marked: {label_a}"
    );
    let mut state = rt.state;

    // Completing A's prompt response clears its running state, leaving B's turn running.
    state.handle_agent_background_event(AgentBackgroundEvent::Response {
        tag: prompt_a,
        result: Ok(json!({ "stopReason": "end_turn" })),
    });
    assert!(!packed_dock(&state, &first_id).running);
    assert!(state.agent_ui.dock.as_ref().unwrap().running);

    // Switching to A shows the background reply, permission card and keeps B running in its tab.
    state.activate_tab(&first_id);
    assert_eq!(state.active_tab_id.as_deref(), Some(first_id.as_str()));
    assert!(
        state
            .agent_ui
            .dock
            .as_ref()
            .unwrap()
            .current_permission()
            .is_some()
    );
    assert!(state.agent_ui.dock.as_ref().unwrap().items.iter().any(
        |item| matches!(item, crate::agent_state::ChatItem::Assistant { text } if text.contains("Background reply for A"))
    ));
    let mut rt = runtime(state, (1120.0, 720.0), true);
    let label_b = label_of(&rt, &format!("tab-{second_id}"));
    assert!(
        label_b.contains("working"),
        "inactive B should still show running while A is active: {label_b}"
    );
    assert!(
        rt.state
            .agent_ui
            .dock
            .as_ref()
            .unwrap()
            .current_permission()
            .is_some()
    );

    // Dismissing the permission in A sends a tab-scoped permission.respond request.
    rt.click("permission-dismiss");
    let (perm_tag, perm_params) = expect_request(&rx, "permission.respond");
    assert_eq!(perm_tag, format!("tab:{first_id}:permission:perm-bg"));
    assert_eq!(perm_params["permissionId"], "perm-bg");
    assert_eq!(perm_params["cancel"], true);
}

#[test]
fn tabs_background_export_and_preview_results_route_to_the_owning_tab() {
    let root = TempRoot::new("bg-media");
    let mut state = state::test_state(root.path());
    let (media, rx) = MediaClient::test_channel();
    state.media = Some(media);
    install_fake_engine(&mut state);
    state.settings.auto_preview = false;
    let exports_root = TempRoot::new("exports-dir");
    let exports = exports_root.path().to_path_buf();
    state.export_dir = exports.clone();
    state.settings.export_dir = Some(exports);

    let first = create_project(&mut state, "Render One");
    let second = create_project(&mut state, "Render Two");
    let first_id = first.id().to_string();
    let second_id = second.id().to_string();
    state.open_project(&first_id);
    drain_media(&rx);
    state.start_export();
    let (export_tag, export_params) = expect_media(&rx, "export.render");
    assert_eq!(export_tag, format!("tab:{first_id}:export:1"));
    let host_job_id = export_params["jobId"].as_str().unwrap().to_string();
    assert!(state.workspace.as_ref().unwrap().export.running);

    // Switch to tab B while A's export is in flight.
    state.open_project(&second_id);
    assert_eq!(state.active_tab_id.as_deref(), Some(second_id.as_str()));
    assert!(packed_workspace(&state, &first_id).export.running);
    drain_media(&rx);

    // Progress notifications find the packed tab's workspace.
    state.handle_background_event(BackgroundEvent::RenderProgress {
        host_job_id: host_job_id.clone(),
        phase: "encode".into(),
        pct: Some(42.0),
    });
    assert_eq!(packed_workspace(&state, &first_id).export.pct, 42.0);
    assert!(state.workspace.as_ref().unwrap().export.phase.is_empty());

    // Export result lands in tab A even though B stays active.
    state.handle_background_event(BackgroundEvent::MediaResponse {
        tag: export_tag,
        result: Ok(json!({
            "durationSeconds": 2.0,
            "width": 640,
            "height": 360,
            "bytes": 1234
        })),
    });
    let packed = packed_workspace(&state, &first_id);
    assert!(!packed.export.running);
    assert_eq!(packed.export.phase, "complete");
    assert!(packed.export.last_output.is_some());
    assert_eq!(packed.export_history.exports.len(), 1);
    assert!(packed.export_history.exports[0].filename.ends_with(".mp4"));
    let active = state.workspace.as_ref().unwrap();
    assert_eq!(active.project_id, second_id);
    assert!(active.export_history.exports.is_empty());
    assert!(
        state
            .toasts
            .iter()
            .any(|toast| toast.title == "Export ready")
    );

    // A background preview for A also routes to A and does not touch B.
    state.with_tab_context(&first_id, |state| state.request_preview_render());
    let (preview_tag, preview_params) = expect_media(&rx, "preview.render");
    assert_eq!(preview_tag, format!("tab:{first_id}:preview:2"));
    let output = std::path::PathBuf::from(preview_params["outputPath"].as_str().unwrap());
    fs::write(&output, b"fake-mp4-bytes").expect("write preview output");
    state.handle_background_event(BackgroundEvent::MediaResponse {
        tag: preview_tag,
        result: Ok(json!({
            "bytes": 14,
            "durationSeconds": 2.0,
            "width": 640,
            "height": 360,
            "fps": 30
        })),
    });
    let packed = packed_workspace(&state, &first_id);
    assert!(packed.preview.is_some());
    assert!(packed.render_pct == 0.0);
    assert!(first.dir.join("preview/preview.mp4").is_file());
    let active = state.workspace.as_ref().unwrap();
    assert_eq!(active.project_id, second_id);
    assert!(active.preview.is_none());
    assert!(!state.queue.has_work());
}

#[test]
fn tabs_background_watcher_updates_inactive_project() {
    let root = TempRoot::new("bg-watch");
    let mut state = state::test_state(root.path());
    let (media, rx) = MediaClient::test_channel();
    state.media = Some(media);
    install_fake_engine(&mut state);
    state.settings.auto_preview = false;
    let first = create_project(&mut state, "Watched One");
    let second = create_project(&mut state, "Watched Two");
    let first_id = first.id().to_string();
    let second_id = second.id().to_string();
    state.open_project(&first_id);
    state.open_project(&second_id);
    drain_media(&rx);
    assert!(state.workspace.as_ref().unwrap().changed_files.is_empty());

    // Edit the background project directly on disk.
    let index = first.dir.join("index.html");
    let mut html = fs::read_to_string(&index).expect("read index");
    html.push_str("\n<!-- background edit -->\n");
    fs::write(&index, html).expect("write index");
    let mut handled = false;
    for _ in 0..30 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        if state.poll_project_watchers() {
            handled = true;
            break;
        }
    }
    assert!(handled, "background watcher should deliver the edit");
    let packed = packed_workspace(&state, &first_id);
    assert!(packed.changed_files.iter().any(|file| file == "index.html"));
    assert!(packed.timeline.is_some());
    assert!(state.workspace.as_ref().unwrap().changed_files.is_empty());
    assert_eq!(state.workspace.as_ref().unwrap().project_id, second_id);
    while let Ok(MediaCommand::Request { method, .. }) = rx.try_recv() {
        assert!(
            method != "project.lint" && method != "project.check",
            "watcher refresh should not request desktop lint/check"
        );
    }
}

#[test]
fn tabs_close_confirmation_appears_for_running_work_and_closes_only_that_tab() {
    let root = TempRoot::new("close-confirm");
    let mut state = state::test_state(root.path());
    let (media, rx) = MediaClient::test_channel();
    state.media = Some(media);
    install_fake_engine(&mut state);
    state.settings.auto_preview = false;
    let exports_root = TempRoot::new("exports-dir");
    let exports = exports_root.path().to_path_buf();
    state.export_dir = exports.clone();
    state.settings.export_dir = Some(exports);
    let first = create_project(&mut state, "Busy One");
    let second = create_project(&mut state, "Idle Two");
    let first_id = first.id().to_string();
    let second_id = second.id().to_string();
    state.open_project(&first_id);
    drain_media(&rx);
    state.start_export();
    let (_export_tag, export_params) = expect_media(&rx, "export.render");
    let host_job_id = export_params["jobId"].as_str().unwrap().to_string();
    state.open_project(&second_id);
    drain_media(&rx);

    // Closing the busy background tab asks for confirmation first.
    state.request_close_tab(&first_id);
    assert!(matches!(
        state.dialog,
        crate::state::ActiveDialog::ConfirmCloseTab(ref id) if id == &first_id
    ));
    assert!(state.tabs.iter().any(|tab| tab.id == first_id));
    let rt = runtime(state, (1120.0, 720.0), true);
    assert!(has_key(&rt, "confirm-close-tab-dialog-dialog"));
    assert!(has_key(&rt, "confirm-close-tab-confirm"));
    assert!(has_key(&rt, "confirm-close-tab-cancel"));
    let mut state = rt.state;

    // Confirming cancels only the closed tab's export and keeps tab B active.
    state.confirm_dialog();
    assert!(matches!(state.dialog, crate::state::ActiveDialog::None));
    assert_eq!(state.tabs.len(), 1);
    assert_eq!(state.tabs[0].id, second_id);
    assert_eq!(state.active_tab_id.as_deref(), Some(second_id.as_str()));
    let cancel = expect_media(&rx, "render.cancel");
    assert_eq!(cancel.1["jobId"], json!(host_job_id));
    // The queue slot is free again for the remaining tab.
    assert!(!state.queue.has_work());

    // A background agent turn also triggers confirmation.
    let rt = runtime(state, (1120.0, 720.0), true);
    let mut state = rt.state;
    state.navigate(Screen::Home);
    state.tabs[0]
        .state
        .as_mut()
        .unwrap()
        .dock
        .as_mut()
        .unwrap()
        .running = true;
    state.request_close_tab(&second_id);
    assert!(matches!(
        state.dialog,
        crate::state::ActiveDialog::ConfirmCloseTab(ref id) if id == &second_id
    ));
    state.close_dialog();
    state.tabs[0]
        .state
        .as_mut()
        .unwrap()
        .dock
        .as_mut()
        .unwrap()
        .running = false;
    state.request_close_tab(&second_id);
    assert!(state.tabs.is_empty());
}

fn packed_workspace<'a>(state: &'a AppState, id: &str) -> &'a crate::workspace::WorkspaceState {
    state
        .tabs
        .iter()
        .find(|tab| tab.id == id)
        .and_then(|tab| tab.state.as_ref())
        .and_then(|packed| packed.workspace.as_ref())
        .expect("packed tab workspace")
}

#[test]
fn tabs_background_running_dock_does_not_animate_visible_working_row() {
    let root = TempRoot::new("bg-mascot");
    let mut state = state::test_state(root.path());
    crate::agent_mascot::note_system_reduced_motion(false);
    let first = create_project(&mut state, "Working Film");
    let second = create_project(&mut state, "Idle Film");
    let first_id = first.id().to_string();
    let second_id = second.id().to_string();
    state.open_project(&first_id);
    crate::agent_state::attach_demo_dock(&mut state, "streaming");
    assert!(state.agent_ui.dock.as_ref().unwrap().running);
    state.working_clock_override = None;
    state.clock = 0.252;
    assert!(state.poll_working_animation());
    assert!(state.working_sample.is_some());

    // Switch to the idle project: the working dock is packed into the background tab.
    state.open_project(&second_id);
    state.clock = 0.75;
    assert!(
        state.poll_working_animation(),
        "clearing the previous tab's sample is a change"
    );
    assert!(state.working_sample.is_none());
    state.clock = 0.9;
    assert!(
        !state.poll_working_animation(),
        "background dock must not animate the visible tab"
    );
    assert!(state.working_sample.is_none());
    assert!(
        state
            .agent_ui
            .dock
            .as_ref()
            .is_some_and(|dock| !dock.running)
    );
    assert!(
        state.tabs.iter().any(|tab| {
            tab.id == first_id
                && tab
                    .state
                    .as_ref()
                    .and_then(|state| state.dock.as_ref())
                    .is_some_and(|dock| dock.running)
        }),
        "background tab keeps its running dock"
    );
    // Switching back resumes animation on the visible working dock.
    assert!(state.activate_tab(&first_id));
    state.clock = 0.75;
    assert!(state.poll_working_animation());
    assert!(state.working_sample.is_some());
}
