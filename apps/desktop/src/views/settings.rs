//! Settings: appearance, projects directory, onboarding, diagnostics and about.

use framekit_core::diagnostics::diagnostics_text;
use framekit_core::settings::ThemePreference;
use framekit_core::tokens::{font_size, radius, weight};
use rune::{Cx, El, FileDialogOptions, TextStyle, col, row, text};
use rune_kit::{Kit, TextInput};

use crate::icons;
use crate::state::AppState;
use crate::theme::Palette;
use crate::views::widgets::{self, caption_style, label_style, style};
use crate::views::{page_column, page_heading, scroll_page};

pub fn view(state: &AppState, p: &Palette, k: &Kit, _cx: &mut Cx<AppState>) -> El {
    let page = page_column()
        .child(page_heading(
            p,
            "Settings",
            Some("Appearance, project storage and diagnostics for this Mac."),
        ))
        .child(appearance_card(state, p, k))
        .child(projects_dir_card(state, p, k))
        .child(onboarding_card(p, k))
        .child(diagnostics_card(state, p, k))
        .child(about_card(p));
    scroll_page(page)
}

fn card_title(p: &Palette, title: &str) -> El {
    text(title)
        .font(style(16.0, weight::SEMIBOLD, 22.0))
        .color(p.text)
}

fn appearance_card(state: &AppState, p: &Palette, k: &Kit) -> El {
    let _ = k;
    let mut choices = row().items_center().gap(8.0);
    for (preference, label, key) in [
        (ThemePreference::System, "System", "theme-system"),
        (ThemePreference::Light, "Light", "theme-light"),
        (ThemePreference::Dark, "Dark", "theme-dark"),
    ] {
        let selected = state.settings.theme == preference;
        choices = choices.child(
            widgets::selected_button(label, selected, *p, move |s: &mut AppState, _| {
                s.set_theme(preference)
            })
            .key(key),
        );
    }
    widgets::shadow_card(p)
        .key("settings-appearance")
        .w_full()
        .padding(18.0)
        .gap(10.0)
        .child(card_title(p, "Appearance"))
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
                        .gap(2.0)
                        .child(
                            text("Theme")
                                .font(label_style())
                                .color(p.text),
                        )
                        .child(
                            text("System follows your Mac's light or dark appearance. Saved immediately.")
                                .font(caption_style())
                                .color(p.text_muted)
                                .wrap(),
                        ),
                )
                .child(choices),
        )
}

fn projects_dir_card(state: &AppState, p: &Palette, k: &Kit) -> El {
    let invalid = state.settings_error.is_some();
    let field = TextInput::new(&state.settings_input)
        .label("Projects folder")
        .placeholder("~/Movies/Framekit")
        .leading_icon(&icons::FOLDER)
        .width(None)
        .large()
        .invalid(invalid)
        .on_edit(|s: &mut AppState| &mut s.settings_input)
        .on_change(|s: &mut AppState, _tx| {
            s.settings_error = None;
        })
        .build(k);

    let mut card = widgets::shadow_card(p)
        .key("settings-projects-dir")
        .w_full()
        .padding(18.0)
        .gap(12.0)
        .child(card_title(p, "Projects folder"))
        .child(
            text("New videos are created in this folder. Existing projects stay where they are — changing this shows the projects in the new folder.")
                .font(caption_style())
                .color(p.text_muted)
                .wrap(),
        )
        .child(field)
        .child(
            row()
                .w_full()
                .items_center()
                .gap(8.0)
                .child(widgets::secondary_button(
                    "Choose folder…",
                    None,
                    k,
                    *p,
                    |s: &mut AppState, tx| {
                        let options = FileDialogOptions {
                            title: "Choose projects folder".into(),
                            directory: Some(s.projects_dir.clone()),
                            confirm_label: Some("Choose".into()),
                            ..FileDialogOptions::default()
                        };
                        tx.open_folder(options, |s: &mut AppState, result, _tx| {
                            match result {
                                Ok(Some(path)) => s.choose_projects_dir(&path),
                                Ok(None) => {}
                                Err(error) => {
                                    s.settings_error = Some(format!(
                                        "Could not open the folder picker: {error}"
                                    ));
                                }
                            }
                        });
                    },
                ).key("settings-choose-folder"))
                .child(widgets::ember_button(
                    "Apply folder",
                    Some(&icons::CHECK),
                    k,
                    *p,
                    |s: &mut AppState, _| {
                        s.apply_projects_dir();
                    },
                ).key("settings-apply-folder"))
                .child(widgets::ghost_button(
                    "Use default",
                    None,
                    k,
                    *p,
                    |s: &mut AppState, _| {
                        let default = s.paths.default_projects_dir();
                        s.choose_projects_dir(&default);
                    },
                ).key("settings-default-folder")),
        );
    if let Some(error) = &state.settings_error {
        card = card.child(widgets::field_error(error, p).key("settings-dir-error"));
    }
    card
}

fn onboarding_card(p: &Palette, k: &Kit) -> El {
    widgets::shadow_card(p)
        .key("settings-onboarding")
        .w_full()
        .padding(18.0)
        .gap(10.0)
        .child(card_title(p, "Setup checklist"))
        .child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .gap(16.0)
                .child(
                    text("Review the three setup items — video engine, agent and voice — or rerun the welcome overview.")
                        .font(caption_style())
                        .color(p.text_muted)
                        .wrap(),
                )
                .child(widgets::secondary_button(
                    "Run setup again",
                    Some(&icons::REFRESH),
                    k,
                    *p,
                    |s: &mut AppState, _| s.open_onboarding(),
                ).key("settings-run-setup")),
        )
}

fn diagnostics_card(state: &AppState, p: &Palette, k: &Kit) -> El {
    let text_block = diagnostics_text(
        state.paths.data_dir(),
        &state.projects_dir,
        state.projects.len(),
    );
    let mut block = col()
        .key("diagnostics-text")
        .w_full()
        .padding(14.0)
        .radius(radius::MD)
        .fill(p.surface_raised)
        .border(1.0, p.border)
        .gap(2.0);
    for line in text_block.lines() {
        block = block.child(
            text(line)
                .font(
                    TextStyle::new(font_size::LABEL, weight::REGULAR)
                        .lh(19.0)
                        .mono(),
                )
                .color(p.text_muted),
        );
    }

    widgets::shadow_card(p)
        .key("settings-diagnostics")
        .w_full()
        .padding(18.0)
        .gap(12.0)
        .child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .gap(12.0)
                .child(card_title(p, "Diagnostics"))
                .child(
                    widgets::secondary_button(
                        "Copy diagnostics",
                        Some(&icons::COPY),
                        k,
                        *p,
                        |s: &mut AppState, tx| s.copy_diagnostics(tx),
                    )
                    .key("settings-copy-diagnostics"),
                ),
        )
        .child(
            text("Read-only versions, paths and counts — no tokens, keys or personal files.")
                .font(caption_style())
                .color(p.text_muted)
                .wrap(),
        )
        .child(block)
}

fn about_card(p: &Palette) -> El {
    let row_item = |label: &str, value: El| {
        row()
            .w_full()
            .items_center()
            .justify_between()
            .gap(16.0)
            .py(7.0)
            .child(text(label).font(label_style()).color(p.text_muted))
            .child(value)
    };
    widgets::shadow_card(p)
        .key("settings-about")
        .w_full()
        .padding(18.0)
        .gap(10.0)
        .child(card_title(p, "About Framekit"))
        .child(
            col()
                .w_full()
                .child(row_item(
                    "Version",
                    text(format!("Framekit {}", framekit_core::APP_VERSION))
                        .font(label_style())
                        .color(p.text),
                ))
                .child(widgets::divider(p))
                .child(row_item(
                    "Rune revision",
                    text(framekit_core::RUNE_REV)
                        .font(
                            TextStyle::new(font_size::CAPTION, weight::MEDIUM)
                                .lh(16.0)
                                .mono(),
                        )
                        .color(p.text_muted),
                ))
                .child(widgets::divider(p))
                .child(row_item(
                    "License",
                    text("MIT · Outfit & IBM Plex Mono under the SIL OFL")
                        .font(caption_style())
                        .color(p.text_muted),
                ))
                .child(widgets::divider(p))
                .child(
                    row()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .gap(12.0)
                        .py(7.0)
                        .child(
                            col()
                                .gap(1.0)
                                .child(
                                    text("Auto-preview after agent edits")
                                        .font(label_style())
                                        .color(p.text_muted),
                                )
                                .child(
                                    text(
                                        "Configured in settings now; rendering arrives in Phase 2.",
                                    )
                                    .font(caption_style())
                                    .color(p.text_faint),
                                ),
                        )
                        .child(widgets::phase_badge(p, "Phase 2")),
                ),
        )
}
