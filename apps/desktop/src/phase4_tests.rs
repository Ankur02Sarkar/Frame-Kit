//! Phase 4 desktop tests: Skills screen, bundled HyperFrames catalogue, folder install/toggle/
//! remove, dock skills chip/popover, project issues pill/dialog, watcher timeline refresh and
//! context payload built for the agent prompt.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::media::BackgroundEvent;
use framekit_core::bridge::RpcError;
use framekit_core::project::{Aspect, NewProject};
use framekit_core::settings::Screen;
use rune::{Env, Key, KeyEvent, Mods, Runtime};
use serde_json::json;

use crate::state::{self, AppState};
use crate::views;
use crate::workspace::IssueStatus;

struct TempRoot(PathBuf);

impl TempRoot {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "framekit-phase4-{label}-{}-{}",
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

fn scene_state(root: &Path, scene: &str) -> AppState {
    let mut state = state::test_state(root);
    let (_, apply) = state::scenes()
        .iter()
        .find(|(name, _)| *name == scene)
        .unwrap_or_else(|| panic!("unknown scene {scene}"));
    apply(&mut state);
    state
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

fn rect(rt: &Runtime<AppState>, key: &str) -> [f32; 4] {
    rt.presented(key)
        .map(|(rect, _)| rect)
        .unwrap_or_else(|| panic!("missing layout rect for {key}"))
}

fn write_skill_folder(root: &Path) -> PathBuf {
    let dir = root.join("source-skill");
    fs::create_dir_all(dir.join("references")).unwrap();
    fs::write(
        dir.join("SKILL.md"),
        "---\nname: demo-style\ndescription: Warm editorial grading for product films.\n---\n\n# Demo Style\n\nUse ember highlights and generous spacing.\n",
    )
    .unwrap();
    fs::write(
        dir.join("framekit.json"),
        r#"{"id":"acme/demo-style","title":"Demo Style","version":"1.2.0","priority":60,"requires":["framekit/core"],"tags":["style"]}"#,
    )
    .unwrap();
    fs::write(dir.join("references/palette.md"), "# Palette\n").unwrap();
    dir
}

#[test]
fn p4_skills_catalogue_bundled_lock_and_user_folder_actions() {
    let root = TempRoot::new("skills");
    let mut state = state::test_state(root.path());
    state.screen = Screen::Skills;
    state.refresh_skills();
    let uids: Vec<String> = state
        .skills
        .catalogue
        .entries
        .iter()
        .map(|entry| entry.uid.clone())
        .collect();
    for expected in [
        "framekit/core",
        "framekit/hyperframes",
        "framekit/hyperframes-cli",
        "framekit/hyperframes-registry",
        "framekit/media-use",
    ] {
        assert!(
            uids.contains(&expected.to_string()),
            "missing {expected} in {uids:?}"
        );
    }
    assert_eq!(state.skills.catalogue.active_count(), 5);
    assert!(
        state
            .skills
            .catalogue
            .by_uid("framekit/core")
            .unwrap()
            .locked
    );
    assert_eq!(
        state.skills.catalogue.active.first().map(String::as_str),
        Some("framekit/core")
    );

    // Locked skills cannot be disabled.
    state.toggle_skill("framekit/core");
    assert!(
        state
            .skills
            .error
            .as_deref()
            .is_some_and(|error| error.contains("locked"))
    );
    assert!(
        state
            .skills
            .catalogue
            .by_uid("framekit/core")
            .unwrap()
            .enabled
    );

    // Install a folder, verify copy/enable/catalogue membership.
    let source = write_skill_folder(root.path());
    state.install_skill_folder(&source);
    assert!(state.skills.error.is_none(), "{:?}", state.skills.error);
    let entry = state
        .skills
        .catalogue
        .by_uid("acme/demo-style")
        .cloned()
        .expect("installed skill in catalogue");
    assert!(entry.enabled);
    assert_eq!(entry.title, "Demo Style");
    assert_eq!(
        state.skills.selected_uid.as_deref(),
        Some("acme/demo-style")
    );
    assert!(
        state
            .skills
            .markdown
            .as_deref()
            .is_some_and(|text| text.contains("Demo Style"))
    );
    assert!(
        state
            .skills
            .files
            .iter()
            .any(|file| file == "references/palette.md")
    );
    assert_eq!(state.skills.catalogue.active_count(), 6);
    let copied = PathBuf::from(&entry.folder);
    assert!(copied.join("SKILL.md").is_file());

    // Installed skill cannot be installed twice.
    state.install_skill_folder(&source);
    assert!(
        state
            .skills
            .error
            .as_deref()
            .is_some_and(|error| error.contains("already installed"))
    );

    // Disable -> hidden from active order, still listed; enable -> returns.
    state.toggle_skill("acme/demo-style");
    assert!(state.skills.error.is_none(), "{:?}", state.skills.error);
    assert!(
        !state
            .skills
            .catalogue
            .by_uid("acme/demo-style")
            .unwrap()
            .enabled
    );
    assert!(
        !state
            .skills
            .catalogue
            .active
            .contains(&"acme/demo-style".into())
    );
    state.toggle_skill("acme/demo-style");
    assert!(
        state
            .skills
            .catalogue
            .by_uid("acme/demo-style")
            .unwrap()
            .enabled
    );
    assert!(
        state
            .skills
            .catalogue
            .active
            .contains(&"acme/demo-style".into())
    );

    // Remove moves the folder to app trash and forgets it.
    state.remove_skill("acme/demo-style");
    assert!(state.skills.error.is_none(), "{:?}", state.skills.error);
    assert!(state.skills.catalogue.by_uid("acme/demo-style").is_none());
    assert!(!copied.exists());
    let trashed = state.paths.data_dir().join("trash/skills/acme-demo-style");
    assert!(trashed.join("SKILL.md").is_file());
}

#[test]
fn p4_skills_screen_renders_and_click_actions_work() {
    let root = TempRoot::new("skills-ui");
    let mut state = state::test_state(root.path());
    state.screen = Screen::Skills;
    state.refresh_skills();
    let source = write_skill_folder(root.path());
    state.install_skill_folder(&source);
    assert!(state.skills.error.is_none());
    let mut rt = runtime(state, (1440.0, 900.0), true);
    assert!(has_key(&rt, "skills-summary"));
    assert!(has_key(&rt, "skills-bundle-framekit-core"));
    assert!(has_key(&rt, "skills-bundle-framekit-hyperframes"));
    assert!(has_key(&rt, "skill-card-acme-demo-style"));
    assert!(has_key(&rt, "skill-detail"));
    assert!(has_text(&rt, "HyperFrames Skill Bundle"));
    assert!(has_text(&rt, "Framekit Core"));
    assert_eq!(
        rt.state.skills.selected_uid.as_deref(),
        Some("acme/demo-style")
    );

    // View the bundled HyperFrames detail.
    rt.click("skills-view-framekit-hyperframes");
    rt.frame(0.02);
    rt.frame(0.02);
    assert_eq!(
        rt.state.skills.selected_uid.as_deref(),
        Some("framekit/hyperframes")
    );
    assert!(has_key(&rt, "skill-markdown"));
    assert!(
        has_text(&rt, "Framekit CLI"),
        "markdown text missing: {:?}",
        rt.elements()
            .into_iter()
            .filter_map(|element| element.text)
            .filter(|text| text.contains("Framekit"))
            .take(10)
            .collect::<Vec<_>>()
    );

    // Toggle the user skill off and back on from its card.
    rt.click("skill-toggle-acme-demo-style");
    rt.frame(0.02);
    rt.frame(0.02);
    assert!(
        !rt.state
            .skills
            .catalogue
            .by_uid("acme/demo-style")
            .unwrap()
            .enabled
    );
    rt.click("skill-toggle-acme-demo-style");
    rt.frame(0.02);
    rt.frame(0.02);
    assert!(
        rt.state
            .skills
            .catalogue
            .by_uid("acme/demo-style")
            .unwrap()
            .enabled
    );

    // Remove from its card.
    rt.click("skill-remove-acme-demo-style");
    rt.frame(0.02);
    rt.frame(0.02);
    assert!(
        rt.state
            .skills
            .catalogue
            .by_uid("acme/demo-style")
            .is_none()
    );
    assert!(!has_key(&rt, "skill-card-acme-demo-style"));
}

#[test]
fn p4_skills_context_payload_tracks_skills_references_and_selection() {
    let root = TempRoot::new("context");
    let mut state = state::test_state(root.path());
    let summary = state
        .store
        .create(NewProject {
            name: "Context Film".into(),
            aspect: Aspect::Landscape,
            fps: 30,
            duration: 10.0,
        })
        .unwrap();
    state.reload_projects();
    state.selected = state.find_project(summary.id()).cloned();
    state.refresh_skills();
    let first = state.agent_prompt_context().expect("context");
    assert!(first.block.contains("framekit/hyperframes —"));
    assert!(
        first
            .block
            .contains("Mandatory: every video task must load `framekit/hyperframes` first")
    );
    assert!(first.block.contains("TTS: Not installed (not installed)"));
    assert!(first.block.contains("References: none"));
    assert!(first.block.contains("Timeline selection: none"));

    // Install a skill + reference and change selection/model.
    let source = write_skill_folder(root.path());
    state.install_skill_folder(&source);
    fs::write(summary.dir.join("references/ref.png"), b"png").unwrap();
    let second = state.agent_prompt_context().expect("context2");
    assert_ne!(first.fingerprint, second.fingerprint);
    assert!(second.block.contains("acme/demo-style — Demo Style"));
    assert!(second.block.contains("references/ref.png (image, 3 bytes)"));
}

#[test]
fn p4_issues_dialog_parses_lint_and_check_events_and_watcher_paths_update() {
    let root = TempRoot::new("issues");
    let mut state = state::test_state(root.path());
    let summary = state
        .store
        .create(NewProject {
            name: "Issues Film".into(),
            aspect: Aspect::Landscape,
            fps: 30,
            duration: 4.0,
        })
        .unwrap();
    state.reload_projects();
    state.selected = state.find_project(summary.id()).cloned();
    state.screen = Screen::Project;
    state.selected = state.find_project(summary.id()).cloned();
    state.settings.last_screen = Screen::Project;
    state.settings.last_project_id = Some(summary.id().to_string());
    crate::workspace::enter_workspace_public(&mut state);
    assert!(state.workspace.is_some());
    let project_dir = summary.dir.clone();

    // Lint result arrives from media-host: findings are normalized with relative file paths.
    let lint = json!({
        "ok": false,
        "errorCount": 1,
        "warningCount": 1,
        "findings": [
            {
                "code": "missing_timeline_registry",
                "severity": "error",
                "message": "Missing `window.__timelines` registration.",
                "fixHint": "Register each composition timeline.",
                "file": project_dir.join("index.html").display().to_string()
            },
            {
                "code": "studio_missing_editable_id",
                "severity": "warning",
                "message": "Timed element has no id.",
                "file": project_dir.join("compositions/intro.html").display().to_string(),
                "line": 11,
                "column": 7,
                "snippet": "<section class=\"clip\">"
            }
        ]
    });
    assert!(
        state.handle_background_event(BackgroundEvent::MediaResponse {
            tag: "lint".into(),
            result: Ok(lint),
        })
    );
    {
        let ws = state.workspace.as_ref().unwrap();
        assert_eq!(ws.issues.status, IssueStatus::Ready);
        assert_eq!(ws.issues.findings.len(), 2);
        assert_eq!(ws.issues.findings[0].file.as_deref(), Some("index.html"));
        assert_eq!(
            ws.issues.findings[1].file.as_deref(),
            Some("compositions/intro.html")
        );
        assert_eq!(ws.issues.findings[1].line, Some(11));
        assert_eq!(ws.issues.error_count(), 1);
        assert_eq!(ws.issues.warning_count(), 1);
    }

    // Full check result sets the check summary.
    let check = json!({
        "ok": false,
        "errorCount": 1,
        "warningCount": 0,
        "findings": [
            {
                "code": "runtime_error",
                "severity": "error",
                "message": "Timeline is not registered.",
                "file": project_dir.join("index.html").display().to_string()
            }
        ]
    });
    state.handle_background_event(BackgroundEvent::MediaResponse {
        tag: "check".into(),
        result: Ok(check),
    });
    {
        let ws = state.workspace.as_ref().unwrap();
        assert!(!ws.issues.check.running);
        assert_eq!(ws.issues.check.ok, Some(false));
        assert!(
            ws.issues.check.summary.as_deref().is_some_and(
                |summary| summary.contains("1 errors") && summary.contains("0 warnings")
            )
        );
    }

    // Lint error surfaces an actionable message.
    state.handle_background_event(BackgroundEvent::MediaResponse {
        tag: "lint".into(),
        result: Err(RpcError {
            code: -32011,
            message: "HyperFrames CLI is missing".into(),
            data: None,
        }),
    });
    assert_eq!(
        state.workspace.as_ref().unwrap().issues.status,
        IssueStatus::Error
    );
    assert!(
        state
            .workspace
            .as_ref()
            .unwrap()
            .issues
            .error
            .as_deref()
            .is_some_and(|error| error.contains("HyperFrames CLI is missing"))
    );

    // Watcher paths feed the changed-files notice and refresh the timeline from disk.
    let html = fs::read_to_string(project_dir.join("index.html")).unwrap();
    let modified = html.replace(
        "id=\"title-card\"",
        "id=\"title-card\" data-test-marker=\"1\"",
    );
    fs::write(project_dir.join("index.html"), modified).unwrap();
    state.handle_project_changed_paths(vec![project_dir.join("index.html")]);
    let ws = state.workspace.as_ref().unwrap();
    assert_eq!(ws.changed_files, vec!["index.html".to_string()]);
    assert!(ws.timeline.is_some());
    assert_eq!(ws.issues.status, IssueStatus::Unavailable);
}

#[test]
fn p4_dock_skills_popover_and_project_updated_notice_render_and_close() {
    let root = TempRoot::new("dock-p4");
    let state = scene_state(root.path(), "dock-skills-popover");
    let mut rt = runtime(state, (1440.0, 900.0), true);
    assert!(has_key(&rt, "dock-skills-chip"));
    assert!(has_key(&rt, "dock-skills-popover"));
    assert!(has_text(&rt, "Active skills"));
    assert!(has_key(&rt, "dock-skill-framekit-core"));
    assert!(has_key(&rt, "dock-skills-manage"));
    rt.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    rt.frame(0.02);
    rt.frame(0.02);
    assert!(!rt.state.agent_ui.skills_popover_open);
    assert!(!has_key(&rt, "dock-skills-popover"));

    // Clicking the chip reopens it; "Manage skills" navigates to Skills and closes it.
    rt.click("dock-skills-chip");
    rt.frame(0.02);
    rt.frame(0.02);
    assert!(has_key(&rt, "dock-skills-popover"));
    rt.click("dock-skills-manage");
    rt.frame(0.02);
    rt.frame(0.02);
    assert_eq!(rt.state.screen, Screen::Skills);
    assert!(!rt.state.agent_ui.skills_popover_open);

    let updated = scene_state(root.path(), "dock-project-updated");
    let rt = runtime(updated, (1440.0, 900.0), true);
    assert!(has_key(&rt, "dock-project-updated"));
    assert!(has_text(
        &rt,
        "Project updated · index.html, compositions/intro.html"
    ));
}

#[test]
fn p4_skills_and_issues_scenes_fit_supported_windows() {
    for size in [(1440.0, 900.0), (1120.0, 720.0)] {
        for scene in [
            "skills",
            "skills-hyperframes",
            "skills-extras",
            "skills-disabled",
            "skills-empty-extras",
            "dock-skills-popover",
            "dock-project-updated",
            "issues-dialog",
            "issues-unavailable",
        ] {
            let root = TempRoot::new(&format!("fit-{scene}-{}", size.0 as u32));
            let state = scene_state(root.path(), scene);
            let rt = runtime(state, size, true);
            let [_, _, width, height] = rect(&rt, "root");
            assert_eq!([width, height], [size.0, size.1], "root size for {scene}");
            for key in [
                "page-heading",
                "skills-layout",
                "skills-summary",
                "skill-detail",
                "workspace-topbar",
                "workspace-issues",
                "agent-dock",
            ] {
                if has_key(&rt, key) {
                    let [x, _, w, _] = rect(&rt, key);
                    assert!(
                        x >= -0.5 && x + w <= size.0 + 0.5,
                        "{scene}: {key} overflows horizontally: x={x} w={w}"
                    );
                }
            }
            for key in ["issues-dialog-dialog", "model-picker-dialog-dialog"] {
                if has_key(&rt, key) {
                    let [x, y, w, h] = rect(&rt, key);
                    assert!(
                        x >= -0.5 && y >= -0.5 && x + w <= size.0 + 0.5 && y + h <= size.1 + 0.5,
                        "{scene}: {key} overflows window: {x},{y} {w}x{h}"
                    );
                }
            }
            if scene == "skills" || scene == "skills-extras" {
                assert!(has_key(&rt, "skills-summary"));
                assert!(has_key(&rt, "skill-detail"));
            }
            if scene == "issues-dialog" {
                assert!(has_key(&rt, "issues-dialog-dialog"));
                assert!(has_key(&rt, "issue-row-0"));
                assert!(has_text(&rt, "missing_timeline_registry"));
            }
            if scene == "issues-unavailable" {
                assert!(has_key(&rt, "issues-dialog-dialog"));
                assert!(has_text(
                    &rt,
                    "Install the video engine to check the project."
                ));
            }
        }
    }
}
