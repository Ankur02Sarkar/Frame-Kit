//! Home / Projects screen: setup checklist, project grid, empty state and broken entries.

use framekit_core::project::{Aspect, ProjectSummary};
use framekit_core::setup::{SetupItem, SetupItemKind};
use framekit_core::tokens::{font_size, radius, weight};
use rune::{El, Icon, Tx, col, el, row, text};
use rune_kit::{Kit, Menu, MenuItem};

use crate::icons;
use crate::state::{AppState, ToastKind};
use crate::theme::Palette;
use crate::views::widgets::{self, body_style, caption_style, label_style, style};
use crate::views::{page_column, page_heading, scroll_page};

const GRID_GAP: f32 = 16.0;

pub fn view(state: &AppState, p: &Palette, k: &Kit, window_width: f32, layer: &mut Vec<El>) -> El {
    let mut page = page_column();

    let header = row()
        .w_full()
        .items_end()
        .justify_between()
        .gap(16.0)
        .child(
            page_heading(
                p,
                "Projects",
                Some("Your agent-built videos live here. Each project is a plain Framekit folder."),
            )
            .grow(1.0)
            .min_w(0.0),
        )
        .child(
            widgets::ember_button(
                "New video",
                Some(&icons::PLUS),
                k,
                *p,
                |s: &mut AppState, _| s.open_new_project_dialog(),
            )
            .key("home-new-project"),
        );
    page = page.child(header);

    if state.setup.ready_count() < 3 {
        page = page.child(setup_strip(state, p, k));
    }

    if !state.broken.is_empty() {
        page = page.child(broken_list(state, p, k));
    }

    if state.projects.is_empty() && state.broken.is_empty() {
        page = page.child(empty_state(p, k));
    } else if !state.projects.is_empty() {
        let rail = state.settings.effective_rail_width() + 6.0;
        let available = ((window_width - rail).min(1080.0) - 68.0).max(320.0);
        let columns = if available >= 800.0 {
            3
        } else if available >= 520.0 {
            2
        } else {
            1
        };
        let card_width = ((available - GRID_GAP * (columns as f32 - 1.0)) / columns as f32)
            .floor()
            .max(220.0);
        let poster_height = (card_width * 0.56).round().clamp(132.0, 188.0);

        let count = state.projects.len();
        let count_label = if count == 1 {
            "1 project".to_string()
        } else {
            format!("{count} projects")
        };
        page = page.child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .child(
                    text(count_label)
                        .key("projects-count")
                        .font(label_style())
                        .color(p.text_muted),
                )
                .child(
                    text("Sorted by last updated")
                        .font(caption_style())
                        .color(p.text_faint),
                ),
        );

        for chunk in state.projects.chunks(columns) {
            let mut grid_row = row().w_full().gap(GRID_GAP).items_start();
            for project in chunk {
                grid_row = grid_row.child(project_card(
                    state,
                    project,
                    p,
                    k,
                    card_width,
                    poster_height,
                    layer,
                ));
            }
            // Keep card widths fixed when a row is partial.
            for _ in chunk.len()..columns {
                grid_row = grid_row.child(el().w(card_width).h(0.0));
            }
            page = page.child(grid_row);
        }
    }

    scroll_page(page)
}

fn setup_strip(state: &AppState, p: &Palette, k: &Kit) -> El {
    let mut items_row = row().w_full().gap(10.0).items_stretch();
    for item in state.setup.items() {
        items_row = items_row.child(setup_item(item, p));
    }
    widgets::shadow_card(p)
        .key("setup-strip")
        .w_full()
        .padding(16.0)
        .gap(14.0)
        .child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .gap(12.0)
                .child(
                    col()
                        .gap(2.0)
                        .child(
                            text("Set up Framekit")
                                .key("setup-title")
                                .font(style(15.0, weight::SEMIBOLD, 20.0))
                                .color(p.text),
                        )
                        .child(
                            text(format!(
                                "{} of 3 ready — video engine, agent and voice.",
                                state.setup.ready_count()
                            ))
                            .key("setup-summary")
                            .font(style(font_size::LABEL, weight::MEDIUM, 17.0))
                            .color(p.text_muted),
                        ),
                )
                .child(
                    widgets::secondary_button(
                        "Run setup",
                        Some(&icons::REFRESH),
                        k,
                        *p,
                        |s: &mut AppState, _| s.open_onboarding(),
                    )
                    .key("setup-run"),
                ),
        )
        .child(items_row)
}

fn setup_item(item: SetupItem, p: &Palette) -> El {
    let icon_def: &'static Icon = match item.kind {
        SetupItemKind::VideoEngine => &icons::FILM,
        SetupItemKind::Agent => &icons::AGENTS,
        SetupItemKind::Voice => &icons::MIC,
    };
    row()
        .grow(1.0)
        .flex_basis(0.0)
        .min_w(0.0)
        .gap(10.0)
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
                .child(icons::render(icon_def, 15.0, p.text_muted)),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(3.0)
                .child(
                    row()
                        .w_full()
                        .items_center()
                        .gap(6.0)
                        .child(
                            text(item.label)
                                .key(format!("setup-{}-label", setup_key(item.kind)))
                                .font(style(font_size::LABEL, weight::SEMIBOLD, 16.0))
                                .color(p.text),
                        )
                        .child(if item.ready {
                            widgets::pill(p, p.success.alpha(0.16), p.success, "Ready")
                        } else if item.needs_repair {
                            widgets::pill(p, p.warning.alpha(0.16), p.warning, "Repair needed")
                        } else {
                            widgets::pill(p, p.surface_overlay, p.text_muted, "Not ready")
                        }),
                )
                .child(
                    text(item.detail)
                        .font(style(font_size::CAPTION, weight::MEDIUM, 15.0))
                        .color(p.text_muted)
                        .wrap(),
                ),
        )
}

fn setup_key(kind: SetupItemKind) -> &'static str {
    match kind {
        SetupItemKind::VideoEngine => "video",
        SetupItemKind::Agent => "agent",
        SetupItemKind::Voice => "voice",
    }
}

fn broken_list(state: &AppState, p: &Palette, k: &Kit) -> El {
    let mut list = col()
        .key("broken-list")
        .w_full()
        .gap(8.0)
        .padding(14.0)
        .radius(radius::LG)
        .fill(p.warning.alpha(0.10))
        .border(1.0, p.warning.alpha(0.35))
        .child(
            row()
                .items_center()
                .gap(8.0)
                .child(icons::render(&icons::WARNING, 15.0, p.warning))
                .child(
                    text("Projects needing attention")
                        .font(style(font_size::LABEL, weight::SEMIBOLD, 18.0))
                        .color(p.text),
                ),
        );
    for broken in &state.broken {
        let dir = broken.dir.clone();
        let dir_reveal = broken.dir.clone();
        let trash_key = format!("broken-trash-{}", broken.folder_name);
        let reveal_key = format!("broken-reveal-{}", broken.folder_name);
        list = list.child(
            row()
                .key(format!("broken-{}", broken.folder_name))
                .w_full()
                .items_center()
                .justify_between()
                .gap(12.0)
                .padding(10.0)
                .radius(radius::MD)
                .fill(p.surface)
                .border(1.0, p.border)
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(
                            text(&broken.folder_name)
                                .font(style(font_size::BODY, weight::SEMIBOLD, 19.0))
                                .color(p.text),
                        )
                        .child(
                            text(&broken.reason)
                                .font(caption_style())
                                .color(p.text_muted)
                                .wrap(),
                        ),
                )
                .child(
                    row()
                        .gap(8.0)
                        .items_center()
                        .child(
                            widgets::secondary_button(
                                "Reveal",
                                Some(&icons::FOLDER),
                                k,
                                *p,
                                move |s: &mut AppState, tx: &mut Tx| {
                                    if let Err(error) =
                                        crate::desktop_integration::reveal_in_file_manager(
                                            tx,
                                            &dir_reveal,
                                        )
                                    {
                                        s.push_toast(
                                            ToastKind::Error,
                                            "Could not reveal folder",
                                            Some(error.to_string()),
                                        );
                                    }
                                },
                            )
                            .key(reveal_key),
                        )
                        .child(
                            widgets::danger_button(
                                "Move to trash",
                                Some(&icons::TRASH),
                                k,
                                *p,
                                move |s: &mut AppState, _| s.prompt_delete_broken(&dir),
                            )
                            .key(trash_key),
                        ),
                ),
        );
    }
    list
}

fn empty_state(p: &Palette, k: &Kit) -> El {
    widgets::shadow_card(p)
        .key("empty-state")
        .w_full()
        .items_center()
        .py(64.0)
        .px(32.0)
        .gap(10.0)
        .child(
            el()
                .size(64.0, 64.0)
                .radius(32.0)
                .fill(p.accent_soft)
                .center()
                .child(icons::render(&icons::PLAY, 24.0, p.accent)),
        )
        .child(
            text("No videos yet")
                .key("empty-title")
                .font(style(21.0, weight::SEMIBOLD, 28.0))
                .color(p.text),
        )
        .child(
            text("Create your first video and Framekit will set up a project, a design brief and agent instructions for you.")
                .key("empty-detail")
                .w(430.0)
                .wrap()
                .align(rune::Align::Center)
                .font(body_style())
                .color(p.text_muted),
        )
        .child(
            row().pt(8.0).child(widgets::ember_button(
                "Create your first video",
                Some(&icons::PLUS),
                k,
                *p,
                |s: &mut AppState, _| s.open_new_project_dialog(),
            ).key("empty-create")),
        )
}

fn updated_label(iso: &str) -> String {
    let date = iso.get(0..10).unwrap_or(iso);
    format!("Updated {date}")
}

fn project_card(
    state: &AppState,
    project: &ProjectSummary,
    p: &Palette,
    k: &Kit,
    width: f32,
    poster_height: f32,
    layer: &mut Vec<El>,
) -> El {
    let meta = &project.meta;
    let id = meta.id.clone();
    let id_menu = meta.id.clone();
    let id_rename = meta.id.clone();
    let id_duplicate = meta.id.clone();
    let id_delete = meta.id.clone();
    let reveal_path = project.dir.clone();
    let menu_key = format!("project-menu-{id}");
    let menu_open = state.project_menu.as_deref() == Some(id.as_str());

    let trigger = widgets::icon_action(
        &icons::MORE,
        "Project actions",
        rune_kit::IconButtonVariant::Ghost,
        k,
        move |s: &mut AppState, _| {
            if s.project_menu.as_deref() == Some(id_menu.as_str()) {
                s.project_menu = None;
            } else {
                s.project_menu = Some(id_menu.clone());
            }
        },
    )
    .key(format!("project-more-{id}"));

    let menu = Menu::new(menu_key.clone())
        .label("Project actions")
        .trigger(trigger)
        .min_width(190.0)
        .item(
            MenuItem::new("Rename…")
                .key("project-action-rename")
                .on_select(move |s: &mut AppState| s.open_rename_dialog(&id_rename)),
        )
        .item(
            MenuItem::new("Duplicate")
                .key("project-action-duplicate")
                .on_select(move |s: &mut AppState| s.duplicate_project(&id_duplicate)),
        )
        .item(
            MenuItem::new("Reveal in Finder")
                .key("project-action-reveal")
                .on_select_tx(move |s: &mut AppState, tx: &mut Tx| {
                    if let Err(error) =
                        crate::desktop_integration::reveal_in_file_manager(tx, &reveal_path)
                    {
                        s.push_toast(
                            ToastKind::Error,
                            "Could not reveal folder",
                            Some(error.to_string()),
                        );
                    }
                }),
        )
        .separator()
        .item(
            MenuItem::new("Delete")
                .key("project-action-delete")
                .danger(true)
                .on_select(move |s: &mut AppState| s.prompt_delete_project(&id_delete)),
        )
        .open(menu_open)
        .on_close(|s: &mut AppState| s.project_menu = None)
        .build(k, layer);

    let open_id = id.clone();
    widgets::shadow_card(p)
        .key(format!("project-card-{id}"))
        .w(width)
        .gap(0.0)
        .child(poster(
            meta.aspect,
            meta.fps,
            meta.duration,
            poster_height,
            p,
        ))
        .child(
            col()
                .w_full()
                .padding(14.0)
                .pt(12.0)
                .gap(10.0)
                .child(
                    text(&meta.name)
                        .key(format!("project-title-{id}"))
                        .font(style(15.0, weight::SEMIBOLD, 20.0))
                        .color(p.text)
                        .wrap(),
                )
                .child(
                    row()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .gap(8.0)
                        .child(
                            text(updated_label(&meta.updated_at))
                                .key(format!("project-updated-{id}"))
                                .font(style(font_size::CAPTION, weight::MEDIUM, 15.0))
                                .color(p.text_faint),
                        )
                        .child(
                            row()
                                .gap(4.0)
                                .items_center()
                                .child(
                                    widgets::secondary_button(
                                        "Open",
                                        None,
                                        k,
                                        *p,
                                        move |s: &mut AppState, _| s.open_project(&open_id),
                                    )
                                    .key(format!("project-open-{id}")),
                                )
                                .child(menu),
                        ),
                ),
        )
}

fn poster(aspect: Aspect, fps: u32, duration: f64, height: f32, p: &Palette) -> El {
    let stage = crate::theme::palette(true);
    let (width, height_px) = aspect.resolution();
    let duration_label = if (duration - duration.round()).abs() < 0.01 {
        format!("{} s", duration.round() as i64)
    } else {
        format!("{duration:.1} s")
    };
    col()
        .key("project-poster")
        .w_full()
        .h(height)
        .padding(12.0)
        .justify_between()
        .fill(stage.stage)
        .child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .child(widgets::pill(
                    &stage,
                    stage.stage_grid,
                    stage.text_muted,
                    aspect.id(),
                ))
                .child(widgets::pill(
                    &stage,
                    stage.stage_grid,
                    stage.text_muted,
                    &format!("{fps} fps · {duration_label}"),
                )),
        )
        .child(
            row().w_full().justify_center().child(
                el().size(52.0, 52.0)
                    .radius(15.0)
                    .fill(stage.surface)
                    .border(1.0, stage.border)
                    .center()
                    .child(icons::render(&icons::PLAY, 20.0, stage.accent)),
            ),
        )
        .child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .child(
                    text(format!("{width} × {height_px}"))
                        .font(style(font_size::CAPTION, weight::MEDIUM, 14.0))
                        .color(stage.text_muted),
                )
                .child(
                    text("Draft")
                        .font(style(font_size::CAPTION, weight::SEMIBOLD, 14.0))
                        .color(stage.text_faint),
                ),
        )
        .child(el().h(0.0).w(0.0).fill(p.bg))
}
