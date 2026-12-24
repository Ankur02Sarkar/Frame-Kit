//! Phase 8a desktop tests: selection context, composer chip, Ask agent, drag edits, validation,
//! history undo/redo, clip flags/track reorder/delete and persisted history.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use framekit_core::project::{Aspect, NewProject, ProjectMeta, ProjectSummary};
use framekit_core::timeline::parse_project_timeline;
use rune::{Env, Key, KeyEvent, Mods, Runtime, Tx};

use crate::agent::AgentCommand as DesktopAgentCommand;
use crate::state::{self, ActiveDialog, AppState};
use crate::timeline_state::{ClipDragKind, TRACK_ROW_HEIGHT};
use crate::views;

struct TempRoot(PathBuf);

impl TempRoot {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "framekit-phase8-{label}-{}-{}",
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

fn pump(rt: &mut Runtime<AppState>) {
    for _ in 0..4 {
        rt.frame(0.016);
        rt.settle_all();
    }
}

fn runtime(state: AppState, size: (f32, f32), dark: bool) -> Runtime<AppState> {
    let mut rt = Runtime::new(state, views::view, size, Env::new(dark, 1.0));
    rt.on_key = Some(views::workspace::handle_key);
    rt.poll = Some(force_poll);
    pump(&mut rt);
    rt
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

fn copy_dir(source: &Path, dest: &Path) {
    fs::create_dir_all(dest).expect("create copy dir");
    for entry in fs::read_dir(source).expect("read fixture dir").flatten() {
        let path = entry.path();
        let target = dest.join(entry.file_name());
        if path.is_dir() {
            copy_dir(&path, &target);
        } else {
            fs::copy(&path, &target).expect("copy fixture file");
        }
    }
}

fn fixture_project(root: &Path, fixture: &str, duration: f64) -> (AppState, ProjectSummary) {
    let mut state = state::test_state(root);
    state.app_resources = Some(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources"));
    let summary = state
        .store
        .create(NewProject {
            name: format!("Phase 8 {fixture} Film"),
            aspect: Aspect::Landscape,
            fps: 24,
            duration,
        })
        .expect("create project");
    let fixture_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../test-fixtures/projects")
        .join(fixture);
    copy_dir(&fixture_dir, &summary.dir);
    let mut meta = ProjectMeta::load_from(&summary.dir).expect("project meta");
    meta.fps = 24;
    meta.duration = duration;
    meta.save_in(&summary.dir).expect("save meta");
    state.reload_projects();
    let summary = state.find_project(summary.id()).cloned().expect("listed");
    state.selected = Some(summary.clone());
    state.open_project(summary.id());
    assert!(state.workspace.is_some());
    (state, summary)
}

fn render_project(root: &Path) -> (AppState, ProjectSummary) {
    fixture_project(root, "render", 2.0)
}

fn fixture_html(project_dir: &Path) -> String {
    fs::read_to_string(project_dir.join("index.html")).expect("read index.html")
}

#[test]
fn p8_selection_context_chip_ask_agent_timecode_and_clear_after_send() {
    let root = TempRoot::new("selection");
    let (mut state, summary) = render_project(root.path());
    crate::agent_state::attach_demo_dock(&mut state, "empty");
    state.select_clip(Some("title".into()));
    let context = state.agent_prompt_context().expect("context");
    let selection = context.snapshot.selection.as_ref().expect("clip selection");
    assert_eq!(selection.kind, "clip");
    assert_eq!(selection.clip_id.as_deref(), Some("title"));
    assert_eq!(selection.selector.as_deref(), Some("#title"));
    assert!(context.block.contains("Timeline selection: clip title"));
    assert!(context.block.contains("selector #title"));

    let mut rt = runtime(state, (1440.0, 900.0), true);
    assert!(has_key(&rt, "clip-inspector"));
    assert!(has_key(&rt, "dock-selection-chip"));
    assert!(
        element_text(&rt, "dock-selection-text")
            .unwrap_or_default()
            .contains("clip title")
    );
    assert!(has_key(&rt, "clip-ask-agent"));

    // Composer chip × clears the selection and removes the chip.
    rt.click("dock-selection-remove");
    pump(&mut rt);
    assert!(rt.state.workspace.as_ref().unwrap().selected_clip.is_none());
    assert!(!has_key(&rt, "dock-selection-chip"));
    assert!(!has_key(&rt, "clip-inspector"));

    // Pinned timecode selection produces a timecode chip.
    rt.click("workspace-timecode");
    pump(&mut rt);
    assert!(rt.state.timeline.selection_timecode);
    assert!(has_key(&rt, "dock-selection-chip"));
    assert!(
        element_text(&rt, "dock-selection-text")
            .unwrap_or_default()
            .starts_with("timecode playhead")
    );
    let context = rt.state.agent_prompt_context().unwrap();
    assert_eq!(context.snapshot.selection.unwrap().kind, "timecode");

    // Escape deselects.
    rt.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    pump(&mut rt);
    assert!(!rt.state.timeline.selection_timecode);
    assert!(!has_key(&rt, "dock-selection-chip"));

    // Clicking a clip selects it again; Ask agent expands the dock and pre-fills the composer.
    rt.state.settings.agent_dock_collapsed = true;
    rt.state.select_clip(Some("title".into()));
    rt.state.settings.agent_dock_collapsed = false;
    pump(&mut rt);
    rt.click("clip-ask-agent");
    pump(&mut rt);
    let dock = rt.state.agent_ui.dock.as_ref().expect("dock");
    assert!(!rt.state.settings.agent_dock_collapsed);
    assert!(dock.composer.text.contains("Edit the selected clip"));
    assert!(dock.composer.text.contains("clip title"));
    assert!(has_key(&rt, "dock-selection-chip"));

    // Successful prompt send includes the stored selection in context and clears UI selection.
    rt.state.agent_ui.dock = None;
    crate::agent_state::attach_demo_dock(&mut rt.state, "empty");
    {
        let dock = rt.state.agent_ui.dock.as_mut().unwrap();
        dock.composer = rune::TextEdit::new("Move the title slightly later");
        dock.session_id = Some("session-1".into());
        dock.restored = false;
        dock.harness = Some("opencode".into());
        dock.model = None;
    }
    rt.state.agent_ui.pending_requests = 0;
    let (client, rx) = crate::agent::AgentClient::test_channel();
    rt.state.agent_ui.client = Some(client);
    rt.state.select_clip(Some("title".into()));
    rt.state.agent_send_prompt();
    pump(&mut rt);
    assert!(rt.state.workspace.as_ref().unwrap().selected_clip.is_none());
    assert!(!has_key(&rt, "dock-selection-chip"));
    let mut found_context = false;
    while let Ok(command) = rx.try_recv() {
        if let DesktopAgentCommand::Request { method, params, .. } = command
            && method == "session.prompt"
        {
            let selection = &params["context"]["snapshot"]["selection"];
            assert_eq!(selection["kind"], "clip");
            assert_eq!(selection["clipId"], "title");
            assert_eq!(selection["selector"], "#title");
            assert!(
                params["context"]["block"]
                    .as_str()
                    .unwrap_or_default()
                    .contains("Timeline selection: clip title")
            );
            found_context = true;
        }
    }
    assert!(
        found_context,
        "session.prompt carrying selection context was sent"
    );
    let _ = summary;
}

#[test]
fn p8_pointer_drag_moves_trims_snaps_and_undo_redo_buttons_work() {
    let root = TempRoot::new("pointer");
    let (state, summary) = render_project(root.path());
    let project_dir = summary.dir.clone();
    let original = fixture_html(&project_dir);
    let mut rt = runtime(state, (1440.0, 900.0), true);
    assert!(has_key(&rt, "timeline-clip-title"));
    assert!(has_key(&rt, "timeline-undo"));
    assert!(has_key(&rt, "timeline-redo"));

    // Drag the title clip body to the right.
    let (cx, cy) = rt.find("timeline-clip-title").expect("title clip bar");
    rt.pointer_down(cx, cy);
    rt.frame(0.016);
    rt.pointer_move(cx + 70.0, cy);
    rt.frame(0.016);
    assert!(
        rt.state.timeline.drag.is_some(),
        "drag draft is active after move"
    );
    let draft = rt.state.timeline.drag.clone();
    rt.pointer_up(cx + 70.0, cy);
    pump(&mut rt);
    assert!(rt.state.timeline.drag.is_none(), "drag ended on pointer up");
    let after_move = fixture_html(&project_dir);
    assert_ne!(
        after_move,
        original,
        "drag move wrote index.html (draft={draft:?}, err={:?}, moved={:?})",
        rt.state.timeline.edit_error,
        draft.as_ref().map(|d| d.moved)
    );
    let doc = parse_project_timeline(&project_dir, 24.0, 2.0).unwrap();
    let title = doc.find_clip("title").unwrap();
    assert!(title.start > 0.05, "title moved right: {}", title.start);
    assert!(
        (title.duration - 2.0).abs() < 0.25,
        "duration roughly preserved: {}",
        title.duration
    );
    assert!(has_key(&rt, "timeline-undo"));
    assert!(has_key(&rt, "clip-inspector"));
    assert_eq!(rt.state.timeline.history.depth, 1);

    // Undo via toolbar restores exact bytes; redo re-applies the move.
    rt.click("timeline-undo");
    pump(&mut rt);
    assert_eq!(fixture_html(&project_dir), original);
    rt.click("timeline-redo");
    pump(&mut rt);
    assert_eq!(fixture_html(&project_dir), after_move);

    // Trim the right edge with the handle.
    let after_redo = fixture_html(&project_dir);
    let (tx, ty) = rt.find("clip-trim-end-title").expect("trim end handle");
    rt.pointer_down(tx, ty);
    rt.frame(0.016);
    rt.pointer_move(tx - 40.0, ty);
    rt.frame(0.016);
    rt.pointer_up(tx - 40.0, ty);
    pump(&mut rt);
    let after_trim = fixture_html(&project_dir);
    assert_ne!(after_trim, after_redo, "trim wrote index.html");
    let doc = parse_project_timeline(&project_dir, 24.0, 2.0).unwrap();
    let title = doc.find_clip("title").unwrap();
    assert!(
        title.duration < 1.95,
        "trim shortened clip: {}",
        title.duration
    );
    assert!(title.start > 0.05, "start preserved by trim end");

    // Keyboard undo (Cmd/Ctrl+Z) and redo (Shift+Cmd/Ctrl+Z).
    rt.key(KeyEvent {
        key: Key::Text("z".into()),
        mods: Mods {
            cmd: true,
            ..Mods::default()
        },
    });
    pump(&mut rt);
    assert_eq!(fixture_html(&project_dir), after_redo);
    rt.key(KeyEvent {
        key: Key::Text("z".into()),
        mods: Mods {
            cmd: true,
            shift: true,
            ..Mods::default()
        },
    });
    pump(&mut rt);
    assert_eq!(fixture_html(&project_dir), after_trim);
    rt.state.leave_workspace();
}

#[test]
fn p8_direct_drag_validation_conflict_and_expression_detach() {
    let root = TempRoot::new("validation");
    let (mut state, summary) = render_project(root.path());
    let project_dir = summary.dir.clone();
    let original = fixture_html(&project_dir);

    // Invalid overlap: move accent (track 1) up onto title's lane at its start.
    state.timeline_drag_start("accent", ClipDragKind::Move);
    state.timeline_drag_update(0.0, -TRACK_ROW_HEIGHT, 600.0, false);
    assert!(state.timeline.drag.is_some());
    let drag = state.timeline.drag.as_ref().unwrap();
    assert!(!drag.valid, "overlap must be invalid");
    assert!(
        drag.error
            .as_deref()
            .unwrap_or_default()
            .contains("overlap"),
        "drag error: {:?}",
        drag.error
    );
    state.timeline_drag_finish(false);
    assert_eq!(
        fixture_html(&project_dir),
        original,
        "invalid drop writes nothing"
    );
    assert!(
        state
            .timeline
            .edit_error
            .as_deref()
            .unwrap_or_default()
            .contains("overlap")
    );
    assert!(!state.timeline.history.can_undo);

    // External agent edit while dragging -> conflict and no overwrite.
    state.select_clip(Some("title".into()));
    state.timeline_drag_start("title", ClipDragKind::Move);
    state.timeline_drag_update(40.0, 0.0, 600.0, false);
    let external = format!("{original}\n<!-- agent edit during drag -->\n");
    fs::write(project_dir.join("index.html"), &external).unwrap();
    state.timeline_drag_finish(false);
    assert_eq!(fixture_html(&project_dir), external);
    assert!(
        state
            .timeline
            .edit_error
            .as_deref()
            .unwrap_or_default()
            .contains("changed while")
    );
    fs::write(project_dir.join("index.html"), &original).unwrap();

    // Expression-backed clip dragged: timing rewrites to numeric and reports detachment.
    let tracks_root = TempRoot::new("expression");
    let (mut track_state, track_summary) = fixture_project(tracks_root.path(), "tracks", 4.0);
    track_state.select_clip(Some("overlay".into()));
    assert!(
        track_state
            .workspace
            .as_ref()
            .unwrap()
            .selected_clip()
            .unwrap()
            .expression_timing
    );
    track_state.timeline_drag_start("overlay", ClipDragKind::Move);
    track_state.timeline_drag_update(24.0, 0.0, 600.0, false);
    track_state.timeline_drag_finish(false);
    let html = fixture_html(&track_summary.dir);
    assert!(!html.contains("data-start=\"intro + 1\""), "{html}");
    assert!(
        track_state
            .timeline
            .notice
            .as_deref()
            .is_some_and(|notice| notice.contains("Detached timing expression"))
    );
    track_state.leave_workspace();
    state.leave_workspace();
}

#[test]
fn p8_inspector_flags_delete_reorder_and_history_persists_across_reopen() {
    let root = TempRoot::new("inspector");
    let (state, summary) = render_project(root.path());
    let project_dir = summary.dir.clone();
    let original = fixture_html(&project_dir);
    let mut state = state;
    state.select_clip(Some("title".into()));
    state.toggle_selected_clip_flag("hidden");
    let doc = parse_project_timeline(&project_dir, 24.0, 2.0).unwrap();
    assert!(doc.find_clip("title").unwrap().hidden);
    assert!(fixture_html(&project_dir).contains(" hidden"));
    state.timeline_undo();
    assert_eq!(fixture_html(&project_dir), original);
    state.timeline_redo();
    assert!(
        parse_project_timeline(&project_dir, 24.0, 2.0)
            .unwrap()
            .find_clip("title")
            .unwrap()
            .hidden
    );
    state.toggle_selected_clip_flag("hidden");

    // Mute and lock flags; locked clip cannot start a drag.
    state.toggle_selected_clip_flag("muted");
    state.toggle_selected_clip_flag("locked");
    let doc = parse_project_timeline(&project_dir, 24.0, 2.0).unwrap();
    let title = doc.find_clip("title").unwrap();
    assert!(title.muted && title.locked);
    state.timeline_drag_start("title", ClipDragKind::Move);
    assert!(state.timeline.drag.is_none());
    assert!(
        state
            .timeline
            .edit_error
            .as_deref()
            .unwrap_or_default()
            .contains("locked")
    );
    state.toggle_selected_clip_flag("locked");
    assert!(
        !parse_project_timeline(&project_dir, 24.0, 2.0)
            .unwrap()
            .find_clip("title")
            .unwrap()
            .locked
    );
    state.toggle_selected_clip_flag("muted");

    // Track reorder swaps title (track 0) and accent (track 1); undo restores.
    let before_reorder = fixture_html(&project_dir);
    state.reorder_selected_track(1);
    let doc = parse_project_timeline(&project_dir, 24.0, 2.0).unwrap();
    assert_eq!(doc.find_clip("title").unwrap().track_index, 1);
    assert_eq!(doc.find_clip("accent").unwrap().track_index, 0);
    state.timeline_undo();
    assert_eq!(fixture_html(&project_dir), before_reorder);

    // Delete with confirmation, undo restores bytes.
    let before_delete = fixture_html(&project_dir);
    state.request_delete_selected_clip();
    assert!(matches!(state.dialog, ActiveDialog::ConfirmDeleteClip(ref id) if id == "title"));
    state.confirm_dialog();
    assert!(
        parse_project_timeline(&project_dir, 24.0, 2.0)
            .unwrap()
            .find_clip("title")
            .is_none()
    );
    assert!(state.workspace.as_ref().unwrap().timeline.is_some());
    state.timeline_undo();
    assert_eq!(fixture_html(&project_dir), before_delete);

    // Undo conflict: external edit after an edit blocks undo and leaves external bytes.
    state.select_clip(Some("accent".into()));
    state.toggle_selected_clip_flag("muted");
    let edited = fixture_html(&project_dir);
    let external = format!("{edited}\n<!-- external -->\n");
    fs::write(project_dir.join("index.html"), &external).unwrap();
    state.timeline_undo();
    assert_eq!(fixture_html(&project_dir), external);
    assert!(
        state
            .timeline
            .edit_error
            .as_deref()
            .unwrap_or_default()
            .contains("changed since that edit")
    );
    fs::remove_file(project_dir.join("index.html")).ok();
    fs::write(project_dir.join("index.html"), &edited).unwrap();
    state.timeline_undo();

    // History survives reopening the project.
    let edit_before_reopen = fixture_html(&project_dir);
    state.select_clip(Some("title".into()));
    state.toggle_selected_clip_flag("hidden");
    let edited_after_reopen = fixture_html(&project_dir);
    assert_ne!(edit_before_reopen, edited_after_reopen);
    state.leave_workspace();
    let mut reopened = state::test_state(root.path());
    reopened.app_resources = Some(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources"));
    reopened.reload_projects();
    reopened.open_project(summary.id());
    assert!(reopened.timeline.history.can_undo);
    reopened.timeline_undo();
    assert_eq!(fixture_html(&project_dir), edit_before_reopen);
    reopened.leave_workspace();
}

#[test]
fn p8_scene_fit_and_selection_guidance() {
    let root = TempRoot::new("scenes");
    for (scene, key) in [
        ("timeline-clip-selected", "clip-inspector"),
        ("timeline-edit-error", "timeline-edit-error"),
        ("timeline-drag", "timeline-snap-guide-0"),
        (
            "timeline-delete-confirm",
            "confirm-delete-clip-dialog-dialog",
        ),
        ("timeline-selection-chip", "dock-selection-chip"),
        ("timeline-timecode-selected", "dock-selection-chip"),
    ] {
        for size in [(1440.0, 900.0), (1120.0, 720.0)] {
            let state = state_clone_for_scene(root.path(), scene);
            let rt = runtime(state, size, true);
            assert!(has_key(&rt, key), "scene {scene} missing {key} at {size:?}");
        }
    }
    let state = state_clone_for_scene(root.path(), "timeline-drag");
    let rt = runtime(state, (1440.0, 900.0), false);
    assert!(has_key(&rt, "timeline-snap-guide-0"));
    assert!(has_key(&rt, "timeline-edit-notice") || has_key(&rt, "clip-inspector"));

    let skill = fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources/skills/framekit/core/SKILL.md"),
    )
    .unwrap();
    assert!(skill.contains("Timeline selection and direct edits"));
    assert!(skill.contains("detaching expression-backed timing"));
    assert!(skill.contains("never assume it persists"));
}

fn state_clone_for_scene(root: &Path, scene: &str) -> AppState {
    let mut state = state::test_state(root);
    state.app_resources = Some(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources"));
    let (_, apply) = state::scenes()
        .iter()
        .find(|(name, _)| *name == scene)
        .unwrap();
    apply(&mut state);
    state
}
