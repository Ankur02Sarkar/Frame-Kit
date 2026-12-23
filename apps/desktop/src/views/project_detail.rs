//! Project detail placeholder: metadata, scaffold facts and Phase 2 workspace note.

use framekit_core::tokens::{font_size, radius, weight};
use rune::{El, Tx, col, el, row, text};
use rune_kit::Kit;

use crate::icons;
use crate::state::{AppState, ToastKind};
use crate::theme::Palette;
use crate::views::widgets::{self, body_style, caption_style, label_style, style};
use crate::views::{page_column, scroll_page};

const SCAFFOLD_FILES: &[(&str, &str)] = &[
    (
        "index.html",
        "Blank HyperFrames composition with offline GSAP",
    ),
    ("design.md", "Palette, typography and motion brief"),
    ("AGENTS.md", "Instructions for your coding agent"),
    (
        "assets/vendor/gsap.min.js",
        "Bundled animation runtime (no network)",
    ),
    (
        ".framekit/project.json",
        "Project metadata managed by Framekit",
    ),
];

const SCAFFOLD_FOLDERS: &[&str] = &[
    "compositions",
    "assets",
    "references",
    "renders",
    "preview",
    ".framekit/cache",
    ".framekit/sessions",
];

pub fn view(state: &AppState, p: &Palette, k: &Kit) -> El {
    let Some(project) = state.selected_project() else {
        let page = page_column().child(
            text("Select a project from the library.")
                .font(body_style())
                .color(p.text_muted),
        );
        return scroll_page(page);
    };
    let meta = &project.meta;
    let (width, height) = meta.resolution();
    let id = meta.id.clone();
    let id_rename = meta.id.clone();
    let id_duplicate = meta.id.clone();
    let id_delete = meta.id.clone();
    let reveal_dir = project.dir.clone();

    let back = widgets::ghost_button(
        "All projects",
        Some(&icons::ARROW_LEFT),
        k,
        *p,
        |s: &mut AppState, _| s.navigate(framekit_core::settings::Screen::Home),
    )
    .key("project-back");

    let actions = row()
        .items_center()
        .gap(8.0)
        .child(
            widgets::secondary_button(
                "Reveal",
                Some(&icons::FOLDER),
                k,
                *p,
                move |s: &mut AppState, tx: &mut Tx| {
                    if let Err(error) = tx.reveal_path(&reveal_dir) {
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
            widgets::secondary_button(
                "Duplicate",
                Some(&icons::COPY),
                k,
                *p,
                move |s: &mut AppState, _| s.duplicate_project(&id_duplicate),
            )
            .key("project-duplicate"),
        )
        .child(
            widgets::secondary_button(
                "Rename",
                Some(&icons::PENCIL),
                k,
                *p,
                move |s: &mut AppState, _| s.open_rename_dialog(&id_rename),
            )
            .key("project-rename"),
        )
        .child(
            widgets::danger_button(
                "Delete",
                Some(&icons::TRASH),
                k,
                *p,
                move |s: &mut AppState, _| s.prompt_delete_project(&id_delete),
            )
            .key("project-delete"),
        );

    let header = col()
        .key("project-header")
        .w_full()
        .gap(10.0)
        .child(row().w_full().justify_start().items_center().child(back))
        .child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .gap(16.0)
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(6.0)
                        .child(
                            text(&meta.name)
                                .key("project-detail-title")
                                .font(widgets::heading_style())
                                .color(p.text)
                                .wrap(),
                        )
                        .child(
                            row()
                                .items_center()
                                .gap(8.0)
                                .child(widgets::meta_chip(
                                    &format!("{} · {}", meta.aspect.id(), meta.aspect.label()),
                                    p,
                                ))
                                .child(widgets::meta_chip(&format!("{width} × {height}"), p))
                                .child(widgets::meta_chip(&format!("{} fps", meta.fps), p))
                                .child(widgets::meta_chip(
                                    &format!(
                                        "{} s · {} frames",
                                        framekit_core::scaffold::format_duration(meta.duration),
                                        meta.total_frames()
                                    ),
                                    p,
                                )),
                        ),
                )
                .child(actions),
        );
    let _ = id;

    let workspace = widgets::shadow_card(p)
        .key("project-workspace-placeholder")
        .w_full()
        .gap(18.0)
        .padding(18.0)
        .child(
            col()
                .key("project-stage")
                .w_full()
                .h(330.0)
                .radius(radius::MD)
                .fill(p.stage)
                .border(1.0, p.stage_grid)
                .items_center()
                .justify_center()
                .gap(12.0)
                .child(
                    el()
                        .size(62.0, 62.0)
                        .radius(18.0)
                        .fill(p.surface)
                        .border(1.0, p.border)
                        .center()
                        .child(icons::render(&icons::FILM, 24.0, p.accent)),
                )
                .child(
                    text("Video workspace arrives in Phase 2")
                        .key("workspace-placeholder-title")
                        .font(style(21.0, weight::SEMIBOLD, 28.0))
                        .color(crate::theme::palette(true).text),
                )
                .child(
                    text("Player controls, the frame-strip timeline, draft previews and agent chat will live here. Your HyperFrames files are already in place.")
                        .key("workspace-placeholder-detail")
                        .w(520.0)
                        .wrap()
                        .align(rune::Align::Center)
                        .font(body_style())
                        .color(crate::theme::palette(true).text_muted),
                ),
        )
        .child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .gap(12.0)
                .child(
                    row()
                        .items_center()
                        .gap(8.0)
                        .child(icons::render(&icons::INFO, 15.0, p.accent_2))
                        .child(
                            text("Phase 2 adds the player, timeline, audio tracks, live preview render and component manager.")
                                .font(label_style())
                                .color(p.text_muted)
                                .wrap(),
                        ),
                )
                .child(widgets::phase_badge(p, "Phase 2")),
        );

    let path_card = widgets::shadow_card(p)
        .key("project-folder-card")
        .grow(1.0)
        .flex_basis(0.0)
        .min_w(0.0)
        .padding(16.0)
        .gap(10.0)
        .child(
            text("Project folder")
                .font(style(15.0, weight::SEMIBOLD, 20.0))
                .color(p.text),
        )
        .child(
            text(project.dir.display().to_string())
                .key("project-path")
                .font(
                    rune::TextStyle::new(font_size::LABEL, weight::REGULAR)
                        .lh(18.0)
                        .mono(),
                )
                .color(p.text_muted)
                .wrap(),
        )
        .child(
            text("A plain folder on disk — edit it with any tool. Existing projects stay where they are if you change the default projects folder later.")
                .font(caption_style())
                .color(p.text_faint)
                .wrap(),
        );

    let mut checklist = col()
        .key("project-scaffold-card")
        .grow(1.0)
        .flex_basis(0.0)
        .min_w(0.0)
        .padding(16.0)
        .gap(9.0)
        .fill(p.surface)
        .border(1.0, p.border)
        .radius(radius::LG)
        .child(
            text("Scaffolded for your agent")
                .font(style(15.0, weight::SEMIBOLD, 20.0))
                .color(p.text),
        );
    for (file, detail) in SCAFFOLD_FILES {
        checklist = checklist.child(
            row()
                .w_full()
                .items_start()
                .gap(8.0)
                .child(
                    el().size(18.0, 18.0)
                        .shrink()
                        .radius(9.0)
                        .fill(p.success.alpha(0.16))
                        .center()
                        .child(icons::render(&icons::CHECK, 11.0, p.success)),
                )
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(1.0)
                        .child(
                            text(*file)
                                .font(
                                    rune::TextStyle::new(font_size::LABEL, weight::MEDIUM)
                                        .lh(17.0)
                                        .mono(),
                                )
                                .color(p.text),
                        )
                        .child(
                            text(*detail)
                                .font(caption_style())
                                .color(p.text_muted)
                                .wrap(),
                        ),
                ),
        );
    }
    checklist = checklist.child(
        text(format!("Folders: {}", SCAFFOLD_FOLDERS.join(" · ")))
            .font(caption_style())
            .color(p.text_faint)
            .wrap(),
    );

    let info_row = row()
        .w_full()
        .gap(16.0)
        .items_start()
        .child(path_card)
        .child(checklist);

    let page = page_column().child(header).child(workspace).child(info_row);

    scroll_page(page)
}
