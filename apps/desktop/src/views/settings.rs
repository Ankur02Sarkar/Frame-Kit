//! Settings: appearance, projects directory, onboarding, diagnostics and about.

use framekit_core::components::{
    CHROMIUM_COMPONENT, ComponentStatus, FFMPEG_COMPONENT, format_bytes,
};
use framekit_core::settings::{ThemePreference, display_user_path};
use framekit_core::tokens::{font_size, radius, weight};
use rune::{Cx, El, FileDialogOptions, TextStyle, col, el, row, text};
use rune_kit::{Kit, TextInput};

use crate::icons;
use crate::state::{AppState, ToastKind};
use crate::theme::Palette;
use crate::views::agents;
use crate::views::widgets::{self, caption_style, label_style, style};
use crate::views::{page_column, page_heading, scroll_page};

pub fn view(state: &AppState, p: &Palette, k: &Kit, _cx: &mut Cx<AppState>) -> El {
    let mut page = page_column().child(page_heading(
        p,
        "Settings",
        Some("Appearance, project storage and diagnostics for this Mac."),
    ));
    if state.video_engine_needs_repair() {
        page = page.child(repair_alert(p, k));
    }
    let page = page
        .child(appearance_card(state, p, k))
        .child(updates_card(state, p, k))
        .child(export_dir_card(state, p, k))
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

fn repair_alert(p: &Palette, k: &Kit) -> El {
    row()
        .key("settings-repair-alert")
        .w_full()
        .items_center()
        .justify_between()
        .gap(12.0)
        .padding(14.0)
        .radius(radius::LG)
        .fill(p.warning.alpha(0.12))
        .border(1.0, p.warning.alpha(0.38))
        .child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .items_center()
                .gap(10.0)
                .child(icons::render(&icons::WARNING, 16.0, p.warning))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(
                            text("Video engine needs repair")
                                .key("settings-repair-title")
                                .font(style(14.0, weight::SEMIBOLD, 18.0))
                                .color(p.text),
                        )
                        .child(
                            text("An installed Chrome or FFmpeg file failed checksum verification. Repair downloads a fresh verified copy — projects and renders stay untouched.")
                                .font(caption_style())
                                .color(p.text_muted)
                                .wrap(),
                        ),
                ),
        )
        .child(
            widgets::ember_button(
                "Repair video engine",
                Some(&icons::REFRESH),
                k,
                *p,
                |s: &mut AppState, _| s.start_engine_setup(),
            )
            .key("settings-repair-engine"),
        )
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

fn export_dir_card(state: &AppState, p: &Palette, k: &Kit) -> El {
    let mut card = widgets::shadow_card(p)
        .key("settings-export-dir")
        .w_full()
        .padding(18.0)
        .gap(12.0)
        .child(card_title(p, "Export folder"))
        .child(
            text("Finished videos are saved in this folder, separate from project files. Exports never overwrite earlier files.")
                .font(caption_style())
                .color(p.text_muted)
                .wrap(),
        )
        .child(
            row()
                .w_full()
                .padding(10.0)
                .radius(radius::MD)
                .fill(p.surface_raised)
                .border(1.0, p.border)
                .child(
                    text(display_user_path(&state.export_dir))
                        .key("settings-export-dir-path")
                        .font(
                            TextStyle::new(font_size::LABEL, weight::MEDIUM)
                                .lh(18.0)
                                .mono(),
                        )
                        .color(p.text)
                        .wrap(),
                ),
        )
        .child(
            row()
                .w_full()
                .items_center()
                .gap(8.0)
                .child(
                    widgets::secondary_button(
                        "Choose folder…",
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
                            tx.open_folder(options, |s: &mut AppState, result, _tx| {
                                match result {
                                    Ok(Some(path)) => {
                                        s.choose_export_dir(&path);
                                    }
                                    Ok(None) => {}
                                    Err(error) => {
                                        s.export_dir_error = Some(format!(
                                            "Could not open the folder picker: {error}"
                                        ));
                                    }
                                }
                            });
                        },
                    )
                    .key("settings-export-choose-folder"),
                )
                .child(
                    widgets::secondary_button(
                        "Open folder",
                        Some(&icons::FOLDER),
                        k,
                        *p,
                        |s: &mut AppState, tx: &mut rune::Tx| {
                            match s.ensure_export_dir_ready() {
                                Ok(()) => {
                                    let path = s.export_dir.clone();
                                    if let Err(error) =
                                        crate::desktop_integration::reveal_in_file_manager(tx, &path)
                                    {
                                        s.push_toast(
                                            ToastKind::Error,
                                            "Could not open export folder",
                                            Some(error),
                                        );
                                    }
                                }
                                Err(error) => s.push_toast(
                                    ToastKind::Error,
                                    "Export folder unavailable",
                                    Some(error),
                                ),
                            }
                        },
                    )
                    .key("settings-export-open-folder"),
                )
                .child(widgets::ghost_button(
                    "Use default",
                    None,
                    k,
                    *p,
                    |s: &mut AppState, _| {
                        s.use_default_export_dir();
                    },
                )
                .key("settings-export-default-folder")),
        );
    if let Some(error) = &state.export_dir_error {
        card = card.child(widgets::field_error(error, p).key("settings-export-dir-error"));
    }
    card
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
                let repair = matches!(status, ComponentStatus::RepairNeeded { .. });
                let label = if repair { "Repair" } else { "Install" };
                item = item.child(
                    widgets::secondary_button(
                        label,
                        Some(&icons::DOWNLOAD),
                        k,
                        *p,
                        move |s: &mut AppState, _| s.install_component(&id),
                    )
                    .key(format!(
                        "settings-{component}-{}",
                        if repair { "repair" } else { "install" }
                    )),
                );
                if repair {
                    let remove_id = component.to_string();
                    item = item.child(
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
    let report = state.cached_diagnostics_report();
    let text_block = report.unwrap_or("Collecting diagnostics…");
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
                .color(p.text_muted)
                .wrap(),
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
                    row()
                        .items_center()
                        .gap(6.0)
                        .child(
                            widgets::ghost_button(
                                "Open report",
                                Some(&icons::INFO),
                                k,
                                *p,
                                |s: &mut AppState, _| s.open_diagnostics(),
                            )
                            .key("settings-open-diagnostics"),
                        )
                        .child(
                            widgets::ghost_button(
                                "Save…",
                                Some(&icons::COPY),
                                k,
                                *p,
                                |s: &mut AppState, tx| s.save_diagnostics(tx),
                            )
                            .key("settings-save-diagnostics"),
                        )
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
                ),
        )
        .child(
            text("Versions, component/harness states, paths and a redacted recent log tail — no tokens, keys or personal files.")
                .font(caption_style())
                .color(p.text_muted)
                .wrap(),
        )
        .child(block)
}

fn updates_card(state: &AppState, p: &Palette, k: &Kit) -> El {
    let update = &state.update;
    let mut card = widgets::shadow_card(p)
        .key("settings-updates")
        .w_full()
        .padding(18.0)
        .gap(10.0)
        .child(card_title(p, "Updates"))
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
                            text(format!("Framekit {}", framekit_core::APP_VERSION))
                                .font(label_style())
                                .color(p.text),
                        )
                        .child(
                            text("Opt-in check for newer releases at startup. No telemetry or credentials; downloads stay manual.")
                                .font(caption_style())
                                .color(p.text_muted)
                                .wrap(),
                        ),
                )
                .child(
                    row()
                        .items_center()
                        .gap(8.0)
                        .child(
                            widgets::selected_button(
                                if state.settings.check_for_updates { "On" } else { "Off" },
                                state.settings.check_for_updates,
                                *p,
                                |s: &mut AppState, _| s.toggle_check_for_updates(),
                            )
                            .key("settings-check-updates"),
                        )
                        .child(
                            widgets::secondary_button(
                                if update.checking {
                                    "Checking…"
                                } else {
                                    "Check now"
                                },
                                Some(&icons::REFRESH),
                                k,
                                *p,
                                |s: &mut AppState, _| s.check_updates_now(),
                            )
                            .key("settings-update-check"),
                        ),
                ),
        );
    if update.checking {
        card = card.child(
            text("Checking the latest release…")
                .key("settings-update-status")
                .font(caption_style())
                .color(p.text_muted),
        );
    } else if let Some(result) = &update.result {
        if result.available {
            card = card.child(
                row()
                    .key("settings-update-available")
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap(12.0)
                    .padding(11.0)
                    .radius(radius::MD)
                    .fill(p.accent.alpha(0.12))
                    .border(1.0, p.accent.alpha(0.35))
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .gap(2.0)
                            .child(
                                text(format!("Version {} available", result.latest.version))
                                    .key("settings-update-title")
                                    .font(style(font_size::LABEL, weight::SEMIBOLD, 18.0))
                                    .color(p.accent),
                            )
                            .child(
                                text(format!(
                                    "You have {}. Release link: {}",
                                    result.current, result.latest.html_url
                                ))
                                .key("settings-update-link")
                                .font(caption_style())
                                .color(p.text_muted)
                                .wrap(),
                            ),
                    )
                    .child(
                        row()
                            .items_center()
                            .gap(6.0)
                            .child(
                                widgets::ghost_button(
                                    "Copy link",
                                    Some(&icons::COPY),
                                    k,
                                    *p,
                                    |s: &mut AppState, tx| {
                                        if let Some(result) = &s.update.result {
                                            tx.copy(result.latest.html_url.clone());
                                            s.push_toast(
                                                crate::state::ToastKind::Info,
                                                "Release link copied",
                                                None,
                                            );
                                        }
                                    },
                                )
                                .key("settings-update-copy"),
                            )
                            .child(
                                widgets::ember_button(
                                    "Open release page",
                                    Some(&icons::EXPORT),
                                    k,
                                    *p,
                                    |s: &mut AppState, _| {
                                        if let Some(result) = &s.update.result
                                            && let Err(error) =
                                                crate::release_state::open_external_url(
                                                    &result.latest.html_url,
                                                )
                                        {
                                            s.push_toast(
                                                crate::state::ToastKind::Error,
                                                "Could not open release page",
                                                Some(error),
                                            );
                                        }
                                    },
                                )
                                .key("settings-update-open"),
                            ),
                    ),
            );
        } else {
            card = card.child(
                row()
                    .key("settings-update-latest")
                    .w_full()
                    .items_center()
                    .gap(7.0)
                    .child(icons::render(&icons::CHECK, 13.0, p.success))
                    .child(
                        text(format!(
                            "You're on the latest version (v{}).",
                            result.current
                        ))
                        .font(caption_style())
                        .color(p.success),
                    ),
            );
        }
    }
    if let Some(error) = &update.error {
        card = card.child(
            text(format!("Update check failed: {error}"))
                .key("settings-update-error")
                .font(caption_style())
                .color(p.warning)
                .wrap(),
        );
    }
    card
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
                                    text("Scrub and play live frames with muted audio. Live preview runs below the project frame rate; it falls back to the rendered draft when unavailable.")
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
                                .grow(1.0)
                                .min_w(0.0)
                                .gap(1.0)
                                .child(
                                    text("Third-party licenses")
                                        .font(label_style())
                                        .color(p.text_muted),
                                )
                                .child(
                                    text("Bundled components, runtime packages, skills and Rust crates.")
                                        .font(caption_style())
                                        .color(p.text_faint)
                                        .wrap(),
                                ),
                        )
                        .child(
                            widgets::secondary_button(
                                "View notices",
                                Some(&icons::INFO),
                                k,
                                *p,
                                |s: &mut AppState, _| s.open_licenses(),
                            )
                            .key("settings-licenses"),
                        ),
                ),
        )
}
