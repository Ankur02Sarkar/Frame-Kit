//! Settings: appearance, projects directory, onboarding, diagnostics and about.

use framekit_core::components::{
    CHROMIUM_COMPONENT, ComponentStatus, FFMPEG_COMPONENT, format_bytes,
};
use framekit_core::diagnostics::diagnostics_text;
use framekit_core::settings::ThemePreference;
use framekit_core::tokens::{font_size, radius, weight};
use rune::{Cx, El, FileDialogOptions, TextStyle, col, el, row, text};
use rune_kit::{Kit, TextInput};

use crate::icons;
use crate::state::AppState;
use crate::theme::Palette;
use crate::views::agents;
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
        .child(agents::settings_section(state, p, k))
        .child(voice_card(state, p, k))
        .child(components_card(state, p, k))
        .child(onboarding_card(p, k))
        .child(diagnostics_card(state, p, k))
        .child(about_card(state, p, k));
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

fn voice_card(state: &AppState, p: &Palette, k: &Kit) -> El {
    let (status, color) = if state.tts_ready() {
        ("Installed", p.success)
    } else if state.tts.status_reason().is_some() {
        ("Repair needed", p.warning)
    } else {
        ("Not installed", p.text_muted)
    };
    let default_voice = state
        .tts
        .catalog
        .describe(&state.settings.default_voice)
        .unwrap_or_else(|| state.settings.default_voice.clone());
    let detail = if state.tts_ready() {
        format!(
            "Kokoro local TTS · {} English voices · default voice {default_voice}",
            state.tts.available_voices.len().max(28)
        )
    } else {
        "Install Kokoro-82M in Voices to generate local voiceovers and give your agent framekit tts."
            .to_string()
    };
    widgets::shadow_card(p)
        .key("settings-voice")
        .w_full()
        .padding(18.0)
        .gap(10.0)
        .child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .gap(12.0)
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(3.0)
                        .child(card_title(p, "Voice"))
                        .child(
                            text(detail)
                                .font(caption_style())
                                .color(p.text_muted)
                                .wrap(),
                        ),
                )
                .child(
                    row()
                        .items_center()
                        .gap(8.0)
                        .child(widgets::pill(p, color.alpha(0.14), color, status))
                        .child(
                            widgets::secondary_button(
                                "Manage voices",
                                Some(&icons::MIC),
                                k,
                                *p,
                                |s: &mut AppState, _| {
                                    s.navigate(framekit_core::settings::Screen::Voices)
                                },
                            )
                            .key("settings-manage-voices"),
                        ),
                ),
        )
}

fn components_card(state: &AppState, p: &Palette, k: &Kit) -> El {
    let overall = if state.engine_ready() {
        ("Video engine ready", p.success)
    } else if state.component_install.is_some() {
        ("Installing…", p.accent)
    } else {
        ("Not set up", p.warning)
    };
    let mut card = widgets::shadow_card(p)
        .key("settings-components")
        .w_full()
        .padding(18.0)
        .gap(12.0)
        .child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .gap(12.0)
                .child(
                    col()
                        .gap(3.0)
                        .child(card_title(p, "Video engine"))
                        .child(
                            text("Chrome headless shell and FFmpeg render draft previews and exports. They are stored under Framekit's app-data folder and verified by checksum.")
                                .font(caption_style())
                                .color(p.text_muted)
                                .wrap(),
                        ),
                )
                .child(widgets::pill(p, overall.1.alpha(0.14), overall.1, overall.0)),
        );
    for component in [CHROMIUM_COMPONENT, FFMPEG_COMPONENT] {
        let def = state.components.component_def(component).ok();
        let name = def
            .map(|def| def.name.clone())
            .unwrap_or_else(|| component.to_string());
        let version = def.map(|def| def.version.clone()).unwrap_or_default();
        let license = def.map(|def| def.license.clone()).unwrap_or_default();
        let status = state.component_status_for(component);
        let (status_label, status_color) = match status {
            ComponentStatus::Installed(_) => ("Installed", p.success),
            ComponentStatus::RepairNeeded { .. } => ("Repair needed", p.warning),
            ComponentStatus::Missing => ("Not installed", p.text_muted),
        };
        let size_label = match status {
            ComponentStatus::Installed(installed) => format_bytes(installed.total_bytes),
            _ => format!(
                "{} download",
                format_bytes(
                    def.map(|def| def.download_bytes(state.components.target()))
                        .unwrap_or(0)
                )
            ),
        };
        let mut item = row()
            .key(format!("settings-component-{component}"))
            .w_full()
            .items_center()
            .gap(12.0)
            .padding(12.0)
            .radius(radius::MD)
            .fill(p.surface_raised)
            .border(1.0, p.border)
            .child(
                el().size(34.0, 34.0)
                    .shrink()
                    .radius(radius::SM)
                    .fill(p.surface_overlay)
                    .center()
                    .child(icons::render(
                        if component == CHROMIUM_COMPONENT {
                            &icons::FILM
                        } else {
                            &icons::PLAY
                        },
                        15.0,
                        status_color,
                    )),
            )
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(2.0)
                    .child(
                        row()
                            .items_center()
                            .gap(7.0)
                            .child(
                                text(&name)
                                    .font(style(font_size::BODY, weight::SEMIBOLD, 19.0))
                                    .color(p.text),
                            )
                            .child(text(&version).font(caption_style()).color(p.text_faint)),
                    )
                    .child(
                        text(format!("{status_label} · {size_label} · {license}"))
                            .font(caption_style())
                            .color(status_color)
                            .wrap(),
                    ),
            );
        if let Some(install) = &state.component_install
            && install.component == component
        {
            let pct = install
                .progress
                .as_ref()
                .map(|progress| progress.percent)
                .unwrap_or(0.0);
            item = item.child(
                text(format!("{:.0}%", pct.clamp(0.0, 100.0)))
                    .font(caption_style())
                    .color(p.accent),
            );
            item = item.child(
                widgets::secondary_button("Cancel", None, k, *p, |s: &mut AppState, _| {
                    s.cancel_component_install()
                })
                .key(format!("settings-{component}-cancel")),
            );
        } else if state.component_install.is_none() {
            if !status.is_installed() {
                let id = component.to_string();
                let label = if matches!(status, ComponentStatus::RepairNeeded { .. }) {
                    "Repair"
                } else {
                    "Install"
                };
                item = item.child(
                    widgets::secondary_button(
                        label,
                        Some(&icons::DOWNLOAD),
                        k,
                        *p,
                        move |s: &mut AppState, _| s.install_component(&id),
                    )
                    .key(format!("settings-{component}-install")),
                );
            } else {
                let verify_id = component.to_string();
                let repair_id = component.to_string();
                let remove_id = component.to_string();
                item = item
                    .child(
                        widgets::ghost_button("Verify", None, k, *p, move |s: &mut AppState, _| {
                            s.verify_component(&verify_id)
                        })
                        .key(format!("settings-{component}-verify")),
                    )
                    .child(
                        widgets::ghost_button("Repair", None, k, *p, move |s: &mut AppState, _| {
                            s.install_component(&repair_id)
                        })
                        .key(format!("settings-{component}-repair")),
                    )
                    .child(
                        widgets::danger_button(
                            "Remove",
                            None,
                            k,
                            *p,
                            move |s: &mut AppState, _| s.remove_component(&remove_id),
                        )
                        .key(format!("settings-{component}-remove")),
                    );
            }
        }
        card = card.child(item);
    }
    if let Some(install) = &state.component_install
        && let Some(progress) = &install.progress
    {
        card = card.child(
            col()
                .w_full()
                .gap(4.0)
                .child(
                    text(format!(
                        "{} · {} of {}",
                        match progress.phase {
                            framekit_core::components::InstallPhase::Downloading => "Downloading",
                            framekit_core::components::InstallPhase::Verifying => "Verifying",
                            framekit_core::components::InstallPhase::Extracting => "Extracting",
                            framekit_core::components::InstallPhase::Finalizing => "Finishing",
                        },
                        format_bytes(progress.downloaded_bytes),
                        format_bytes(progress.total_bytes)
                    ))
                    .font(caption_style())
                    .color(p.text_muted),
                )
                .child(
                    el().w_full().h(5.0).radius(2.5).fill(p.border).child(
                        el().w((progress.percent.clamp(0.0, 100.0) / 100.0) * 680.0)
                            .h(5.0)
                            .radius(2.5)
                            .fill(p.accent),
                    ),
                ),
        );
    }
    if !state.engine_ready() && state.component_install.is_none() {
        card = card.child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .gap(12.0)
                .child(
                    text("Install both components in one step.")
                        .font(caption_style())
                        .color(p.text_faint),
                )
                .child(
                    widgets::ember_button(
                        "Set up video engine",
                        Some(&icons::DOWNLOAD),
                        k,
                        *p,
                        |s: &mut AppState, _| s.start_engine_setup(),
                    )
                    .key("settings-engine-setup"),
                ),
        );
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

fn about_card(state: &AppState, p: &Palette, k: &Kit) -> El {
    let _ = k;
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
    let auto_label = if state.settings.auto_preview {
        "On"
    } else {
        "Off"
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
                                    text("Auto-preview after edits")
                                        .font(label_style())
                                        .color(p.text_muted),
                                )
                                .child(
                                    text(format!(
                                        "Render a draft preview after changes, debounced {} ms.",
                                        state.settings.preview_debounce_ms
                                    ))
                                    .font(caption_style())
                                    .color(p.text_faint),
                                ),
                        )
                        .child(
                            widgets::selected_button(
                                auto_label,
                                state.settings.auto_preview,
                                *p,
                                |s: &mut AppState, _| s.toggle_auto_preview(),
                            )
                            .key("settings-auto-preview"),
                        ),
                )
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
                                    text("Live scrub preview")
                                        .font(label_style())
                                        .color(p.text_muted),
                                )
                                .child(
                                    text("Scrub and play headless Chrome frames (muted audio); falls back to the rendered draft.")
                                        .font(caption_style())
                                        .color(p.text_faint)
                                        .wrap(),
                                ),
                        )
                        .child(
                            widgets::selected_button(
                                if state.settings.live_preview { "On" } else { "Off" },
                                state.settings.live_preview,
                                *p,
                                |s: &mut AppState, _| s.toggle_live_preview(),
                            )
                            .key("settings-live-preview"),
                        ),
                ),
        )
}
