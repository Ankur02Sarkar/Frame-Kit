//! Phase 0 Rune capability spike (compiled only with `--features spike`).
//!
//! Proves the components Framekit's later phases rely on: `rune-kit` shell/Page, Sidebar,
//! Markdown, Timeline, the native `Player` + `Thumbnails`, and the background-subprocess
//! pattern used by the runtime sidecars. Findings are recorded in
//! `docs/adr/0006-rune-capabilities.md`.

use std::sync::mpsc;
use std::time::Duration;

use framekit_core::tokens::layout;
use rune::{
    Cx, El, Env, Player, Runtime, SurfaceFit, ThumbnailPrecision, Thumbnails, col, el, row,
};
use rune_kit::shell::{Page, Sidebar, SidebarRow};
use rune_kit::{ClipTone, Kit, Markdown, Timeline, TimelineClip, TimelineState, TimelineTrack};

/// Spike state: one timeline with a video clip and a music clip.
pub struct SpikeState {
    pub timeline: TimelineState,
}

impl Default for SpikeState {
    fn default() -> Self {
        let mut timeline = TimelineState::new();
        timeline.set_fps(24.0);
        timeline.add_track(TimelineTrack::new("video", "Video").tone(ClipTone::Accent));
        timeline.add_track(TimelineTrack::new("music", "Music").tone(ClipTone::Warning));
        timeline.add_clip(
            TimelineClip::new("scene-1", "video", 0, 36)
                .label("Title card")
                .tone(ClipTone::Accent),
        );
        timeline.add_clip(
            TimelineClip::new("music-1", "music", 0, 48)
                .label("Soundtrack")
                .tone(ClipTone::Warning),
        );
        Self { timeline }
    }
}

/// A full shell page containing sidebar, markdown and timeline components.
pub fn view(s: &SpikeState, cx: &mut Cx<SpikeState>) -> El {
    let dark = cx.system_dark();
    let k = Kit::neutral(dark);

    let sidebar = Sidebar::new()
        .label("Framekit sections")
        .child(
            SidebarRow::new("Projects")
                .on_select(|_: &mut SpikeState, _| {})
                .build(&k)
                .key("spike-sidebar-projects"),
        )
        .child(
            SidebarRow::new("Templates")
                .on_select(|_: &mut SpikeState, _| {})
                .build(&k)
                .key("spike-sidebar-templates"),
        )
        .build(&k);

    let markdown = Markdown::new(
        "# Rune capabilities\n\nThis page verifies `rune-kit` shell, markdown and timeline in one **headless** snapshot.\n\n- Custom Outfit font + design tokens\n- Native timeline (tracks, clips, ruler)\n- Player + thumbnails in the next test",
    )
    .key("spike-markdown")
    .build(&k);

    let timeline = Timeline::new(|s: &mut SpikeState| &mut s.timeline)
        .key("spike-timeline")
        .label("Spike sequence")
        .build(&s.timeline, [840.0, 200.0], &k);

    let body = row()
        .w_full()
        .h_full()
        .child(col().w(220.0).h_full().child(sidebar))
        .child(
            col()
                .grow(1.0)
                .min_h(0.0)
                .h_full()
                .px(24.0)
                .py(20.0)
                .gap(16.0)
                .fill(k.c.bg_base)
                .child(markdown)
                .child(timeline),
        );

    Page::new(body)
        .title("Capabilities spike")
        .titlebar_inset(cx.titlebar_inset())
        .build(&k)
}

struct PlayerState {
    clip: Player,
}

fn player_view(s: &PlayerState, _: &mut Cx<PlayerState>) -> El {
    el().key("spike-video")
        .size(320.0, 180.0)
        .video(&s.clip, SurfaceFit::Fit)
}

/// Headless Rune environment shared by the spike tests.
fn env() -> Env {
    Env {
        system_dark: true,
        scale: 1.0,
    }
}

#[test]
fn rune_kit_shell_sidebar_markdown_timeline_render_headlessly() {
    let mut rt = Runtime::new(
        SpikeState::default(),
        view,
        (layout::WINDOW_DEFAULT_WIDTH, 720.0),
        env(),
    );
    rt.frame(0.0);
    rt.frame(0.0);
    for key in ["spike-timeline", "spike-sidebar-projects", "spike-markdown"] {
        assert!(rt.find(key).is_some(), "missing spike element: {key}");
    }
    assert_eq!(rt.state.timeline.tracks().len(), 2);
    assert_eq!(rt.state.timeline.clips().len(), 2);
    assert_eq!(rt.state.timeline.fps(), 24.0);
}

fn make_test_clip() -> Option<std::path::PathBuf> {
    let path = std::env::temp_dir().join(format!("framekit-spike-{}.mp4", std::process::id()));
    let status = std::process::Command::new("ffmpeg")
        .args([
            "-y",
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=160x90:rate=10",
            "-t",
            "1",
            "-pix_fmt",
            "yuv420p",
            "-c:v",
            "libx264",
        ])
        .arg(&path)
        .status();
    match status {
        Ok(s) if s.success() => Some(path),
        _ => None,
    }
}

#[test]
fn player_and_thumbnails_read_a_local_mp4() {
    let Some(path) = make_test_clip() else {
        // ffmpeg is a runtime component; Phase 2 component tests cover it when absent.
        return;
    };
    let clip = Player::file(&path);
    let mut rt = Runtime::new(
        PlayerState { clip: clip.clone() },
        player_view,
        (320.0, 180.0),
        env(),
    );
    rt.frame(0.0);
    rt.frame(0.0);
    assert!(rt.find("spike-video").is_some());
    assert!(!clip.is_audio());

    let strip = Thumbnails::request(path.as_path())
        .times([0.0, 0.5])
        .max_size(80)
        .precision(ThumbnailPrecision::NearestKeyframe)
        .start();
    strip.wait();
    assert_eq!(strip.len(), 2);
    assert!(strip.is_done(), "thumbnail batch did not settle");
    assert_eq!(strip.completed(), 2);
    #[cfg(target_os = "macos")]
    assert!(
        strip.frame(0).is_some_and(|thumb| thumb.is_ready()),
        "expected a decoded thumbnail on macOS: {:?}",
        strip.frame(0).and_then(|thumb| thumb.error())
    );
    let _ = std::fs::remove_file(&path);
}

#[test]
fn subprocess_stdout_can_be_read_on_a_background_thread_via_channel() {
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};

    #[cfg(unix)]
    let mut command = {
        let mut cmd = Command::new("sh");
        cmd.args(["-c", "printf 'framekit-ready\\n'"])
            .stdout(Stdio::piped());
        cmd
    };
    #[cfg(windows)]
    let mut command = {
        let mut cmd = Command::new("cmd");
        cmd.args(["/C", "echo framekit-ready"])
            .stdout(Stdio::piped());
        cmd
    };

    let mut child = command.spawn().expect("spawn fixture process");
    let stdout = child.stdout.take().expect("piped stdout");
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let line = BufReader::new(stdout).lines().next();
        let _ = tx.send(line);
    });
    let line = rx
        .recv_timeout(Duration::from_secs(5))
        .expect("worker sent line")
        .expect("readable stdout")
        .expect("stdout line");
    assert_eq!(line.trim(), "framekit-ready");
    let _ = child.wait();
}
