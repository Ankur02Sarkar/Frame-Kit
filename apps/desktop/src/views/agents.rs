//! Agents screen: connect coding-agent harnesses over ACP, manage sign-in, model catalogs and
//! diagnostics. Shared by Settings and Onboarding.

use framekit_core::tokens::{font_size, radius, weight};
use rune::{Color, El, FileDialogOptions, Icon, TextStyle, Tx, col, el, row, text};
use rune_kit::Kit;

use crate::agent::{ConfigOption, HarnessCard};
use crate::icons;
use crate::state::{AppState, ToastKind};
use crate::theme::Palette;
use crate::views::widgets::{self, body_style, caption_style, label_style, style};
use crate::views::{page_column, page_heading, scroll_page};

pub fn state_label(state: &str) -> &'static str {
    match state {
        "ready" => "Ready",
        "signed_out" => "Sign-in needed",
        "outdated" => "Outdated",
        "missing" => "Not installed",
        "checking" => "Checking",
        "error" => "Error",
        _ => "Unknown",
    }
}

pub fn state_colors(state: &str, p: &Palette) -> (Color, Color) {
    match state {
        "ready" => (p.success.alpha(0.16), p.success),
        "signed_out" => (p.warning.alpha(0.16), p.warning),
        "outdated" => (p.danger.alpha(0.14), p.danger),
        "missing" => (p.surface_overlay, p.text_muted),
        "error" => (p.danger.alpha(0.14), p.danger),
        _ => (p.surface_overlay, p.accent),
    }
}

pub fn status_pill(card: &HarnessCard, p: &Palette) -> El {
    let (fill, ink) = state_colors(&card.state, p);
    let label = if card.sign_in_active {
        "Waiting for sign-in"
    } else {
        state_label(&card.state)
    };
    widgets::pill(p, fill, ink, label)
}

fn harness_icon(card: &HarnessCard) -> &'static Icon {
    match card.id.as_str() {
        "opencode" => &icons::FILM,
        "claude" => &icons::SPARKLE,
        "antigravity" => &icons::AGENTS,
        "codex" => &icons::AGENTS,
        _ => &icons::AGENTS,
    }
}

fn model_preview(state: &AppState, card: &HarnessCard) -> Option<String> {
    if card.state != "ready" && card.model_count == 0 {
        return None;
    }
    let current = state
        .agent_ui
        .catalog
        .as_ref()
        .filter(|catalog| catalog.harness == card.id)
        .and_then(|catalog| {
            catalog
                .config_options
                .iter()
                .find(|option| option.category.as_deref() == Some("model") || option.id == "model")
                .map(model_option_label)
        })
        .or_else(|| card.current_model.clone());
    match (card.model_count, current) {
        (count, Some(label)) if count > 0 => Some(format!("{count} models · current: {label}")),
        (count, _) if count > 0 => Some(format!("{count} models")),
        _ => None,
    }
}

pub fn model_option_label(option: &ConfigOption) -> String {
    let current = option.current_string();
    option
        .options
        .iter()
        .find(|choice| choice.value == current)
        .map(|choice| choice.name.clone())
        .unwrap_or(current)
}

pub fn view(state: &AppState, p: &Palette, k: &Kit) -> El {
    let ui = &state.agent_ui;
    let mut page = page_column()
        .child(
            row()
                .w_full()
                .items_end()
                .justify_between()
                .gap(16.0)
                .child(
                    page_heading(
                        p,
                        "Agents",
                        Some(
                            "Connect the coding-agent harness you already use. Framekit talks to it over ACP and never sees your sign-in credentials.",
                        ),
                    )
                    .grow(1.0)
                    .min_w(0.0),
                )
                .child(
                    widgets::secondary_button(
                        if ui.scanning { "Checking…" } else { "Recheck all" },
                        Some(&icons::REFRESH),
                        k,
                        *p,
                        |s: &mut AppState, _| s.agent_refresh_cards(),
                    )
                    .key("agents-recheck"),
                ),
        )
        .child(auth_note(p));

    if let Some(error) = &ui.agents_error {
        page = page.child(
            row()
                .key("agents-error")
                .w_full()
                .padding(12.0)
                .radius(radius::MD)
                .fill(p.danger.alpha(0.12))
                .border(1.0, p.danger.alpha(0.35))
                .items_center()
                .gap(9.0)
                .child(icons::render(&icons::WARNING, 15.0, p.danger))
                .child(
                    text(error)
                        .grow(1.0)
                        .min_w(0.0)
                        .wrap()
                        .font(caption_style())
                        .color(p.danger),
                ),
        );
    }
    if let Some(notice) = &ui.notice {
        page = page.child(
            row()
                .key("agents-notice")
                .w_full()
                .padding(12.0)
                .radius(radius::MD)
                .fill(p.accent_soft)
                .border(1.0, p.accent.alpha(0.35))
                .items_center()
                .gap(9.0)
                .child(icons::render(&icons::INFO, 15.0, p.accent))
                .child(
                    text(notice)
                        .grow(1.0)
                        .min_w(0.0)
                        .wrap()
                        .font(caption_style())
                        .color(p.text),
                ),
        );
    }

    if ui.cards.is_empty() {
        page = page.child(
            widgets::shadow_card(p)
                .key("agents-empty")
                .w_full()
                .padding(24.0)
                .items_center()
                .gap(8.0)
                .child(
                    text(if ui.scanning || ui.pending_requests > 0 {
                        "Checking installed harnesses…"
                    } else {
                        "No harness status yet"
                    })
                    .font(style(font_size::TITLE, weight::SEMIBOLD, 24.0))
                    .color(p.text),
                )
                .child(
                    text("Framekit searches your PATH and common install folders, then asks each harness for its version and models.")
                        .w(520.0)
                        .wrap()
                        .align(rune::Align::Center)
                        .font(caption_style())
                        .color(p.text_muted),
                )
                .child(
                    widgets::secondary_button(
                        "Scan for harnesses",
                        Some(&icons::REFRESH),
                        k,
                        *p,
                        |s: &mut AppState, _| s.agent_refresh_cards(),
                    )
                    .key("agents-scan"),
                ),
        );
    } else {
        for card in &ui.cards {
            page = page.child(card_view(state, card, p, k));
        }
    }

    page = page.child(
        row()
            .w_full()
            .padding(4.0)
            .items_center()
            .gap(8.0)
            .child(el().size(6.0, 6.0).radius(3.0).fill(p.accent_2))
            .child(
                text("More ACP harnesses (from the ACP registry) and HyperFrames skills arrive in Phase 4.")
                    .font(caption_style())
                    .color(p.text_faint),
            ),
    );
    scroll_page(page)
}

fn auth_note(p: &Palette) -> El {
    row()
        .key("agents-auth-note")
        .w_full()
        .padding(12.0)
        .radius(radius::MD)
        .fill(p.surface_raised)
        .border(1.0, p.border)
        .items_center()
        .gap(10.0)
        .child(icons::render(&icons::LOCK, 15.0, p.accent_2))
        .child(
            text("Sign-in always happens in your Terminal with the harness's own command. Credentials stay with OpenCode, Claude Code, Antigravity or Codex — Framekit stores only your path and model preferences.")
                .grow(1.0)
                .min_w(0.0)
                .wrap()
                .font(caption_style())
                .color(p.text_muted),
        )
}

fn card_view(state: &AppState, card: &HarnessCard, p: &Palette, k: &Kit) -> El {
    let id = card.id.clone();
    let mut header_meta = row().items_center().gap(6.0);
    if let Some(version) = &card.version {
        header_meta = header_meta.child(widgets::meta_chip(&format!("v{version}"), p));
    }
    if card.installed {
        header_meta = header_meta.child(widgets::meta_chip(
            &format!("tested ≥ {}", card.minimum_version),
            p,
        ));
    }
    if let Some(preview) = model_preview(state, card) {
        header_meta = header_meta.child(widgets::meta_chip(&preview, p));
    }
    if let Some(labels) = card.account_labels.first() {
        header_meta = header_meta.child(widgets::meta_chip(&format!("Account: {labels}"), p));
    }

    let mut details = col().grow(1.0).min_w(0.0).gap(4.0).child(
        row()
            .items_center()
            .gap(8.0)
            .child(
                text(&card.name)
                    .key(format!("agent-name-{}", card.id))
                    .font(style(18.0, weight::SEMIBOLD, 24.0))
                    .color(p.text),
            )
            .child(header_meta),
    );
    details = details.child(
        text(&card.description)
            .font(caption_style())
            .color(p.text_muted)
            .wrap(),
    );
    if card.installed
        && let Some(path) = &card.path
    {
        details = details.child(
            text(path)
                .key(format!("agent-path-{}", card.id))
                .font(
                    TextStyle::new(font_size::CAPTION, weight::MEDIUM)
                        .lh(15.0)
                        .mono(),
                )
                .color(p.text_faint)
                .truncate(),
        );
    }
    details = details.child(
        text(&card.status_message)
            .key(format!("agent-status-message-{}", card.id))
            .font(label_style())
            .color(crate::views::agents::state_colors(&card.state, p).1)
            .wrap(),
    );
    if let Some(error) = &card.catalog_error {
        let retry = card
            .next_retry_at
            .as_deref()
            .map(|at| format!(" · next retry {at}"))
            .unwrap_or_default();
        details = details.child(
            text(format!("{error}{retry}"))
                .font(caption_style())
                .color(p.warning)
                .wrap(),
        );
    }
    if let Some(sign_in) = &card.sign_in_command
        && (card.state == "signed_out" || card.sign_in_active)
    {
        details = details.child(
            text(format!("Sign-in command: {sign_in}"))
                .font(
                    TextStyle::new(font_size::CAPTION, weight::MEDIUM)
                        .lh(15.0)
                        .mono(),
                )
                .color(p.text_faint),
        );
    }

    let mut card_col = widgets::shadow_card(p)
        .key(format!("agent-card-{}", card.id))
        .w_full()
        .padding(16.0)
        .gap(12.0)
        .child(
            row()
                .w_full()
                .items_start()
                .gap(12.0)
                .child(
                    el().size(42.0, 42.0)
                        .shrink()
                        .radius(radius::MD)
                        .fill(p.surface_overlay)
                        .center()
                        .child(icons::render(harness_icon(card), 19.0, p.accent)),
                )
                .child(details)
                .child(status_pill(card, p)),
        );

    card_col = card_col.child(actions_row(card, p, k, &id));

    if state.agent_ui.expanded_diagnostics.as_deref() == Some(card.id.as_str()) {
        let diag = state.agent_card_diagnostics(card);
        let copy_text = diag.clone();
        let mut block = col()
            .key(format!("agent-diagnostics-{}", card.id))
            .w_full()
            .padding(12.0)
            .radius(radius::MD)
            .fill(p.surface_raised)
            .border(1.0, p.border)
            .gap(4.0)
            .child(
                row()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap(8.0)
                    .child(
                        text("DIAGNOSTICS")
                            .font(style(font_size::CAPTION, weight::SEMIBOLD, 14.0).tracking(1.1))
                            .color(p.text_faint),
                    )
                    .child(
                        widgets::ghost_button(
                            "Copy diagnostics",
                            Some(&icons::COPY),
                            k,
                            *p,
                            move |s: &mut AppState, tx: &mut Tx| {
                                tx.copy(&copy_text);
                                s.push_toast(
                                    ToastKind::Success,
                                    "Diagnostics copied",
                                    Some("Harness diagnostics are on your clipboard.".into()),
                                );
                            },
                        )
                        .key(format!("agent-copy-diagnostics-{}", card.id)),
                    ),
            );
        for line in diag.lines() {
            block = block.child(
                text(line)
                    .font(
                        TextStyle::new(font_size::CAPTION, weight::REGULAR)
                            .lh(16.0)
                            .mono(),
                    )
                    .color(p.text_muted)
                    .wrap(),
            );
        }
        card_col = card_col.child(block);
    }
    card_col
}

fn actions_row(card: &HarnessCard, p: &Palette, k: &Kit, id: &str) -> El {
    let mut actions = row()
        .key(format!("agent-actions-{id}"))
        .w_full()
        .items_center()
        .gap(6.0)
        .flex_wrap();

    if card.sign_in_active {
        actions = actions
            .child(
                widgets::secondary_button(
                    "Waiting for sign-in…",
                    Some(&icons::REFRESH),
                    k,
                    *p,
                    |_, _| {},
                )
                .disabled(true)
                .key(format!("agent-signin-active-{id}")),
            )
            .child(
                widgets::secondary_button("Cancel", None, k, *p, {
                    let id = id.to_string();
                    move |s: &mut AppState, _| s.agent_cancel_sign_in(&id)
                })
                .key(format!("agent-cancel-signin-{id}")),
            );
    } else if card.state == "signed_out" && card.can_sign_in {
        actions = actions.child(
            widgets::ember_button("Connect in Terminal", Some(&icons::DOWNLOAD), k, *p, {
                let id = id.to_string();
                move |s: &mut AppState, _| s.agent_sign_in(&id)
            })
            .key(format!("agent-signin-{id}")),
        );
    } else if card.state == "signed_out" && card.sign_in_command.is_some() {
        actions = actions.child(
            widgets::ember_button("How to sign in", Some(&icons::INFO), k, *p, {
                let id = id.to_string();
                move |s: &mut AppState, _| s.agent_sign_in(&id)
            })
            .key(format!("agent-signin-{id}")),
        );
    }
    if card.state == "ready" {
        actions = actions
            .child(
                widgets::secondary_button("Refresh models", Some(&icons::REFRESH), k, *p, {
                    let id = id.to_string();
                    move |s: &mut AppState, _| s.agent_refresh_models(&id)
                })
                .key(format!("agent-refresh-models-{id}")),
            )
            .child(
                widgets::ghost_button(
                    "Open in chat",
                    Some(&icons::ARROW_RIGHT),
                    k,
                    *p,
                    |s: &mut AppState, _| {
                        if s.selected.is_some() {
                            s.navigate(framekit_core::settings::Screen::Project);
                        } else if let Some(project) = s.projects.first().cloned() {
                            s.open_project(project.id());
                        } else {
                            s.push_toast(
                                ToastKind::Info,
                                "Create a video first",
                                Some("Open or create a project to chat with your agent.".into()),
                            );
                        }
                    },
                )
                .key(format!("agent-open-chat-{id}")),
            );
    }
    if card.state == "outdated" {
        let command = card.update_command.clone();
        actions = actions.child(
            widgets::ember_button(
                "Copy update command",
                Some(&icons::COPY),
                k,
                *p,
                move |s: &mut AppState, tx: &mut Tx| {
                    tx.copy(&command);
                    s.push_toast(
                        ToastKind::Success,
                        "Update command copied",
                        Some(command.clone()),
                    );
                },
            )
            .key(format!("agent-copy-update-{id}")),
        );
    }
    if card.state == "missing" {
        let command = card.install_command.clone();
        actions = actions.child(
            widgets::ember_button(
                "Copy install command",
                Some(&icons::COPY),
                k,
                *p,
                move |s: &mut AppState, tx: &mut Tx| {
                    tx.copy(&command);
                    s.push_toast(
                        ToastKind::Success,
                        "Install command copied",
                        Some(command.clone()),
                    );
                },
            )
            .key(format!("agent-copy-install-{id}")),
        );
    }
    if let Some(sign_in) = &card.sign_in_command {
        let sign_in = sign_in.clone();
        actions = actions.child(
            widgets::ghost_button(
                "Copy sign-in",
                None,
                k,
                *p,
                move |s: &mut AppState, tx: &mut Tx| {
                    tx.copy(&sign_in);
                    s.push_toast(
                        ToastKind::Success,
                        "Sign-in command copied",
                        Some(sign_in.clone()),
                    );
                },
            )
            .key(format!("agent-copy-signin-{id}")),
        );
    }

    actions = actions.child(
        widgets::secondary_button("Recheck", None, k, *p, |s: &mut AppState, _| {
            s.agent_refresh_cards()
        })
        .key(format!("agent-refresh-{id}")),
    );
    if card.can_locate {
        actions = actions.child(
            widgets::ghost_button("Locate…", Some(&icons::FOLDER), k, *p, {
                let id = id.to_string();
                let name = card.name.clone();
                move |s: &mut AppState, tx: &mut Tx| {
                    open_locate_picker(s, &id, &name, tx);
                }
            })
            .key(format!("agent-locate-{id}")),
        );
    }
    if card.docs_url.starts_with("http") {
        let url = card.docs_url.clone();
        actions = actions.child(
            widgets::ghost_button("Docs", None, k, *p, move |s: &mut AppState, tx: &mut Tx| {
                if let Err(error) = tx.open_url(&url) {
                    s.push_toast(
                        ToastKind::Error,
                        "Could not open docs",
                        Some(error.to_string()),
                    );
                }
            })
            .key(format!("agent-docs-{id}")),
        );
    }
    if card.can_logout {
        actions = actions.child(
            widgets::ghost_button("Sign out", None, k, *p, {
                let id = id.to_string();
                move |s: &mut AppState, _| s.agent_logout(&id)
            })
            .key(format!("agent-logout-{id}")),
        );
    }
    actions.child(
        widgets::ghost_button("Diagnostics", None, k, *p, {
            let id = id.to_string();
            move |s: &mut AppState, _| s.agent_toggle_diagnostics(&id)
        })
        .key(format!("agent-diagnostics-toggle-{id}")),
    )
}

fn open_locate_picker(state: &AppState, id: &str, name: &str, tx: &mut Tx) {
    let options = FileDialogOptions {
        title: format!("Locate {name} executable"),
        directory: state
            .agent_card(id)
            .and_then(|card| card.path.as_ref())
            .and_then(|path| {
                std::path::Path::new(path)
                    .parent()
                    .map(|dir| dir.to_path_buf())
            }),
        confirm_label: Some("Use executable".into()),
        ..FileDialogOptions::default()
    };
    let id = id.to_string();
    tx.open_files(options, move |s: &mut AppState, result, _tx| match result {
        Ok(Some(paths)) => {
            if let Some(path) = paths.into_iter().next() {
                s.agent_locate(&id, Some(path.display().to_string()));
            }
        }
        Ok(None) => {}
        Err(error) => {
            s.push_toast(
                ToastKind::Error,
                "Could not open file picker",
                Some(error.to_string()),
            );
        }
    });
}

/// Compact Agent section embedded in Settings.
pub fn settings_section(state: &AppState, p: &Palette, k: &Kit) -> El {
    let mut list = col().key("settings-agents").w_full().gap(8.0);
    if state.agent_ui.cards.is_empty() {
        list = list.child(
            text(if state.agent_ui.scanning {
                "Checking installed harnesses…"
            } else {
                "Open Agents to scan for installed harnesses."
            })
            .font(caption_style())
            .color(p.text_muted),
        );
    } else {
        for card in &state.agent_ui.cards {
            let mut line = row()
                .w_full()
                .items_center()
                .gap(8.0)
                .padding(9.0)
                .radius(radius::SM)
                .fill(p.surface_raised)
                .border(1.0, p.border)
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(1.0)
                        .child(
                            text(&card.name)
                                .font(style(font_size::LABEL, weight::SEMIBOLD, 17.0))
                                .color(p.text),
                        )
                        .child(
                            text(
                                card.version
                                    .as_ref()
                                    .map(|version| format!("v{version} · {}", card.status_message))
                                    .unwrap_or_else(|| card.status_message.clone()),
                            )
                            .font(caption_style())
                            .color(p.text_muted)
                            .truncate(),
                        ),
                )
                .child(status_pill(card, p));
            if card.sign_in_active {
                line = line.child(
                    widgets::secondary_button("Cancel sign-in", None, k, *p, {
                        let id = card.id.clone();
                        move |s: &mut AppState, _| s.agent_cancel_sign_in(&id)
                    })
                    .key(format!("settings-agent-cancel-{}", card.id)),
                );
            } else if card.state == "signed_out" && card.can_sign_in {
                line = line.child(
                    widgets::secondary_button("Sign in…", None, k, *p, {
                        let id = card.id.clone();
                        move |s: &mut AppState, _| s.agent_sign_in(&id)
                    })
                    .key(format!("settings-agent-signin-{}", card.id)),
                );
            }
            list = list.child(line);
        }
    }
    widgets::shadow_card(p)
        .key("settings-agents-card")
        .w_full()
        .padding(18.0)
        .gap(11.0)
        .child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .gap(12.0)
                .child(
                    col()
                        .gap(3.0)
                        .child(
                            text("Agents")
                                .font(style(16.0, weight::SEMIBOLD, 22.0))
                                .color(p.text),
                        )
                        .child(
                            text("Coding-agent harnesses connected over ACP. Credentials stay with each harness.")
                                .font(caption_style())
                                .color(p.text_muted)
                                .wrap(),
                        ),
                )
                .child(
                    widgets::secondary_button(
                        "Manage agents",
                        Some(&icons::ARROW_RIGHT),
                        k,
                        *p,
                        |s: &mut AppState, _| s.go_to_agents(),
                    )
                    .key("settings-manage-agents"),
                ),
        )
        .child(list)
}

// Keep body_style referenced for shared typography helpers in future sections.
#[allow(dead_code)]
fn _body_style() -> TextStyle {
    body_style()
}
