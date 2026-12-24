//! Phase 8a core tests: direct clip edits, guards, history transactions and expression policy.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use framekit_core::agent_context::{ContextSelection, build_agent_context, diff_context};
use framekit_core::audio::sha256_hex;
use framekit_core::error::CoreError;
use framekit_core::history::{
    HistoryOutcome, begin_capture, commit_capture, redo, state as history_state, undo,
};
use framekit_core::project::{Aspect, NewProject, ProjectMeta};
use framekit_core::store::ProjectStore;
use framekit_core::timeline::parse_project_timeline;
use framekit_core::timeline_edit::{
    ClipChanges, EditContext, apply_clip_changes, delete_clip, reorder_track,
};

fn temp_root(label: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "framekit-timeline-edit-{label}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    fs::create_dir_all(&root).unwrap();
    root
}

fn copy_dir(source: &Path, dest: &Path) {
    fs::create_dir_all(dest).unwrap();
    for entry in fs::read_dir(source).unwrap().flatten() {
        let path = entry.path();
        let target = dest.join(entry.file_name());
        if path.is_dir() {
            copy_dir(&path, &target);
        } else {
            fs::copy(&path, &target).unwrap();
        }
    }
}

fn fixture_project(root: &Path) -> (PathBuf, ProjectMeta) {
    let fixture =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../test-fixtures/projects/render");
    let store = ProjectStore::new(root.join("data"), root.join("projects"));
    store.ensure_dirs().unwrap();
    let summary = store
        .create(NewProject {
            name: "Timeline Test".into(),
            aspect: Aspect::Landscape,
            fps: 24,
            duration: 2.0,
        })
        .unwrap();
    copy_dir(&fixture, &summary.dir);
    let mut meta = ProjectMeta::load_from(&summary.dir).unwrap();
    meta.duration = 2.0;
    meta.save_in(&summary.dir).unwrap();
    (summary.dir, meta)
}

fn edit_context(project_dir: &Path) -> EditContext {
    EditContext {
        base_dir: project_dir.to_path_buf(),
        fps: 24.0,
        project_duration: 2.0,
        media_durations: BTreeMap::new(),
    }
}

fn lint_project(project_dir: &Path) -> Option<serde_json::Value> {
    let cli = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../services/runtime/node_modules/hyperframes/bin/hyperframes.mjs");
    if !cli.is_file() {
        return None;
    }
    let output = std::process::Command::new("node")
        .arg(&cli)
        .arg("lint")
        .arg("--json")
        .current_dir(project_dir)
        .env("HYPERFRAMES_NO_UPDATE_CHECK", "1")
        .env("HYPERFRAMES_NO_TELEMETRY", "1")
        .env("HYPERFRAMES_NO_AUTO_INSTALL", "1")
        .output()
        .ok()?;
    serde_json::from_slice(&output.stdout).ok()
}

#[test]
fn t8_direct_edit_html_preserves_markup_and_passes_lint() {
    let root = temp_root("direct");
    let (project_dir, _) = fixture_project(&root);
    let index = project_dir.join("index.html");
    let html = fs::read_to_string(&index).unwrap();
    // Introduce an unrelated comment + custom block that edits must preserve byte-for-byte.
    let html = html.replace(
        "<h1 id=\"title\"",
        "<!-- keep this comment -->\n      <div id=\"note\" data-agent=\"keep\">note</div>\n      <h1 id=\"title\"",
    );
    fs::write(&index, &html).unwrap();
    let ctx = edit_context(&project_dir);
    let before = parse_project_timeline(&project_dir, 24.0, 2.0).unwrap();
    let title = before.find_clip("title").unwrap();
    assert_eq!(title.selector.as_deref(), Some("#title"));

    // Move and trim title.
    let moved = apply_clip_changes(
        &html,
        "title",
        &ClipChanges {
            start: Some(0.1),
            duration: Some(1.7),
            ..ClipChanges::default()
        },
        &ctx,
    )
    .unwrap();
    assert!(moved.html.contains("<!-- keep this comment -->"));
    assert!(moved.html.contains("id=\"note\" data-agent=\"keep\""));
    let after =
        framekit_core::timeline::parse_timeline_html(&moved.html, &project_dir, 24.0, 2.0).unwrap();
    let title_after = after.find_clip("title").unwrap();
    assert!((title_after.start - 0.1).abs() < 1e-6);
    assert!((title_after.duration - 1.7).abs() < 1e-6);
    // Sibling clip untouched.
    assert!(moved.html.contains("<div id=\"accent\" class=\"clip\" data-start=\"0.2\" data-duration=\"1.8\" data-track-index=\"1\"></div>"));

    // Flags roundtrip: mute, hide, lock then unlock / unhide / unmute.
    let flagged = apply_clip_changes(
        &moved.html,
        "title",
        &ClipChanges {
            muted: Some(true),
            hidden: Some(true),
            locked: Some(true),
            ..ClipChanges::default()
        },
        &ctx,
    )
    .unwrap();
    let doc = framekit_core::timeline::parse_timeline_html(&flagged.html, &project_dir, 24.0, 2.0)
        .unwrap();
    let clip = doc.find_clip("title").unwrap();
    assert!(clip.muted && clip.hidden && clip.locked);
    let unlocked_locked = apply_clip_changes(
        &flagged.html,
        "title",
        &ClipChanges {
            locked: Some(false),
            ..ClipChanges::default()
        },
        &ctx,
    )
    .unwrap();
    let unlocked = apply_clip_changes(
        &unlocked_locked.html,
        "title",
        &ClipChanges {
            muted: Some(false),
            hidden: Some(false),
            ..ClipChanges::default()
        },
        &ctx,
    )
    .unwrap();
    let doc = framekit_core::timeline::parse_timeline_html(&unlocked.html, &project_dir, 24.0, 2.0)
        .unwrap();
    let clip = doc.find_clip("title").unwrap();
    assert!(!clip.muted && !clip.hidden && !clip.locked);

    // Delete sibling and verify element/line removal.
    let deleted = delete_clip(&unlocked.html, "accent", &ctx).unwrap();
    assert!(!deleted.html.contains("id=\"accent\""));
    assert!(deleted.html.contains("id=\"title\""));

    // Track reorder swaps lane indexes in clips and section wrappers.
    let reordered = reorder_track(&moved.html, 0, 1, &ctx).unwrap();
    let doc =
        framekit_core::timeline::parse_timeline_html(&reordered.html, &project_dir, 24.0, 2.0)
            .unwrap();
    assert_eq!(doc.find_clip("title").unwrap().track_index, 1);
    assert_eq!(doc.find_clip("accent").unwrap().track_index, 0);

    // Write an edited file and let HyperFrames lint validate it.
    let mut final_html = deleted.html.clone();
    final_html = apply_clip_changes(
        &final_html,
        "title",
        &ClipChanges {
            start: Some(0.25),
            duration: Some(1.5),
            muted: Some(true),
            ..ClipChanges::default()
        },
        &ctx,
    )
    .unwrap()
    .html;
    fs::write(&index, &final_html).unwrap();
    if let Some(lint) = lint_project(&project_dir) {
        assert_eq!(lint["errorCount"], 0, "lint errors: {lint}");
        assert_eq!(lint["warningCount"], 0, "lint warnings: {lint}");
    }
    fs::remove_dir_all(root).ok();
}

#[test]
fn t8_invalid_edit_guard_blocks_overlap_range_lock_and_media_bounds() {
    let root = temp_root("guard");
    let (project_dir, _) = fixture_project(&root);
    let index = project_dir.join("index.html");
    let html = fs::read_to_string(&index).unwrap();
    let ctx = edit_context(&project_dir);

    // Same-track overlap: move accent onto title's lane at 0.5..2.3 overlapping title 0..2.
    let overlap = apply_clip_changes(
        &html,
        "accent",
        &ClipChanges {
            start: Some(0.5),
            track_index: Some(0),
            ..ClipChanges::default()
        },
        &ctx,
    )
    .unwrap_err();
    assert!(overlap.to_string().contains("overlap"), "{overlap}");

    // Touching endpoints on the same lane are allowed.
    let touching = apply_clip_changes(
        &html,
        "accent",
        &ClipChanges {
            start: Some(0.2),
            duration: Some(1.8),
            track_index: Some(0),
            ..ClipChanges::default()
        },
        &ctx,
    );
    // Title still occupies 0..2 on track 0, so this still overlaps; move title out first.
    assert!(touching.is_err());
    let title_moved = apply_clip_changes(
        &html,
        "title",
        &ClipChanges {
            start: Some(0.0),
            duration: Some(0.5),
            ..ClipChanges::default()
        },
        &ctx,
    )
    .unwrap();
    let touching = apply_clip_changes(
        &title_moved.html,
        "accent",
        &ClipChanges {
            start: Some(0.5),
            duration: Some(1.5),
            track_index: Some(0),
            ..ClipChanges::default()
        },
        &ctx,
    )
    .unwrap();
    assert!(touching.html.contains("data-start=\"0.5\""));

    // Out-of-range and minimum duration.
    for changes in [
        ClipChanges {
            start: Some(-0.5),
            ..ClipChanges::default()
        },
        ClipChanges {
            duration: Some(0.05),
            ..ClipChanges::default()
        },
        ClipChanges {
            duration: Some(601.0),
            ..ClipChanges::default()
        },
    ] {
        assert!(apply_clip_changes(&html, "accent", &changes, &ctx).is_err());
    }

    // Media source bounds only apply when a media duration is known.
    let mut media_ctx = edit_context(&project_dir);
    media_ctx.media_durations.insert("clip.mp4".into(), 3.0);
    let media_html = "<div data-composition-id=\"main\" data-duration=\"10\">\n  <video id=\"v\" class=\"clip\" src=\"clip.mp4\" data-start=\"0\" data-duration=\"2\" data-track-index=\"0\"></video>\n</div>";
    assert!(
        apply_clip_changes(
            media_html,
            "v",
            &ClipChanges {
                source_in: Some(2.0),
                duration: Some(2.0),
                ..ClipChanges::default()
            },
            &media_ctx
        )
        .is_err()
    );
    assert!(
        apply_clip_changes(
            media_html,
            "v",
            &ClipChanges {
                source_in: Some(1.0),
                duration: Some(2.0),
                ..ClipChanges::default()
            },
            &media_ctx
        )
        .is_ok()
    );

    // Locked clip: drag/trim rejected, unlock allowed; section lock blocks unlock.
    let locked = apply_clip_changes(
        &html,
        "title",
        &ClipChanges {
            locked: Some(true),
            ..ClipChanges::default()
        },
        &ctx,
    )
    .unwrap();
    let err = apply_clip_changes(
        &locked.html,
        "title",
        &ClipChanges {
            start: Some(0.1),
            ..ClipChanges::default()
        },
        &ctx,
    )
    .unwrap_err();
    assert!(err.to_string().contains("locked"), "{err}");
    assert!(
        apply_clip_changes(
            &locked.html,
            "title",
            &ClipChanges {
                locked: Some(false),
                ..ClipChanges::default()
            },
            &ctx
        )
        .is_ok()
    );
    let section_locked = "<div data-composition-id=\"main\" data-duration=\"5\">\n  <section data-track-index=\"0\" data-locked=\"true\">\n    <div id=\"a\" class=\"clip\" data-start=\"0\" data-duration=\"1\" data-track-index=\"0\"></div>\n  </section>\n</div>";
    let err = apply_clip_changes(
        section_locked,
        "a",
        &ClipChanges {
            locked: Some(false),
            ..ClipChanges::default()
        },
        &ctx,
    )
    .unwrap_err();
    assert!(err.to_string().contains("track section"), "{err}");

    // Expression reference blocks deletion; malformed HTML / no root rejected.
    let expr = "<div data-composition-id=\"main\" data-duration=\"10\">\n  <div id=\"intro\" class=\"clip\" data-start=\"0\" data-duration=\"2\" data-track-index=\"0\"></div>\n  <div id=\"later\" class=\"clip\" data-start=\"intro + 1\" data-duration=\"2\" data-track-index=\"1\"></div>\n</div>";
    let err = delete_clip(expr, "intro", &ctx).unwrap_err();
    assert!(err.to_string().contains("referenced by later"), "{err}");
    let bad = apply_clip_changes(
        "<p>nothing</p>",
        "title",
        &ClipChanges {
            start: Some(0.1),
            ..ClipChanges::default()
        },
        &ctx,
    );
    assert!(bad.is_err());
    fs::remove_dir_all(root).ok();
}

#[test]
fn t8_history_undo_redo_persistence_conflict_and_duplicate_exclusion() {
    let root = temp_root("history");
    let (project_dir, _) = fixture_project(&root);
    let index = project_dir.join("index.html");
    let original = fs::read_to_string(&index).unwrap();
    let original_meta = fs::read_to_string(project_dir.join(".framekit/project.json")).unwrap();
    let ctx = edit_context(&project_dir);
    let capture = begin_capture(&project_dir).unwrap();
    let outcome = apply_clip_changes(
        &original,
        "title",
        &ClipChanges {
            start: Some(0.5),
            duration: Some(1.2),
            ..ClipChanges::default()
        },
        &ctx,
    )
    .unwrap();
    fs::write(&index, &outcome.html).unwrap();
    let mut meta = ProjectMeta::load_from(&project_dir).unwrap();
    meta.updated_at = "2026-12-24T12:00:00Z".into();
    meta.save_in(&project_dir).unwrap();
    assert!(commit_capture(&project_dir, capture, "Move clip", "move", Some("title")).unwrap());
    let state = history_state(&project_dir);
    assert!(state.can_undo && !state.can_redo);
    assert_eq!(state.undo_label.as_deref(), Some("Move clip"));

    let undone: HistoryOutcome = undo(&project_dir).unwrap();
    assert_eq!(undone.clip_id.as_deref(), Some("title"));
    assert_eq!(fs::read_to_string(&index).unwrap(), original);
    assert_eq!(
        fs::read_to_string(project_dir.join(".framekit/project.json")).unwrap(),
        original_meta
    );
    assert!(history_state(&project_dir).can_redo);
    redo(&project_dir).unwrap();
    assert_eq!(fs::read_to_string(&index).unwrap(), outcome.html);

    // Stale undo is refused without touching an external agent edit.
    let external = format!(
        "{}\n<!-- agent edit -->\n",
        fs::read_to_string(&index).unwrap()
    );
    fs::write(&index, &external).unwrap();
    let err = undo(&project_dir).unwrap_err();
    assert!(matches!(err, CoreError::Conflict(_)));
    assert_eq!(fs::read_to_string(&index).unwrap(), external);
    // Restore expected state, undo, then a new edit clears redo.
    fs::write(&index, &outcome.html).unwrap();
    undo(&project_dir).unwrap();
    let capture = begin_capture(&project_dir).unwrap();
    let second = apply_clip_changes(
        &original,
        "accent",
        &ClipChanges {
            muted: Some(true),
            ..ClipChanges::default()
        },
        &ctx,
    )
    .unwrap();
    fs::write(&index, &second.html).unwrap();
    commit_capture(&project_dir, capture, "Mute clip", "mute", Some("accent")).unwrap();
    assert!(!history_state(&project_dir).can_redo);

    // Persisted history survives a reload and is excluded from project duplicate.
    let store = ProjectStore::new(root.join("data"), root.join("projects"));
    let summary = store
        .list()
        .unwrap()
        .into_iter()
        .next()
        .unwrap()
        .summary()
        .cloned()
        .unwrap();
    let duplicated = store.duplicate(&summary.meta.id).unwrap();
    assert!(!duplicated.dir.join(".framekit/history").exists());
    assert!(project_dir.join(".framekit/history/index.json").is_file());
    fs::remove_dir_all(root).ok();
}

#[test]
fn t8_context_selection_snapshot_block_and_change_notes() {
    let root = temp_root("selection");
    let (project_dir, _) = fixture_project(&root);
    let data = root.join("data");
    let clip = parse_project_timeline(&project_dir, 24.0, 2.0)
        .unwrap()
        .find_clip("title")
        .cloned()
        .unwrap();
    let selection = ContextSelection::clip(&clip, 0.5, 24.0);
    let first = build_agent_context(&project_dir, &data, None, None, None).unwrap();
    let selected = build_agent_context(&project_dir, &data, None, Some(&selection), None).unwrap();
    assert!(first.block.contains("Timeline selection: none"));
    assert!(selected.block.contains("Timeline selection: clip title"));
    assert!(selected.block.contains("selector #title"));
    assert!(selected.block.contains("playhead 00:00.50"));
    assert!(selected.block.contains("frame 12"));
    assert_ne!(first.fingerprint, selected.fingerprint);
    let diff = diff_context(&first.snapshot, &selected.snapshot);
    assert!(
        diff.lines
            .iter()
            .any(|line| line.starts_with("Timeline selection: none → clip title"))
    );
    let timecode = ContextSelection::timecode(1.25, 24.0);
    let time_selected =
        build_agent_context(&project_dir, &data, None, Some(&timecode), None).unwrap();
    assert!(
        time_selected
            .block
            .contains("Timeline selection: timecode playhead 00:01.25")
    );
    let cleared = build_agent_context(&project_dir, &data, None, None, None).unwrap();
    let diff = diff_context(&time_selected.snapshot, &cleared.snapshot);
    assert!(
        diff.lines
            .iter()
            .any(|line| line.contains("Timeline selection: timecode") && line.ends_with("→ none"))
    );
    let _ = sha256_hex(b"x");
    fs::remove_dir_all(root).ok();
}
