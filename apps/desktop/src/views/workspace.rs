//! Project workspace: stage, native player transport, timeline dock, export dialog.

use framekit_core::components::{CHROMIUM_COMPONENT, FFMPEG_COMPONENT, format_bytes};
use framekit_core::exports::{ExportHistory, ExportQuality};
use framekit_core::settings::{Screen, display_user_path};
use framekit_core::timeline::{ClipKind, TimelineClip, TimelineDoc, TrackKind};
use framekit_core::tokens::{dark, font_size, layout, light, radius, weight};
use rune::{
    Color, Cursor, El, FileDialogOptions, Icon, Key, KeyEvent, Phase, ScrollSpec, SurfaceFit,
    TextStyle, Tx, col, el, row, text,
};
use rune_kit::{Dialog, Kit};

use crate::icons;
use crate::state::{AppState, ToastKind};
use crate::theme::Palette;
use crate::timeline_state::ClipDragKind;
use crate::views::widgets::{self, body_style, caption_style, label_style, style};
use crate::workspace::{ExportUi, FitMode, LivePhase, WorkspaceState, live_fps_estimate};

const TRACK_LABEL_H: f32 = 28.0;

pub fn view(state: &AppState, p: &Palette, k: &Kit, window_width: f32, layer: &mut Vec<El>) -> El {
    let Some(ws) = &state.workspace else {
        return col()
            .key("workspace-empty")
            .w_full()
            .h_full()
            .items_center()
            .justify_center()
            .child(
                text("Select a project from the library.")
                    .font(body_style())
                    .color(p.text_muted),
            );
    };
    let rail = if state.settings.rail_expanded {
        state.settings.effective_rail_width() + 6.0
    } else {
        layout::RAIL_WIDTH + 1.0
    };
    let content_width = (window_width - rail).max(320.0);
    let dock_visible = state.agent_ui.dock.is_some() && !state.settings.agent_dock_collapsed;
    let dock_total = if dock_visible {
        crate::views::agent_dock::frame_width(state) + 1.0
    } else {
        0.0
    };
    let main_width = (content_width - dock_total).max(320.0);
    let main_col = col()
        .key("workspace-main")
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .min_h(0.0)
        .child(stage_area(state, ws, p, k, main_width))
        .child(transport_bar(state, ws, p, k, main_width < 720.0))
        .child(timeline_dock(state, ws, p, k, main_width));
    let body = if dock_visible {
        row()
            .key("workspace-body")
            .w_full()
            .grow(1.0)
            .shrink()
            .min_h(0.0)
            .items_stretch()
            .child(main_col)
            .child(crate::views::agent_dock::resize_handle(state, p))
            .child(crate::views::agent_dock::view(state, p, k, layer))
    } else {
        row()
            .key("workspace-body")
            .w_full()
            .grow(1.0)
            .shrink()
            .min_h(0.0)
            .items_stretch()
            .child(main_col)
    };

    if ws.export.dialog_open {
        export_dialog(state, ws, k, p, layer);
    }
    if ws.issues_dialog_open {
        issues_dialog(ws, k, p, layer);
    }
    crate::views::agent_dock::build_overlays(state, k, p, layer);

    col()
        .key("workspace")
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .fill(p.bg)
        .child(topbar(state, ws, p, k))
        .child(divider(p, "workspace-top-divider"))
        .child(body)
}

fn divider(p: &Palette, key: &'static str) -> El {
    el().key(key).w_full().h(1.0).shrink().fill(p.border)
}

fn topbar(state: &AppState, ws: &WorkspaceState, p: &Palette, k: &Kit) -> El {
    let name = state
        .selected
        .as_ref()
        .map(|project| project.meta.name.clone())
        .unwrap_or_else(|| "Project".into());
    let aspect = state
        .selected
        .as_ref()
        .map(|project| project.meta.aspect)
        .unwrap_or(framekit_core::project::Aspect::Landscape);
    let back = widgets::icon_action(
        &icons::ARROW_LEFT,
        "Back to projects",
        rune_kit::IconButtonVariant::Ghost,
        k,
        |s: &mut AppState, _| s.navigate(Screen::Home),
    )
    .key("workspace-back");

    let (status_label, status_color) = preview_status(ws, p);
    let status_key = "workspace-status";
    let status = row()
        .key(status_key)
        .h(28.0)
        .px(10.0)
        .items_center()
        .gap(7.0)
        .radius(radius::PILL)
        .fill(p.surface_raised)
        .border(1.0, p.border)
        .focusable(true)
        .role("button")
        .label(format!("Preview status: {status_label}"))
        .help(status_label.as_str())
        .on_press(|s: &mut AppState, _tx: &mut Tx| {
            if let Some(ws) = &s.workspace {
                if !ws.engine_ready {
                    s.open_engine_onboarding();
                } else {
                    s.request_preview_render();
                }
            }
        })
        .on_key(|s: &mut AppState, ev: &KeyEvent, tx| {
            if crate::views::activation_key(ev) {
                if let Some(ws) = &s.workspace {
                    if !ws.engine_ready {
                        s.open_engine_onboarding();
                    } else {
                        s.request_preview_render();
                    }
                }
                let _ = tx;
                true
            } else {
                false
            }
        })
        .child(el().size(7.0, 7.0).radius(3.5).fill(status_color))
        .child(
            text(&status_label)
                .key("workspace-status-label")
                .font(style(font_size::LABEL, weight::MEDIUM, 16.0))
                .color(p.text),
        );

    let mut actions = row().items_center().gap(2.0);
    if let Some(summary) = state.selected.clone() {
        let id_reveal = summary.meta.id.clone();
        let id_rename = summary.meta.id.clone();
        let id_duplicate = summary.meta.id.clone();
        let id_delete = summary.meta.id.clone();
        let reveal_path = summary.dir.clone();
        actions = actions
            .child(
                widgets::icon_action(
                    &icons::FOLDER,
                    "Reveal project folder",
                    rune_kit::IconButtonVariant::Ghost,
                    k,
                    move |s: &mut AppState, tx: &mut Tx| {
                        if let Err(error) =
                            crate::desktop_integration::reveal_in_file_manager(tx, &reveal_path)
                        {
                            s.push_toast(
                                ToastKind::Error,
                                "Could not reveal folder",
                                Some(error.to_string()),
                            );
                        }
                    },
                )
                .key("project-reveal"),
            )
            .child(
                widgets::icon_action(
                    &icons::PENCIL,
                    "Rename project",
                    rune_kit::IconButtonVariant::Ghost,
                    k,
                    move |s: &mut AppState, _tx: &mut Tx| s.open_rename_dialog(&id_rename),
                )
                .key("project-rename"),
            )
            .child(
                widgets::icon_action(
                    &icons::COPY,
                    "Duplicate project",
                    rune_kit::IconButtonVariant::Ghost,
                    k,
                    move |s: &mut AppState, _tx: &mut Tx| s.duplicate_project(&id_duplicate),
                )
                .key("project-duplicate"),
            )
            .child(
                widgets::icon_action(
                    &icons::TRASH,
                    "Delete project",
                    rune_kit::IconButtonVariant::Ghost,
                    k,
                    move |s: &mut AppState, _tx: &mut Tx| s.prompt_delete_project(&id_delete),
                )
                .key("project-delete"),
            );
        let _ = id_reveal;
    }

    let right = if ws.engine_ready {
        widgets::ember_button(
            "Export…",
            Some(&icons::EXPORT),
            k,
            *p,
            |s: &mut AppState, _| s.open_export_dialog(),
        )
        .key("workspace-export")
    } else {
        widgets::ember_button(
            "Set up engine",
            Some(&icons::DOWNLOAD),
            k,
            *p,
            |s: &mut AppState, _| s.open_engine_onboarding(),
        )
        .key("workspace-setup-engine")
    };

    let meta_row = row()
        .items_center()
        .gap(6.0)
        .child(widgets::meta_chip(
            &format!("{} · {}", aspect.id(), aspect.label()),
            p,
        ))
        .child(widgets::meta_chip(&format!("{} fps", ws.project_fps), p))
        .child(widgets::meta_chip(
            &format!(
                "{} s",
                framekit_core::scaffold::format_duration(ws.project_duration)
            ),
            p,
        ));

    row()
        .key("workspace-topbar")
        .w_full()
        .h(56.0)
        .shrink()
        .px(16.0)
        .items_center()
        .gap(10.0)
        .fill(p.bg)
        .child(back)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(
                    text(&name)
                        .key("workspace-title")
                        .font(style(17.0, weight::SEMIBOLD, 22.0))
                        .color(p.text)
                        .truncate(),
                )
                .child(meta_row),
        )
        .child(actions)
        .child(
            widgets::secondary_button(
                "Agent",
                Some(&icons::AGENTS),
                k,
                *p,
                |s: &mut AppState, _| s.agent_toggle_dock(),
            )
            .key("workspace-agent-toggle"),
        )
        .child(issues_pill(ws, p))
        .child(status)
        .child(
            widgets::secondary_button(
                "Voiceover…",
                Some(&icons::MIC),
                k,
                *p,
                |s: &mut AppState, _| s.open_voiceover_dialog(),
            )
            .key("workspace-voiceover"),
        )
        .child(right)
}

fn issues_pill(ws: &WorkspaceState, p: &Palette) -> El {
    use crate::workspace::IssueStatus;
    let (label, color) = match ws.issues.status {
        IssueStatus::Idle => ("Issues".to_string(), p.text_faint),
        IssueStatus::Checking => ("Checking…".to_string(), p.accent),
        IssueStatus::Unavailable => ("Issues · engine needed".to_string(), p.warning),
        IssueStatus::Error => ("Issues · check failed".to_string(), p.danger),
        IssueStatus::Ready => {
            let errors = ws.issues.error_count();
            let warnings = ws.issues.warning_count();
            if errors == 0 && warnings == 0 {
                ("No issues".to_string(), p.success)
            } else {
                (
                    format!("Issues {errors}E {warnings}W"),
                    if errors > 0 { p.danger } else { p.warning },
                )
            }
        }
    };
    row()
        .key("workspace-issues")
        .h(28.0)
        .px(10.0)
        .items_center()
        .gap(7.0)
        .radius(radius::PILL)
        .fill(p.surface_raised)
        .border(1.0, p.border)
        .focusable(true)
        .role("button")
        .label(format!("Project issues: {label}"))
        .help(label.as_str())
        .on_press(|s: &mut AppState, _tx: &mut Tx| s.toggle_issues_dialog())
        .on_key(|s: &mut AppState, ev: &KeyEvent, _tx| {
            if crate::views::activation_key(ev) {
                s.toggle_issues_dialog();
                true
            } else {
                false
            }
        })
        .child(el().size(7.0, 7.0).radius(3.5).fill(color))
        .child(
            text(&label)
                .key("workspace-issues-label")
                .font(style(font_size::LABEL, weight::MEDIUM, 16.0))
                .color(p.text),
        )
}

fn issues_dialog(ws: &WorkspaceState, k: &Kit, p: &Palette, layer: &mut Vec<El>) {
    use crate::workspace::IssueStatus;
    let mut body = col().key("issues-body").w_full().gap(12.0).pt(2.0);
    let status_line = match ws.issues.status {
        IssueStatus::Idle => "Run lint to check this project.".to_string(),
        IssueStatus::Checking => "Checking the composition…".to_string(),
        IssueStatus::Unavailable => ws
            .issues
            .error
            .clone()
            .unwrap_or_else(|| "Install the video engine to check the project.".into()),
        IssueStatus::Error => ws
            .issues
            .error
            .clone()
            .unwrap_or_else(|| "The project check could not be completed.".into()),
        IssueStatus::Ready => {
            let errors = ws.issues.error_count();
            let warnings = ws.issues.warning_count();
            if errors == 0 && warnings == 0 {
                "Framekit lint found no errors or warnings.".to_string()
            } else {
                format!("Framekit lint: {errors} error(s) · {warnings} warning(s)")
            }
        }
    };
    let status_color = match ws.issues.status {
        IssueStatus::Ready if ws.issues.error_count() == 0 && ws.issues.warning_count() == 0 => {
            p.success
        }
        IssueStatus::Ready if ws.issues.error_count() > 0 => p.danger,
        IssueStatus::Ready => p.warning,
        IssueStatus::Error => p.danger,
        IssueStatus::Unavailable => p.warning,
        _ => p.text_muted,
    };
    body = body.child(
        row()
            .key("issues-status")
            .w_full()
            .items_center()
            .gap(8.0)
            .child(el().size(8.0, 8.0).radius(4.0).fill(status_color))
            .child(
                text(status_line)
                    .font(caption_style())
                    .color(p.text_muted)
                    .grow(1.0)
                    .min_w(0.0)
                    .wrap(),
            ),
    );
    if let Some(error) = &ws.issues.check.error {
        body = body.child(widgets::field_error(error, p).key("issues-check-error"));
    }
    if let Some(summary) = &ws.issues.check.summary {
        let ok = ws.issues.check.ok.unwrap_or(false);
        body = body.child(
            row()
                .key("issues-check-summary")
                .w_full()
                .items_center()
                .gap(8.0)
                .child(widgets::pill(
                    p,
                    if ok {
                        p.success.alpha(0.16)
                    } else {
                        p.danger.alpha(0.14)
                    },
                    if ok { p.success } else { p.danger },
                    if ok {
                        "Check passed"
                    } else {
                        "Check needs attention"
                    },
                ))
                .child(
                    text(format!("Full check: {summary}"))
                        .font(caption_style())
                        .color(p.text_muted),
                ),
        );
    }

    let mut findings = col().key("issues-list").w_full().gap(8.0);
    let mut shown = 0usize;
    for (index, finding) in ws.issues.findings.iter().enumerate() {
        if shown >= 30 {
            break;
        }
        shown += 1;
        let (badge_fill, badge_ink) = match finding.severity.as_str() {
            "error" => (p.danger.alpha(0.14), p.danger),
            "warning" => (p.warning.alpha(0.14), p.warning),
            _ => (p.surface_overlay, p.text_muted),
        };
        let location = match (&finding.file, finding.line) {
            (Some(file), Some(line)) => format!("{file}:{line}"),
            (Some(file), None) => file.clone(),
            _ => String::new(),
        };
        let mut card = col()
            .key(format!("issue-row-{index}"))
            .w_full()
            .padding(10.0)
            .radius(radius::MD)
            .fill(p.surface_raised)
            .border(1.0, p.border)
            .gap(4.0)
            .child(
                row()
                    .w_full()
                    .items_center()
                    .gap(7.0)
                    .child(widgets::pill(
                        p,
                        badge_fill,
                        badge_ink,
                        &finding.severity.to_uppercase(),
                    ))
                    .child(
                        text(&finding.code)
                            .font(TextStyle::new(font_size::CAPTION, weight::MEDIUM).mono())
                            .color(p.text_muted),
                    )
                    .child(el().grow(1.0).min_w(0.0))
                    .child(
                        text(location)
                            .font(caption_style())
                            .color(p.text_faint)
                            .truncate(),
                    ),
            )
            .child(
                text(&finding.message)
                    .font(style(font_size::LABEL, weight::MEDIUM, 17.0))
                    .color(p.text)
                    .wrap(),
            );
        if let Some(hint) = &finding.fix_hint {
            card = card.child(text(hint).font(caption_style()).color(p.text_muted).wrap());
        }
        if let Some(snippet) = &finding.snippet {
            card = card.child(
                text(snippet.clone())
                    .font(TextStyle::new(font_size::CAPTION, weight::REGULAR).mono())
                    .color(p.text_faint)
                    .truncate(),
            );
        }
        findings = findings.child(card);
    }
    if ws.issues.findings.is_empty() {
        findings = findings.child(
            text(match ws.issues.status {
                IssueStatus::Checking => "Lint is running…",
                IssueStatus::Unavailable => {
                    "The issue list appears once Chrome and FFmpeg are installed."
                }
                IssueStatus::Error => "Fix the error above and recheck.",
                _ => "No findings to fix.",
            })
            .key("issues-empty")
            .font(caption_style())
            .color(p.text_muted)
            .wrap(),
        );
    } else {
        findings = findings.child(
            text(format!(
                "Showing {} of {} finding(s).",
                shown,
                ws.issues.findings.len()
            ))
            .font(caption_style())
            .color(p.text_faint),
        );
    }
    body = body.child(
        row()
            .key("issues-scroll")
            .w_full()
            .max_h(360.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .child(findings),
    );

    let footer = row()
        .key("issues-footer")
        .w_full()
        .items_center()
        .justify_between()
        .px(18.0)
        .py(12.0)
        .child(
            widgets::ghost_button("Close", None, k, *p, |s: &mut AppState, _| {
                s.toggle_issues_dialog()
            })
            .key("issues-close"),
        )
        .child(
            row()
                .items_center()
                .gap(8.0)
                .child(
                    widgets::secondary_button(
                        if ws.issues.check.running {
                            "Checking project…"
                        } else {
                            "Run full check"
                        },
                        None,
                        k,
                        *p,
                        |s: &mut AppState, _| s.request_project_check(),
                    )
                    .key("issues-run-check"),
                )
                .child(
                    widgets::ember_button(
                        "Recheck lint",
                        Some(&icons::REFRESH),
                        k,
                        *p,
                        |s: &mut AppState, _| s.request_lint(),
                    )
                    .key("issues-recheck"),
                ),
        );

    Dialog::new("issues-dialog", "Project issues")
        .description(
            "Framekit lint and the optional full check surface problems the agent should fix.",
        )
        .open(true)
        .fit()
        .width(620.0)
        .body_padded(true)
        .footer(footer)
        .on_close(|s: &mut AppState| s.toggle_issues_dialog())
        .on_key(|s: &mut AppState, ev: &KeyEvent, _tx| {
            if matches!(ev.key, Key::Escape) {
                s.toggle_issues_dialog();
                true
            } else {
                false
            }
        })
        .child(body)
        .build(k, layer);
}

fn preview_status(ws: &WorkspaceState, p: &Palette) -> (String, Color) {
    if !ws.engine_ready {
        ("Engine not set up".into(), p.warning)
    } else if ws.rendering {
        (
            format!("Rendering draft… {:.0}%", ws.render_pct.clamp(0.0, 100.0)),
            p.accent,
        )
    } else if ws.preview_error.is_some() && ws.preview.is_none() {
        ("Render failed".into(), p.danger)
    } else if ws.preview.is_none() {
        ("No preview yet".into(), p.text_muted)
    } else if ws.preview_stale {
        ("Preview out of date".into(), p.warning)
    } else {
        ("Preview ready".into(), p.success)
    }
}

// ---------------------------------------------------------------------------
// Stage
// ---------------------------------------------------------------------------

fn stage_area(
    state: &AppState,
    ws: &WorkspaceState,
    p: &Palette,
    k: &Kit,
    content_width: f32,
) -> El {
    let inner_width = (content_width - 60.0).max(200.0);
    let stage_inner = if !ws.engine_ready {
        if let Some(install) = &state.component_install {
            installing_card(state, install, p, k, inner_width)
        } else {
            missing_engine_card(state, p, k, inner_width)
        }
    } else if ws.live_active() {
        if ws.live.frame.is_some() {
            live_stage(ws, p, k, inner_width)
        } else {
            live_loading_card(ws, p, k, inner_width)
        }
    } else if ws.preview.is_some() {
        preview_stage(ws, p, k, inner_width)
    } else if ws.rendering {
        rendering_card(ws, p, k, inner_width)
    } else if let Some(error) = &ws.preview_error {
        error_card(error, p, k)
    } else {
        no_preview_card(p, k)
    };

    col()
        .key("workspace-stage-wrap")
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .px(16.0)
        .pt(12.0)
        .pb(8.0)
        .child(
            col()
                .key("workspace-stage")
                .w_full()
                .h_full()
                .min_h(0.0)
                .radius(radius::LG)
                .fill(p.stage)
                .border(1.0, p.stage_grid)
                .items_center()
                .justify_center()
                .child(stage_inner),
        )
}

fn missing_engine_card(state: &AppState, p: &Palette, k: &Kit, inner_width: f32) -> El {
    let chromium = state.components.component_def(CHROMIUM_COMPONENT).ok();
    let ffmpeg = state.components.component_def(FFMPEG_COMPONENT).ok();
    let size_line = format!(
        "{} download · managed privately by Framekit",
        format_bytes(
            chromium
                .map(|def| def.download_bytes(state.components.target()))
                .unwrap_or(0)
                + ffmpeg
                    .map(|def| def.download_bytes(state.components.target()))
                    .unwrap_or(0)
        )
    );
    let comp_row = row()
        .items_center()
        .gap(8.0)
        .child(component_chip(
            "Chrome headless shell",
            chromium
                .map(|def| def.version.as_str())
                .unwrap_or("158.0.8127.107"),
            chromium
                .map(|def| def.download_bytes(state.components.target()))
                .unwrap_or(111_826_542),
            p,
        ))
        .child(component_chip(
            "FFmpeg",
            ffmpeg.map(|def| def.version.as_str()).unwrap_or("6.1.1"),
            ffmpeg
                .map(|def| def.download_bytes(state.components.target()))
                .unwrap_or(167_642_880),
            p,
        ));
    col()
        .key("engine-missing-card")
        .w(inner_width.min(620.0))
        .items_center()
        .gap(10.0)
        .padding(14.0)
        .child(
            el().size(44.0, 44.0)
                .radius(14.0)
                .fill(p.surface)
                .border(1.0, p.border)
                .center()
                .child(icons::render(&icons::FILM, 20.0, p.accent)),
        )
        .child(
            text("Set up the video engine")
                .key("engine-missing-title")
                .font(style(19.0, weight::SEMIBOLD, 26.0))
                .color(Color::WHITE),
        )
        .child(
            text("Framekit renders previews and exports with its own headless Chrome and FFmpeg. Install them once — nothing else leaves your Mac.")
                .key("engine-missing-detail")
                .max_w(520.0)
                .wrap()
                .align(rune::Align::Center)
                .font(style(font_size::LABEL, weight::REGULAR, 18.0))
                .color(p.text_muted),
        )
        .child(comp_row)
        .child(
            text(&size_line)
                .font(style(font_size::CAPTION, weight::MEDIUM, 15.0))
                .color(p.text_faint),
        )
        .child(
            row().pt(2.0).child(
                widgets::ember_button(
                    "Set up video engine",
                    Some(&icons::DOWNLOAD),
                    k,
                    *p,
                    |s: &mut AppState, _| s.start_engine_setup(),
                )
                .key("engine-setup-start"),
            ),
        )
}

fn component_chip(name: &str, version: &str, bytes: u64, p: &Palette) -> El {
    row()
        .h(28.0)
        .px(10.0)
        .items_center()
        .gap(6.0)
        .radius(radius::SM)
        .fill(p.surface)
        .border(1.0, p.border)
        .child(
            text(name)
                .font(style(font_size::LABEL, weight::MEDIUM, 16.0))
                .color(p.text),
        )
        .child(
            text(format!("{version} · {}", format_bytes(bytes)))
                .font(style(font_size::CAPTION, weight::MEDIUM, 14.0))
                .color(p.text_muted),
        )
}

fn installing_card(
    state: &AppState,
    install: &crate::state::ComponentInstallUi,
    p: &Palette,
    k: &Kit,
    inner_width: f32,
) -> El {
    let component_name = state
        .components
        .component_def(&install.component)
        .map(|def| def.name.clone())
        .unwrap_or_else(|_| install.component.clone());
    let (phase_label, downloaded, total, pct) = match &install.progress {
        Some(progress) => {
            let phase = match progress.phase {
                framekit_core::components::InstallPhase::Downloading => "Downloading",
                framekit_core::components::InstallPhase::Verifying => "Verifying",
                framekit_core::components::InstallPhase::Extracting => "Extracting",
                framekit_core::components::InstallPhase::Finalizing => "Finishing",
            };
            (
                phase.to_string(),
                progress.downloaded_bytes,
                progress.total_bytes,
                progress.percent,
            )
        }
        None => ("Preparing".to_string(), 0, 0, 0.0),
    };
    let label = if install.cancelling {
        "Cancelling installation…".to_string()
    } else {
        format!("Installing {component_name} · {phase_label}")
    };
    col()
        .key("engine-installing-card")
        .w(inner_width.min(560.0))
        .items_center()
        .gap(12.0)
        .padding(16.0)
        .child(
            el().size(42.0, 42.0)
                .radius(14.0)
                .fill(p.surface)
                .border(1.0, p.border)
                .center()
                .child(icons::render(&icons::DOWNLOAD, 19.0, p.accent)),
        )
        .child(
            text(&label)
                .key("engine-installing-title")
                .font(style(18.0, weight::SEMIBOLD, 24.0))
                .color(Color::WHITE),
        )
        .child(progress_bar(pct / 100.0, 460.0, 6.0, p.accent, p.border))
        .child(
            text(format!(
                "{:.0}% · {} of {}",
                pct.clamp(0.0, 100.0),
                format_bytes(downloaded),
                format_bytes(total)
            ))
            .key("engine-installing-detail")
            .font(
                TextStyle::new(font_size::CAPTION, weight::MEDIUM)
                    .lh(15.0)
                    .mono(),
            )
            .color(p.text_muted),
        )
        .child(
            widgets::secondary_button("Cancel", None, k, *p, |s: &mut AppState, _| {
                s.cancel_component_install()
            })
            .key("engine-installing-cancel"),
        )
}

fn progress_bar(fraction: f32, width: f32, height: f32, color: Color, track: Color) -> El {
    let fill_width = (fraction.clamp(0.0, 1.0) * width).max(0.0);
    el().w(width)
        .h(height)
        .radius(height / 2.0)
        .fill(track)
        .child(
            el().w(fill_width)
                .h(height)
                .radius(height / 2.0)
                .fill(color),
        )
}

fn live_stage(ws: &WorkspaceState, p: &Palette, k: &Kit, _inner_width: f32) -> El {
    let Some(image) = ws.live.frame.as_ref() else {
        return el();
    };
    let fps = live_fps_estimate(ws.live.last_capture_ms);
    let project_fps = ws.project_fps.max(1);
    let time_label = ws
        .live
        .frame_time
        .map(|t| format!("{t:.2} s"))
        .unwrap_or_else(|| "0.00 s".into());
    let detail = if ws.live.phase == LivePhase::Opening {
        "starting…".to_string()
    } else if let Some(fps) = fps {
        format!("{time_label} · ~{fps}/{project_fps} fps")
    } else if ws.live.inflight.is_some() {
        "updating…".to_string()
    } else {
        "muted".to_string()
    };
    let info = widgets::icon_action(
        &icons::INFO,
        "About live preview frame rate",
        rune_kit::IconButtonVariant::Ghost,
        k,
        |s: &mut AppState, _| s.toggle_live_info(),
    )
    .key("live-stage-info");
    let header = row()
        .key("live-stage-badge")
        .w_full()
        .h(26.0)
        .shrink()
        .px(10.0)
        .items_center()
        .gap(7.0)
        .fill(p.surface)
        .child(el().size(7.0, 7.0).radius(3.5).fill(p.accent))
        .child(
            text("Live preview · muted audio")
                .key("live-stage-title")
                .font(style(font_size::CAPTION, weight::MEDIUM, 14.0))
                .color(p.text),
        )
        .child(info)
        .child(el().grow(1.0).min_w(0.0))
        .child(
            text(detail)
                .key("live-stage-detail")
                .shrink()
                .min_w(0.0)
                .truncate()
                .font(
                    TextStyle::new(font_size::CAPTION, weight::MEDIUM)
                        .lh(14.0)
                        .mono(),
                )
                .color(p.text_faint),
        );
    let mut card = col()
        .key("live-stage-card")
        .w_full()
        .h_full()
        .min_h(0.0)
        .gap(0.0)
        .fill(p.stage)
        .child(header);
    if ws.live.info_open {
        let info_text = match fps {
            Some(fps) => format!(
                "Live preview captures one frame at a time, so playback runs at about {fps} fps instead of the project's {project_fps} fps. Frames hold until the next capture is ready; use the rendered preview for smooth playback."
            ),
            None => format!(
                "Live preview captures one frame at a time, so playback runs below the project's {project_fps} fps. Frames hold until the next capture is ready; use the rendered preview for smooth playback."
            ),
        };
        card = card.child(
            row()
                .key("live-stage-info-banner")
                .w_full()
                .shrink()
                .px(10.0)
                .py(6.0)
                .items_center()
                .gap(7.0)
                .fill(p.surface_raised)
                .child(icons::render(&icons::INFO, 13.0, p.accent))
                .child(
                    text(info_text)
                        .key("live-stage-info-text")
                        .grow(1.0)
                        .min_w(0.0)
                        .wrap()
                        .font(caption_style())
                        .color(p.text_muted),
                ),
        );
    }
    card.child(
        el().key("live-stage-frame")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .pixels_fit(image.pixels(), ws.fit.to_surface()),
    )
}

fn live_loading_card(ws: &WorkspaceState, p: &Palette, k: &Kit, inner_width: f32) -> El {
    let detail = if ws.live.failures > 0 {
        "Retrying the live session…"
    } else {
        "Framekit is starting the live preview in headless Chrome. This takes about half a second."
    };
    col()
        .key("live-loading-card")
        .w(inner_width.min(480.0))
        .items_center()
        .gap(10.0)
        .padding(16.0)
        .child(
            el().size(42.0, 42.0)
                .radius(14.0)
                .fill(p.surface)
                .border(1.0, p.border)
                .center()
                .child(icons::render(&icons::PLAY, 18.0, p.accent)),
        )
        .child(
            text("Starting live preview…")
                .key("live-loading-title")
                .font(style(18.0, weight::SEMIBOLD, 24.0))
                .color(Color::WHITE),
        )
        .child(
            text(detail)
                .key("live-loading-detail")
                .max_w(400.0)
                .wrap()
                .align(rune::Align::Center)
                .font(caption_style())
                .color(p.text_muted),
        )
        .child(
            widgets::secondary_button(
                "Use rendered preview",
                Some(&icons::FILM),
                k,
                *p,
                |s: &mut AppState, _| s.toggle_live_preview(),
            )
            .key("stage-use-rendered"),
        )
}

fn preview_stage(ws: &WorkspaceState, p: &Palette, k: &Kit, inner_width: f32) -> El {
    let mut content = col().w_full().h_full().min_h(0.0).gap(0.0);
    if ws.live.enabled && ws.live.phase == LivePhase::Fallback {
        let reason = ws
            .live
            .fallback_reason
            .clone()
            .unwrap_or_else(|| "Live preview is unavailable.".into());
        content = content.child(
            row()
                .key("stage-live-fallback")
                .w_full()
                .h(30.0)
                .px(10.0)
                .items_center()
                .gap(8.0)
                .fill(p.warning.alpha(0.14))
                .child(icons::render(&icons::WARNING, 13.0, p.warning))
                .child(
                    text(format!(
                        "Live preview unavailable — using rendered draft preview · {}",
                        first_line(&reason)
                    ))
                    .grow(1.0)
                    .min_w(0.0)
                    .truncate()
                    .font(caption_style())
                    .color(p.warning),
                )
                .child(
                    widgets::ghost_button(
                        "Retry live",
                        Some(&icons::REFRESH),
                        k,
                        *p,
                        |s: &mut AppState, _| s.retry_live_preview(),
                    )
                    .key("stage-retry-live"),
                ),
        );
    }
    if ws.rendering {
        content = content.child(
            row()
                .key("stage-render-progress")
                .w_full()
                .h(28.0)
                .px(10.0)
                .items_center()
                .gap(8.0)
                .child(
                    text(format!(
                        "{} · {:.0}%",
                        if ws.render_phase.is_empty() {
                            "Rendering draft".into()
                        } else {
                            ws.render_phase.clone()
                        },
                        ws.render_pct
                    ))
                    .font(style(font_size::CAPTION, weight::MEDIUM, 14.0))
                    .color(p.text),
                )
                .child(progress_bar(
                    ws.render_pct / 100.0,
                    (inner_width - 180.0).max(60.0),
                    4.0,
                    p.accent,
                    p.border,
                ))
                .child(el().grow(1.0))
                .child(
                    widgets::ghost_button("Cancel", None, k, *p, |s: &mut AppState, _| {
                        s.cancel_preview_render()
                    })
                    .key("workspace-cancel-preview"),
                ),
        );
    }
    if ws.preview_stale && !ws.rendering {
        content = content.child(
            row()
                .key("stage-stale-badge")
                .w_full()
                .h(30.0)
                .px(12.0)
                .items_center()
                .gap(8.0)
                .child(icons::render(&icons::WARNING, 13.0, p.warning))
                .child(
                    text("Preview out of date — render to refresh")
                        .font(style(font_size::CAPTION, weight::MEDIUM, 14.0))
                        .color(p.warning),
                )
                .child(el().grow(1.0))
                .child(
                    widgets::secondary_button(
                        "Render now",
                        Some(&icons::REFRESH),
                        k,
                        *p,
                        |s: &mut AppState, _| s.request_preview_render(),
                    )
                    .key("stage-render-now"),
                ),
        );
    }
    if let Some(error) = &ws.preview_error {
        content = content.child(
            row()
                .key("stage-error-banner")
                .w_full()
                .px(12.0)
                .py(6.0)
                .items_center()
                .gap(8.0)
                .fill(p.danger.alpha(0.14))
                .child(icons::render(&icons::WARNING, 13.0, p.danger))
                .child(
                    text(first_line(error))
                        .grow(1.0)
                        .min_w(0.0)
                        .truncate()
                        .font(caption_style())
                        .color(p.danger),
                )
                .child(
                    widgets::secondary_button(
                        "Retry",
                        Some(&icons::REFRESH),
                        k,
                        *p,
                        |s: &mut AppState, _| s.request_preview_render(),
                    )
                    .key("workspace-retry"),
                ),
        );
    }
    let video = if let Some(player) = &ws.player {
        el().key("workspace-video")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .video(player, ws.fit.to_surface())
    } else {
        el().key("workspace-video-placeholder")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .center()
            .child(icons::render(&icons::FILM, 26.0, p.text_muted))
    };
    content.child(video)
}

fn rendering_card(ws: &WorkspaceState, p: &Palette, k: &Kit, inner_width: f32) -> El {
    let _ = k;
    col()
        .key("stage-rendering-card")
        .w(inner_width.min(520.0))
        .items_center()
        .gap(12.0)
        .child(
            el().size(42.0, 42.0)
                .radius(14.0)
                .fill(p.surface)
                .border(1.0, p.border)
                .center()
                .child(icons::render(&icons::FILM, 19.0, p.accent)),
        )
        .child(
            text(format!(
                "{} · {:.0}%",
                if ws.render_phase.is_empty() {
                    "Rendering draft preview".into()
                } else {
                    ws.render_phase.clone()
                },
                ws.render_pct
            ))
            .key("stage-rendering-title")
            .font(style(18.0, weight::SEMIBOLD, 24.0))
            .color(Color::WHITE),
        )
        .child(progress_bar(
            ws.render_pct / 100.0,
            inner_width.min(420.0),
            5.0,
            p.accent,
            p.border,
        ))
        .child(
            text("Framekit is capturing frames with Chrome and encoding with FFmpeg.")
                .w(inner_width.min(420.0))
                .wrap()
                .align(rune::Align::Center)
                .font(caption_style())
                .color(p.text_muted),
        )
        .child(
            widgets::secondary_button("Cancel render", None, k, *p, |s: &mut AppState, _| {
                s.cancel_preview_render()
            })
            .key("workspace-cancel-preview"),
        )
}

fn error_card(error: &str, p: &Palette, k: &Kit) -> El {
    col()
        .key("stage-error-card")
        .w(560.0)
        .max_w(90.0)
        .items_center()
        .gap(10.0)
        .padding(16.0)
        .child(
            el().size(42.0, 42.0)
                .radius(14.0)
                .fill(p.danger.alpha(0.15))
                .border(1.0, p.danger.alpha(0.35))
                .center()
                .child(icons::render(&icons::WARNING, 19.0, p.danger)),
        )
        .child(
            text("Preview couldn't render")
                .key("stage-error-title")
                .font(style(18.0, weight::SEMIBOLD, 24.0))
                .color(Color::WHITE),
        )
        .child(
            text(truncate(error, 360))
                .key("stage-error-detail")
                .w(480.0)
                .wrap()
                .align(rune::Align::Center)
                .font(
                    TextStyle::new(font_size::CAPTION, weight::MEDIUM)
                        .lh(16.0)
                        .mono(),
                )
                .color(p.text_muted),
        )
        .child(
            widgets::ember_button(
                "Try again",
                Some(&icons::REFRESH),
                k,
                *p,
                |s: &mut AppState, _| s.request_preview_render(),
            )
            .key("workspace-retry"),
        )
}

fn no_preview_card(p: &Palette, k: &Kit) -> El {
    col()
        .key("stage-no-preview-card")
        .items_center()
        .gap(10.0)
        .padding(16.0)
        .child(
            el().size(42.0, 42.0)
                .radius(14.0)
                .fill(p.surface)
                .border(1.0, p.border)
                .center()
                .child(icons::render(&icons::FILM, 19.0, p.accent)),
        )
        .child(
            text("No preview yet")
                .key("stage-no-preview-title")
                .font(style(18.0, weight::SEMIBOLD, 24.0))
                .color(Color::WHITE),
        )
        .child(
            text("Render a draft preview to play the video and see the frame strip and timeline.")
                .w(430.0)
                .wrap()
                .align(rune::Align::Center)
                .font(caption_style())
                .color(p.text_muted),
        )
        .child(
            widgets::ember_button(
                "Render preview",
                Some(&icons::PLAY),
                k,
                *p,
                |s: &mut AppState, _| s.request_preview_render(),
            )
            .key("workspace-render-preview"),
        )
}

fn first_line(value: &str) -> &str {
    value.lines().next().unwrap_or(value)
}

fn truncate(value: &str, max: usize) -> String {
    if value.chars().count() <= max {
        return value.to_string();
    }
    let mut out: String = value.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

// ---------------------------------------------------------------------------
// Transport
// ---------------------------------------------------------------------------

fn transport_bar(
    state: &AppState,
    ws: &WorkspaceState,
    p: &Palette,
    _k: &Kit,
    compact: bool,
) -> El {
    let enabled = ws.player_enabled();
    let playing = ws.is_playing();
    let play_icon = if playing { &icons::PAUSE } else { &icons::PLAY };
    let transport_button = |icon_def: &'static Icon,
                            label: &str,
                            key: &'static str,
                            primary: bool,
                            enabled: bool,
                            on_press: fn(&mut AppState)| {
        let fill = if primary { p.accent } else { p.surface_raised };
        let ink = if primary { p.on_accent } else { p.text };
        let mut button = row()
            .key(key)
            .size(32.0, 32.0)
            .items_center()
            .justify_center()
            .radius(16.0)
            .fill(if enabled { fill } else { p.surface_raised })
            .role("button")
            .label(label)
            .help(label)
            .focusable(enabled)
            .focus_ring(2.0, 2.0, p.focus)
            .child(icons::render(
                icon_def,
                16.0,
                if enabled { ink } else { p.text_faint },
            ));
        if enabled {
            button = button
                .on_press(move |s: &mut AppState, _tx: &mut Tx| on_press(s))
                .on_key(move |s: &mut AppState, ev: &KeyEvent, _tx| {
                    if crate::views::activation_key(ev) {
                        on_press(s);
                        true
                    } else {
                        false
                    }
                });
        }
        button
    };

    let speed_label = if (ws.speed - ws.speed.round()).abs() < 0.01 {
        format!("{}×", ws.speed.round() as i32)
    } else {
        format!("{:.1}×", ws.speed)
    };
    let speed_button = chip_button(
        &speed_label,
        "transport-speed",
        "Playback speed",
        false,
        enabled,
        p,
        |s| {
            if let Some(ws) = &s.workspace {
                let next = if (ws.speed - 0.5).abs() < 0.01 {
                    1.0
                } else if ws.speed < 1.25 {
                    1.5
                } else if ws.speed < 1.75 {
                    2.0
                } else {
                    0.5
                };
                s.set_speed(next);
            }
        },
    );
    let fit_button = chip_button(
        ws.fit.label(),
        "transport-fit",
        "Video fit",
        ws.fit != FitMode::Fit,
        enabled,
        p,
        |s| s.cycle_fit(),
    );

    let volume = volume_control(ws, p, enabled);

    let loop_button = icon_toggle_button(
        &icons::LOOP,
        "Loop playback",
        "transport-loop",
        ws.looping,
        enabled,
        p,
        |s| s.toggle_loop(),
    );
    let mute_button = transport_button_map(
        if ws.muted {
            &icons::MUTE
        } else {
            &icons::VOLUME
        },
        if ws.muted { "Unmute" } else { "Mute" },
        "transport-mute",
        ws.muted,
        enabled,
        p,
        |s| s.toggle_mute(),
    );
    let fullscreen = row()
        .key("transport-fullscreen")
        .size(30.0, 30.0)
        .items_center()
        .justify_center()
        .radius(radius::SM)
        .role("button")
        .label("Toggle full screen")
        .help("Toggle full screen")
        .focusable(true)
        .focus_ring(2.0, 2.0, p.focus)
        .on_press(|_s: &mut AppState, tx: &mut Tx| tx.toggle_full_screen())
        .child(icons::render(&icons::FULLSCREEN, 15.0, p.text));

    let mut bar = row()
        .key("workspace-transport")
        .w_full()
        .h(48.0)
        .shrink()
        .px(if compact { 10.0 } else { 16.0 })
        .items_center()
        .gap(if compact { 4.0 } else { 6.0 })
        .fill(p.surface);
    if !compact {
        bar = bar.child(transport_button(
            &icons::SKIP_START,
            "Jump to start",
            "transport-start",
            false,
            enabled,
            |s| s.jump_time(0.0),
        ));
    }
    bar = bar
        .child(transport_button(
            &icons::STEP_BACK,
            "Previous frame",
            "transport-prev-frame",
            false,
            enabled,
            |s| s.step_frame(-1),
        ))
        .child(transport_button(
            play_icon,
            if playing { "Pause" } else { "Play" },
            "transport-play",
            true,
            enabled,
            |s| s.toggle_play(),
        ))
        .child(transport_button(
            &icons::STEP_FORWARD,
            "Next frame",
            "transport-next-frame",
            false,
            enabled,
            |s| s.step_frame(1),
        ));
    if !compact {
        bar = bar.child(transport_button(
            &icons::SKIP_END,
            "Jump to end",
            "transport-end",
            false,
            enabled,
            |s| {
                if let Some(ws) = &s.workspace {
                    let end = ws.duration.max(ws.timeline_duration());
                    s.jump_time(end);
                }
            },
        ));
    }
    let timecode_selected = state.timeline.selection_timecode;
    bar = bar.child(el().w(if compact { 4.0 } else { 8.0 })).child(
        row()
            .key("workspace-timecode")
            .h(24.0)
            .px(5.0)
            .items_center()
            .radius(radius::SM)
            .fill(if timecode_selected {
                p.accent_soft
            } else {
                Color::TRANSPARENT
            })
            .cursor(Cursor::Pointer)
            .focusable(true)
            .role("button")
            .label("Attach playhead timecode to the agent context")
            .on_press(|s: &mut AppState, _tx: &mut Tx| s.toggle_timecode_selection())
            .child(
                text(format!("{} / {}", ws.timecode(), ws.duration_timecode()))
                    .font(
                        TextStyle::new(font_size::LABEL, weight::MEDIUM)
                            .lh(18.0)
                            .mono(),
                    )
                    .color(if enabled { p.text } else { p.text_muted }),
            ),
    );
    if !compact {
        bar = bar.child(
            text(format!("{} fps", ws.project_fps))
                .key("workspace-fps-label")
                .font(style(font_size::CAPTION, weight::MEDIUM, 14.0))
                .color(p.text_faint),
        );
    }
    bar = bar
        .child(el().grow(1.0).min_w(0.0))
        .child(speed_button)
        .child(fit_button);
    if !compact {
        bar = bar.child(volume);
    }
    bar.child(mute_button)
        .child(loop_button)
        .child(el().w(if compact { 0.0 } else { 4.0 }))
        .child(fullscreen)
}

fn transport_button_map(
    icon_def: &'static Icon,
    label: &str,
    key: &'static str,
    active: bool,
    enabled: bool,
    p: &Palette,
    on_press: fn(&mut AppState),
) -> El {
    icon_toggle_button(icon_def, label, key, active, enabled, p, on_press)
}

fn icon_toggle_button(
    icon_def: &'static Icon,
    label: &str,
    key: &'static str,
    active: bool,
    enabled: bool,
    p: &Palette,
    on_press: fn(&mut AppState),
) -> El {
    let fill = if active {
        p.accent_soft
    } else {
        Color::TRANSPARENT
    };
    let ink = if !enabled {
        p.text_faint
    } else if active {
        p.accent
    } else {
        p.text
    };
    let mut button = row()
        .key(key)
        .size(30.0, 30.0)
        .items_center()
        .justify_center()
        .radius(radius::SM)
        .fill(fill)
        .role("button")
        .label(label)
        .help(label)
        .focusable(enabled)
        .focus_ring(2.0, 2.0, p.focus)
        .child(icons::render(icon_def, 15.0, ink));
    if enabled {
        button = button
            .on_press(move |s: &mut AppState, _tx: &mut Tx| on_press(s))
            .on_key(move |s: &mut AppState, ev: &KeyEvent, _tx| {
                if crate::views::activation_key(ev) {
                    on_press(s);
                    true
                } else {
                    false
                }
            });
    }
    button
}

fn chip_button(
    label: &str,
    key: &'static str,
    accessible_label: &str,
    active: bool,
    enabled: bool,
    p: &Palette,
    on_press: fn(&mut AppState),
) -> El {
    let ink = if !enabled {
        p.text_faint
    } else if active {
        p.text
    } else {
        p.text_muted
    };
    let button = row()
        .key(key)
        .h(26.0)
        .px(8.0)
        .items_center()
        .gap(4.0)
        .radius(radius::SM)
        .fill(if active && enabled {
            p.accent_soft
        } else {
            p.surface_raised
        })
        .role("button")
        .label(format!("{accessible_label}: {label}"))
        .help(accessible_label)
        .focusable(enabled)
        .focus_ring(2.0, 2.0, p.focus)
        .child(
            text(label)
                .font(TextStyle::new(font_size::CAPTION, weight::SEMIBOLD).lh(14.0))
                .color(ink),
        )
        .child(icons::render(
            &icons::CHEVRON_DOWN,
            10.0,
            if enabled { ink } else { p.text_faint },
        ));
    if enabled {
        button
            .on_press(move |s: &mut AppState, _tx: &mut Tx| on_press(s))
            .on_key(move |s: &mut AppState, ev: &KeyEvent, _tx| {
                if crate::views::activation_key(ev) {
                    on_press(s);
                    true
                } else {
                    false
                }
            })
    } else {
        button
    }
}

fn volume_control(ws: &WorkspaceState, p: &Palette, enabled: bool) -> El {
    let width = 64.0;
    let volume = if ws.muted { 0.0 } else { ws.volume };
    let fill_width = (volume.clamp(0.0, 1.0) * width).max(0.0);
    let mut slider = el()
        .key("transport-volume")
        .w(width)
        .h(20.0)
        .role("slider")
        .label("Volume")
        .range_value(volume as f64, 0.0, 1.0)
        .range_step(0.05)
        .a11y_value(format!("{:.0}%", volume * 100.0))
        .focusable(enabled)
        .on_step(move |s: &mut AppState, steps, _tx| {
            if let Some(ws) = &s.workspace {
                s.set_volume(ws.volume + steps as f32 * 0.05);
            }
        })
        .on_set_value(move |s: &mut AppState, value, _tx| {
            s.set_volume(value as f32);
        })
        .child(
            el().w(width)
                .h(4.0)
                .absolute(0.0, 8.0)
                .radius(2.0)
                .fill(p.border),
        )
        .child(
            el().w(fill_width)
                .h(4.0)
                .absolute(0.0, 8.0)
                .radius(2.0)
                .fill(if enabled { p.accent } else { p.text_faint }),
        )
        .child(
            el().size(10.0, 10.0)
                .absolute(fill_width - 5.0, 5.0)
                .radius(5.0)
                .fill(if enabled { p.accent } else { p.text_faint }),
        );
    if enabled {
        slider = slider.on_drag(move |s: &mut AppState, drag, _tx| {
            if drag.w <= 0.0 {
                return;
            }
            let next = (drag.x / drag.w).clamp(0.0, 1.0);
            s.set_volume(next);
        });
    }
    slider
}

// ---------------------------------------------------------------------------
// Timeline
// ---------------------------------------------------------------------------

fn timeline_dock(
    state: &AppState,
    ws: &WorkspaceState,
    p: &Palette,
    k: &Kit,
    content_width: f32,
) -> El {
    let collapsed = state.settings.timeline_collapsed;
    let height = layout::TIMELINE_DEFAULT_HEIGHT;
    let dock_height = if collapsed { 30.0 } else { height };
    let header_w = layout::TIMELINE_HEADER_WIDTH;
    let lane_width = (content_width - 32.0 - header_w).max(120.0);
    let mut dock = col()
        .key("workspace-timeline")
        .w_full()
        .h(dock_height)
        .shrink()
        .fill(p.surface)
        .border(1.0, p.border);
    if !collapsed {
        dock = dock.child(timeline_resize_handle(state, p));
    }
    let compact = content_width < 760.0;
    dock = dock.child(timeline_toolbar(state, ws, p, k, collapsed, compact));
    if !collapsed {
        if let Some((clip, is_voice, media_duration)) = state.selected_audio_clip() {
            dock = dock.child(audio_clip_inspector(
                state,
                &clip,
                is_voice,
                media_duration,
                p,
                k,
                compact,
            ));
        } else if let Some(clip) = ws.selected_clip() {
            dock = dock.child(clip_inspector(state, ws, clip, p, k, compact));
        }
        if let Some(error) = &state.timeline.edit_error {
            dock = dock.child(timeline_edit_banner(
                "timeline-edit-error",
                error,
                p.danger.alpha(0.12),
                p.danger,
                p,
            ));
        } else if let Some(notice) = &state.timeline.notice {
            dock = dock.child(timeline_edit_banner(
                "timeline-edit-notice",
                notice,
                p.accent_soft.alpha(0.55),
                p.accent,
                p,
            ));
        }
        dock = dock
            .child(timeline_ruler(ws, p, lane_width, header_w))
            .child(frame_strip(state, ws, p, lane_width, header_w))
            .child(tracks_area(state, ws, p, k, lane_width, header_w));
    }
    dock
}

fn timeline_resize_handle(_state: &AppState, p: &Palette) -> El {
    el().key("timeline-resize")
        .w_full()
        .h(5.0)
        .shrink()
        .fill(Color::TRANSPARENT)
        .cursor(rune::Cursor::ResizeNs)
        .role("separator")
        .label("Resize timeline")
        .focusable(true)
        .on_drag(|s: &mut AppState, drag, _tx| match drag.phase {
            Phase::Down => {
                s.timeline_resize_start = Some(s.settings.timeline_height);
            }
            Phase::Move => {
                if let Some(start) = s.timeline_resize_start {
                    // Dragging up grows the timeline.
                    let next = (start - drag.dy)
                        .clamp(layout::TIMELINE_MIN_HEIGHT, layout::TIMELINE_MAX_HEIGHT);
                    s.settings.timeline_height = next;
                }
            }
            Phase::Up => {
                s.timeline_resize_start = None;
                s.persist_settings();
            }
        })
        .child(
            el().w(42.0)
                .h(3.0)
                .absolute(0.0, 1.0)
                .radius(1.5)
                .fill(p.border_strong),
        )
}

#[allow(clippy::too_many_arguments)]
fn timeline_toolbar(
    state: &AppState,
    ws: &WorkspaceState,
    p: &Palette,
    k: &Kit,
    collapsed: bool,
    compact: bool,
) -> El {
    let collapse_icon = if collapsed {
        &icons::CHEVRON_UP
    } else {
        &icons::CHEVRON_DOWN
    };
    let collapse = widgets::icon_action(
        collapse_icon,
        if collapsed {
            "Expand timeline"
        } else {
            "Collapse timeline"
        },
        rune_kit::IconButtonVariant::Ghost,
        k,
        |s: &mut AppState, _| s.toggle_timeline_collapsed(),
    )
    .key("timeline-collapse");

    let clip_count = ws.timeline.as_ref().map_or(0, TimelineDoc::clip_count);
    let track_count = ws.timeline.as_ref().map_or(0, |doc| doc.tracks.len());
    let mut toolbar = row()
        .key("timeline-toolbar")
        .w_full()
        .h(30.0)
        .shrink()
        .px(10.0)
        .items_center()
        .gap(6.0)
        .fill(p.surface)
        .child(collapse)
        .child(
            text("Timeline")
                .font(style(font_size::LABEL, weight::SEMIBOLD, 16.0))
                .color(p.text),
        )
        .child(
            text(if compact {
                String::new()
            } else {
                format!("{track_count} tracks · {clip_count} clips")
            })
            .key("timeline-summary")
            .font(caption_style())
            .color(p.text_faint),
        )
        .child(
            widgets::secondary_button(
                "+ Music",
                Some(&icons::PLUS),
                k,
                *p,
                |s: &mut AppState, tx: &mut Tx| s.audio_request_picker(tx, true),
            )
            .key("timeline-add-music"),
        )
        .child(
            widgets::icon_action(
                &icons::VOLUME,
                "Music library",
                rune_kit::IconButtonVariant::Ghost,
                k,
                |s: &mut AppState, _| s.audio_open_music_dialog(),
            )
            .key("timeline-music-library"),
        )
        .child(
            widgets::icon_action_enabled(
                &icons::UNDO,
                "Undo timeline edit",
                rune_kit::IconButtonVariant::Ghost,
                k,
                state.timeline.history.can_undo,
                |s: &mut AppState, _| s.timeline_undo(),
            )
            .key("timeline-undo"),
        )
        .child(
            widgets::icon_action_enabled(
                &icons::REDO,
                "Redo timeline edit",
                rune_kit::IconButtonVariant::Ghost,
                k,
                state.timeline.history.can_redo,
                |s: &mut AppState, _| s.timeline_redo(),
            )
            .key("timeline-redo"),
        )
        .child(el().grow(1.0));
    if collapsed {
        toolbar = toolbar.child(
            text(ws.timecode())
                .font(
                    TextStyle::new(font_size::CAPTION, weight::MEDIUM)
                        .lh(15.0)
                        .mono(),
                )
                .color(p.text_muted),
        );
        return toolbar;
    }
    let zoom_out = widgets::icon_action(
        &icons::MINUS,
        "Zoom out timeline",
        rune_kit::IconButtonVariant::Ghost,
        k,
        |s: &mut AppState, _| s.zoom_timeline(0.75),
    )
    .key("timeline-zoom-out");
    let zoom_in = widgets::icon_action(
        &icons::PLUS,
        "Zoom in timeline",
        rune_kit::IconButtonVariant::Ghost,
        k,
        |s: &mut AppState, _| s.zoom_timeline(1.3),
    )
    .key("timeline-zoom-in");
    let zoom_slider = el()
        .key("timeline-zoom-slider")
        .w(84.0)
        .h(20.0)
        .role("slider")
        .label("Timeline zoom")
        .range_value(ws.zoom as f64, 1.0, 16.0)
        .range_step(0.5)
        .a11y_value(format!("{:.1}×", ws.zoom))
        .focusable(true)
        .on_step(|s: &mut AppState, steps, _| {
            s.zoom_timeline(1.25_f32.powi(steps));
        })
        .on_set_value(|s: &mut AppState, value, _| s.set_timeline_zoom(value as f32))
        .on_drag(|s: &mut AppState, drag, _| {
            if drag.w <= 0.0 {
                return;
            }
            let frac = (drag.x / drag.w).clamp(0.0, 1.0);
            let zoom = (1.0 + frac * 15.0).powf(1.35);
            s.set_timeline_zoom(zoom.clamp(1.0, 16.0));
        });
    let zoom_slider = zoom_slider
        .child(
            el().w(84.0)
                .h(4.0)
                .absolute(0.0, 8.0)
                .radius(2.0)
                .fill(p.border),
        )
        .child(
            el().w(((ws.zoom - 1.0) / 15.0).clamp(0.0, 1.0) * 84.0)
                .h(4.0)
                .absolute(0.0, 8.0)
                .radius(2.0)
                .fill(p.accent),
        );
    let fit = widgets::ghost_button("Fit", None, k, *p, |s: &mut AppState, _| s.fit_timeline())
        .key("timeline-fit");
    let live_on = ws.live.enabled && ws.live.phase != LivePhase::Fallback;
    let live = toggle_chip(
        "Live",
        "timeline-live",
        "Live scrub preview (muted audio)",
        live_on,
        p,
        |s| s.toggle_live_preview(),
    );
    let follow = toggle_chip(
        "Follow",
        "timeline-follow",
        "Follow playhead",
        ws.follow_playhead,
        p,
        |s| s.toggle_follow_playhead(),
    );
    let snap = toggle_chip(
        "Snap",
        "timeline-snap",
        "Snap clips to edges, the playhead and the timeline",
        ws.snapping,
        p,
        |s| s.toggle_snapping(),
    );
    let _ = state;
    toolbar = toolbar.child(zoom_out);
    if !compact {
        toolbar = toolbar.child(zoom_slider);
    }
    toolbar = toolbar.child(zoom_in);
    if !compact {
        toolbar = toolbar.child(fit);
    }
    toolbar
        .child(el().w(4.0))
        .child(live)
        .child(follow)
        .child(snap)
}

#[allow(clippy::too_many_arguments)]
fn audio_clip_inspector(
    state: &AppState,
    clip: &TimelineClip,
    is_voice: bool,
    media_duration: Option<f64>,
    p: &Palette,
    k: &Kit,
    compact: bool,
) -> El {
    let drafted = state
        .workspace
        .as_ref()
        .and_then(|ws| ws.audio_volume_draft);
    let volume = drafted.unwrap_or(clip.volume as f32).clamp(0.0, 1.0);
    let width = if compact { 58.0_f32 } else { 96.0_f32 };
    let fill = volume * width;
    let mut slider = el()
        .key("audio-clip-volume")
        .w(width)
        .h(20.0)
        .role("slider")
        .label("Clip volume")
        .range_value(volume as f64, 0.0, 1.0)
        .range_step(0.05)
        .a11y_value(format!("{:.0}%", volume * 100.0))
        .focusable(true)
        .on_step(|s: &mut AppState, steps, _| {
            let current = s
                .workspace
                .as_ref()
                .and_then(|ws| ws.selected_clip())
                .map(|clip| clip.volume as f32)
                .unwrap_or(1.0);
            s.audio_commit_clip_volume(current + steps as f32 * 0.05);
        })
        .on_set_value(|s: &mut AppState, value, _| {
            s.audio_commit_clip_volume(value as f32);
        })
        .child(
            el().w(width)
                .h(4.0)
                .absolute(0.0, 8.0)
                .radius(2.0)
                .fill(p.border),
        )
        .child(
            el().w(fill.max(2.0))
                .h(4.0)
                .absolute(0.0, 8.0)
                .radius(2.0)
                .fill(p.accent),
        )
        .child(
            el().size(10.0, 10.0)
                .absolute((fill - 5.0).max(0.0), 5.0)
                .radius(5.0)
                .fill(p.accent),
        )
        .on_drag(|s: &mut AppState, drag, _| {
            if drag.w <= 0.0 {
                return;
            }
            let next = (drag.x / drag.w).clamp(0.0, 1.0);
            match drag.phase {
                Phase::Down | Phase::Move => s.audio_set_clip_volume_draft(next),
                Phase::Up => s.audio_commit_clip_volume(next),
            }
        });
    let _ = &mut slider;
    let trim_in = clip.source_in.max(0.0);
    let trim_out = trim_in + clip.duration;
    let kind_label = if is_voice { "Voice" } else { "Music" };
    let kind_color = if is_voice { p.accent_2 } else { p.accent };
    let trim_hint = match media_duration {
        Some(duration) => format!("source {:.2} s", duration),
        None => "length unknown".into(),
    };
    let label = if clip.label.trim().is_empty() {
        clip.id.clone()
    } else {
        clip.label.clone()
    };
    let mut controls = row()
        .w_full()
        .items_center()
        .gap(7.0)
        .child(widgets::pill(
            p,
            kind_color.alpha(0.14),
            kind_color,
            kind_label,
        ))
        .child(
            text(label)
                .key("audio-clip-label")
                .max_w(if compact { 72.0 } else { 170.0 })
                .font(label_style())
                .color(if clip.muted { p.text_muted } else { p.text })
                .truncate(),
        )
        .child(
            widgets::icon_action(
                if clip.muted {
                    &icons::MUTE
                } else {
                    &icons::VOLUME
                },
                if clip.muted {
                    "Unmute clip"
                } else {
                    "Mute clip"
                },
                rune_kit::IconButtonVariant::Ghost,
                k,
                |s: &mut AppState, _| s.audio_toggle_clip_mute(),
            )
            .key("audio-clip-mute"),
        )
        .child(slider);
    if !compact {
        controls = controls.child(
            text(format!("{:.0}%", volume * 100.0))
                .key("audio-clip-volume-value")
                .w(38.0)
                .font(style(12.0, weight::MEDIUM, 15.0).mono())
                .color(if clip.muted { p.text_faint } else { p.text }),
        );
    }
    controls = controls
        .child(el().w(1.0).h(16.0).fill(p.border))
        .child(text("In").font(caption_style()).color(p.text_faint))
        .child(
            text(format!(
                "{} s",
                framekit_core::audio_clip::format_seconds(trim_in)
            ))
            .key("audio-clip-trim-in")
            .font(style(12.0, weight::MEDIUM, 15.0).mono())
            .color(p.text),
        )
        .child(
            widgets::icon_action(
                &icons::MINUS,
                "Trim in earlier by 0.1 s",
                rune_kit::IconButtonVariant::Ghost,
                k,
                |s: &mut AppState, _| s.audio_trim_in_step(-0.1),
            )
            .key("audio-clip-trim-in-dec"),
        )
        .child(
            widgets::icon_action(
                &icons::PLUS,
                "Trim in later by 0.1 s",
                rune_kit::IconButtonVariant::Ghost,
                k,
                |s: &mut AppState, _| s.audio_trim_in_step(0.1),
            )
            .key("audio-clip-trim-in-inc"),
        )
        .child(text("Out").font(caption_style()).color(p.text_faint))
        .child(
            text(format!(
                "{} s",
                framekit_core::audio_clip::format_seconds(trim_out)
            ))
            .key("audio-clip-trim-out")
            .font(style(12.0, weight::MEDIUM, 15.0).mono())
            .color(p.text),
        )
        .child(
            widgets::icon_action(
                &icons::MINUS,
                "Trim out earlier by 0.1 s",
                rune_kit::IconButtonVariant::Ghost,
                k,
                |s: &mut AppState, _| s.audio_trim_out_step(-0.1),
            )
            .key("audio-clip-trim-out-dec"),
        )
        .child(
            widgets::icon_action(
                &icons::PLUS,
                "Trim out later by 0.1 s",
                rune_kit::IconButtonVariant::Ghost,
                k,
                |s: &mut AppState, _| s.audio_trim_out_step(0.1),
            )
            .key("audio-clip-trim-out-inc"),
        )
        .child(el().grow(1.0));
    if !compact {
        controls = controls.child(
            text(trim_hint)
                .key("audio-clip-trim-source")
                .font(caption_style())
                .color(p.text_faint)
                .truncate(),
        );
    }
    if compact {
        controls = controls.child(
            widgets::icon_action(
                &icons::COPY,
                "Duplicate clip",
                rune_kit::IconButtonVariant::Ghost,
                k,
                |s: &mut AppState, _| s.audio_duplicate_selected_clip(),
            )
            .key("audio-clip-duplicate"),
        );
    } else {
        controls = controls.child(
            widgets::ghost_button(
                "Duplicate",
                Some(&icons::COPY),
                k,
                *p,
                |s: &mut AppState, _| s.audio_duplicate_selected_clip(),
            )
            .key("audio-clip-duplicate"),
        );
    }
    if !is_voice {
        if compact {
            controls = controls.child(
                widgets::icon_action(
                    &icons::REFRESH,
                    "Replace clip music",
                    rune_kit::IconButtonVariant::Ghost,
                    k,
                    |s: &mut AppState, tx: &mut Tx| s.audio_replace_request_picker(tx),
                )
                .key("audio-clip-replace"),
            );
        } else {
            controls = controls.child(
                widgets::ghost_button(
                    "Replace…",
                    Some(&icons::REFRESH),
                    k,
                    *p,
                    |s: &mut AppState, tx: &mut Tx| s.audio_replace_request_picker(tx),
                )
                .key("audio-clip-replace"),
            );
        }
    }
    if compact {
        controls = controls.child(
            widgets::icon_action(
                &icons::TRASH,
                "Remove clip",
                rune_kit::IconButtonVariant::Ghost,
                k,
                |s: &mut AppState, _| s.audio_remove_selected_clip(),
            )
            .key("audio-clip-remove"),
        );
    } else {
        controls = controls.child(
            widgets::danger_button(
                "Remove",
                Some(&icons::TRASH),
                k,
                *p,
                |s: &mut AppState, _| s.audio_remove_selected_clip(),
            )
            .key("audio-clip-remove"),
        );
    }
    let mut inspector = col()
        .key("audio-inspector")
        .w_full()
        .shrink()
        .px(12.0)
        .py(5.0)
        .gap(4.0)
        .fill(p.surface_raised)
        .border(1.0, p.border)
        .child(controls);
    if let Some(error) = state
        .workspace
        .as_ref()
        .and_then(|ws| ws.audio_inspector_error.clone())
    {
        inspector = inspector.child(
            row()
                .key("audio-inspector-error")
                .w_full()
                .items_center()
                .gap(6.0)
                .child(icons::render(&icons::WARNING, 12.0, p.danger))
                .child(text(error).font(caption_style()).color(p.danger).wrap()),
        );
    } else if state
        .audio
        .waveform_errors
        .contains_key(clip.src.as_deref().unwrap_or(""))
    {
        let message = state
            .audio
            .waveform_errors
            .get(clip.src.as_deref().unwrap_or(""))
            .cloned()
            .unwrap_or_else(|| "Waveform unavailable".into());
        inspector = inspector.child(
            row()
                .key("audio-waveform-error")
                .w_full()
                .items_center()
                .gap(6.0)
                .child(icons::render(&icons::WARNING, 12.0, p.warning))
                .child(
                    text(format!("Waveform unavailable — {message}"))
                        .grow(1.0)
                        .min_w(0.0)
                        .font(caption_style())
                        .color(p.warning)
                        .truncate(),
                )
                .child(
                    widgets::ghost_button("Retry", None, k, *p, |s: &mut AppState, _| {
                        s.audio_retry_waveforms()
                    })
                    .key("audio-waveform-retry"),
                ),
        );
    }
    inspector
}

fn toggle_chip(
    label: &str,
    key: &'static str,
    accessible_label: &str,
    active: bool,
    p: &Palette,
    on_press: fn(&mut AppState),
) -> El {
    row()
        .key(key)
        .h(24.0)
        .px(8.0)
        .items_center()
        .radius(radius::SM)
        .fill(if active {
            p.accent_soft
        } else {
            Color::TRANSPARENT
        })
        .border(
            1.0,
            if active {
                p.accent.alpha(0.4)
            } else {
                p.border
            },
        )
        .role("button")
        .label(format!(
            "{accessible_label}, {}",
            if active { "on" } else { "off" }
        ))
        .help(accessible_label)
        .focusable(true)
        .focus_ring(2.0, 2.0, p.focus)
        .on_press(move |s: &mut AppState, _tx: &mut Tx| on_press(s))
        .on_key(move |s: &mut AppState, ev: &KeyEvent, _tx| {
            if crate::views::activation_key(ev) {
                on_press(s);
                true
            } else {
                false
            }
        })
        .child(
            text(label)
                .font(TextStyle::new(font_size::CAPTION, weight::SEMIBOLD).lh(14.0))
                .color(if active { p.accent } else { p.text_muted }),
        )
}

fn scrub_drag(s: &mut AppState, drag: &mut rune::Drag, tx: &mut Tx) {
    if drag.w <= 0.0 {
        return;
    }
    match drag.phase {
        Phase::Down => {
            s.scrub_start();
            let time = s
                .workspace
                .as_ref()
                .map(|ws| ws.time_for_x(drag.x, drag.w))
                .unwrap_or(0.0);
            s.scrub_to(time);
        }
        Phase::Move => {
            let time = s
                .workspace
                .as_ref()
                .map(|ws| ws.time_for_x(drag.x, drag.w))
                .unwrap_or(0.0);
            s.scrub_to(time);
            tx.instant();
        }
        Phase::Up => {
            let time = if drag.cancelled() {
                let _ = (s, tx);
                return;
            } else {
                s.workspace
                    .as_ref()
                    .map(|ws| ws.time_for_x(drag.x, drag.w))
                    .unwrap_or(0.0)
            };
            s.scrub_end(time);
        }
    }
}

fn timeline_ruler(ws: &WorkspaceState, p: &Palette, lane_width: f32, header_w: f32) -> El {
    let visible_start = ws.visible_start();
    let visible = ws.visible_duration();
    let step = nice_step(visible / 8.0);
    let mut ticks: Vec<El> = Vec::new();
    let first = (visible_start / step).ceil() * step;
    let mut time = first;
    let mut index = 0;
    while time <= visible_start + visible + 1e-6 && index < 40 {
        let x = ws.x_for_time(time, lane_width);
        if x >= 0.0 && x <= lane_width - 2.0 {
            ticks.push(
                el().w(1.0)
                    .h(7.0)
                    .absolute(x, 12.0)
                    .fill(p.border_strong)
                    .a11y_hidden(),
            );
            ticks.push(
                text(format_tick(time))
                    .absolute(x + 3.0, 2.0)
                    .font(TextStyle::new(9.5, weight::MEDIUM).lh(12.0).mono())
                    .color(p.text_faint)
                    .a11y_hidden(),
            );
        }
        time += step;
        index += 1;
    }
    let playhead_x = ws.x_for_time(ws.current_time(), lane_width);
    let mut lane = el()
        .key("timeline-ruler")
        .w(lane_width)
        .h(18.0)
        .shrink()
        .fill(p.surface_raised)
        .role("slider")
        .label("Timeline playhead")
        .range_value(ws.current_time(), 0.0, ws.timeline_duration())
        .range_step(ws.frame_duration())
        .a11y_value(format!("{} of {}", ws.timecode(), ws.duration_timecode()))
        .focusable(true)
        .on_key(|s: &mut AppState, ev: &KeyEvent, _tx| {
            let Some(ws) = &s.workspace else { return false };
            let frame = ws.frame_duration();
            match ev.key {
                Key::Left => {
                    s.step_frame(-1);
                    true
                }
                Key::Right => {
                    s.step_frame(1);
                    true
                }
                Key::Home => {
                    s.jump_time(0.0);
                    true
                }
                Key::End => {
                    let end = ws.duration.max(ws.timeline_duration());
                    s.jump_time(end);
                    true
                }
                _ => {
                    let _ = frame;
                    false
                }
            }
        })
        .on_drag(scrub_drag)
        .children(ticks);
    lane = lane.child(
        el().key("timeline-playhead")
            .absolute(playhead_x - 4.0, 0.0)
            .w(9.0)
            .h(18.0)
            .a11y_hidden()
            .child(
                el().w(9.0)
                    .h(3.0)
                    .absolute(0.0, 0.0)
                    .radius(1.5)
                    .fill(p.accent),
            )
            .child(el().w(2.0).h(18.0).absolute(3.5, 0.0).fill(p.accent)),
    );
    row()
        .key("timeline-ruler-row")
        .w_full()
        .h(18.0)
        .shrink()
        .px(16.0)
        .items_center()
        .child(
            el().w(header_w)
                .h(18.0)
                .shrink()
                .px(8.0)
                .items_center()
                .child(
                    text("TRACKS")
                        .font(style(9.5, weight::SEMIBOLD, 12.0).tracking(0.8))
                        .color(p.text_faint),
                ),
        )
        .child(lane)
}

fn nice_step(target: f64) -> f64 {
    let candidates = [
        0.1, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0,
    ];
    for candidate in candidates {
        if candidate >= target {
            return candidate;
        }
    }
    600.0
}

fn format_tick(time: f64) -> String {
    if time >= 60.0 {
        let minutes = (time / 60.0).floor() as i64;
        let seconds = time - minutes as f64 * 60.0;
        format!("{minutes}:{:02.0}", seconds.floor())
    } else if (time - time.round()).abs() < 0.001 {
        format!("{}s", time.round() as i64)
    } else {
        format!("{time:.2}s")
    }
}

fn frame_strip(
    state: &AppState,
    ws: &WorkspaceState,
    p: &Palette,
    lane_width: f32,
    header_w: f32,
) -> El {
    let strip_h = 40.0;
    let lane_content: El = if ws.preview.is_some() {
        if let Some(strip) = &ws.strip {
            let mut tiles = Vec::new();
            for (index, frame) in strip.strip.frames().iter().enumerate() {
                let mut tile = el()
                    .key(format!("strip-tile-{index}"))
                    .grow(1.0)
                    .flex_basis(0.0)
                    .min_w(0.0)
                    .h(36.0)
                    .radius(4.0)
                    .clip_rounded(4.0);
                if frame.is_ready() {
                    tile = tile.pixels_fit(frame.pixels(), SurfaceFit::Fill);
                } else {
                    tile = tile.fill(p.surface_overlay);
                }
                tiles.push(tile);
            }
            if tiles.is_empty() {
                col().w_full().h_full().center().child(
                    text("Preparing frame strip…")
                        .font(caption_style())
                        .color(p.text_faint),
                )
            } else {
                row()
                    .w_full()
                    .h_full()
                    .gap(1.0)
                    .items_center()
                    .children(tiles)
            }
        } else {
            col().w_full().h_full().center().child(
                text("Preparing frame strip…")
                    .font(caption_style())
                    .color(p.text_faint),
            )
        }
    } else {
        col()
            .key("strip-empty")
            .w_full()
            .h_full()
            .fill(p.surface_raised)
            .center()
            .child(
                text("Render a preview to see frame thumbnails")
                    .font(caption_style())
                    .color(p.text_faint),
            )
    };
    let _ = state;
    row()
        .key("timeline-strip-row")
        .w_full()
        .h(strip_h)
        .shrink()
        .px(16.0)
        .items_center()
        .gap(0.0)
        .child(
            el().w(header_w)
                .h(strip_h)
                .shrink()
                .px(8.0)
                .items_center()
                .child(
                    text("FRAMES")
                        .font(style(9.5, weight::SEMIBOLD, 12.0).tracking(0.8))
                        .color(p.text_faint),
                ),
        )
        .child(
            el().key("timeline-strip")
                .w(lane_width)
                .h(36.0)
                .shrink()
                .clip_rounded(4.0)
                .on_drag(scrub_drag)
                .child(lane_content),
        )
}

fn tracks_area(
    state: &AppState,
    ws: &WorkspaceState,
    p: &Palette,
    k: &Kit,
    lane_width: f32,
    header_w: f32,
) -> El {
    let mut area = col()
        .key("timeline-tracks-area")
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .px(16.0)
        .pt(2.0);
    if let Some(error) = &ws.timeline_error {
        area = area.child(
            row()
                .key("timeline-error")
                .w_full()
                .items_center()
                .gap(8.0)
                .py(8.0)
                .child(icons::render(&icons::WARNING, 14.0, p.warning))
                .child(
                    text(format!("Timeline couldn't parse index.html — {error}"))
                        .font(caption_style())
                        .color(p.warning)
                        .wrap(),
                ),
        );
    } else if let Some(doc) = &ws.timeline {
        let mut list = col()
            .key("timeline-tracks")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .gap(0.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            });
        for (row_index, track) in doc.tracks.iter().enumerate() {
            list = list.child(track_row(
                state, ws, track, row_index, p, k, lane_width, header_w,
            ));
        }
        if doc.tracks.is_empty() {
            list = list.child(
                row().w_full().py(12.0).justify_center().child(
                    text("No timed clips found in index.html yet.")
                        .font(caption_style())
                        .color(p.text_faint),
                ),
            );
        }
        area = area.child(list);
    } else {
        area = area.child(
            row().w_full().py(12.0).justify_center().child(
                text("No timeline available.")
                    .font(caption_style())
                    .color(p.text_faint),
            ),
        );
    }
    let footer = if let Some(clip) = ws.selected_clip() {
        Some(
            row()
                .key("timeline-readout")
                .w_full()
                .h(20.0)
                .shrink()
                .items_center()
                .gap(8.0)
                .px(4.0)
                .child(icons::render(
                    &icons::INFO,
                    12.0,
                    track_color(track_kind_of_clip(clip), p),
                ))
                .child(
                    text(clip_readout(clip))
                        .font(
                            TextStyle::new(font_size::CAPTION, weight::MEDIUM)
                                .lh(14.0)
                                .mono(),
                        )
                        .color(p.text_muted)
                        .grow(1.0)
                        .min_w(0.0)
                        .truncate(),
                )
                .child(
                    widgets::ghost_button(
                        "Ask agent",
                        Some(&icons::SPARKLE),
                        k,
                        *p,
                        |s: &mut AppState, _| s.agent_ask_edit_selected(),
                    )
                    .key("clip-ask-agent"),
                ),
        )
    } else if ws
        .timeline
        .as_ref()
        .is_some_and(|doc| !doc.warnings.is_empty())
    {
        let warnings = ws.timeline.as_ref().map_or(0, |doc| doc.warnings.len());
        Some(
            row()
                .key("timeline-warnings")
                .w_full()
                .h(20.0)
                .shrink()
                .items_center()
                .gap(6.0)
                .px(4.0)
                .child(icons::render(&icons::WARNING, 12.0, p.warning))
                .child(
                    text(format!(
                        "{warnings} timeline {} could not be resolved — click a clip for details; preview is unaffected.",
                        if warnings == 1 { "expression" } else { "expressions" }
                    ))
                    .font(caption_style())
                    .color(p.warning)
                    .truncate(),
                ),
        )
    } else {
        None
    };
    if let Some(footer) = footer {
        area = area.child(footer);
    }
    let _ = (state, k);
    area
}

#[allow(clippy::too_many_arguments)]
fn track_row(
    state: &AppState,
    ws: &WorkspaceState,
    track: &framekit_core::timeline::TimelineTrack,
    row_index: usize,
    p: &Palette,
    k: &Kit,
    lane_width: f32,
    header_w: f32,
) -> El {
    let color = track_color(track.kind, p);
    let mut header = row()
        .w(header_w)
        .h(TRACK_LABEL_H)
        .shrink()
        .px(6.0)
        .gap(5.0)
        .items_center()
        .child(el().w(3.0).h(18.0).radius(1.5).fill(color))
        .child(
            text(&track.name)
                .key(format!("track-name-{row_index}"))
                .font(style(font_size::CAPTION, weight::MEDIUM, 15.0))
                .color(if track.hidden { p.text_faint } else { p.text })
                .truncate(),
        )
        .child(el().grow(1.0));
    if track.hidden {
        header = header.child(
            icons::render(&icons::EYE_OFF, 11.0, p.text_faint)
                .key(format!("track-hidden-{row_index}")),
        );
    }
    if track.muted {
        header = header.child(
            icons::render(&icons::MUTE, 11.0, p.text_faint).key(format!("track-muted-{row_index}")),
        );
    }
    if track.locked {
        header = header.child(
            icons::render(&icons::LOCK, 11.0, p.text_faint)
                .key(format!("track-locked-{row_index}")),
        );
    }

    let mut lane = el()
        .key(format!("track-lane-{row_index}"))
        .w(lane_width)
        .h(TRACK_LABEL_H)
        .shrink()
        .fill(if row_index.is_multiple_of(2) {
            p.bg.alpha(0.35)
        } else {
            Color::TRANSPARENT
        });
    let visible_start = ws.visible_start();
    let visible_end = visible_start + ws.visible_duration();
    let active_drag = state.timeline.drag.as_ref();
    for clip in &track.clips {
        let is_dragged = active_drag.is_some_and(|drag| drag.clip_id == clip.id);
        if is_dragged && active_drag.is_some_and(|drag| drag.draft_track != track.index) {
            continue;
        }
        let (display_start, display_duration) = if is_dragged {
            let drag = active_drag.expect("checked");
            (drag.draft_start, drag.draft_duration)
        } else {
            (clip.start, clip.duration)
        };
        let display_end = display_start + display_duration;
        if display_end < visible_start || display_start > visible_end {
            continue;
        }
        let x = ws.x_for_time(display_start, lane_width);
        let end_x = ws.x_for_time(display_end, lane_width);
        let width = (end_x - x).max(4.0);
        let selected = ws.selected_clip.as_deref() == Some(clip.id.as_str());
        let bar_color = if is_dragged {
            if active_drag.is_some_and(|drag| !drag.valid) {
                p.danger
            } else {
                p.accent
            }
        } else {
            color
        };
        lane = lane.child(clip_bar(
            state, ws, clip, x, width, selected, bar_color, p, row_index, lane_width, k, is_dragged,
        ));
    }
    if let Some(drag) = active_drag
        && drag.draft_track == track.index
        && let Some(snap_time) = drag.snap_time
        && snap_time >= visible_start
        && snap_time <= visible_end
    {
        let snap_x = ws.x_for_time(snap_time, lane_width);
        lane = lane.child(
            el().key(format!("timeline-snap-guide-{row_index}"))
                .absolute(snap_x - 0.5, 0.0)
                .w(1.0)
                .h(TRACK_LABEL_H)
                .fill(p.accent)
                .a11y_hidden(),
        );
    }
    let playhead_x = ws.x_for_time(ws.current_time(), lane_width);
    lane = lane.child(
        el().key(format!("playhead-line-{row_index}"))
            .absolute(playhead_x - 0.5, 0.0)
            .w(1.0)
            .h(TRACK_LABEL_H)
            .fill(p.accent.alpha(0.7))
            .a11y_hidden(),
    );
    row()
        .key(format!("timeline-track-{row_index}"))
        .w_full()
        .h(TRACK_LABEL_H)
        .shrink()
        .items_center()
        .child(header)
        .child(lane)
}

#[allow(clippy::too_many_arguments)]
fn clip_bar(
    state: &AppState,
    ws: &WorkspaceState,
    clip: &TimelineClip,
    x: f32,
    width: f32,
    selected: bool,
    color: Color,
    p: &Palette,
    row_index: usize,
    lane_width: f32,
    k: &Kit,
    is_dragged: bool,
) -> El {
    let id = clip.id.clone();
    let drag_id = clip.id.clone();
    let fill = if selected {
        color.alpha(0.42)
    } else {
        color.alpha(0.24)
    };
    let border = if selected { color } else { color.alpha(0.55) };
    let label_color = if clip.hidden || clip.muted {
        p.text_muted
    } else {
        p.text
    };
    let mut bar = el()
        .key(format!("timeline-clip-{}", compact_key(&clip.id)))
        .absolute(x, 3.0)
        .w(width)
        .h(TRACK_LABEL_H - 6.0)
        .radius(5.0)
        .clip_rounded(5.0)
        .fill(fill)
        .border(1.0, border)
        .role("button")
        .label(format!(
            "Clip {}: {} on {}",
            clip.id,
            clip_kind_label(clip.kind),
            track_label_for_track(ws, row_index)
        ))
        .help(clip.id.as_str())
        .focusable(true)
        .focus_ring(2.0, 0.0, p.focus)
        .on_press(move |s: &mut AppState, _tx: &mut Tx| s.select_clip(Some(id.clone())))
        .on_drag(move |s: &mut AppState, drag, _tx| {
            let clip_id = drag_id.clone();
            match drag.phase {
                Phase::Down => {
                    s.select_clip(Some(clip_id.clone()));
                    s.timeline_drag_start(&clip_id, ClipDragKind::Move);
                }
                Phase::Move => {
                    let snap = s.workspace.as_ref().map(|ws| ws.snapping).unwrap_or(true)
                        && !drag.press_mods.alt;
                    s.timeline_drag_update(drag.dx, drag.dy, lane_width, snap);
                }
                Phase::Up => s.timeline_drag_finish(drag.escaped || drag.cancelled()),
            }
        });
    let waveforms = clip.src.as_ref().and_then(|src| ws.waveforms.get(src));
    let inner: El = if clip.kind == ClipKind::Audio {
        if let Some(wave) = waveforms {
            let bins = &wave.bins;
            let mut bars = row().h(9.0).items_center().gap(1.0);
            let bar_count = ((width - 10.0) / 3.0).floor().clamp(4.0, 72.0) as usize;
            let media_duration = wave.duration.max(0.0);
            let source_start = clip.source_in.max(0.0);
            let source_end = source_start + clip.duration.max(0.001);
            for index in 0..bar_count {
                let fraction = if media_duration > 0.0 {
                    let source_time = source_start
                        + ((index as f64 + 0.5) / bar_count as f64) * (source_end - source_start);
                    (source_time / media_duration).clamp(0.0, 1.0)
                } else {
                    (index as f64 + 0.5) / bar_count as f64
                };
                let bin_idx = (fraction * bins.len() as f64)
                    .floor()
                    .min(bins.len().saturating_sub(1) as f64)
                    as usize;
                let value = bins.get(bin_idx).copied().unwrap_or(0.0).clamp(0.0, 1.0);
                let h = 2.0 + value * 7.0;
                bars = bars.child(
                    el().w(2.0)
                        .h(h)
                        .radius(1.0)
                        .fill(p.text.alpha(if clip.muted { 0.25 } else { 0.55 }))
                        .a11y_hidden(),
                );
            }
            let mut label_row = row().items_center().gap(3.0);
            if clip.locked {
                label_row = label_row.child(icons::render(&icons::LOCK, 8.0, p.text_faint));
            }
            if clip.hidden {
                label_row = label_row.child(icons::render(&icons::EYE_OFF, 8.0, p.text_faint));
            }
            if clip.muted {
                label_row = label_row.child(icons::render(&icons::MUTE, 8.0, p.text_faint));
            }
            label_row = label_row.child(
                text(&clip.label)
                    .font(style(8.5, weight::MEDIUM, 10.0))
                    .color(label_color)
                    .truncate(),
            );
            col()
                .w_full()
                .h_full()
                .px(5.0)
                .justify_center()
                .gap(0.0)
                .child(label_row)
                .child(bars)
        } else {
            row().w_full().h_full().px(6.0).items_center().child(
                text(&clip.label)
                    .font(style(font_size::CAPTION, weight::MEDIUM, 14.0))
                    .color(label_color)
                    .truncate(),
            )
        }
    } else {
        let mut label_row = row().w_full().h_full().px(6.0).items_center().gap(3.0);
        if clip.locked {
            label_row = label_row.child(icons::render(&icons::LOCK, 9.0, p.text_faint));
        }
        if clip.hidden {
            label_row = label_row.child(icons::render(&icons::EYE_OFF, 9.0, p.text_faint));
        }
        if clip.muted && matches!(clip.kind, ClipKind::Video | ClipKind::Audio) {
            label_row = label_row.child(icons::render(&icons::MUTE, 9.0, p.text_faint));
        }
        label_row = label_row.child(
            text(&clip.label)
                .font(style(font_size::CAPTION, weight::MEDIUM, 14.0))
                .color(label_color)
                .truncate(),
        );
        label_row
    };
    bar = bar.child(inner);
    if width >= 24.0 && !clip.locked {
        let start_id = clip.id.clone();
        let start_press = clip.id.clone();
        bar = bar.child(
            el().key(format!("clip-trim-start-{}", compact_key(&clip.id)))
                .absolute(0.0, 0.0)
                .w(7.0)
                .h_full()
                .cursor(Cursor::ResizeEw)
                .focusable(true)
                .role("separator")
                .label("Trim clip start")
                .help("Drag to trim clip start")
                .on_drag(move |s: &mut AppState, drag, _tx| {
                    let clip_id = start_id.clone();
                    match drag.phase {
                        Phase::Down => {
                            s.select_clip(Some(clip_id.clone()));
                            s.timeline_drag_start(&clip_id, ClipDragKind::TrimStart);
                        }
                        Phase::Move => {
                            let snap = s.workspace.as_ref().map(|ws| ws.snapping).unwrap_or(true)
                                && !drag.press_mods.alt;
                            s.timeline_drag_update(drag.dx, drag.dy, lane_width, snap);
                        }
                        Phase::Up => s.timeline_drag_finish(drag.escaped || drag.cancelled()),
                    }
                }),
        );
        let _ = start_press;
        let end_id = clip.id.clone();
        bar = bar.child(
            el().key(format!("clip-trim-end-{}", compact_key(&clip.id)))
                .absolute((width - 7.0).max(0.0), 0.0)
                .w(7.0)
                .h_full()
                .cursor(Cursor::ResizeEw)
                .focusable(true)
                .role("separator")
                .label("Trim clip end")
                .help("Drag to trim clip end")
                .on_drag(move |s: &mut AppState, drag, _tx| {
                    let clip_id = end_id.clone();
                    match drag.phase {
                        Phase::Down => {
                            s.select_clip(Some(clip_id.clone()));
                            s.timeline_drag_start(&clip_id, ClipDragKind::TrimEnd);
                        }
                        Phase::Move => {
                            let snap = s.workspace.as_ref().map(|ws| ws.snapping).unwrap_or(true)
                                && !drag.press_mods.alt;
                            s.timeline_drag_update(drag.dx, drag.dy, lane_width, snap);
                        }
                        Phase::Up => s.timeline_drag_finish(drag.escaped || drag.cancelled()),
                    }
                }),
        );
    }
    let _ = (state, k, is_dragged);
    bar
}

fn timeline_edit_banner(
    key: &'static str,
    message: &str,
    fill: Color,
    ink: Color,
    p: &Palette,
) -> El {
    row()
        .key(key)
        .w_full()
        .min_h(24.0)
        .shrink()
        .px(12.0)
        .py(3.0)
        .items_center()
        .gap(7.0)
        .fill(fill)
        .child(icons::render(&icons::WARNING, 12.0, ink))
        .child(
            text(message)
                .font(caption_style())
                .color(ink)
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        )
        .child(
            el().size(18.0, 18.0)
                .radius(radius::SM)
                .center()
                .cursor(Cursor::Pointer)
                .focusable(true)
                .role("button")
                .label("Dismiss message")
                .on_press(|s: &mut AppState, _tx: &mut Tx| {
                    s.timeline.edit_error = None;
                    s.timeline.notice = None;
                })
                .child(text("×").font(label_style()).color(p.text_muted)),
        )
}

#[allow(clippy::too_many_arguments)]
fn clip_inspector(
    state: &AppState,
    ws: &WorkspaceState,
    clip: &TimelineClip,
    p: &Palette,
    k: &Kit,
    compact: bool,
) -> El {
    let _ = ws;
    let color = track_color(track_kind_of_clip(clip), p);
    let kind_label = clip_kind_label(clip.kind);
    let locked = clip.locked;
    let mut controls = row()
        .w_full()
        .items_center()
        .gap(6.0)
        .child(widgets::pill(p, color.alpha(0.14), color, kind_label))
        .child(
            text(&clip.label)
                .key("clip-inspector-label")
                .max_w(if compact { 90.0 } else { 170.0 })
                .font(label_style())
                .color(if clip.hidden || clip.muted {
                    p.text_muted
                } else {
                    p.text
                })
                .truncate(),
        );
    if !compact {
        controls = controls.child(
            text(format!(
                "{}–{} s",
                framekit_core::audio_clip::format_seconds(clip.start),
                framekit_core::audio_clip::format_seconds(clip.end())
            ))
            .key("clip-inspector-range")
            .font(style(12.0, weight::MEDIUM, 15.0).mono())
            .color(p.text_muted),
        );
    }
    controls = controls
        .child(el().grow(1.0))
        .child(
            widgets::icon_action(
                if clip.muted {
                    &icons::MUTE
                } else {
                    &icons::VOLUME
                },
                if clip.muted {
                    "Unmute clip"
                } else {
                    "Mute clip"
                },
                rune_kit::IconButtonVariant::Ghost,
                k,
                |s: &mut AppState, _| s.toggle_selected_clip_flag("muted"),
            )
            .key("clip-flag-mute"),
        )
        .child(
            widgets::icon_action(
                &icons::EYE_OFF,
                if clip.hidden {
                    "Show clip"
                } else {
                    "Hide clip"
                },
                rune_kit::IconButtonVariant::Ghost,
                k,
                |s: &mut AppState, _| s.toggle_selected_clip_flag("hidden"),
            )
            .key("clip-flag-hide"),
        )
        .child(
            widgets::icon_action(
                &icons::LOCK,
                if locked { "Unlock clip" } else { "Lock clip" },
                rune_kit::IconButtonVariant::Ghost,
                k,
                |s: &mut AppState, _| s.toggle_selected_clip_flag("locked"),
            )
            .key("clip-flag-lock"),
        )
        .child(
            widgets::icon_action(
                &icons::CHEVRON_UP,
                "Move track up",
                rune_kit::IconButtonVariant::Ghost,
                k,
                |s: &mut AppState, _| s.reorder_selected_track(-1),
            )
            .key("clip-track-up"),
        )
        .child(
            widgets::icon_action(
                &icons::CHEVRON_DOWN,
                "Move track down",
                rune_kit::IconButtonVariant::Ghost,
                k,
                |s: &mut AppState, _| s.reorder_selected_track(1),
            )
            .key("clip-track-down"),
        )
        .child(if compact {
            widgets::icon_action(
                &icons::TRASH,
                "Delete clip",
                rune_kit::IconButtonVariant::Ghost,
                k,
                |s: &mut AppState, _| s.request_delete_selected_clip(),
            )
            .key("clip-delete")
        } else {
            widgets::danger_button(
                "Delete",
                Some(&icons::TRASH),
                k,
                *p,
                |s: &mut AppState, _| s.request_delete_selected_clip(),
            )
            .key("clip-delete")
        });
    let inspector = col()
        .key("clip-inspector")
        .w_full()
        .shrink()
        .px(12.0)
        .py(5.0)
        .gap(4.0)
        .fill(p.surface_raised)
        .border(1.0, p.border)
        .child(controls);
    let _ = state;
    inspector
}

fn track_label_for_track(ws: &WorkspaceState, row_index: usize) -> String {
    ws.timeline
        .as_ref()
        .and_then(|doc| doc.tracks.get(row_index))
        .map(|track| track.name.clone())
        .unwrap_or_default()
}

fn compact_key(id: &str) -> String {
    id.chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch
            } else {
                '-'
            }
        })
        .collect()
}

fn clip_kind_label(kind: ClipKind) -> &'static str {
    match kind {
        ClipKind::Composition => "Composition",
        ClipKind::Video => "Video",
        ClipKind::Image => "Image",
        ClipKind::Audio => "Audio",
        ClipKind::Element => "Element",
    }
}

fn track_kind_of_clip(_clip: &TimelineClip) -> TrackKind {
    TrackKind::Scene
}

fn track_color(kind: TrackKind, p: &Palette) -> Color {
    let hex = match kind {
        TrackKind::Scene => Some(dark::ACCENT2),
        TrackKind::Overlay => Some(framekit_core::tokens::track::OVERLAY),
        TrackKind::Voice => Some(dark::ACCENT),
        TrackKind::Music => Some(dark::WARNING),
        TrackKind::Caption => Some(framekit_core::tokens::track::CAPTION),
        TrackKind::Other => None,
    };
    let _ = (p, light::BG);
    hex.and_then(rune::hex).unwrap_or(p.text_muted)
}

fn clip_readout(clip: &TimelineClip) -> String {
    let mut text = format!(
        "{} · {} · {:.2} s → {:.2} s ({:.2} s) · track {}",
        clip.label,
        clip_kind_label(clip.kind),
        clip.start,
        clip.end(),
        clip.duration,
        clip.track_index + 1
    );
    if clip.kind == ClipKind::Audio {
        text.push_str(&format!(" · vol {:.0}%", clip.volume * 100.0));
        if clip.muted {
            text.push_str(" · muted");
        }
    }
    if clip.source_in > 0.0 {
        text.push_str(&format!(" · in {:.2} s", clip.source_in));
    }
    text
}

// ---------------------------------------------------------------------------
// Export dialog
// ---------------------------------------------------------------------------

fn history_file_label(history: &ExportHistory) -> String {
    let count = history.exports.len();
    if count == 1 {
        "1 export".into()
    } else {
        format!("{count} exports")
    }
}

fn export_dialog(state: &AppState, ws: &WorkspaceState, k: &Kit, p: &Palette, layer: &mut Vec<El>) {
    let export = &ws.export;
    let mut body = col().key("export-body").w_full().gap(14.0).pt(2.0);

    if !ws.engine_ready {
        body = body.child(
            row()
                .key("export-engine-missing")
                .w_full()
                .padding(12.0)
                .radius(radius::MD)
                .fill(p.warning.alpha(0.12))
                .border(1.0, p.warning.alpha(0.35))
                .items_center()
                .gap(10.0)
                .child(icons::render(&icons::WARNING, 15.0, p.warning))
                .child(
                    text("Set up the video engine before exporting. Chrome and FFmpeg are installed from Settings or the workspace.")
                        .grow(1.0)
                        .min_w(0.0)
                        .wrap()
                        .font(caption_style())
                        .color(p.text_muted),
                ),
        );
    }

    // Quality
    let quality_row = row().items_center().gap(8.0);
    let mut quality_choices = quality_row;
    for (quality, key) in [
        (ExportQuality::Draft, "export-quality-draft"),
        (ExportQuality::Looks, "export-quality-looks"),
        (ExportQuality::Delivery, "export-quality-delivery"),
    ] {
        let selected = export.quality == quality;
        quality_choices = quality_choices.child(
            widgets::selected_button(quality.label(), selected, *p, move |s, _| {
                s.set_export_quality(quality)
            })
            .key(key),
        );
    }
    body = body.child(
        col()
            .w_full()
            .gap(6.0)
            .child(text("Quality").font(label_style()).color(p.text))
            .child(quality_choices)
            .child(
                text(export.quality.description())
                    .key("export-quality-description")
                    .font(caption_style())
                    .color(p.text_muted),
            ),
    );

    // FPS
    let mut fps_choices = row().items_center().gap(8.0);
    for fps in [24_u32, 30, 60] {
        let selected = export.fps == fps;
        fps_choices = fps_choices.child(
            widgets::selected_button(&format!("{fps} fps"), selected, *p, move |s, _| {
                s.set_export_fps(fps)
            })
            .key(format!("export-fps-{fps}")),
        );
    }
    body = body.child(
        col()
            .w_full()
            .gap(6.0)
            .child(text("Frame rate").font(label_style()).color(p.text))
            .child(fps_choices)
            .child(
                text(format!(
                    "Project default is {} fps. Exports are saved to your export folder.",
                    ws.project_fps
                ))
                .font(caption_style())
                .color(p.text_muted),
            ),
    );

    // Output preview row
    let output_filename = export
        .last_output
        .as_ref()
        .and_then(|path| path.file_name())
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| format!("{}_<timestamp>.mp4", ws.project_slug));
    let export_dir_label = display_user_path(&state.export_dir);
    let mut output_header = row()
        .w_full()
        .items_center()
        .justify_between()
        .gap(8.0)
        .child(
            text("Output file")
                .font(caption_style())
                .color(p.text_faint),
        );
    if !export.running {
        output_header = output_header.child(
            widgets::secondary_button(
                "Change folder…",
                Some(&icons::FOLDER),
                k,
                *p,
                |s: &mut AppState, tx| {
                    let options = FileDialogOptions {
                        title: "Choose export folder".into(),
                        directory: Some(s.export_dir.clone()),
                        confirm_label: Some("Choose".into()),
                        ..FileDialogOptions::default()
                    };
                    tx.open_folder(options, |s: &mut AppState, result, _tx| match result {
                        Ok(Some(path)) => {
                            s.choose_export_dir(&path);
                        }
                        Ok(None) => {}
                        Err(error) => {
                            s.export_dir_error =
                                Some(format!("Could not open the folder picker: {error}"));
                        }
                    });
                },
            )
            .key("export-change-folder"),
        );
    }
    body = body.child(
        col()
            .key("export-output")
            .w_full()
            .gap(5.0)
            .padding(10.0)
            .radius(radius::MD)
            .fill(p.surface_raised)
            .border(1.0, p.border)
            .child(output_header)
            .child(
                text(&output_filename)
                    .key("export-output-filename")
                    .font(
                        TextStyle::new(font_size::LABEL, weight::MEDIUM)
                            .lh(18.0)
                            .mono(),
                    )
                    .color(p.text)
                    .truncate(),
            )
            .child(
                text(format!("Saved to {export_dir_label}"))
                    .key("export-output-folder")
                    .font(caption_style())
                    .color(p.text_muted)
                    .truncate(),
            )
            .child(
                text(format!(
                    "{} · {} × {} · {:.0} s",
                    ws.project_slug,
                    ws.timeline
                        .as_ref()
                        .map(|doc| doc.composition.width)
                        .unwrap_or(1920),
                    ws.timeline
                        .as_ref()
                        .map(|doc| doc.composition.height)
                        .unwrap_or(1080),
                    ws.timeline_duration()
                ))
                .font(caption_style())
                .color(p.text_muted),
            ),
    );
    if let Some(error) = &state.export_dir_error
        && !export.running
    {
        body = body.child(widgets::field_error(error, p).key("export-folder-error"));
    }

    if export.running {
        let phase = if export.phase.is_empty() {
            "Rendering".to_string()
        } else if (export.phase == "Start" || export.phase == "Starting") && export.pct <= 0.0 {
            "Starting render".to_string()
        } else {
            format!("{} · {:.0}%", export.phase, export.pct)
        };
        body = body.child(
            col()
                .key("export-progress")
                .w_full()
                .gap(7.0)
                .child(
                    text(&phase)
                        .key("export-progress-label")
                        .font(label_style())
                        .color(p.text),
                )
                .child(progress_bar(
                    export.pct / 100.0,
                    500.0,
                    6.0,
                    p.accent,
                    p.border,
                )),
        );
    }
    if let Some(error) = &export.error {
        body = body.child(widgets::field_error(error, p).key("export-error"));
    }
    if let Some(output) = &export.last_output
        && !export.running
        && export.error.is_none()
    {
        let path = output.clone();
        let saved_to = output
            .parent()
            .map(display_user_path)
            .unwrap_or_else(|| display_user_path(&state.export_dir));
        body = body.child(
            row()
                .key("export-success")
                .w_full()
                .items_center()
                .gap(8.0)
                .padding(10.0)
                .radius(radius::MD)
                .fill(p.success.alpha(0.12))
                .border(1.0, p.success.alpha(0.35))
                .child(icons::render(&icons::CHECK, 14.0, p.success))
                .child(
                    text(format!("Export saved to {saved_to}"))
                        .key("export-success-text")
                        .grow(1.0)
                        .min_w(0.0)
                        .wrap()
                        .font(label_style())
                        .color(p.text),
                )
                .child(
                    widgets::secondary_button(
                        "Reveal",
                        Some(&icons::FOLDER),
                        k,
                        *p,
                        move |s: &mut AppState, tx: &mut Tx| {
                            if let Err(error) =
                                crate::desktop_integration::reveal_in_file_manager(tx, &path)
                            {
                                s.push_toast(
                                    ToastKind::Error,
                                    "Could not reveal export",
                                    Some(error.to_string()),
                                );
                            }
                        },
                    )
                    .key("export-reveal"),
                ),
        );
    }

    // History
    let mut history = col().key("export-history").w_full().gap(6.0).child(
        row()
            .w_full()
            .items_center()
            .justify_between()
            .child(text("Recent exports").font(label_style()).color(p.text))
            .child(
                text(history_file_label(&ws.export_history))
                    .font(caption_style())
                    .color(p.text_faint),
            ),
    );
    if ws.export_history.exports.is_empty() {
        history = history.child(
            text("No exports yet. Your first MP4 will appear here.")
                .font(caption_style())
                .color(p.text_faint),
        );
    } else {
        for (index, record) in ws.export_history.exports.iter().rev().take(4).enumerate() {
            let output_path = record.resolved_output_path();
            let meta = format!(
                "{} · {} · {} fps · {:.1} s · {}",
                record.quality.label(),
                record.width,
                record.fps,
                record.duration_seconds,
                format_bytes(record.size_bytes)
            );
            let mut row_history = row()
                .key(format!("export-history-row-{index}"))
                .w_full()
                .items_center()
                .gap(8.0)
                .padding(8.0)
                .radius(radius::SM)
                .fill(p.surface_raised)
                .border(1.0, p.border)
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(1.0)
                        .child(
                            text(&record.filename)
                                .font(
                                    TextStyle::new(font_size::CAPTION, weight::MEDIUM)
                                        .lh(15.0)
                                        .mono(),
                                )
                                .color(p.text)
                                .truncate(),
                        )
                        .child(
                            text(&meta)
                                .font(caption_style())
                                .color(p.text_muted)
                                .truncate(),
                        ),
                );
            if let Some(path) = output_path {
                row_history = row_history.child(
                    widgets::icon_action(
                        &icons::FOLDER,
                        "Reveal export",
                        rune_kit::IconButtonVariant::Ghost,
                        k,
                        move |s: &mut AppState, tx: &mut Tx| {
                            if let Err(error) =
                                crate::desktop_integration::reveal_in_file_manager(tx, &path)
                            {
                                s.push_toast(
                                    ToastKind::Error,
                                    "Could not reveal export",
                                    Some(error.to_string()),
                                );
                            }
                        },
                    )
                    .key(format!("export-history-reveal-{index}")),
                );
            }
            history = history.child(row_history);
        }
    }
    body = body.child(history);

    let mut footer = row()
        .key("export-footer")
        .w_full()
        .items_center()
        .justify_between()
        .px(18.0)
        .py(12.0);
    let left_actions = if export.running {
        widgets::secondary_button("Cancel export", None, k, *p, |s: &mut AppState, _| {
            s.cancel_export()
        })
        .key("export-cancel")
    } else {
        widgets::ghost_button("Close", None, k, *p, |s: &mut AppState, _| {
            s.close_export_dialog()
        })
        .key("export-close")
    };
    footer = footer.child(left_actions);
    if !export.running {
        let primary = if ws.engine_ready {
            widgets::ember_button(
                "Export MP4",
                Some(&icons::EXPORT),
                k,
                *p,
                |s: &mut AppState, _| s.start_export(),
            )
            .key("export-start")
        } else {
            widgets::secondary_button(
                "Run engine setup",
                Some(&icons::DOWNLOAD),
                k,
                *p,
                |s: &mut AppState, _| {
                    s.close_export_dialog();
                    s.open_engine_onboarding();
                },
            )
            .key("export-engine-setup")
        };
        footer = footer.child(primary);
    }

    let _ = state;
    Dialog::new("export-dialog", "Export video")
        .description("Render an MP4 with Framekit. Exports never overwrite earlier files.")
        .open(true)
        .fit()
        .width(560.0)
        .body_padded(true)
        .footer(footer)
        .on_close(|s: &mut AppState| s.close_export_dialog())
        .on_key(|s: &mut AppState, ev: &KeyEvent, _tx| {
            if matches!(ev.key, Key::Escape) {
                s.close_export_dialog();
                true
            } else {
                false
            }
        })
        .child(body)
        .build(k, layer);
}

/// Handles global workspace keyboard shortcuts. Returns true when consumed.
pub fn handle_key(state: &mut AppState, event: &KeyEvent, _tx: &mut Tx) -> bool {
    if state.screen != Screen::Project
        || state.onboarding.is_some()
        || state.dialog != crate::state::ActiveDialog::None
    {
        return false;
    }
    let Some(ws) = &state.workspace else {
        return false;
    };
    if ws.export.dialog_open {
        return false;
    }
    let has_player = ws.player_enabled();
    let shift = event.mods.shift;
    if (event.mods.cmd || event.mods.ctrl)
        && let Key::Text(value) = &event.key
        && value.eq_ignore_ascii_case("j")
        && !event.mods.shift
        && !event.mods.alt
    {
        state.agent_toggle_dock();
        return true;
    }
    if (event.mods.cmd || event.mods.ctrl)
        && let Key::Text(value) = &event.key
        && value.eq_ignore_ascii_case("z")
        && !event.mods.alt
    {
        if event.mods.shift {
            state.timeline_redo();
        } else {
            state.timeline_undo();
        }
        return true;
    }
    if matches!(event.key, Key::Escape) {
        let has_dock_ui = state.agent_ui.dock.as_ref().is_some_and(|dock| {
            dock.model_picker_open
                || dock.harness_menu_open
                || dock.option_menu_open.is_some()
                || dock.current_permission().is_some()
        });
        if state
            .workspace
            .as_ref()
            .is_some_and(|ws| ws.issues_dialog_open)
        {
            state.toggle_issues_dialog();
            return true;
        }
        let editing =
            state.dialog != crate::state::ActiveDialog::None || state.onboarding.is_some();
        if editing {
            return false;
        }
        if has_dock_ui {
            let model_picker = state
                .agent_ui
                .dock
                .as_ref()
                .is_some_and(|dock| dock.model_picker_open);
            let harness_menu = state
                .agent_ui
                .dock
                .as_ref()
                .is_some_and(|dock| dock.harness_menu_open);
            let option_menu = state
                .agent_ui
                .dock
                .as_ref()
                .is_some_and(|dock| dock.option_menu_open.is_some());
            if model_picker {
                state.agent_close_model_picker();
            } else if harness_menu {
                state.agent_close_harness_menu();
            } else if option_menu {
                state.agent_close_option_menu();
            } else {
                state.agent_dismiss_permission();
            }
            return true;
        }
        if state.timeline.drag.is_some() {
            state.timeline_cancel_drag();
            return true;
        }
        if state
            .workspace
            .as_ref()
            .is_some_and(|ws| ws.selected_clip.is_some())
            || state.timeline.selection_timecode
        {
            state.clear_timeline_selection();
            return true;
        }
        return false;
    }
    match &event.key {
        Key::Text(value) if value == " " || value.eq_ignore_ascii_case("k") => {
            if has_player {
                state.toggle_play();
                true
            } else {
                false
            }
        }
        Key::Text(value) if value.eq_ignore_ascii_case("m") => {
            if has_player {
                state.toggle_mute();
                true
            } else {
                false
            }
        }
        Key::Text(value) if value.eq_ignore_ascii_case("l") => {
            if has_player {
                state.toggle_loop();
                true
            } else {
                false
            }
        }
        Key::Left => {
            if !has_player {
                return false;
            }
            if shift {
                let frame = ws.frame_duration();
                let time = ws.current_time();
                state.jump_time(time - 1.0);
                let _ = frame;
            } else {
                state.step_frame(-1);
            }
            true
        }
        Key::Right => {
            if !has_player {
                return false;
            }
            if shift {
                let time = ws.current_time();
                state.jump_time(time + 1.0);
            } else {
                state.step_frame(1);
            }
            true
        }
        Key::Home => {
            if has_player {
                state.jump_time(0.0);
                true
            } else {
                false
            }
        }
        Key::End if has_player => {
            let end = ws.duration.max(ws.timeline_duration());
            state.jump_time(end);
            true
        }
        _ => false,
    }
}

// Keep unused exports available for tests and timeline editing.
#[allow(dead_code)]
pub fn export_ui_is_running(export: &ExportUi) -> bool {
    export.running
}
