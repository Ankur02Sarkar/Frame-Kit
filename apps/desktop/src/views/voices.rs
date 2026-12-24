//! Voices screen (Kokoro local TTS install, voice library, preview, composer, insert) and the
//! workspace voiceover dialog.

use framekit_core::components::{KOKORO_COMPONENT, format_bytes};
use framekit_core::tokens::{font_size, radius, weight};
use framekit_core::tts::{KOKORO_SPEED_MAX, KOKORO_SPEED_MIN, VoiceInfo};
use rune::{Cursor, El, Key, Tx, col, el, row, text};
use rune_kit::{Dialog, Kit, TextArea, TextInput};

use crate::icons;
use crate::state::{ActiveDialog, AppState};
use crate::theme::Palette;
use crate::tts_state::TtsGeneration;
use crate::views::widgets::{self, body_style, caption_style, label_style, style};
use crate::views::{page_column, scroll_page};

const SPEED_PRESETS: [f32; 4] = [0.75, 1.0, 1.25, 1.5];

pub fn view(state: &AppState, p: &Palette, k: &Kit) -> El {
    let mut page = page_column().child(
        crate::views::page_heading(
            p,
            "Voices",
            Some("Local Kokoro text-to-speech — install once, pick a voice, and generate voiceovers that stay on your machine."),
        ),
    );

    let installing = state
        .component_install
        .as_ref()
        .filter(|install| install.component == KOKORO_COMPONENT);

    if let Some(install) = installing {
        page = page.child(installing_card(state, install, p, k));
    } else if state.tts.status.is_installed() {
        page = page.child(installed_status_card(state, p, k));
        if let Some(error) = &state.tts.error {
            page = page.child(error_banner(error, p));
        }
        page = page.child(installed_layout(state, p, k));
    } else if let Some(reason) = state.tts.status_reason() {
        page = page.child(repair_card(state, &reason, p, k));
        if let Some(error) = &state.tts.error {
            page = page.child(error_banner(error, p));
        }
    } else {
        if let Some(error) = &state.tts.error {
            page = page.child(error_banner(error, p));
        }
        page = page.child(missing_hero(state, p, k));
    }
    if let Some(error) = &state.tts.host_error
        && !state.tts.installed()
        && state.tts.error.is_none()
    {
        page = page.child(error_banner(error, p));
    }
    scroll_page(page)
}

fn error_banner(message: &str, p: &Palette) -> El {
    row()
        .key("voices-error")
        .w_full()
        .items_start()
        .gap(8.0)
        .padding(12.0)
        .radius(radius::MD)
        .fill(p.danger.alpha(0.10))
        .border(1.0, p.danger.alpha(0.35))
        .child(
            el().mt(2.0)
                .child(icons::render(&icons::WARNING, 15.0, p.danger)),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(text(message).font(caption_style()).color(p.danger).wrap()),
        )
}

fn progress_bar(percent: f32, p: &Palette, height: f32) -> El {
    let pct = percent.clamp(0.0, 100.0) / 100.0;
    row()
        .w(220.0)
        .h(height)
        .radius(height / 2.0)
        .fill(p.border)
        .clip_rounded(height / 2.0)
        .child(
            el().h(height)
                .w((220.0 * pct).max(2.0))
                .radius(height / 2.0)
                .fill(p.accent),
        )
}

fn missing_hero(state: &AppState, p: &Palette, k: &Kit) -> El {
    let size = state
        .components
        .component_def(KOKORO_COMPONENT)
        .map(|def| def.download_bytes(state.components.target()))
        .unwrap_or(106_987_490);
    let facts = [
        ("Model", "Kokoro-82M q8 ONNX"),
        ("Voices", "28 English voices · default af_heart"),
        (
            "Download",
            &format!("{} · on-device playback", format_bytes(size)),
        ),
        ("License", "Apache-2.0 · no Python needed"),
    ];
    let mut fact_col = col().w_full().gap(8.0);
    for (label, value) in facts {
        fact_col = fact_col.child(
            row()
                .w_full()
                .items_center()
                .gap(12.0)
                .child(
                    text(label.to_uppercase())
                        .w(96.0)
                        .font(style(font_size::CAPTION, weight::SEMIBOLD, 15.0).tracking(0.8))
                        .color(p.text_faint),
                )
                .child(
                    text(value)
                        .grow(1.0)
                        .min_w(0.0)
                        .font(label_style())
                        .color(p.text)
                        .wrap(),
                ),
        );
    }
    widgets::shadow_card(p)
        .key("voices-missing")
        .w_full()
        .padding(26.0)
        .gap(18.0)
        .child(
            row()
                .w_full()
                .items_start()
                .gap(16.0)
                .child(
                    el().size(56.0, 56.0)
                        .shrink()
                        .radius(radius::LG)
                        .fill(p.accent_soft)
                        .center()
                        .child(icons::render(&icons::MIC, 24.0, p.accent)),
                )
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(6.0)
                        .child(
                            text("LOCAL TEXT-TO-SPEECH")
                                .font(
                                    style(font_size::CAPTION, weight::SEMIBOLD, 14.0)
                                        .tracking(1.2),
                                )
                                .color(p.accent_2),
                        )
                        .child(
                            text("Local voice, one click away")
                                .key("voices-hero-title")
                                .font(style(font_size::TITLE + 2.0, weight::SEMIBOLD, 28.0))
                                .color(p.text),
                        )
                        .child(
                            text("Install Kokoro-82M (ONNX) into Framekit's private app-data folder. Generation is fully offline: nothing leaves your machine, and your agent can write voiceovers straight into projects.")
                                .font(body_style())
                                .color(p.text_muted)
                                .wrap(),
                        ),
                ),
        )
        .child(widgets::divider(p))
        .child(fact_col)
        .child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .gap(12.0)
                .child(
                    text("One download sets up the model and all 28 voices. You can remove it any time.")
                        .grow(1.0)
                        .min_w(0.0)
                        .font(caption_style())
                        .color(p.text_faint)
                        .wrap(),
                )
                .child(
                    widgets::ember_button(
                        &format!("Install Kokoro ({})", format_bytes(size)),
                        Some(&icons::DOWNLOAD),
                        k,
                        *p,
                        |s: &mut AppState, _| s.voices_install(),
                    )
                    .key("voices-install"),
                ),
        )
}

fn installing_card(
    _state: &AppState,
    install: &crate::state::ComponentInstallUi,
    p: &Palette,
    k: &Kit,
) -> El {
    let (phase, downloaded, total, pct) = match &install.progress {
        Some(progress) => (
            match progress.phase {
                framekit_core::components::InstallPhase::Downloading => "Downloading",
                framekit_core::components::InstallPhase::Verifying => "Verifying",
                framekit_core::components::InstallPhase::Extracting => "Unpacking",
                framekit_core::components::InstallPhase::Finalizing => "Finishing",
            },
            progress.downloaded_bytes,
            progress.total_bytes,
            progress.percent,
        ),
        None => ("Preparing", 0, 0, 0.0),
    };
    widgets::shadow_card(p)
        .key("voices-installing")
        .w_full()
        .padding(24.0)
        .gap(12.0)
        .child(
            row()
                .items_center()
                .gap(10.0)
                .child(icons::render(&icons::DOWNLOAD, 18.0, p.accent))
                .child(
                    text("Installing Kokoro local voice engine")
                        .font(style(20.0, weight::SEMIBOLD, 26.0))
                        .color(p.text),
                ),
        )
        .child(
            text(format!(
                "{phase} · {} of {} · {:.0}%{}",
                format_bytes(downloaded),
                format_bytes(total),
                pct,
                if install.cancelling { " · cancelling…" } else { "" }
            ))
            .key("voices-installing-phase")
            .font(caption_style())
            .color(p.text_muted),
        )
        .child(progress_bar(pct, p, 8.0))
        .child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .gap(12.0)
                .child(
                    text("Downloading the q8 model and 28 voices from the pinned Hugging Face revision.")
                        .grow(1.0)
                        .min_w(0.0)
                        .font(caption_style())
                        .color(p.text_faint)
                        .wrap(),
                )
                .child(if install.cancelling {
                    widgets::ghost_button("Cancelling…", None, k, *p, |_, _| {}).key("voices-cancel-disabled")
                } else {
                    widgets::ghost_button("Cancel install", None, k, *p, |s: &mut AppState, _| {
                        s.voices_cancel_install()
                    })
                    .key("voices-cancel-install")
                }),
        )
}

fn installed_status_card(state: &AppState, p: &Palette, k: &Kit) -> El {
    let (version, size, voices) = match &state.tts.status {
        framekit_core::tts::TtsState::Installed {
            version,
            voice_count,
            ..
        } => (version.clone(), "122 MB", *voice_count),
        _ => ("1.0.0".into(), "122 MB", 0),
    };
    let default_voice = state
        .tts
        .catalog
        .describe(&state.settings.default_voice)
        .unwrap_or_else(|| state.settings.default_voice.clone());
    widgets::shadow_card(p)
        .key("voices-status")
        .w_full()
        .padding(16.0)
        .gap(10.0)
        .child(
            row()
                .w_full()
                .items_center()
                .gap(12.0)
                .child(el().size(10.0, 10.0).radius(5.0).fill(p.success))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(
                            text("Kokoro local TTS is installed")
                                .key("voices-status-title")
                                .font(style(18.0, weight::SEMIBOLD, 24.0))
                                .color(p.text),
                        )
                        .child(
                            text(format!(
                                "Kokoro-82M q8 · v{version} · {voices} English voices · {size} on disk · Default voice: {default_voice}"
                            ))
                            .key("voices-status-detail")
                            .font(caption_style())
                            .color(p.text_muted)
                            .truncate(),
                        ),
                )
                .child(
                    widgets::secondary_button(
                        "Verify files",
                        Some(&icons::CHECK),
                        k,
                        *p,
                        |s: &mut AppState, _| s.voices_verify(),
                    )
                    .key("voices-verify"),
                )
                .child(
                    widgets::ghost_button("Remove…", Some(&icons::TRASH), k, *p, |s: &mut AppState, _| {
                        s.prompt_remove_kokoro()
                    })
                    .key("voices-remove"),
                ),
        )
}

fn repair_card(state: &AppState, reason: &str, p: &Palette, k: &Kit) -> El {
    widgets::shadow_card(p)
        .key("voices-repair")
        .w_full()
        .padding(22.0)
        .gap(12.0)
        .child(
            row()
                .items_center()
                .gap(10.0)
                .child(icons::render(&icons::WARNING, 18.0, p.warning))
                .child(
                    text("Kokoro needs repair")
                        .font(style(20.0, weight::SEMIBOLD, 26.0))
                        .color(p.text),
                ),
        )
        .child(
            text(format!(
                "Some Kokoro files are missing or damaged ({reason}). Repair re-downloads the verified model and voices."
            ))
            .key("voices-repair-reason")
            .font(body_style())
            .color(p.text_muted)
            .wrap(),
        )
        .child(
            row()
                .items_center()
                .gap(8.0)
                .child(
                    widgets::ember_button(
                        "Repair Kokoro",
                        Some(&icons::REFRESH),
                        k,
                        *p,
                        |s: &mut AppState, _| s.voices_repair(),
                    )
                    .key("voices-repair-btn"),
                )
                .child(
                    widgets::ghost_button("Remove", Some(&icons::TRASH), k, *p, |s: &mut AppState, _| {
                        s.prompt_remove_kokoro()
                    })
                    .key("voices-remove"),
                )
                .child(
                    widgets::ghost_button("Verify files", None, k, *p, |s: &mut AppState, _| {
                        s.voices_verify()
                    })
                    .key("voices-verify"),
                )
                .child(
                    text("You can also reinstall from Settings → Components.")
                        .font(caption_style())
                        .color(p.text_faint),
                ),
        )
        .child(
            text(format!(
                "Default voice: {}. {} voice files are listed in the Kokoro component receipt.",
                state.settings.default_voice,
                state.tts.catalog.voices.len()
            ))
            .font(caption_style())
            .color(p.text_faint)
            .wrap(),
        )
}

fn installed_layout(state: &AppState, p: &Palette, k: &Kit) -> El {
    row()
        .key("voices-layout")
        .w_full()
        .items_start()
        .gap(18.0)
        .child(voice_library(state, p, k))
        .child(voice_composer(state, p, k, false))
}

fn voice_library(state: &AppState, p: &Palette, k: &Kit) -> El {
    let query = state.tts.search.text.trim().to_ascii_lowercase();
    let matches = |voice: &VoiceInfo| {
        query.is_empty()
            || voice.id.to_ascii_lowercase().contains(&query)
            || voice.name.to_ascii_lowercase().contains(&query)
            || voice.language_label.to_ascii_lowercase().contains(&query)
            || voice.gender.to_ascii_lowercase().contains(&query)
            || voice.overall_grade.to_ascii_lowercase() == query
    };
    let search = TextInput::new(&state.tts.search)
        .placeholder("Search voices, names, language…")
        .width(None)
        .on_edit(|s: &mut AppState| &mut s.tts.search)
        .build(k);
    let mut card = widgets::shadow_card(p)
        .key("voices-library")
        .grow(1.0)
        .min_w(0.0)
        .padding(16.0)
        .gap(12.0)
        .child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .gap(10.0)
                .child(
                    text("Voice library")
                        .font(style(18.0, weight::SEMIBOLD, 24.0))
                        .color(p.text),
                )
                .child(
                    text(format!(
                        "{} voices · {}",
                        state
                            .tts
                            .available_voices
                            .len()
                            .max(if state.tts.installed() {
                                state.tts.catalog.voices.len()
                            } else {
                                0
                            }),
                        state.tts.catalog.engine
                    ))
                    .font(caption_style())
                    .color(p.text_faint),
                ),
        )
        .child(search);

    let groups = state.tts.catalog.language_groups();
    let mut any = false;
    for (label, voices) in &groups {
        let mut visible: Vec<&VoiceInfo> = voices
            .iter()
            .copied()
            .filter(|voice| matches(voice))
            .collect();
        visible.sort_by(|left, right| {
            right.recommended.cmp(&left.recommended).then_with(|| {
                left.target_quality
                    .as_bytes()
                    .first()
                    .cmp(&right.target_quality.as_bytes().first())
            })
        });
        if visible.is_empty() {
            continue;
        }
        any = true;
        let mut group_col = col()
            .key(format!(
                "voice-group-{}",
                label.replace(' ', "-").to_lowercase()
            ))
            .w_full()
            .gap(4.0)
            .child(
                text(format!("{} · {}", label.to_uppercase(), visible.len()))
                    .font(style(font_size::CAPTION, weight::SEMIBOLD, 14.0).tracking(0.9))
                    .color(p.text_faint),
            );
        for voice in visible {
            group_col = group_col.child(voice_row(state, voice, p, k));
        }
        card = card.child(group_col);
    }
    if !any {
        card = card.child(
            text("No voices match this search.")
                .key("voices-empty-search")
                .font(caption_style())
                .color(p.text_muted)
                .wrap(),
        );
    }
    card
}

fn voice_row(state: &AppState, voice: &VoiceInfo, p: &Palette, k: &Kit) -> El {
    let selected = state.tts.selected_voice == voice.id;
    let is_default = state.settings.default_voice == voice.id;
    let id = voice.id.clone();
    let preview_id = voice.id.clone();
    let previewing = state.tts.preview_voice.as_deref() == Some(voice.id.as_str());
    let playing = previewing && state.tts.preview_playing;
    let preview_icon = if playing {
        &icons::PAUSE
    } else if previewing && state.tts.preview_loading {
        &icons::REFRESH
    } else {
        &icons::PLAY
    };
    let initial: String = voice.name.chars().take(1).collect();
    let mut badges = row().items_center().gap(5.0);
    if voice.recommended {
        badges = badges.child(widgets::pill(p, p.accent_soft, p.accent, "Recommended"));
    }
    if is_default {
        badges = badges.child(widgets::pill(
            p,
            p.success.alpha(0.16),
            p.success,
            "Default",
        ));
    }
    row()
        .key(format!("voice-row-{}", voice.id))
        .w_full()
        .items_center()
        .gap(10.0)
        .px(10.0)
        .py(7.0)
        .radius(radius::MD)
        .fill(if selected {
            p.surface_raised
        } else {
            p.surface
        })
        .border(1.0, if selected { p.accent } else { p.border })
        .cursor(Cursor::Pointer)
        .focusable(true)
        .role("button")
        .label(format!("Select voice {} — {}", voice.id, voice.name))
        .on_press(move |s: &mut AppState, _tx: &mut Tx| s.voices_select_voice(&id))
        .child(
            el().size(30.0, 30.0)
                .shrink()
                .radius(15.0)
                .fill(if selected {
                    p.accent
                } else {
                    p.surface_overlay
                })
                .center()
                .child(
                    text(&initial)
                        .font(style(15.0, weight::SEMIBOLD, 18.0))
                        .color(if selected { p.on_accent } else { p.text }),
                ),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(1.0)
                .child(
                    row()
                        .w_full()
                        .items_center()
                        .gap(6.0)
                        .child(text(&voice.name).font(label_style()).color(p.text))
                        .child(
                            text(&voice.id)
                                .font(style(13.0, weight::MEDIUM, 15.0).mono())
                                .color(p.text_faint),
                        )
                        .child(el().grow(1.0)),
                )
                .child(
                    text(format!(
                        "{} · {} · grade {}",
                        voice.language_label, voice.gender, voice.overall_grade
                    ))
                    .font(style(13.5, weight::MEDIUM, 16.0))
                    .color(p.text_muted)
                    .truncate(),
                ),
        )
        .child(badges)
        .child(
            widgets::icon_action(
                preview_icon,
                &format!("Preview {}", voice.name),
                rune_kit::IconButtonVariant::Ghost,
                k,
                move |s: &mut AppState, _| {
                    if s.tts.preview_voice.as_deref() == Some(preview_id.as_str())
                        && (s.tts.preview_playing || s.tts.preview.is_some())
                    {
                        s.voices_toggle_preview();
                    } else {
                        s.voices_preview(Some(&preview_id));
                    }
                },
            )
            .key(format!("voice-preview-{}", voice.id)),
        )
}

fn speed_controls(state: &AppState, p: &Palette) -> El {
    let speed = state.tts.speed;
    let mut presets = row().w_full().items_center().gap(6.0).child(
        text(format!("{speed:.2}×"))
            .key("voice-speed-value")
            .w(52.0)
            .font(style(font_size::LABEL, weight::SEMIBOLD, 17.0).mono())
            .color(p.text),
    );
    for preset in SPEED_PRESETS {
        let active = (speed - preset).abs() < 0.005;
        presets = presets.child(
            widgets::selected_button(
                &format!("{preset:.2}×"),
                active,
                *p,
                move |s: &mut AppState, _| s.voices_set_speed(preset),
            )
            .key(format!(
                "voice-speed-{}",
                format!("{preset:.2}").replace('.', "-")
            )),
        );
    }
    let width = 320.0_f32;
    let fraction =
        ((speed - KOKORO_SPEED_MIN) / (KOKORO_SPEED_MAX - KOKORO_SPEED_MIN)).clamp(0.0, 1.0);
    let slider = el()
        .key("voice-speed-slider")
        .w(width)
        .h(22.0)
        .role("slider")
        .label("Voiceover speed")
        .range_value(
            speed as f64,
            KOKORO_SPEED_MIN as f64,
            KOKORO_SPEED_MAX as f64,
        )
        .range_step(0.05)
        .a11y_value(format!("{speed:.2}×"))
        .focusable(true)
        .on_step(|s: &mut AppState, steps, _| {
            s.voices_set_speed(s.tts.speed + steps as f32 * 0.05);
        })
        .on_set_value(|s: &mut AppState, value, _| s.voices_set_speed(value as f32))
        .on_drag(|s: &mut AppState, drag, _| {
            if drag.w > 0.0 {
                let frac = (drag.x / drag.w).clamp(0.0, 1.0);
                s.voices_set_speed(KOKORO_SPEED_MIN + frac * (KOKORO_SPEED_MAX - KOKORO_SPEED_MIN));
            }
        });
    let slider = slider
        .child(
            el().w(width)
                .h(4.0)
                .absolute(0.0, 9.0)
                .radius(2.0)
                .fill(p.border),
        )
        .child(
            el().w(fraction * width)
                .h(4.0)
                .absolute(0.0, 9.0)
                .radius(2.0)
                .fill(p.accent),
        )
        .child(
            el().size(12.0, 12.0)
                .absolute((fraction * width - 6.0).max(0.0), 5.0)
                .radius(6.0)
                .fill(p.accent),
        );
    col().w_full().gap(6.0).child(presets).child(slider)
}

fn script_text_area(state: &AppState, k: &Kit, max_rows: usize) -> El {
    TextArea::new(&state.tts.script)
        .placeholder("Type or paste the words to speak…")
        .plain()
        .auto_grow(3, max_rows)
        .width(None)
        .return_inserts_newline(true)
        .on_edit(|s: &mut AppState| {
            s.tts.error = None;
            &mut s.tts.script
        })
        .build(k)
}

fn result_card(state: &AppState, p: &Palette, k: &Kit, compact: bool) -> Option<El> {
    let result = state.tts.result.as_ref()?;
    let play_icon = if state.tts.playing {
        &icons::PAUSE
    } else {
        &icons::PLAY
    };
    let elapsed = state.tts.playback_time.max(0.0);
    let duration = state
        .tts
        .playback_duration
        .max(result.duration_seconds)
        .max(0.01);
    let progress = (elapsed / duration).clamp(0.0, 1.0) as f32;
    let voice_label = match &result.voice_name {
        Some(name) => format!("{} ({name})", result.voice),
        None => result.voice.clone(),
    };
    let mut card = col()
        .key("voice-result")
        .w_full()
        .padding(14.0)
        .gap(8.0)
        .radius(radius::MD)
        .fill(p.surface_raised)
        .border(1.0, p.border)
        .child(
            row()
                .w_full()
                .items_center()
                .gap(10.0)
                .child(
                    widgets::icon_action(
                        play_icon,
                        if state.tts.playing {
                            "Pause voiceover"
                        } else {
                            "Play voiceover"
                        },
                        rune_kit::IconButtonVariant::Ghost,
                        k,
                        |s: &mut AppState, _| s.voices_toggle_result_playback(),
                    )
                    .key("voice-result-play"),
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
                                .gap(8.0)
                                .child(text("Voiceover ready").font(label_style()).color(p.text))
                                .child(
                                    text(format!("{elapsed:.1}s / {duration:.1}s"))
                                        .key("voice-result-time")
                                        .font(style(13.0, weight::MEDIUM, 16.0).mono())
                                        .color(p.text_faint),
                                )
                                .child(el().grow(1.0)),
                        )
                        .child(
                            row().w_full().h(5.0).radius(2.5).fill(p.border).child(
                                el().h(5.0)
                                    .w((progress * 160.0).max(1.0))
                                    .radius(2.5)
                                    .fill(p.accent),
                            ),
                        ),
                ),
        )
        .child(
            text(format!(
                "{voice_label} · {:.2}× · {:.1} s · {} · {} chunk{}",
                result.speed,
                result.duration_seconds,
                format_bytes(result.bytes),
                result.chunks,
                if result.chunks == 1 { "" } else { "s" },
            ))
            .font(caption_style())
            .color(p.text_muted)
            .wrap(),
        );
    if !compact {
        card = card.child(
            row()
                .w_full()
                .items_center()
                .gap(8.0)
                .child(
                    text(
                        result
                            .path
                            .file_name()
                            .map(|name| name.to_string_lossy().to_string())
                            .unwrap_or_else(|| "voiceover.wav".into()),
                    )
                    .font(style(13.0, weight::MEDIUM, 16.0).mono())
                    .color(p.text_faint)
                    .truncate(),
                )
                .child(el().grow(1.0))
                .child(
                    widgets::ghost_button("Dismiss", None, k, *p, |s: &mut AppState, _| {
                        s.voices_dismiss_result()
                    })
                    .key("voice-result-dismiss"),
                ),
        );
    }
    Some(card)
}

fn generation_row(state: &AppState, p: &Palette, k: &Kit) -> El {
    let progress = state.tts.progress.clone().unwrap_or(TtsGeneration {
        phase: "loading".into(),
        chunk: 0,
        chunk_total: 1,
        pct: 0.0,
    });
    col()
        .key("voice-generating")
        .w_full()
        .gap(8.0)
        .child(
            row()
                .w_full()
                .items_center()
                .gap(10.0)
                .child(
                    text(progress.label())
                        .key("voice-generating-label")
                        .grow(1.0)
                        .min_w(0.0)
                        .font(caption_style())
                        .color(p.text_muted)
                        .truncate(),
                )
                .child(
                    text(format!("{:.0}%", progress.pct))
                        .font(style(13.0, weight::SEMIBOLD, 16.0).mono())
                        .color(p.accent),
                )
                .child(
                    widgets::ghost_button("Cancel", None, k, *p, |s: &mut AppState, _| {
                        s.voices_cancel_generation()
                    })
                    .key("voice-cancel"),
                ),
        )
        .child(progress_bar(progress.pct, p, 6.0))
}

fn voice_composer(state: &AppState, p: &Palette, k: &Kit, in_dialog: bool) -> El {
    let selected = state.tts.catalog.voice(&state.tts.selected_voice).cloned();
    let is_default = state.settings.default_voice == state.tts.selected_voice;
    let chars = state.tts.script_chars();
    let estimate = state.tts.estimated_seconds();
    let script_el = script_text_area(state, k, if in_dialog { 6 } else { 7 });

    let mut col_el = col()
        .key("voices-composer")
        .padding(16.0)
        .gap(11.0)
        .fill(p.surface)
        .border(1.0, p.border)
        .radius(radius::LG)
        .shadow(10.0, 28.0, p.bg);
    col_el = if in_dialog {
        col_el.w_full()
    } else {
        col_el.w(380.0).shrink()
    };

    if !in_dialog {
        col_el = col_el.child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .gap(8.0)
                .child(
                    text("Generate a voiceover")
                        .font(style(18.0, weight::SEMIBOLD, 24.0))
                        .color(p.text),
                )
                .child(widgets::meta_chip(&state.tts.catalog.engine, p)),
        );
    }

    // Selected voice summary.
    let voice_name = selected
        .as_ref()
        .map(|voice| format!("{} · {}", voice.name, voice.id))
        .unwrap_or_else(|| state.tts.selected_voice.clone());
    let voice_meta = selected
        .as_ref()
        .map(|voice| {
            format!(
                "{} · {} · grade {}",
                voice.language_label, voice.gender, voice.overall_grade
            )
        })
        .unwrap_or_default();
    col_el = col_el.child(
        col()
            .w_full()
            .gap(4.0)
            .child(
                row()
                    .w_full()
                    .items_center()
                    .gap(8.0)
                    .child(
                        text("VOICE")
                            .font(style(font_size::CAPTION, weight::SEMIBOLD, 14.0).tracking(0.9))
                            .color(p.text_faint),
                    )
                    .child(el().grow(1.0))
                    .child(if is_default {
                        widgets::pill(p, p.success.alpha(0.16), p.success, "Default")
                    } else {
                        widgets::ghost_button(
                            "Set as default",
                            None,
                            k,
                            *p,
                            |s: &mut AppState, _| s.voices_set_default(None),
                        )
                        .key("voices-set-default")
                    }),
            )
            .child(
                text(voice_name)
                    .key("voices-selected-voice")
                    .font(label_style())
                    .color(p.text)
                    .truncate(),
            )
            .child(
                text(voice_meta)
                    .font(caption_style())
                    .color(p.text_muted)
                    .truncate(),
            )
            .child(
                text(match (&state.tts.preview_loading, &state.tts.preview) {
                    (true, _) => "Preparing voice preview…".to_string(),
                    (false, Some(preview)) => format!(
                        "Preview: {} · {} · {:.1} s · {}{}",
                        preview.voice,
                        preview
                            .path
                            .file_name()
                            .map(|name| name.to_string_lossy().to_string())
                            .unwrap_or_default(),
                        preview.duration,
                        if preview.cached {
                            "cached"
                        } else {
                            "generated"
                        },
                        if state.tts.preview_playing {
                            " · playing"
                        } else {
                            ""
                        }
                    ),
                    (false, None) => "Press ▶ on a voice to hear a short sample.".to_string(),
                })
                .key("voice-preview-status")
                .font(style(13.0, weight::MEDIUM, 16.0))
                .color(p.text_faint)
                .truncate(),
            ),
    );

    // Speed.
    col_el = col_el.child(
        col()
            .w_full()
            .gap(6.0)
            .child(
                text("SPEED")
                    .font(style(font_size::CAPTION, weight::SEMIBOLD, 14.0).tracking(0.9))
                    .color(p.text_faint),
            )
            .child(speed_controls(state, p)),
    );

    // Script.
    col_el = col_el.child(
        col()
            .w_full()
            .gap(5.0)
            .child(
                row()
                    .w_full()
                    .items_center()
                    .gap(8.0)
                    .child(
                        text("SCRIPT")
                            .font(style(font_size::CAPTION, weight::SEMIBOLD, 14.0).tracking(0.9))
                            .color(p.text_faint),
                    )
                    .child(el().grow(1.0))
                    .child(
                        text(format!(
                            "{chars} chars · ~{estimate:.1} s at {:.2}×",
                            state.tts.speed
                        ))
                        .key("voice-script-count")
                        .font(style(13.0, weight::MEDIUM, 16.0))
                        .color(p.text_faint),
                    ),
            )
            .child(script_el),
    );

    if let Some(error) = &state.tts.error {
        col_el = col_el.child(widgets::field_error(error, p).key("voices-error-inline"));
    }

    // Generate / progress / result.
    if state.tts.generating {
        col_el = col_el.child(generation_row(state, p, k));
    } else {
        let can_generate = state.tts_ready() && !state.tts.script.text.trim().is_empty();
        let button = if can_generate {
            widgets::ember_button(
                "Generate voiceover",
                Some(&icons::MIC),
                k,
                *p,
                |s: &mut AppState, _| s.voices_generate(),
            )
        } else {
            widgets::ember_button("Generate voiceover", Some(&icons::MIC), k, *p, |_, _| {})
        };
        col_el = col_el.child(button.key("voice-generate").w_full());
    }

    if let Some(result) = result_card(state, p, k, in_dialog) {
        col_el = col_el.child(result);
    }

    if in_dialog {
        return col_el;
    }

    // Insert controls (Voices screen).
    if state.tts.result.is_some() {
        col_el = col_el.child(widgets::divider(p));
        col_el = col_el.child(insert_controls(state, p, k, "voices"));
    }
    if let Some(record) = &state.tts.last_inserted {
        let project_id = state.tts.target_project_id.clone().unwrap_or_default();
        col_el = col_el.child(
            row()
                .key("voice-inserted")
                .w_full()
                .items_center()
                .gap(8.0)
                .padding(10.0)
                .radius(radius::MD)
                .fill(p.success.alpha(0.10))
                .border(1.0, p.success.alpha(0.30))
                .child(icons::render(&icons::CHECK, 14.0, p.success))
                .child(
                    text(format!(
                        "Added {} at {} s",
                        record.file,
                        framekit_core::voiceover::format_seconds(record.start_seconds)
                    ))
                    .grow(1.0)
                    .min_w(0.0)
                    .font(caption_style())
                    .color(p.text)
                    .truncate(),
                )
                .child(
                    widgets::ghost_button(
                        "Open project",
                        None,
                        k,
                        *p,
                        move |s: &mut AppState, _| s.open_project(&project_id),
                    )
                    .key("voice-open-project"),
                ),
        );
    }
    col_el
}

fn insert_controls(state: &AppState, p: &Palette, k: &Kit, prefix: &'static str) -> El {
    let target = state.voiceover_target_project();
    let target_name = target
        .as_ref()
        .map(|project| project.meta.name.clone())
        .unwrap_or_else(|| "No projects yet".into());
    let can_insert = target.is_some() && state.tts.result.is_some() && !state.tts.inserting;
    let start_input = TextInput::new(&state.tts.insert_start)
        .placeholder("0")
        .width(None)
        .on_edit(|s: &mut AppState| {
            s.tts.error = None;
            &mut s.tts.insert_start
        })
        .build(k);
    let insert_button = if can_insert {
        widgets::ember_button(
            "Insert into project",
            Some(&icons::PLUS),
            k,
            *p,
            |s: &mut AppState, _| s.voices_insert(),
        )
    } else {
        widgets::ember_button("Insert into project", Some(&icons::PLUS), k, *p, |_, _| {})
    };
    col()
        .key(format!("{prefix}-insert-controls"))
        .w_full()
        .gap(8.0)
        .child(
            col()
                .w_full()
                .gap(4.0)
                .child(
                    text("PROJECT")
                        .font(style(font_size::CAPTION, weight::SEMIBOLD, 14.0).tracking(0.9))
                        .color(p.text_faint),
                )
                .child(
                    row()
                        .w_full()
                        .items_center()
                        .gap(6.0)
                        .child(
                            widgets::icon_action(
                                &icons::CHEVRON_LEFT,
                                "Previous project",
                                rune_kit::IconButtonVariant::Ghost,
                                k,
                                |s: &mut AppState, _| s.voiceover_cycle_target(-1),
                            )
                            .key(format!("{prefix}-target-prev")),
                        )
                        .child(
                            text(&target_name)
                                .key(format!("{prefix}-target-project"))
                                .grow(1.0)
                                .min_w(0.0)
                                .font(label_style())
                                .color(if target.is_some() { p.text } else { p.text_faint })
                                .truncate(),
                        )
                        .child(
                            widgets::icon_action(
                                &icons::CHEVRON_RIGHT,
                                "Next project",
                                rune_kit::IconButtonVariant::Ghost,
                                k,
                                |s: &mut AppState, _| s.voiceover_cycle_target(1),
                            )
                            .key(format!("{prefix}-target-next")),
                        ),
                ),
        )
        .child(
            col()
                .w_full()
                .gap(4.0)
                .child(
                    text("START (SECONDS)")
                        .font(style(font_size::CAPTION, weight::SEMIBOLD, 14.0).tracking(0.9))
                        .color(p.text_faint),
                )
                .child(start_input),
        )
        .child(insert_button.key(format!("{prefix}-insert")).w_full())
        .child(
            text("Adds a root-level <audio class=\"clip\"> clip in index.html and saves the WAV + metadata under assets/voice/.")
                .font(style(13.0, weight::MEDIUM, 16.0))
                .color(p.text_faint)
                .wrap(),
        )
}

// ---------------------------------------------------------------------------
// Workspace voiceover dialog
// ---------------------------------------------------------------------------

pub fn build_voiceover_dialog(state: &AppState, k: &Kit, p: &Palette, layer: &mut Vec<El>) {
    if !matches!(state.dialog, ActiveDialog::Voiceover) {
        return;
    }
    let project_name = state
        .voiceover_target_project()
        .map(|project| project.meta.name.clone())
        .unwrap_or_else(|| "this project".into());

    let mut body;
    let footer;
    if !state.tts_ready() {
        let reason = state
            .tts
            .status_reason()
            .unwrap_or_else(|| "Kokoro local TTS is not installed.".into());
        body = col()
            .key("voiceover-unavailable")
            .w_full()
            .gap(12.0)
            .child(
                row()
                    .items_start()
                    .gap(12.0)
                    .child(
                        el().size(44.0, 44.0)
                            .shrink()
                            .radius(radius::MD)
                            .fill(p.accent_soft)
                            .center()
                            .child(icons::render(&icons::MIC, 20.0, p.accent)),
                    )
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .gap(4.0)
                            .child(
                                text("Install local voice to add voiceovers")
                                    .font(style(19.0, weight::SEMIBOLD, 25.0))
                                    .color(p.text)
                                    .wrap(),
                            )
                            .child(
                                text(format!(
                                    "{reason} Kokoro-82M is a one-click, ~102 MB on-device install with 28 English voices."
                                ))
                                .font(caption_style())
                                .color(p.text_muted)
                                .wrap(),
                            ),
                    ),
            );
        footer = row()
            .w_full()
            .px(18.0)
            .py(12.0)
            .items_center()
            .justify_end()
            .gap(8.0)
            .child(
                widgets::ghost_button("Close", None, k, *p, |s: &mut AppState, _| {
                    s.close_voiceover_dialog()
                })
                .key("voiceover-close"),
            )
            .child(
                widgets::ember_button(
                    "Open Voices",
                    Some(&icons::MIC),
                    k,
                    *p,
                    |s: &mut AppState, _| {
                        s.close_voiceover_dialog();
                        s.navigate(framekit_core::settings::Screen::Voices);
                    },
                )
                .key("voiceover-open-voices"),
            );
    } else {
        let selected = state.tts.catalog.describe(&state.tts.selected_voice);
        body = voice_composer(state, p, k, true);
        body = body.key("voiceover-body");
        footer = {
            let mut row_el = row()
                .w_full()
                .px(18.0)
                .py(12.0)
                .items_center()
                .gap(8.0)
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(
                            text(format!(
                                "Voice: {}",
                                selected.unwrap_or_else(|| state.tts.selected_voice.clone())
                            ))
                            .font(caption_style())
                            .color(p.text_muted)
                            .truncate(),
                        )
                        .child(
                            text(format!(
                                "Inserts into {project_name} at the start time above."
                            ))
                            .font(style(13.0, weight::MEDIUM, 16.0))
                            .color(p.text_faint)
                            .truncate(),
                        ),
                );
            if state.tts.result.is_some() {
                let can_insert = !state.tts.inserting;
                let button = if can_insert {
                    widgets::ember_button(
                        "Insert at playhead",
                        Some(&icons::PLUS),
                        k,
                        *p,
                        |s: &mut AppState, _| {
                            s.voices_insert();
                            if s.tts.last_inserted.is_some() {
                                s.close_voiceover_dialog();
                            }
                        },
                    )
                } else {
                    widgets::ember_button(
                        "Insert at playhead",
                        Some(&icons::PLUS),
                        k,
                        *p,
                        |_, _| {},
                    )
                };
                row_el = row_el.child(button.key("voiceover-insert"));
            }
            row_el = row_el.child(
                widgets::ghost_button("Close", None, k, *p, |s: &mut AppState, _| {
                    s.close_voiceover_dialog()
                })
                .key("voiceover-close"),
            );
            row_el
        };
    }
    Dialog::new("voiceover-dialog", "Add a voiceover")
        .description("Generate a local Kokoro voiceover and add it to the project's root composition at the current playhead.")
        .open(true)
        .width(600.0)
        .fit()
        .body_padded(true)
        .footer(footer)
        .on_close(|s: &mut AppState| s.close_voiceover_dialog())
        .on_key(|s: &mut AppState, ev: &rune::KeyEvent, _tx| match ev.key {
            Key::Escape => {
                s.close_voiceover_dialog();
                true
            }
            _ => false,
        })
        .child(body)
        .build(k, layer);
}
