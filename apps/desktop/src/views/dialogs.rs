//! New project, rename and destructive confirmation dialogs.

use framekit_core::project::{Aspect, SUPPORTED_FPS, validate_duration};
use framekit_core::tokens::{radius, weight};
use rune::{El, Key, col, row, text};
use rune_kit::{Dialog, Kit, TextInput};

use crate::icons;
use crate::state::{ActiveDialog, AppState};
use crate::theme::Palette;
use crate::views::widgets::{self, body_style, caption_style, label_style, style};

pub fn build(state: &AppState, k: &Kit, p: &Palette, layer: &mut Vec<El>) {
    match &state.dialog {
        ActiveDialog::None => {}
        ActiveDialog::NewProject => new_project_dialog(state, k, p, layer),
        ActiveDialog::RenameProject(_) => rename_dialog(state, k, p, layer),
        ActiveDialog::ConfirmDeleteProject(id) => delete_project_dialog(state, id, k, p, layer),
        ActiveDialog::ConfirmDeleteBroken(dir) => delete_broken_dialog(state, dir, k, p, layer),
        ActiveDialog::ConfirmCloseTab(id) => close_tab_dialog(state, id, k, p, layer),
        ActiveDialog::AddReference => add_reference_dialog(state, k, p, layer),
        ActiveDialog::UseTemplate(_) => {
            crate::views::templates::build_use_dialog(state, k, p, layer)
        }
        ActiveDialog::ConfirmRemoveKokoro => confirm_remove_kokoro_dialog(state, k, p, layer),
        ActiveDialog::Voiceover => crate::views::voices::build_voiceover_dialog(state, k, p, layer),
        ActiveDialog::MusicLibrary => crate::views::music::build_dialog(state, k, p, layer),
        ActiveDialog::ConfirmRemoveAudio(file) => {
            crate::views::music::confirm_remove_dialog(state, file, k, p, layer)
        }
        ActiveDialog::ConfirmDeleteClip(clip_id) => delete_clip_dialog(state, clip_id, k, p, layer),
        ActiveDialog::Licenses => licenses_dialog(state, k, p, layer),
        ActiveDialog::Diagnostics => diagnostics_dialog(state, k, p, layer),
    }
}

fn add_reference_dialog(state: &AppState, k: &Kit, p: &Palette, layer: &mut Vec<El>) {
    let invalid = state.agent_ui.reference_error.is_some();
    let input = TextInput::new(&state.agent_ui.reference_url)
        .label("Reference link")
        .placeholder("https://example.com/reference")
        .width(None)
        .large()
        .invalid(invalid)
        .on_edit(|s: &mut AppState| &mut s.agent_ui.reference_url)
        .on_change(|s: &mut AppState, _tx| {
            s.agent_ui.reference_error = None;
        })
        .on_submit(|s: &mut AppState, _tx| s.agent_submit_add_reference())
        .build(k);
    let mut body = col()
        .key("add-reference-body")
        .w_full()
        .gap(10.0)
        .child(
            text("Paste an http(s) link. The agent receives the URL as reference material and can review it when helpful.")
                .font(caption_style())
                .color(p.text_muted)
                .wrap(),
        )
        .child(col().key("add-reference-url").w_full().child(input));
    if let Some(error) = &state.agent_ui.reference_error {
        body = body.child(widgets::field_error(error, p).key("add-reference-error"));
    }
    let footer = row()
        .w_full()
        .justify_end()
        .gap(8.0)
        .child(
            widgets::secondary_button("Cancel", None, k, *p, |s: &mut AppState, _| {
                s.agent_ui.reference_error = None;
                s.dialog = ActiveDialog::None;
            })
            .key("add-reference-cancel"),
        )
        .child(
            widgets::ember_button("Add link", None, k, *p, |s: &mut AppState, _| {
                s.agent_submit_add_reference()
            })
            .key("add-reference-submit"),
        );
    Dialog::new("add-reference-dialog", "Add link reference")
        .description("Links are attached to the next message, not downloaded.")
        .open(true)
        .fit()
        .width(500.0)
        .body_padded(true)
        .footer(footer)
        .on_close(|s: &mut AppState| {
            s.agent_ui.reference_error = None;
            s.dialog = ActiveDialog::None;
        })
        .on_key(|s: &mut AppState, ev: &rune::KeyEvent, _tx| match ev.key {
            Key::Escape => {
                s.agent_ui.reference_error = None;
                s.dialog = ActiveDialog::None;
                true
            }
            Key::Enter => {
                s.agent_submit_add_reference();
                true
            }
            _ => false,
        })
        .child(body)
        .build(k, layer);
}

fn field_label(p: &Palette, label: &str) -> El {
    text(label).font(label_style()).color(p.text)
}

fn new_project_dialog(state: &AppState, k: &Kit, p: &Palette, layer: &mut Vec<El>) {
    let form = &state.new_project;
    let invalid_name = form.error.is_some();

    let name_input = TextInput::new(&form.name)
        .label("Video name")
        .placeholder("Untitled video")
        .width(None)
        .large()
        .invalid(invalid_name)
        .on_edit(|s: &mut AppState| &mut s.new_project.name)
        .on_change(|s: &mut AppState, _tx| {
            s.new_project.error = None;
        })
        .build(k);

    let mut aspects = row().items_center().gap(6.0);
    for aspect in Aspect::ALL {
        let selected = form.aspect == aspect;
        aspects = aspects.child(
            widgets::selected_button(aspect.id(), selected, *p, move |s: &mut AppState, _| {
                s.new_project.aspect = aspect;
                s.new_project.error = None;
            })
            .key(format!("new-aspect-{}", aspect.id())),
        );
    }

    let mut rates = row().items_center().gap(6.0);
    for fps in SUPPORTED_FPS {
        let selected = form.fps == fps;
        rates = rates.child(
            widgets::selected_button(
                &format!("{fps} fps"),
                selected,
                *p,
                move |s: &mut AppState, _| {
                    s.new_project.fps = fps;
                    s.new_project.error = None;
                },
            )
            .key(format!("new-fps-{fps}")),
        );
    }

    let duration_input = TextInput::new(&form.duration)
        .label("Duration in seconds")
        .placeholder("10")
        .width(Some(150.0))
        .large()
        .invalid(form.error.is_some())
        .on_edit(|s: &mut AppState| &mut s.new_project.duration)
        .on_change(|s: &mut AppState, _tx| {
            s.new_project.error = None;
        })
        .build(k);

    let mut presets = row().items_center().gap(5.0);
    for seconds in [5_u32, 10, 15, 30, 60] {
        let value = form.duration.text.trim().parse::<f64>().ok();
        let selected = value.is_some_and(|v| (v - seconds as f64).abs() < 0.01);
        presets = presets.child(
            widgets::selected_button(
                &format!("{seconds}s"),
                selected,
                *p,
                move |s: &mut AppState, _| {
                    s.new_project.duration = rune::TextEdit::new(seconds.to_string());
                    s.new_project.error = None;
                },
            )
            .key(format!("new-duration-{seconds}")),
        );
    }

    let parsed_duration = form.duration.text.trim().parse::<f64>().ok();
    let duration = parsed_duration
        .and_then(|value| validate_duration(value).ok())
        .unwrap_or(0.0);
    let (width, height) = form.aspect.resolution();
    let frames = (duration * form.fps as f64).round().max(0.0) as u64;
    let summary_text = if duration > 0.0 {
        format!(
            "{width} × {height} · {} · {} frames · {} fps",
            form.aspect.label(),
            frames,
            form.fps
        )
    } else {
        format!(
            "{width} × {height} · {} · enter a duration",
            form.aspect.label()
        )
    };
    let summary = row()
        .key("new-project-summary")
        .w_full()
        .items_center()
        .gap(9.0)
        .padding(11.0)
        .radius(radius::MD)
        .fill(p.surface_raised)
        .border(1.0, p.border)
        .child(icons::render(&icons::FILM, 16.0, p.accent))
        .child(
            text(summary_text)
                .font(style(
                    framekit_core::tokens::font_size::LABEL,
                    weight::MEDIUM,
                    17.0,
                ))
                .color(p.text)
                .wrap(),
        );

    let aspect_caption = format!("{} · {width} × {height}", form.aspect.label());

    let mut body = col()
        .key("new-project-body")
        .w_full()
        .gap(14.0)
        .child(
            col()
                .w_full()
                .gap(6.0)
                .child(field_label(p, "Name"))
                .child(name_input),
        )
        .child(
            col()
                .w_full()
                .gap(6.0)
                .child(
                    row()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .child(field_label(p, "Aspect ratio"))
                        .child(
                            text(aspect_caption)
                                .font(caption_style())
                                .color(p.text_muted),
                        ),
                )
                .child(aspects),
        )
        .child(
            col()
                .w_full()
                .gap(6.0)
                .child(field_label(p, "Frame rate"))
                .child(rates),
        )
        .child(
            col()
                .w_full()
                .gap(6.0)
                .child(field_label(p, "Duration"))
                .child(
                    row()
                        .w_full()
                        .items_center()
                        .gap(8.0)
                        .child(duration_input)
                        .child(presets),
                )
                .child(
                    text("Anywhere from 1 to 600 seconds.")
                        .font(caption_style())
                        .color(p.text_muted),
                ),
        )
        .child(summary);
    if let Some(error) = &form.error {
        body = body.child(widgets::field_error(error, p).key("new-project-error"));
    }

    let footer = row()
        .w_full()
        .px(18.0)
        .py(12.0)
        .items_center()
        .justify_end()
        .gap(8.0)
        .child(
            widgets::ghost_button("Cancel", None, k, *p, |s: &mut AppState, _| {
                s.close_dialog()
            })
            .key("new-project-cancel"),
        )
        .child(
            widgets::ember_button(
                "Create video",
                Some(&icons::PLUS),
                k,
                *p,
                |s: &mut AppState, _| s.submit_new_project(),
            )
            .key("new-project-create"),
        );

    Dialog::new("new-project-dialog", "New video")
        .description("A blank Framekit project with a design brief and agent instructions.")
        .open(true)
        .fit()
        .width(520.0)
        .body_padded(true)
        .footer(footer)
        .on_close(|s: &mut AppState| s.close_dialog())
        .on_key(|s: &mut AppState, ev, _tx| {
            if matches!(ev.key, Key::Enter) {
                s.submit_new_project();
                true
            } else {
                false
            }
        })
        .child(body)
        .build(k, layer);
}

fn rename_dialog(state: &AppState, k: &Kit, p: &Palette, layer: &mut Vec<El>) {
    let invalid = state.rename.error.is_some();
    let input = TextInput::new(&state.rename.name)
        .label("Project name")
        .placeholder("Untitled video")
        .width(None)
        .large()
        .invalid(invalid)
        .on_edit(|s: &mut AppState| &mut s.rename.name)
        .on_change(|s: &mut AppState, _tx| {
            s.rename.error = None;
        })
        .build(k);

    let mut body = col()
        .key("rename-body")
        .w_full()
        .gap(10.0)
        .child(input)
        .child(
            text("The display name can contain spaces, emoji and slashes. It never changes where the project is stored.")
                .font(caption_style())
                .color(p.text_muted)
                .wrap(),
        );
    if let Some(error) = &state.rename.error {
        body = body.child(widgets::field_error(error, p).key("rename-error"));
    }

    let footer = row()
        .w_full()
        .px(18.0)
        .py(12.0)
        .items_center()
        .justify_end()
        .gap(8.0)
        .child(
            widgets::ghost_button("Cancel", None, k, *p, |s: &mut AppState, _| {
                s.close_dialog()
            })
            .key("rename-cancel"),
        )
        .child(
            widgets::ember_button(
                "Save name",
                Some(&icons::CHECK),
                k,
                *p,
                |s: &mut AppState, _| s.submit_rename(),
            )
            .key("rename-save"),
        );

    Dialog::new("rename-dialog", "Rename project")
        .open(true)
        .fit()
        .width(440.0)
        .body_padded(true)
        .footer(footer)
        .on_close(|s: &mut AppState| s.close_dialog())
        .on_key(|s: &mut AppState, ev, _tx| {
            if matches!(ev.key, Key::Enter) {
                s.submit_rename();
                true
            } else {
                false
            }
        })
        .child(body)
        .build(k, layer);
}

fn close_tab_dialog(state: &AppState, id: &str, k: &Kit, p: &Palette, layer: &mut Vec<El>) {
    let name = state
        .tabs
        .iter()
        .find(|tab| tab.id == id)
        .map(|tab| tab.name.clone())
        .unwrap_or_else(|| "this tab".into());
    let body = col()
        .key("confirm-close-tab-body")
        .w_full()
        .gap(12.0)
        .child(
            text(name)
                .font(style(15.0, weight::SEMIBOLD, 20.0))
                .color(p.text),
        )
        .child(
            text("Closing this tab stops the work running in it and closes its project view. Other tabs keep working.")
                .font(caption_style())
                .color(p.text_muted)
                .wrap(),
        );
    let footer = row()
        .w_full()
        .px(18.0)
        .py(12.0)
        .items_center()
        .justify_end()
        .gap(8.0)
        .child(
            widgets::ghost_button("Cancel", None, k, *p, |s: &mut AppState, _| {
                s.close_dialog()
            })
            .key("confirm-close-tab-cancel"),
        )
        .child(
            widgets::ember_button("Close tab", None, k, *p, |s: &mut AppState, _| {
                s.confirm_dialog()
            })
            .key("confirm-close-tab-confirm"),
        );
    Dialog::alert("confirm-close-tab-dialog", "Close tab?")
        .description("Work is still running in this tab.")
        .open(true)
        .fit()
        .width(450.0)
        .body_padded(true)
        .footer(footer)
        .on_close(|s: &mut AppState| s.close_dialog())
        .child(body)
        .build(k, layer);
}

fn delete_project_dialog(state: &AppState, id: &str, k: &Kit, p: &Palette, layer: &mut Vec<El>) {
    let name = state
        .find_project(id)
        .map(|project| project.meta.name.clone())
        .unwrap_or_else(|| "this project".into());
    let body = col()
        .key("confirm-delete-body")
        .w_full()
        .gap(12.0)
        .child(
            row()
                .w_full()
                .items_center()
                .gap(10.0)
                .padding(12.0)
                .radius(radius::MD)
                .fill(p.surface_raised)
                .border(1.0, p.border)
                .child(icons::render(&icons::FILM, 16.0, p.accent))
                .child(
                    text(name)
                        .font(style(15.0, weight::SEMIBOLD, 20.0))
                        .color(p.text),
                ),
        )
        .child(
            text("The project moves to Framekit's trash, so nothing is lost if you change your mind.")
                .font(caption_style())
                .color(p.text_muted)
                .wrap(),
        );

    let footer = row()
        .w_full()
        .px(18.0)
        .py(12.0)
        .items_center()
        .justify_end()
        .gap(8.0)
        .child(
            widgets::ghost_button("Cancel", None, k, *p, |s: &mut AppState, _| {
                s.close_dialog()
            })
            .key("confirm-delete-cancel"),
        )
        .child(
            widgets::danger_button(
                "Move to trash",
                Some(&icons::TRASH),
                k,
                *p,
                |s: &mut AppState, _| s.confirm_dialog(),
            )
            .key("confirm-delete-confirm"),
        );

    Dialog::alert("confirm-delete-dialog", "Delete project?")
        .description("This moves the project to Framekit's trash.")
        .open(true)
        .fit()
        .width(450.0)
        .body_padded(true)
        .footer(footer)
        .on_close(|s: &mut AppState| s.close_dialog())
        .child(body)
        .build(k, layer);
}

fn delete_broken_dialog(
    state: &AppState,
    dir: &std::path::Path,
    k: &Kit,
    p: &Palette,
    layer: &mut Vec<El>,
) {
    let broken = state.broken.iter().find(|item| item.dir == dir);
    let reason = broken
        .map(|item| item.reason.clone())
        .unwrap_or_else(|| "the project metadata is missing or invalid".into());
    let body = col()
        .key("confirm-broken-body")
        .w_full()
        .gap(10.0)
        .child(
            text("Unreadable video")
                .font(style(15.0, weight::SEMIBOLD, 20.0))
                .color(p.text),
        )
        .child(text(reason).font(caption_style()).color(p.danger).wrap())
        .child(
            text("It will be moved to Framekit's trash so nothing is lost.")
                .font(caption_style())
                .color(p.text_muted)
                .wrap(),
        );
    let footer = row()
        .w_full()
        .px(18.0)
        .py(12.0)
        .items_center()
        .justify_end()
        .gap(8.0)
        .child(
            widgets::ghost_button("Cancel", None, k, *p, |s: &mut AppState, _| {
                s.close_dialog()
            })
            .key("confirm-broken-cancel"),
        )
        .child(
            widgets::danger_button(
                "Move to trash",
                Some(&icons::TRASH),
                k,
                *p,
                |s: &mut AppState, _| s.confirm_dialog(),
            )
            .key("confirm-broken-confirm"),
        );
    Dialog::alert("confirm-broken-dialog", "Remove broken project?")
        .open(true)
        .fit()
        .width(450.0)
        .body_padded(true)
        .footer(footer)
        .on_close(|s: &mut AppState| s.close_dialog())
        .child(body)
        .build(k, layer);
}

fn confirm_remove_kokoro_dialog(state: &AppState, k: &Kit, p: &Palette, layer: &mut Vec<El>) {
    let body = col()
        .w_full()
        .gap(8.0)
        .child(
            text("Kokoro model and voice files are removed from this device. Voiceovers already saved in projects stay untouched; generating new ones needs a reinstall.")
                .font(body_style())
                .color(p.text_muted)
                .wrap(),
        );
    let footer = row()
        .w_full()
        .px(18.0)
        .py(12.0)
        .items_center()
        .justify_end()
        .gap(8.0)
        .child(
            widgets::ghost_button("Cancel", None, k, *p, |s: &mut AppState, _| {
                s.close_dialog()
            })
            .key("remove-kokoro-cancel"),
        )
        .child(
            widgets::danger_button(
                "Remove Kokoro",
                Some(&icons::TRASH),
                k,
                *p,
                |s: &mut AppState, _| s.confirm_remove_kokoro(),
            )
            .key("remove-kokoro-confirm"),
        );
    Dialog::new("remove-kokoro-dialog", "Remove Kokoro local TTS?")
        .open(true)
        .width(460.0)
        .fit()
        .body_padded(true)
        .footer(footer)
        .on_close(|s: &mut AppState| s.close_dialog())
        .on_key(|s: &mut AppState, ev: &rune::KeyEvent, _tx| match ev.key {
            Key::Escape => {
                s.close_dialog();
                true
            }
            _ => false,
        })
        .child(body)
        .build(k, layer);
    let _ = state;
}

fn delete_clip_dialog(state: &AppState, clip_id: &str, k: &Kit, p: &Palette, layer: &mut Vec<El>) {
    let clip = state
        .workspace
        .as_ref()
        .and_then(|ws| ws.timeline.as_ref())
        .and_then(|doc| doc.find_clip(clip_id));
    let label = clip
        .map(|clip| format!("{} ({})", clip.label, clip.id))
        .unwrap_or_else(|| clip_id.to_string());
    let body = col()
        .key("confirm-delete-clip-body")
        .w_full()
        .gap(8.0)
        .child(
            text(label)
                .font(style(15.0, weight::SEMIBOLD, 20.0))
                .color(p.text),
        )
        .child(
            text("The clip element is removed from index.html and the timeline. Its media file stays in the project; Undo can bring the clip back.")
                .font(body_style())
                .color(p.text_muted)
                .wrap(),
        );
    let footer = row()
        .w_full()
        .px(18.0)
        .py(12.0)
        .items_center()
        .justify_end()
        .gap(8.0)
        .child(
            widgets::ghost_button("Cancel", None, k, *p, |s: &mut AppState, _| {
                s.close_dialog()
            })
            .key("confirm-delete-clip-cancel"),
        )
        .child(
            widgets::danger_button(
                "Delete clip",
                Some(&icons::TRASH),
                k,
                *p,
                |s: &mut AppState, _| s.confirm_dialog(),
            )
            .key("confirm-delete-clip-confirm"),
        );
    Dialog::alert("confirm-delete-clip-dialog", "Delete timeline clip?")
        .description("Removes the clip from index.html; media files stay.")
        .open(true)
        .fit()
        .width(450.0)
        .body_padded(true)
        .footer(footer)
        .on_close(|s: &mut AppState| s.close_dialog())
        .child(body)
        .build(k, layer);
}

fn licenses_dialog(state: &AppState, k: &Kit, p: &Palette, layer: &mut Vec<El>) {
    use rune::ScrollSpec;
    let mut body = col()
        .key("licenses-body")
        .w_full()
        .max_h(430.0)
        .gap(8.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        });
    if let Some(notices) = &state.licenses {
        for section in &notices.sections {
            body = body.child(
                text(&section.title)
                    .key(format!("licenses-section-{}", section.title))
                    .font(style(14.0, weight::SEMIBOLD, 19.0))
                    .color(p.text),
            );
            for entry in &section.entries {
                let version = if entry.version.is_empty() {
                    String::new()
                } else {
                    format!(" {}", entry.version)
                };
                body = body.child(
                    text(format!(
                        "{} {}{} — {} — {}",
                        entry.name, version, "", entry.license, entry.source
                    ))
                    .font(caption_style())
                    .color(p.text_muted)
                    .wrap(),
                );
            }
            body = body.child(widgets::divider(p));
        }
    } else {
        body = body.child(
            text(
                state
                    .licenses_error
                    .clone()
                    .unwrap_or_else(|| "License notices are not bundled in this build.".into()),
            )
            .key("licenses-empty")
            .font(caption_style())
            .color(p.warning)
            .wrap(),
        );
    }
    let footer = row().w_full().justify_end().gap(8.0).child(
        widgets::secondary_button("Close", None, k, *p, |s: &mut AppState, _| {
            s.dialog = ActiveDialog::None;
        })
        .key("licenses-close"),
    );
    Dialog::new("licenses-dialog", "Third-party licenses")
        .description(
            "Generated from packaging/licenses.json, the runtime manifest and Cargo metadata.",
        )
        .open(true)
        .fit()
        .width(680.0)
        .body_padded(true)
        .footer(footer)
        .on_close(|s: &mut AppState| s.dialog = ActiveDialog::None)
        .on_key(|s: &mut AppState, ev: &rune::KeyEvent, _tx| {
            if matches!(ev.key, Key::Escape) {
                s.dialog = ActiveDialog::None;
                true
            } else {
                false
            }
        })
        .child(body)
        .build(k, layer);
}

fn diagnostics_dialog(state: &AppState, k: &Kit, p: &Palette, layer: &mut Vec<El>) {
    use rune::{ScrollSpec, TextStyle};
    let report = state
        .cached_diagnostics_report()
        .unwrap_or("Collecting diagnostics…");
    let mut body = col()
        .key("diagnostics-report-body")
        .w_full()
        .max_h(470.0)
        .padding(12.0)
        .gap(2.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        });
    for line in report.lines() {
        body = body.child(
            text(line)
                .font(
                    TextStyle::new(framekit_core::tokens::font_size::LABEL, weight::REGULAR)
                        .lh(19.0)
                        .mono(),
                )
                .color(p.text_muted)
                .wrap(),
        );
    }
    let footer = row()
        .w_full()
        .items_center()
        .justify_between()
        .gap(8.0)
        .child(
            text("Redacted before copying or saving — no tokens or emails.")
                .font(caption_style())
                .color(p.text_faint),
        )
        .child(
            row()
                .items_center()
                .gap(6.0)
                .child(
                    widgets::ghost_button(
                        "Save…",
                        Some(&icons::COPY),
                        k,
                        *p,
                        |s: &mut AppState, tx| s.save_diagnostics(tx),
                    )
                    .key("diagnostics-dialog-save"),
                )
                .child(
                    widgets::secondary_button(
                        "Copy diagnostics",
                        Some(&icons::COPY),
                        k,
                        *p,
                        |s: &mut AppState, tx| s.copy_diagnostics(tx),
                    )
                    .key("diagnostics-dialog-copy"),
                )
                .child(
                    widgets::secondary_button("Close", None, k, *p, |s: &mut AppState, _| {
                        s.dialog = ActiveDialog::None;
                    })
                    .key("diagnostics-dialog-close"),
                ),
        );
    Dialog::new("diagnostics-dialog", "Diagnostics report")
        .description("Framekit, runtime, components, harnesses and a redacted recent log tail.")
        .open(true)
        .fit()
        .width(760.0)
        .body_padded(true)
        .footer(footer)
        .on_close(|s: &mut AppState| s.dialog = ActiveDialog::None)
        .on_key(|s: &mut AppState, ev: &rune::KeyEvent, _tx| {
            if matches!(ev.key, Key::Escape) {
                s.dialog = ActiveDialog::None;
                true
            } else {
                false
            }
        })
        .child(body)
        .build(k, layer);
}
