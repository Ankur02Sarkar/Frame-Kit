//! First-run onboarding: Welcome → setup overview → finish.

use framekit_core::components::{
    CHROMIUM_COMPONENT, ComponentStatus, FFMPEG_COMPONENT, format_bytes,
};
use framekit_core::setup::{SetupItem, SetupItemKind};
use framekit_core::tokens::{font_size, radius, weight};
use rune::{El, Icon, col, el, row, text};
use rune_kit::{Dialog, Kit};

use crate::icons;
use crate::state::{AppState, ONBOARDING_STEPS};
use crate::theme::Palette;
use crate::views::widgets::{self, body_style, caption_style, label_style, style};

fn step_title(step: u8) -> &'static str {
    match step {
        0 => "Welcome to Framekit",
        1 => "Your setup checklist",
        _ => "You're ready to begin",
    }
}

pub fn build(state: &AppState, k: &Kit, p: &Palette, layer: &mut Vec<El>) {
    let onboarding = state.onboarding.unwrap_or_default();
    let step = onboarding.step.min(ONBOARDING_STEPS.saturating_sub(1));
    let title = step_title(step);

    let progress = row()
        .items_center()
        .gap(6.0)
        .child(
            text(format!("STEP {} OF {}", step + 1, ONBOARDING_STEPS))
                .font(style(font_size::CAPTION, weight::SEMIBOLD, 14.0).tracking(1.2))
                .color(p.accent_2),
        )
        .child(
            row()
                .gap(4.0)
                .items_center()
                .children((0..ONBOARDING_STEPS).map(|index| {
                    el().w(if index == step { 18.0 } else { 6.0 })
                        .h(4.0)
                        .radius(2.0)
                        .fill(if index <= step { p.accent } else { p.border })
                })),
        );

    let content = match step {
        0 => welcome_body(p),
        1 => checklist_body(state, p, k),
        _ => finish_body(state, p),
    };

    let body = col()
        .key("onboarding-body")
        .w_full()
        .gap(14.0)
        .pt(4.0)
        .child(progress)
        .child(content);

    let footer = row()
        .key("onboarding-footer")
        .w_full()
        .items_center()
        .justify_between()
        .px(18.0)
        .py(12.0)
        .child(
            widgets::ghost_button("Skip for now", None, k, *p, |s: &mut AppState, _| {
                s.skip_onboarding()
            })
            .key("onboarding-skip"),
        )
        .child(
            row()
                .items_center()
                .gap(8.0)
                .child(if step > 0 {
                    widgets::secondary_button(
                        "Back",
                        Some(&icons::ARROW_LEFT),
                        k,
                        *p,
                        |s: &mut AppState, _| s.onboarding_back(),
                    )
                    .key("onboarding-back")
                } else {
                    el().w(0.0).h(0.0)
                })
                .child(if step + 1 == ONBOARDING_STEPS {
                    widgets::ember_button(
                        "Finish setup",
                        Some(&icons::CHECK),
                        k,
                        *p,
                        |s: &mut AppState, _| s.finish_onboarding(),
                    )
                    .key("onboarding-finish")
                } else {
                    widgets::ember_button(
                        if step == 0 { "Get started" } else { "Continue" },
                        Some(&icons::ARROW_RIGHT),
                        k,
                        *p,
                        |s: &mut AppState, _| s.onboarding_next(),
                    )
                    .key("onboarding-next")
                }),
        );

    Dialog::new("onboarding-dialog", title)
        .open(true)
        .fit()
        .width(580.0)
        .close_button(false)
        .click_outside(false)
        .body_padded(true)
        .on_close(|s: &mut AppState| s.skip_onboarding())
        .on_key(|s: &mut AppState, ev, _tx| {
            if matches!(ev.key, rune::Key::Enter) {
                s.onboarding_next();
                true
            } else {
                false
            }
        })
        .child(body)
        .footer(footer)
        .build(k, layer);
}

fn welcome_body(p: &Palette) -> El {
    col()
        .key("onboarding-welcome")
        .w_full()
        .gap(14.0)
        .child(
            row()
                .gap(14.0)
                .items_start()
                .child(widgets::brand_mark(*p, 44.0))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(4.0)
                        .child(
                            text("Your agent makes the video. You stay in the frame.")
                                .key("onboarding-headline")
                                .font(style(font_size::TITLE + 2.0, weight::SEMIBOLD, 28.0))
                                .color(p.text)
                                .wrap(),
                        )
                        .child(
                            text("Framekit is a native studio that connects the coding agent you already use to a HyperFrames project folder — a deterministic HTML composition your agent can edit.")
                                .key("onboarding-lede")
                                .font(body_style())
                                .color(p.text_muted)
                                .wrap(),
                        ),
                ),
        )
        .child(
            col()
                .w_full()
                .gap(8.0)
                .child(welcome_point(
                    p,
                    &icons::FILM,
                    "Projects are plain folders",
                    "Every video is a HyperFrames composition with a design brief and agent instructions already scaffolded.",
                ))
                .child(welcome_point(
                    p,
                    &icons::AGENTS,
                    "No lock-in, local-first",
                    "Bring OpenCode, Claude Code, Antigravity or Codex later in Phase 3. Credentials stay with your harness.",
                ))
                .child(welcome_point(
                    p,
                    &icons::VOICES,
                    "Ready to grow",
                    "Templates, skills, voiceovers and music join the studio in the next phases. Nothing needs installing today.",
                )),
        )
}

fn welcome_point(p: &Palette, icon_def: &'static Icon, title: &str, detail: &str) -> El {
    row()
        .w_full()
        .gap(11.0)
        .items_start()
        .padding(12.0)
        .radius(radius::MD)
        .fill(p.surface_raised)
        .border(1.0, p.border)
        .child(
            el().size(30.0, 30.0)
                .shrink()
                .radius(radius::SM)
                .fill(p.surface_overlay)
                .center()
                .child(icons::render(icon_def, 15.0, p.accent)),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(
                    text(title)
                        .font(style(font_size::BODY, weight::SEMIBOLD, 19.0))
                        .color(p.text),
                )
                .child(
                    text(detail)
                        .font(caption_style())
                        .color(p.text_muted)
                        .wrap(),
                ),
        )
}

fn checklist_body(state: &AppState, p: &Palette, k: &Kit) -> El {
    let mut list = col().key("onboarding-checklist").w_full().gap(9.0);
    for item in state.setup.items() {
        if item.kind == SetupItemKind::VideoEngine {
            list = list.child(engine_setup_item(state, item, p, k));
        } else {
            list = list.child(checklist_item(item, p));
        }
    }
    list.child(
        text("Chrome and FFmpeg install into Framekit's private app-data folder and can be removed any time. Agent and voice setup arrive in Phases 3 and 6.")
            .font(caption_style())
            .color(p.text_faint)
            .wrap(),
    )
}

fn engine_setup_item(state: &AppState, item: SetupItem, p: &Palette, k: &Kit) -> El {
    let mut card = col()
        .key("onboarding-engine-card")
        .w_full()
        .gap(9.0)
        .padding(12.0)
        .radius(radius::MD)
        .fill(p.surface_raised)
        .border(1.0, p.border)
        .child(
            row()
                .w_full()
                .items_center()
                .gap(9.0)
                .child(
                    el().size(30.0, 30.0)
                        .shrink()
                        .radius(radius::SM)
                        .fill(p.surface_overlay)
                        .center()
                        .child(icons::render(&icons::FILM, 15.0, p.accent)),
                )
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(1.0)
                        .child(
                            text("Video engine")
                                .font(style(font_size::BODY, weight::SEMIBOLD, 19.0))
                                .color(p.text),
                        )
                        .child(
                            text(if item.ready {
                                "Chrome headless shell and FFmpeg are installed."
                            } else {
                                "Install Chrome headless shell and FFmpeg once to render previews and exports."
                            })
                            .font(caption_style())
                            .color(p.text_muted)
                            .wrap(),
                        ),
                )
                .child(if item.ready {
                    widgets::pill(p, p.success.alpha(0.16), p.success, "Ready")
                } else {
                    widgets::phase_badge(p, "Phase 2")
                }),
        );
    for component in [CHROMIUM_COMPONENT, FFMPEG_COMPONENT] {
        let def = state.components.component_def(component).ok();
        let status = state.component_status_for(component);
        let name = def
            .map(|def| def.name.clone())
            .unwrap_or_else(|| component.to_string());
        let version = def.map(|def| def.version.clone()).unwrap_or_default();
        let bytes = match status {
            ComponentStatus::Installed(installed) => installed.total_bytes,
            _ => def
                .map(|def| def.download_bytes(state.components.target()))
                .unwrap_or(0),
        };
        let status_label = match status {
            ComponentStatus::Installed(_) => "Installed",
            ComponentStatus::RepairNeeded { .. } => "Needs repair",
            ComponentStatus::Missing => "Not installed",
        };
        let mut row_el = row()
            .key(format!("onboarding-component-{component}"))
            .w_full()
            .items_center()
            .gap(8.0)
            .padding(8.0)
            .radius(radius::SM)
            .fill(p.surface)
            .border(1.0, p.border)
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(1.0)
                    .child(
                        text(format!("{name} {version}"))
                            .font(style(font_size::LABEL, weight::SEMIBOLD, 16.0))
                            .color(p.text)
                            .truncate(),
                    )
                    .child(
                        text(format!(
                            "{} · {} · {}",
                            status_label,
                            format_bytes(bytes),
                            def.map(|def| def.license.as_str()).unwrap_or("")
                        ))
                        .font(caption_style())
                        .color(p.text_muted)
                        .truncate(),
                    ),
            );
        if let Some(install) = &state.component_install
            && install.component == component
        {
            row_el = row_el.child(
                text(match &install.progress {
                    Some(progress) => format!("{:.0}%", progress.percent),
                    None => "Starting…".into(),
                })
                .font(caption_style())
                .color(p.accent),
            );
        } else if !state.engine_ready() {
            // The single main CTA below installs both components in order.
            row_el = row_el.child(widgets::pill(
                p,
                if status.is_installed() {
                    p.success.alpha(0.16)
                } else {
                    p.surface_overlay
                },
                if status.is_installed() {
                    p.success
                } else {
                    p.text_muted
                },
                if status.is_installed() {
                    "Ready"
                } else {
                    "Pending"
                },
            ));
        }
        card = card.child(row_el);
    }
    if let Some(install) = &state.component_install {
        let pct = install
            .progress
            .as_ref()
            .map(|progress| progress.percent)
            .unwrap_or(0.0);
        card = card.child(
            row()
                .w_full()
                .items_center()
                .gap(8.0)
                .child(
                    el().grow(1.0).h(4.0).radius(2.0).fill(p.border).child(
                        el().w((pct.clamp(0.0, 100.0) / 100.0) * 300.0)
                            .h(4.0)
                            .radius(2.0)
                            .fill(p.accent),
                    ),
                )
                .child(
                    widgets::secondary_button("Cancel", None, k, *p, |s: &mut AppState, _| {
                        s.cancel_component_install()
                    })
                    .key("onboarding-engine-cancel"),
                ),
        );
    }
    card.child(
        row()
            .w_full()
            .items_center()
            .justify_between()
            .gap(8.0)
            .child(
                text(if item.ready {
                    "Preview rendering and exports are ready."
                } else if state.component_install.is_some() {
                    "Installing the video engine…"
                } else {
                    "One download sets up both components."
                })
                .font(caption_style())
                .color(p.text_faint)
                .wrap(),
            )
            .child(if item.ready {
                el().w(0.0)
            } else {
                widgets::ember_button(
                    if state.component_install.is_some() {
                        "Installing…"
                    } else {
                        "Set up video engine"
                    },
                    Some(&icons::DOWNLOAD),
                    k,
                    *p,
                    |s: &mut AppState, _| s.start_engine_setup(),
                )
                .key("onboarding-engine-setup")
            }),
    )
}

fn checklist_item(item: SetupItem, p: &Palette) -> El {
    let icon_def: &'static Icon = match item.kind {
        SetupItemKind::VideoEngine => &icons::FILM,
        SetupItemKind::Agent => &icons::AGENTS,
        SetupItemKind::Voice => &icons::MIC,
    };
    let status = match item.kind {
        SetupItemKind::VideoEngine => "Not set up",
        SetupItemKind::Agent => "Not connected",
        SetupItemKind::Voice => "Not installed",
    };
    row()
        .w_full()
        .items_center()
        .gap(11.0)
        .padding(12.0)
        .radius(radius::MD)
        .fill(p.surface_raised)
        .border(1.0, p.border)
        .child(
            el().size(32.0, 32.0)
                .shrink()
                .radius(radius::SM)
                .fill(p.surface_overlay)
                .center()
                .child(icons::render(icon_def, 16.0, p.text_muted)),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(
                    text(item.label)
                        .font(style(font_size::BODY, weight::SEMIBOLD, 19.0))
                        .color(p.text),
                )
                .child(
                    text(item.detail)
                        .font(caption_style())
                        .color(p.text_muted)
                        .wrap(),
                ),
        )
        .child(
            col()
                .items_end()
                .gap(5.0)
                .child(widgets::phase_badge(p, &format!("Phase {}", item.phase)))
                .child(
                    text(status)
                        .font(style(font_size::CAPTION, weight::MEDIUM, 14.0))
                        .color(p.text_faint),
                ),
        )
}

fn finish_body(state: &AppState, p: &Palette) -> El {
    col()
        .key("onboarding-finish-body")
        .w_full()
        .gap(14.0)
        .child(
            text("Your project library is ready. Create a video now, or explore the studio and come back when your idea is ready.")
                .font(body_style())
                .color(p.text_muted)
                .wrap(),
        )
        .child(
            col()
                .w_full()
                .gap(8.0)
                .padding(12.0)
                .radius(radius::MD)
                .fill(p.surface_raised)
                .border(1.0, p.border)
                .child(
                    text("Projects folder")
                        .font(caption_style())
                        .color(p.text_faint),
                )
                .child(
                    text(state.projects_dir.display().to_string())
                        .key("onboarding-projects-path")
                        .font(style(font_size::LABEL, weight::MEDIUM, 18.0))
                        .color(p.text)
                        .wrap(),
                ),
        )
        .child(
            row()
                .gap(8.0)
                .items_center()
                .child(icons::render(&icons::INFO, 15.0, p.accent_2))
                .child(
                    text("Change this later in Settings. Existing projects stay where they are.")
                        .font(label_style())
                        .color(p.text_muted)
                        .wrap(),
                ),
        )
        .child(
            row()
                .gap(8.0)
                .items_center()
                .child(icons::render(&icons::SPARKLE, 15.0, p.accent))
                .child(
                    text("Next up in Phase 2: video player, frame-strip timeline, audio and live draft preview.")
                        .font(label_style())
                        .color(p.text_muted)
                        .wrap(),
                ),
        )
}
