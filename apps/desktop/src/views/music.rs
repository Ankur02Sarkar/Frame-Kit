//! Music & audio dialog: project music library, bundled CC0 loops, voiceover assets, import,
//! preview playback, add at playhead and remove.

use framekit_core::components::format_bytes;
use framekit_core::tokens::{radius, weight};
use rune::{El, Key, ScrollSpec, Tx, col, el, row, text};
use rune_kit::{Dialog, Kit};

use crate::audio_state::{entry_origin_label, format_audio_duration, format_audio_format};
use crate::icons;
use crate::state::{ActiveDialog, AppState, ToastKind};
use crate::theme::Palette;
use crate::views::widgets::{self, body_style, caption_style, label_style, style};

pub fn build_dialog(state: &AppState, k: &Kit, p: &Palette, layer: &mut Vec<El>) {
    if !matches!(state.dialog, ActiveDialog::MusicLibrary) {
        return;
    }
    let mut body = col().key("music-dialog-body").w_full().gap(12.0);
    if !state.engine_ready() {
        body = body.child(
            row()
                .key("music-engine-needed")
                .w_full()
                .items_start()
                .gap(10.0)
                .padding(12.0)
                .radius(radius::MD)
                .fill(p.warning.alpha(0.10))
                .border(1.0, p.warning.alpha(0.35))
                .child(el().mt(1.0).child(icons::render(&icons::WARNING, 15.0, p.warning)))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(6.0)
                        .child(
                            text("Video engine not installed")
                                .font(label_style())
                                .color(p.text),
                        )
                        .child(
                            text("Install Chrome and FFmpeg in Settings → Components to probe compressed audio, draw waveforms and preview music. WAV files can still be imported and added; preview renders need the engine.")
                                .font(caption_style())
                                .color(p.text_muted)
                                .wrap(),
                        )
                        .child(
                            widgets::secondary_button(
                                "Open Settings",
                                Some(&icons::SETTINGS),
                                k,
                                *p,
                                |s: &mut AppState, _| s.audio_close_and_open_settings(),
                            )
                            .key("music-open-settings"),
                        ),
                ),
        );
    }
    if let Some(error) = &state.audio.import_error {
        body = body.child(
            row()
                .key("music-error")
                .w_full()
                .items_start()
                .gap(8.0)
                .padding(10.0)
                .radius(radius::MD)
                .fill(p.danger.alpha(0.10))
                .border(1.0, p.danger.alpha(0.32))
                .child(
                    el().mt(1.0)
                        .child(icons::render(&icons::WARNING, 14.0, p.danger)),
                )
                .child(
                    text(error)
                        .key("music-error-text")
                        .grow(1.0)
                        .min_w(0.0)
                        .font(caption_style())
                        .color(p.danger)
                        .wrap(),
                ),
        );
    }

    // Project music library.
    let entry_count = state.audio.entries.len();
    body = body.child(
        row()
            .w_full()
            .items_center()
            .justify_between()
            .gap(10.0)
            .child(
                col()
                    .gap(2.0)
                    .child(
                        text("Project music")
                            .font(style(17.0, weight::SEMIBOLD, 22.0))
                            .color(p.text),
                    )
                    .child(
                        text(format!(
                            "{entry_count} track{} · MP3, M4A, AAC, WAV, FLAC, OGG · up to {} each",
                            if entry_count == 1 { "" } else { "s" },
                            format_bytes(framekit_core::audio::MAX_MUSIC_BYTES)
                        ))
                        .key("music-summary")
                        .font(caption_style())
                        .color(p.text_muted),
                    ),
            )
            .child(import_button(state, k, p, true)),
    );

    let mut list = col().key("music-library-list").w_full().gap(8.0);
    if state.audio.entries.is_empty() {
        list = list.child(
            col()
                .key("music-empty")
                .w_full()
                .items_center()
                .gap(8.0)
                .padding(22.0)
                .radius(radius::MD)
                .fill(p.surface_raised)
                .border(1.0, p.border)
                .child(icons::render(&icons::VOLUME, 22.0, p.text_faint))
                .child(
                    text("No music yet")
                        .font(style(17.0, weight::SEMIBOLD, 22.0))
                        .color(p.text),
                )
                .child(
                    text("Import local audio files into assets/music, or add one of the bundled CC0 loops below.")
                        .font(caption_style())
                        .color(p.text_muted)
                        .wrap(),
                ),
        );
    } else {
        for entry in &state.audio.entries {
            let referenced = state.audio_entry_referenced(&entry.file);
            let probing = state.audio.probing(&entry.file);
            let probe_error = state.audio.probe_errors.get(&entry.file).cloned();
            list = list.child(entry_row(
                state,
                entry,
                referenced,
                probing,
                probe_error,
                k,
                p,
            ));
        }
    }
    body = body.child(list.max_h(250.0).scroll(ScrollSpec {
        stick_bottom: false,
    }));

    // Bundled CC0 loops.
    if !state.audio.bundled.is_empty() {
        body = body.child(widgets::divider(p));
        let mut bundled = col().key("music-bundled").w_full().gap(7.0);
        bundled = bundled.child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .child(
                    text("Bundled samples")
                        .font(style(15.0, weight::SEMIBOLD, 20.0))
                        .color(p.text),
                )
                .child(
                    text("Original CC0 loops — added to assets/music")
                        .font(caption_style())
                        .color(p.text_faint),
                ),
        );
        for track in &state.audio.bundled {
            let id = track.id.clone();
            let usable = track.path.is_some()
                && !state.audio_entry_referenced(&format!("assets/music/{}", track.file));
            let _ = usable;
            bundled = bundled.child(
                row()
                    .key(format!("music-bundled-{}", track.id))
                    .w_full()
                    .items_center()
                    .gap(10.0)
                    .padding(9.0)
                    .radius(radius::MD)
                    .fill(p.surface_raised)
                    .border(1.0, p.border)
                    .child(
                        el().size(30.0, 30.0)
                            .shrink()
                            .radius(radius::SM)
                            .fill(p.accent_soft)
                            .center()
                            .child(icons::render(&icons::VOLUME, 14.0, p.accent)),
                    )
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .gap(1.0)
                            .child(
                                row()
                                    .items_center()
                                    .gap(6.0)
                                    .child(text(&track.title).font(label_style()).color(p.text))
                                    .child(widgets::pill(p, p.accent_soft, p.accent, "CC0"))
                                    .child(
                                        text(format_audio_duration(Some(track.duration_seconds)))
                                            .font(style(12.0, weight::MEDIUM, 15.0).mono())
                                            .color(p.text_faint),
                                    ),
                            )
                            .child(
                                text(&track.description)
                                    .font(caption_style())
                                    .color(p.text_muted)
                                    .truncate(),
                            ),
                    )
                    .child(
                        widgets::secondary_button(
                            "Add at playhead",
                            Some(&icons::PLUS),
                            k,
                            *p,
                            move |s: &mut AppState, _| s.audio_add_bundled(&id),
                        )
                        .key(format!("music-add-bundled-{}", track.id)),
                    ),
            );
        }
        body = body.child(bundled);
    }

    // Voiceover assets already in the project.
    let project_dir = state.workspace.as_ref().map(|ws| ws.project_dir.clone());
    let voices = project_dir
        .as_deref()
        .map(framekit_core::voiceover::list_project_voiceovers)
        .unwrap_or_default();
    if !voices.is_empty() {
        body = body.child(widgets::divider(p));
        let mut section = col().key("music-voices").w_full().gap(6.0).child(
            text(format!("Voiceovers · {}", voices.len()))
                .font(style(15.0, weight::SEMIBOLD, 20.0))
                .color(p.text),
        );
        for record in voices {
            let file = record.file.clone();
            let id = record.id.clone();
            let title: String = record.text.chars().take(48).collect();
            let preview_file = file.clone();
            let reveal_file = file.clone();
            let voice_title = record.text.clone();
            let duration = Some(record.duration_seconds);
            section = section.child(
                row()
                    .key(format!("music-voice-{}", id))
                    .w_full()
                    .items_center()
                    .gap(8.0)
                    .padding(8.0)
                    .radius(radius::MD)
                    .fill(p.surface_raised)
                    .border(1.0, p.border)
                    .child(
                        el().size(28.0, 28.0)
                            .shrink()
                            .radius(radius::SM)
                            .fill(p.accent_2.alpha(0.12))
                            .center()
                            .child(icons::render(&icons::MIC, 13.0, p.accent_2)),
                    )
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .gap(1.0)
                            .child(text(&title).font(label_style()).color(p.text).truncate())
                            .child(
                                text(format!(
                                    "assets/voice · {}",
                                    format_audio_duration(duration)
                                ))
                                .font(caption_style())
                                .color(p.text_faint)
                                .truncate(),
                            ),
                    )
                    .child(
                        widgets::icon_action(
                            if state.audio.previewing(&preview_file) {
                                &icons::PAUSE
                            } else {
                                &icons::PLAY
                            },
                            "Preview voiceover",
                            rune_kit::IconButtonVariant::Ghost,
                            k,
                            move |s: &mut AppState, _| s.audio_toggle_preview(&preview_file),
                        )
                        .key(format!("music-voice-preview-{}", id)),
                    )
                    .child(
                        widgets::icon_action(
                            &icons::FOLDER,
                            "Reveal voiceover file",
                            rune_kit::IconButtonVariant::Ghost,
                            k,
                            move |s: &mut AppState, tx: &mut Tx| {
                                s.audio_reveal_entry(tx, &reveal_file)
                            },
                        )
                        .key(format!("music-voice-reveal-{}", id)),
                    )
                    .child(
                        widgets::secondary_button(
                            "Add at playhead",
                            Some(&icons::PLUS),
                            k,
                            *p,
                            move |s: &mut AppState, _| {
                                s.audio_add_voice_asset_at_playhead(&file, &voice_title)
                            },
                        )
                        .key(format!("music-voice-add-{}", id)),
                    ),
            );
        }
        body = body.child(section.max_h(140.0).scroll(ScrollSpec {
            stick_bottom: false,
        }));
    }

    if let Some(preview) = &state.audio.preview {
        body = body.child(
            row()
                .key("music-now-playing")
                .w_full()
                .items_center()
                .gap(8.0)
                .padding(8.0)
                .radius(radius::MD)
                .fill(p.accent_soft)
                .child(icons::render(
                    if preview.playing {
                        &icons::VOLUME
                    } else {
                        &icons::PAUSE
                    },
                    13.0,
                    p.accent,
                ))
                .child(
                    text(format!(
                        "Previewing {} · {:.1} / {:.1} s",
                        preview.file, preview.time, preview.duration
                    ))
                    .key("music-now-playing-text")
                    .grow(1.0)
                    .min_w(0.0)
                    .font(caption_style())
                    .color(p.accent)
                    .truncate(),
                )
                .child(
                    widgets::ghost_button("Stop", None, k, *p, |s: &mut AppState, _| {
                        s.audio_stop_preview()
                    })
                    .key("music-preview-stop"),
                ),
        );
    }

    let footer = row()
        .w_full()
        .px(18.0)
        .py(12.0)
        .items_center()
        .gap(8.0)
        .child(
            text("Audio edits keep root <audio class=\"clip\"> elements in index.html and re-render the preview.")
                .grow(1.0)
                .min_w(0.0)
                .font(caption_style())
                .color(p.text_faint)
                .wrap(),
        )
        .child(
            widgets::secondary_button("Close", None, k, *p, |s: &mut AppState, _| {
                s.audio_close_music_dialog()
            })
            .key("music-close"),
        );

    Dialog::new("music-dialog", "Music & audio")
        .description("Import local music, add it at the playhead, and manage project audio.")
        .open(true)
        .width(780.0)
        .fit()
        .body_padded(true)
        .footer(footer)
        .on_close(|s: &mut AppState| s.audio_close_music_dialog())
        .on_key(|s: &mut AppState, ev: &rune::KeyEvent, _tx| match ev.key {
            Key::Escape => {
                s.audio_close_music_dialog();
                true
            }
            _ => false,
        })
        .child(body)
        .build(k, layer);
}

fn import_button(state: &AppState, k: &Kit, p: &Palette, footer_style: bool) -> El {
    let _ = (state, footer_style);
    widgets::ember_button(
        "Import files…",
        Some(&icons::PLUS),
        k,
        *p,
        |s: &mut AppState, tx: &mut Tx| s.audio_request_picker(tx, false),
    )
    .key("music-import")
}

fn entry_row(
    state: &AppState,
    entry: &framekit_core::audio::AudioEntry,
    referenced: bool,
    probing: bool,
    probe_error: Option<String>,
    k: &Kit,
    p: &Palette,
) -> El {
    let id = entry.id.clone();
    let file = entry.file.clone();
    let preview_file = file.clone();
    let add_file = file.clone();
    let reveal_file = file.clone();
    let remove_file = file.clone();
    let retry_file = file.clone();
    let playing = state.audio.previewing(&file);
    let preview_icon = if playing { &icons::PAUSE } else { &icons::PLAY };
    let mut meta = format!(
        "{} · {} · {}",
        format_audio_format(entry),
        format_audio_duration(entry.duration_seconds),
        format_bytes(entry.bytes)
    );
    if let Some(codec) = &entry.codec_name {
        meta.push_str(&format!(" · {codec}"));
    }
    let mut info = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(
            row()
                .items_center()
                .gap(7.0)
                .child(
                    text(&entry.title)
                        .font(label_style())
                        .color(p.text)
                        .truncate(),
                )
                .child(widgets::pill(
                    p,
                    if entry.origin == "bundled" {
                        p.accent_soft
                    } else {
                        p.surface_overlay
                    },
                    if entry.origin == "bundled" {
                        p.accent
                    } else {
                        p.text_muted
                    },
                    entry_origin_label(entry),
                ))
                .child(
                    text(&entry.file)
                        .font(style(12.0, weight::MEDIUM, 15.0).mono())
                        .color(p.text_faint)
                        .truncate(),
                ),
        )
        .child(
            text(meta)
                .key(format!("music-entry-meta-{}", id))
                .font(caption_style())
                .color(p.text_muted)
                .truncate(),
        );
    if probing {
        info = info.child(
            text("Reading audio…")
                .key(format!("music-probe-pending-{}", id))
                .font(caption_style())
                .color(p.accent),
        );
    } else if let Some(error) = probe_error {
        info = info.child(
            row()
                .w_full()
                .items_center()
                .gap(6.0)
                .child(text(error).font(caption_style()).color(p.danger).wrap())
                .child(
                    widgets::ghost_button(
                        "Retry probe",
                        None,
                        k,
                        *p,
                        move |s: &mut AppState, _| s.audio_retry_probe(&retry_file),
                    )
                    .key(format!("music-probe-retry-{}", id)),
                ),
        );
    }
    let mut actions = row().items_center().gap(4.0).child(
        widgets::icon_action(
            preview_icon,
            if playing {
                "Pause preview"
            } else {
                "Preview track"
            },
            rune_kit::IconButtonVariant::Ghost,
            k,
            move |s: &mut AppState, _| s.audio_toggle_preview(&preview_file),
        )
        .key(format!("music-preview-{}", id)),
    );
    let add_enabled = entry.duration_seconds.is_some() && !probing;
    let add = if add_enabled {
        widgets::secondary_button(
            "Add at playhead",
            Some(&icons::PLUS),
            k,
            *p,
            move |s: &mut AppState, _| s.audio_add_entry_at_playhead(&add_file),
        )
    } else {
        widgets::secondary_button(
            "Add at playhead",
            Some(&icons::PLUS),
            k,
            *p,
            |s: &mut AppState, _| {
                s.audio.import_error = Some(
                    "Audio length is not known yet — wait for probing or install the video engine."
                        .into(),
                );
            },
        )
    };
    actions = actions.child(add.key(format!("music-add-{}", id)));
    actions = actions.child(
        widgets::icon_action(
            &icons::FOLDER,
            "Reveal in folder",
            rune_kit::IconButtonVariant::Ghost,
            k,
            move |s: &mut AppState, tx: &mut Tx| s.audio_reveal_entry(tx, &reveal_file),
        )
        .key(format!("music-reveal-{}", id)),
    );
    if referenced {
        actions = actions.child(widgets::pill(p, p.accent_soft, p.accent, "In timeline"));
    } else {
        actions = actions.child(
            widgets::icon_action(
                &icons::TRASH,
                "Remove from project",
                rune_kit::IconButtonVariant::Ghost,
                k,
                move |s: &mut AppState, _| s.prompt_remove_audio_entry(&remove_file),
            )
            .key(format!("music-remove-{}", id)),
        );
    }
    row()
        .key(format!("music-entry-{}", id))
        .w_full()
        .items_center()
        .gap(10.0)
        .padding(10.0)
        .radius(radius::MD)
        .fill(p.surface_raised)
        .border(1.0, p.border)
        .child(
            el().size(34.0, 34.0)
                .shrink()
                .radius(radius::SM)
                .fill(p.surface_overlay)
                .center()
                .child(icons::render(&icons::VOLUME, 15.0, p.accent)),
        )
        .child(info)
        .child(actions)
}

pub fn confirm_remove_dialog(
    state: &AppState,
    file: &str,
    k: &Kit,
    p: &Palette,
    layer: &mut Vec<El>,
) {
    if !matches!(state.dialog, ActiveDialog::ConfirmRemoveAudio(_)) {
        return;
    }
    let target = file.to_string();
    let target2 = file.to_string();
    let body = col().w_full().gap(8.0).child(
        text(format!(
            "Removes {} from assets/music and the project library. Timeline clips using it must be removed first. This cannot be undone from the library."
            , file
        ))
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
            .key("music-remove-cancel"),
        )
        .child(
            widgets::danger_button(
                "Remove music",
                Some(&icons::TRASH),
                k,
                *p,
                move |s: &mut AppState, _| s.confirm_remove_audio_entry(&target),
            )
            .key("music-remove-confirm"),
        );
    let _ = target2;
    Dialog::new("music-remove-dialog", "Remove music file?")
        .open(true)
        .width(480.0)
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
    let _ = ToastKind::Info;
}
