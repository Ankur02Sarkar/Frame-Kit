//! Workspace agent dock: harness/model header, chat timeline, permission cards, composer and
//! the searchable model picker dialog.

use framekit_core::tokens::{font_size, layout, radius, weight};
use rune::{
    Color, Cursor, El, Key, KeyEvent, Phase, ScrollSpec, TextStyle, Tx, col, el, row, text,
};
use rune_kit::{Dialog, Kit, Menu, MenuItem, TextArea, TextInput};

use crate::agent::{ConfigOption, HarnessCard, PermissionOptionDto};
use crate::agent_state::{AgentDock, ChatItem, PermissionRequestUi};
use crate::icons;
use crate::state::{AppState, ToastKind};
use crate::theme::Palette;
use crate::views::agents;
use crate::views::widgets::{self, caption_style, label_style, style};

/// Width of the divider + drag handle strip between the main workspace and the dock.
pub const HANDLE_W: f32 = 6.0;

pub fn dock_width(state: &AppState) -> f32 {
    state
        .settings
        .agent_dock_width
        .clamp(layout::AGENT_DOCK_WIDTH_MIN, layout::AGENT_DOCK_WIDTH_MAX)
}

pub fn frame_width(state: &AppState) -> f32 {
    dock_width(state) + HANDLE_W
}

/// Draggable divider immediately to the left of the dock. Dragging left widens the dock.
pub fn resize_handle(state: &AppState, p: &Palette) -> El {
    let _ = state;
    row()
        .key("agent-dock-resize")
        .w(HANDLE_W)
        .h_full()
        .shrink()
        .items_stretch()
        .cursor(Cursor::ResizeEw)
        .role("separator")
        .label("Resize agent dock")
        .focusable(true)
        .on_drag(|s: &mut AppState, drag, _tx| {
            let Some(dock) = &mut s.agent_ui.dock else {
                return;
            };
            match drag.phase {
                Phase::Down => {
                    dock.resize_start = Some(s.settings.agent_dock_width);
                }
                Phase::Move => {
                    if let Some(start) = dock.resize_start {
                        let next = (start - drag.dx)
                            .clamp(layout::AGENT_DOCK_WIDTH_MIN, layout::AGENT_DOCK_WIDTH_MAX);
                        s.settings.agent_dock_width = next;
                    }
                }
                Phase::Up => {
                    dock.resize_start = None;
                    s.settings.agent_dock_width = s
                        .settings
                        .agent_dock_width
                        .round()
                        .clamp(layout::AGENT_DOCK_WIDTH_MIN, layout::AGENT_DOCK_WIDTH_MAX);
                    s.persist_settings();
                }
            }
        })
        .child(
            el().key("agent-dock-divider")
                .w(1.0)
                .h_full()
                .fill(p.border),
        )
        .child(el().w(5.0).h_full().fill(Color::TRANSPARENT))
}

pub fn view(state: &AppState, p: &Palette, k: &Kit, layer: &mut Vec<El>) -> El {
    let Some(dock) = &state.agent_ui.dock else {
        return col().key("agent-dock-missing");
    };
    let header = header(state, dock, p, k, layer);
    let options = options_row(state, dock, p, k, layer);
    let body = chat_body(state, dock, p, k);
    let composer = composer(state, dock, p, k);
    let changed = state
        .workspace
        .as_ref()
        .map(|ws| ws.changed_files.clone())
        .unwrap_or_default();

    let mut dock_col = col()
        .key("agent-dock")
        .w(dock_width(state))
        .h_full()
        .shrink()
        .min_h(0.0)
        .fill(p.surface)
        .child(header)
        .child(el().w_full().h(1.0).shrink().fill(p.border))
        .child(options);
    if !changed.is_empty() {
        dock_col = dock_col.child(
            row()
                .key("dock-project-updated")
                .w_full()
                .px(12.0)
                .py(7.0)
                .items_center()
                .gap(6.0)
                .fill(p.accent_soft.alpha(0.5))
                .child(icons::render(&icons::CHECK, 12.0, p.accent))
                .child(
                    text(format!("Project updated · {}", changed.join(", ")))
                        .font(caption_style())
                        .color(p.text_muted)
                        .grow(1.0)
                        .min_w(0.0)
                        .truncate(),
                ),
        );
    }
    dock_col.child(body).child(composer)
}

fn header(state: &AppState, dock: &AgentDock, p: &Palette, k: &Kit, layer: &mut Vec<El>) -> El {
    let selected_harness = dock.harness.clone();
    let selected_card = selected_harness
        .as_deref()
        .and_then(|id| state.agent_card(id));
    let title = selected_card
        .map(|card| card.name.clone())
        .or_else(|| selected_harness.clone())
        .unwrap_or_else(|| "No agent".into());
    let (dot_color, status_text) = match selected_card {
        Some(card) if card.is_ready() => (p.success, "Ready".to_string()),
        Some(card) if card.sign_in_active => (p.accent, "Signing in…".into()),
        Some(card) => (
            agents::state_colors(&card.state, p).1,
            agents::state_label(&card.state).to_string(),
        ),
        None => (p.text_faint, "Choose a harness".into()),
    };

    let trigger = row()
        .key("dock-harness-trigger")
        .h(30.0)
        .grow(1.0)
        .min_w(0.0)
        .px(8.0)
        .items_center()
        .gap(7.0)
        .radius(radius::SM)
        .fill(p.surface_raised)
        .border(1.0, p.border)
        .cursor(Cursor::Pointer)
        .focusable(true)
        .role("button")
        .label(format!("Change harness · {title} · {status_text}"))
        .on_press(|s: &mut AppState, _tx: &mut Tx| s.agent_toggle_harness_menu())
        .child(el().size(7.0, 7.0).shrink().radius(3.5).fill(dot_color))
        .child(
            text(&title)
                .key("dock-harness-name")
                .grow(1.0)
                .min_w(0.0)
                .font(style(font_size::LABEL, weight::SEMIBOLD, 17.0))
                .color(p.text)
                .truncate(),
        )
        .child(icons::render(&icons::CHEVRON_DOWN, 13.0, p.text_muted));

    let mut menu = Menu::new("dock-harness-menu")
        .trigger(trigger)
        .open(dock.harness_menu_open)
        .min_width(280.0)
        .max_width(340.0)
        .on_close(|s: &mut AppState| s.agent_close_harness_menu());
    if state.agent_ui.cards.is_empty() {
        menu = menu.item(
            MenuItem::new(if state.agent_ui.scanning {
                "Checking installed harnesses…"
            } else {
                "Scan for harnesses in Agents"
            })
            .key("dock-harness-none"),
        );
    } else {
        for card in &state.agent_ui.cards {
            let id = card.id.clone();
            let selected = selected_harness.as_deref() == Some(card.id.as_str());
            let description = format!(
                "{} · {}",
                agents::state_label(&card.state),
                if card.model_count > 0 {
                    format!("{} models", card.model_count)
                } else {
                    card.status_message.clone()
                }
            );
            menu = menu.item(
                MenuItem::new(&card.name)
                    .key(format!("dock-harness-option-{}", card.id))
                    .description(description)
                    .selected(selected)
                    .on_select(move |s: &mut AppState| s.agent_select_harness(&id)),
            );
        }
    }
    let trigger = menu.build(k, layer);

    let refresh = widgets::icon_action(
        &icons::REFRESH,
        "Refresh models",
        rune_kit::IconButtonVariant::Ghost,
        k,
        |s: &mut AppState, _| {
            if let Some(harness) = s
                .agent_ui
                .dock
                .as_ref()
                .and_then(|dock| dock.harness.clone())
            {
                s.agent_refresh_models(&harness);
            }
        },
    )
    .key("dock-refresh-models");

    let new_session = widgets::icon_action(
        &icons::PLUS,
        "New session",
        rune_kit::IconButtonVariant::Ghost,
        k,
        |s: &mut AppState, _| s.agent_new_session(),
    )
    .key("dock-new-session");

    let collapse = widgets::icon_action(
        &icons::COLLAPSE,
        "Collapse agent dock (Cmd+J)",
        rune_kit::IconButtonVariant::Ghost,
        k,
        |s: &mut AppState, _| s.agent_toggle_dock(),
    )
    .key("dock-collapse");

    row()
        .key("dock-header")
        .w_full()
        .h(48.0)
        .shrink()
        .px(10.0)
        .items_center()
        .gap(2.0)
        .child(trigger)
        .child(refresh)
        .child(new_session)
        .child(collapse)
}

fn options_row(
    state: &AppState,
    dock: &AgentDock,
    p: &Palette,
    k: &Kit,
    layer: &mut Vec<El>,
) -> El {
    let card_ready = dock
        .harness
        .as_deref()
        .and_then(|id| state.agent_card(id))
        .is_some_and(HarnessCard::is_ready);
    if !card_ready {
        return row().key("dock-options-empty");
    }
    let model_label = dock
        .model_option()
        .map(agents::model_option_label)
        .or_else(|| dock.model.clone())
        .unwrap_or_else(|| "Choose model".into());
    let options_width = (dock_width(state) - 20.0).max(120.0);
    let model_max_chars = (((options_width - 52.0).max(76.0)) / 8.2).floor() as usize;
    let model_button_label =
        truncate_text(&format!("Model · {model_label}"), model_max_chars.max(12));
    let model_button = widgets::secondary_button(
        &model_button_label,
        Some(&icons::CHEVRON_DOWN),
        k,
        *p,
        |s: &mut AppState, _| s.agent_toggle_model_picker(),
    )
    .key("dock-model-picker");

    let mut row_options = row()
        .key("dock-options")
        .w_full()
        .px(10.0)
        .pb(8.0)
        .items_center()
        .gap(6.0)
        .flex_wrap()
        .child(model_button);

    for option in dock.dependent_options() {
        if option.option_type == "boolean" {
            let id = option.id.clone();
            let next = !option.current_bool();
            let label = format!("{}: {}", option.short_name(), option.current_label());
            row_options = row_options.child(
                widgets::selected_button(&label, option.current_bool(), *p, move |s, _| {
                    s.agent_set_config_option(&id, serde_json::Value::Bool(next));
                })
                .key(format!("dock-option-{}", option.id)),
            );
            continue;
        }
        let trigger = widgets::secondary_button(
            &format!("{}: {} ▾", option.short_name(), short_label(option)),
            None,
            k,
            *p,
            {
                let id = option.id.clone();
                move |s: &mut AppState, _| s.agent_toggle_option_menu(&id)
            },
        )
        .key(format!("dock-option-trigger-{}", option.id));
        let open = dock.option_menu_open.as_deref() == Some(option.id.as_str());
        let mut menu = Menu::new(format!("dock-option-menu-{}", option.id))
            .trigger(trigger)
            .open(open)
            .min_width(200.0)
            .max_width(280.0)
            .on_close(|s: &mut AppState| s.agent_close_option_menu());
        let current = option.current_string();
        for choice in &option.options {
            if let Some(group) = &choice.group {
                let _ = group;
            }
            let id = option.id.clone();
            let value = choice.value.clone();
            menu = menu.item(
                MenuItem::new(&choice.name)
                    .key(format!(
                        "dock-option-{}-choice-{}",
                        option.id,
                        key_safe(&choice.value)
                    ))
                    .selected(current == choice.value)
                    .description(choice.group.clone().unwrap_or_default())
                    .on_select(move |s: &mut AppState| {
                        s.agent_set_config_option(&id, serde_json::Value::String(value.clone()));
                    }),
            );
        }
        row_options = row_options.child(menu.build(k, layer));
    }
    row_options
}

fn short_label(option: &ConfigOption) -> String {
    agents::model_option_label(option)
}

fn key_safe(value: &str) -> String {
    value
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.') {
                ch
            } else {
                '-'
            }
        })
        .collect()
}

fn chat_body(state: &AppState, dock: &AgentDock, p: &Palette, k: &Kit) -> El {
    let mut chat = col()
        .key("dock-chat")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(12.0)
        .px(12.0)
        .py(12.0)
        .scroll(ScrollSpec { stick_bottom: true });

    let card = dock.harness.as_deref().and_then(|id| state.agent_card(id));
    if dock.items.is_empty() && !dock.running {
        return chat.child(match card {
            Some(card) if card.is_ready() => ready_empty_state(dock, card, p, k),
            Some(card) => {
                let mut blocked = build_blocked_state(state, dock, card, p, k);
                if let Some(error) = &dock.error {
                    blocked = blocked.child(widgets::field_error(error, p).key("dock-error"));
                }
                blocked
            }
            None => {
                let mut empty = empty_card(
                    p,
                    "Connect an agent",
                    if let Some(error) = &state.agent_ui.agents_error {
                        error.as_str()
                    } else if state.agent_ui.scanning || state.agent_ui.pending_requests > 0 {
                        "Checking installed harnesses…"
                    } else {
                        "Open Agents to scan for OpenCode, Claude Code, Antigravity or Codex."
                    },
                )
                .child(
                    widgets::ember_button(
                        "Open Agents",
                        Some(&icons::AGENTS),
                        k,
                        *p,
                        |s: &mut AppState, _tx: &mut Tx| s.go_to_agents(),
                    )
                    .key("dock-open-agents"),
                );
                if let Some(error) = &dock.error {
                    empty = empty.child(widgets::field_error(error, p).key("dock-error"));
                }
                empty
            }
        });
    }

    for (index, item) in dock.items.iter().enumerate() {
        chat = chat.child(chat_item(index, item, p, k));
    }

    if dock.running {
        chat = chat.child(
            row()
                .key("dock-working")
                .items_center()
                .gap(7.0)
                .child(el().size(6.0, 6.0).radius(3.0).fill(p.accent))
                .child(
                    text(if dock.stopping {
                        "Stopping…"
                    } else {
                        "Agent is working…"
                    })
                    .font(caption_style())
                    .color(p.text_muted),
                ),
        );
    }

    match card {
        Some(card) if !card.is_ready() => {
            chat = chat.child(
                row()
                    .key("dock-chat-blocked")
                    .w_full()
                    .padding(9.0)
                    .radius(radius::SM)
                    .fill(p.warning.alpha(0.12))
                    .border(1.0, p.warning.alpha(0.3))
                    .items_center()
                    .gap(8.0)
                    .child(
                        text(format!(
                            "{} is not connected. Open Agents to reconnect before sending more messages.",
                            card.name
                        ))
                        .grow(1.0)
                        .min_w(0.0)
                        .wrap()
                        .font(caption_style())
                        .color(p.text_muted),
                    )
                    .child(
                        widgets::ghost_button("Open Agents", None, k, *p, |s: &mut AppState, _tx: &mut Tx| {
                            s.go_to_agents()
                        })
                        .key("dock-chat-open-agents"),
                    ),
            );
        }
        None => {
            chat = chat.child(
                row()
                    .key("dock-chat-blocked")
                    .w_full()
                    .padding(9.0)
                    .radius(radius::SM)
                    .fill(p.surface_raised)
                    .border(1.0, p.border)
                    .child(
                        text("Checking installed harnesses…")
                            .grow(1.0)
                            .min_w(0.0)
                            .wrap()
                            .font(caption_style())
                            .color(p.text_muted),
                    ),
            );
        }
        _ => {}
    }

    if dock.restored
        && let Some(notice) = &dock.notice
    {
        chat = chat.child(
            row()
                .key("dock-notice")
                .w_full()
                .padding(9.0)
                .radius(radius::SM)
                .fill(p.warning.alpha(0.12))
                .border(1.0, p.warning.alpha(0.3))
                .child(
                    text(notice)
                        .grow(1.0)
                        .min_w(0.0)
                        .wrap()
                        .font(caption_style())
                        .color(p.warning),
                ),
        );
    }

    if let Some(permission) = dock.current_permission() {
        chat = chat.child(permission_card(
            permission,
            dock.responding_permission.is_some(),
            p,
            k,
        ));
    }

    if let Some(error) = &dock.error
        && !dock
            .items
            .iter()
            .any(|item| matches!(item, ChatItem::Error { message, .. } if message == error))
    {
        chat = chat.child(widgets::field_error(error, p).key("dock-error"));
    }

    chat
}

fn empty_card(p: &Palette, title: &str, detail: &str) -> El {
    col()
        .key("dock-state-card")
        .w_full()
        .gap(9.0)
        .padding(14.0)
        .radius(radius::MD)
        .fill(p.surface_raised)
        .border(1.0, p.border)
        .child(
            text(title)
                .font(style(16.0, weight::SEMIBOLD, 22.0))
                .color(p.text),
        )
        .child(
            text(detail)
                .font(caption_style())
                .color(p.text_muted)
                .wrap(),
        )
}

fn ready_empty_state(dock: &AgentDock, card: &HarnessCard, p: &Palette, k: &Kit) -> El {
    let mut empty = col()
        .key("dock-empty")
        .w_full()
        .gap(10.0)
        .padding(4.0)
        .child(
            row()
                .items_center()
                .gap(8.0)
                .child(
                    el().size(30.0, 30.0)
                        .radius(radius::MD)
                        .fill(p.accent_soft)
                        .center()
                        .child(icons::render(&icons::SPARKLE, 15.0, p.accent)),
                )
                .child(
                    text(format!("Chat with {}", card.name))
                        .font(style(16.0, weight::SEMIBOLD, 22.0))
                        .color(p.text),
                ),
        )
        .child(
            text("Describe the video you want. The agent edits this project's files directly, and the preview refreshes when it renders.")
                .font(caption_style())
                .color(p.text_muted)
                .wrap(),
        );
    if let Some(notice) = &dock.notice {
        empty = empty.child(
            row()
                .key("dock-notice")
                .w_full()
                .padding(9.0)
                .radius(radius::SM)
                .fill(p.warning.alpha(0.12))
                .border(1.0, p.warning.alpha(0.3))
                .child(
                    text(notice)
                        .grow(1.0)
                        .min_w(0.0)
                        .wrap()
                        .font(caption_style())
                        .color(p.warning),
                ),
        );
    }
    empty = empty.child(
        text("SUGGESTIONS")
            .font(style(font_size::CAPTION, weight::SEMIBOLD, 14.0).tracking(1.1))
            .color(p.text_faint),
    );
    for (index, prompt) in [
        "Draft a 10-second title sequence with a bold headline",
        "Rewrite the opening scene with my brand colors",
        "Add a lower-third scene for a guest speaker",
    ]
    .into_iter()
    .enumerate()
    {
        empty = empty.child(
            widgets::secondary_button(
                prompt,
                Some(&icons::SPARKLE),
                k,
                *p,
                move |s: &mut AppState, _| {
                    if let Some(dock) = &mut s.agent_ui.dock {
                        dock.composer = rune::TextEdit::new(prompt);
                        dock.error = None;
                    }
                },
            )
            .key(format!("dock-suggestion-{index}")),
        );
    }
    empty = empty.child(
        row()
            .w_full()
            .padding(9.0)
            .radius(radius::SM)
            .fill(p.surface_raised)
            .border(1.0, p.border)
            .items_start()
            .gap(7.0)
            .child(icons::render(&icons::INFO, 13.0, p.text_faint).shrink())
            .child(
                text("The agent edits your project files directly; Framekit watches for changes and refreshes the preview.")
                    .grow(1.0)
                    .min_w(0.0)
                    .wrap()
                    .font(caption_style())
                    .color(p.text_faint),
            ),
    );
    if let Some(error) = &dock.error {
        empty = empty.child(widgets::field_error(error, p).key("dock-error"));
    }
    empty
}

fn build_blocked_state(
    state: &AppState,
    dock: &AgentDock,
    card: &HarnessCard,
    p: &Palette,
    k: &Kit,
) -> El {
    let id = card.id.clone();
    let mut block = empty_card(p, &card.name, &card.status_message).key("dock-blocked");

    if card.sign_in_active {
        block = block.child(
            row()
                .w_full()
                .padding(9.0)
                .radius(radius::SM)
                .fill(p.accent_soft)
                .child(
                    text("Finish signing in in the Terminal window that opened. Framekit will connect automatically.")
                        .grow(1.0)
                        .min_w(0.0)
                        .wrap()
                        .font(caption_style())
                        .color(p.text),
                ),
        );
        block = block.child(
            row()
                .w_full()
                .gap(6.0)
                .flex_wrap()
                .child(
                    widgets::secondary_button("Cancel sign-in", None, k, *p, {
                        let id = id.clone();
                        move |s: &mut AppState, _| s.agent_cancel_sign_in(&id)
                    })
                    .key("dock-blocked-cancel-signin"),
                )
                .child(
                    widgets::ghost_button("Open Agents", Some(&icons::AGENTS), k, *p, |s, _| {
                        s.go_to_agents()
                    })
                    .key("dock-open-agents"),
                ),
        );
        return block;
    }

    match card.state.as_str() {
        "signed_out" => {
            if card.can_sign_in {
                block = block.child(
                    widgets::ember_button("Connect in Terminal", Some(&icons::DOWNLOAD), k, *p, {
                        let id = id.clone();
                        move |s: &mut AppState, _| s.agent_sign_in(&id)
                    })
                    .key("dock-blocked-signin"),
                );
            } else if let Some(command) = &card.sign_in_command {
                let command_text = command.clone();
                block = block.child(
                    widgets::ember_button("How to sign in", Some(&icons::INFO), k, *p, {
                        let id = id.clone();
                        move |s: &mut AppState, _| s.agent_sign_in(&id)
                    })
                    .key("dock-blocked-signin"),
                );
                block = block.child(
                    widgets::ghost_button(
                        "Copy sign-in command",
                        Some(&icons::COPY),
                        k,
                        *p,
                        move |s: &mut AppState, tx: &mut Tx| {
                            tx.copy(&command_text);
                            s.push_toast(
                                ToastKind::Success,
                                "Sign-in command copied",
                                Some(command_text.clone()),
                            );
                        },
                    )
                    .key("dock-blocked-copy-signin"),
                );
            }
            block = block.child(
                text(format!(
                    "Sign in with the {} app or Terminal, then recheck. Credentials never leave the harness.",
                    card.name
                ))
                .font(caption_style())
                .color(p.text_faint)
                .wrap(),
            );
        }
        "outdated" => {
            let text_update = card.update_command.clone();
            block = block.child(
                widgets::secondary_button(
                    "Copy update command",
                    Some(&icons::COPY),
                    k,
                    *p,
                    move |s: &mut AppState, tx: &mut Tx| {
                        tx.copy(&text_update);
                        s.push_toast(
                            ToastKind::Success,
                            "Update command copied",
                            Some(text_update.clone()),
                        );
                    },
                )
                .key("dock-blocked-copy-update"),
            );
        }
        "missing" => {
            let command = card.install_command.clone();
            block = block.child(
                widgets::secondary_button(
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
                .key("dock-blocked-copy-install"),
            );
        }
        _ => {
            block = block.child(
                widgets::secondary_button("Recheck", Some(&icons::REFRESH), k, *p, |s, _| {
                    s.agent_refresh_cards()
                })
                .key("dock-blocked-recheck"),
            );
        }
    }
    if let Some(error) = &card.last_error
        && card.state != "signed_out"
    {
        block = block.child(text(error).font(caption_style()).color(p.warning).wrap());
    }
    let _ = dock;
    let _ = state;
    block.child(
        widgets::ghost_button(
            "Open Agents",
            Some(&icons::AGENTS),
            k,
            *p,
            |s: &mut AppState, _| s.go_to_agents(),
        )
        .key("dock-open-agents"),
    )
}

fn chat_item(index: usize, item: &ChatItem, p: &Palette, k: &Kit) -> El {
    match item {
        ChatItem::User {
            text: body,
            attachments,
        } => {
            let mut bubble = col()
                .key(format!("chat-user-{index}"))
                .max_w(288.0)
                .gap(4.0)
                .padding(10.0)
                .radius(radius::MD)
                .fill(p.accent_soft)
                .border(1.0, p.accent.alpha(0.28));
            if !body.is_empty() {
                bubble = bubble.child(
                    text(body)
                        .key(format!("chat-user-text-{index}"))
                        .wrap_anywhere()
                        .font(style(font_size::BODY, weight::MEDIUM, 21.0))
                        .color(p.text),
                );
            }
            if !attachments.is_empty() {
                bubble = bubble.child(
                    text(format!("Attached: {}", attachments.join(", ")))
                        .key(format!("chat-user-attachments-{index}"))
                        .font(caption_style())
                        .color(p.text_muted)
                        .wrap(),
                );
            }
            row()
                .key(format!("chat-user-row-{index}"))
                .w_full()
                .justify_end()
                .child(bubble)
        }
        ChatItem::Assistant { text: body } => col()
            .key(format!("chat-assistant-{index}"))
            .w_full()
            .gap(3.0)
            .child(
                text("AGENT")
                    .font(style(font_size::CAPTION, weight::SEMIBOLD, 14.0).tracking(1.1))
                    .color(p.text_faint),
            )
            .child(
                col()
                    .key(format!("chat-assistant-body-{index}"))
                    .w_full()
                    .child(
                        rune_kit::Markdown::new(body.as_str())
                            .key(format!("chat-assistant-md-{index}"))
                            .build(k),
                    ),
            ),
        ChatItem::Thought {
            text: body,
            expanded,
        } => {
            let preview = if *expanded {
                body.clone()
            } else {
                let first = body.lines().next().unwrap_or(body);
                truncate_text(first, 76)
            };
            col()
                .key(format!("chat-thought-{index}"))
                .w_full()
                .gap(4.0)
                .child(
                    row()
                        .key(format!("chat-thought-toggle-{index}"))
                        .w_full()
                        .items_center()
                        .gap(6.0)
                        .cursor(Cursor::Pointer)
                        .focusable(true)
                        .role("button")
                        .label(if *expanded {
                            "Hide thinking"
                        } else {
                            "Show thinking"
                        })
                        .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                            if let Some(dock) = &mut s.agent_ui.dock {
                                dock.toggle_thought(index);
                            }
                        })
                        .child(icons::render(
                            if *expanded {
                                &icons::CHEVRON_DOWN
                            } else {
                                &icons::ARROW_RIGHT
                            },
                            12.0,
                            p.text_faint,
                        ))
                        .child(text("Thinking").font(label_style()).color(p.text_muted)),
                )
                .child(
                    text(&preview)
                        .key(format!("chat-thought-text-{index}"))
                        .w_full()
                        .wrap()
                        .font(caption_style())
                        .color(p.text_faint),
                )
        }
        ChatItem::Tool {
            title,
            kind,
            status,
            raw_input,
            raw_output,
            expanded,
            ..
        } => {
            let (dot, status_label) = match status.as_str() {
                "completed" => (p.success, "Completed"),
                "failed" => (p.danger, "Failed"),
                "in_progress" => (p.accent, "Running"),
                _ => (p.text_faint, "Pending"),
            };
            let mut block = col()
                .key(format!("chat-tool-{index}"))
                .w_full()
                .gap(6.0)
                .padding(9.0)
                .radius(radius::SM)
                .fill(p.surface_raised)
                .border(1.0, p.border);
            block = block
                .child(
                    row()
                        .key(format!("chat-tool-toggle-{index}"))
                        .w_full()
                        .items_center()
                        .gap(7.0)
                        .cursor(Cursor::Pointer)
                        .focusable(true)
                        .role("button")
                        .label(format!("{title} · {status_label}"))
                        .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                            if let Some(dock) = &mut s.agent_ui.dock {
                                dock.toggle_tool(index);
                            }
                        })
                        .child(el().size(7.0, 7.0).shrink().radius(3.5).fill(dot))
                        .child(
                            text(title)
                                .key(format!("chat-tool-title-{index}"))
                                .grow(1.0)
                                .min_w(0.0)
                                .font(style(font_size::LABEL, weight::SEMIBOLD, 17.0))
                                .color(p.text)
                                .truncate(),
                        )
                        .child(text(status_label).font(caption_style()).color(p.text_muted))
                        .child(icons::render(
                            if *expanded {
                                &icons::CHEVRON_UP
                            } else {
                                &icons::CHEVRON_DOWN
                            },
                            12.0,
                            p.text_faint,
                        )),
                )
                .child(
                    row().items_center().gap(6.0).child(
                        text(format!(
                            "{} · {}",
                            kind.as_deref().unwrap_or("tool"),
                            status_label
                        ))
                        .key(format!("chat-tool-summary-{index}"))
                        .font(caption_style())
                        .color(p.text_faint),
                    ),
                );
            if *expanded {
                if !raw_input.trim().is_empty() {
                    block = block.child(
                        text(raw_input)
                            .key(format!("chat-tool-input-{index}"))
                            .font(
                                TextStyle::new(font_size::CAPTION, weight::REGULAR)
                                    .lh(16.0)
                                    .mono(),
                            )
                            .color(p.text_muted)
                            .wrap_anywhere(),
                    );
                }
                if !raw_output.trim().is_empty() {
                    block = block.child(text("Result").font(caption_style()).color(p.text_faint));
                    block = block.child(
                        text(raw_output)
                            .key(format!("chat-tool-output-{index}"))
                            .font(
                                TextStyle::new(font_size::CAPTION, weight::REGULAR)
                                    .lh(16.0)
                                    .mono(),
                            )
                            .color(p.text_muted)
                            .wrap_anywhere(),
                    );
                }
            }
            block
        }
        ChatItem::Plan { entries } => {
            let mut block = col()
                .key("chat-plan")
                .w_full()
                .gap(6.0)
                .padding(10.0)
                .radius(radius::SM)
                .fill(p.surface_raised)
                .border(1.0, p.border)
                .child(
                    text("PLAN")
                        .font(style(font_size::CAPTION, weight::SEMIBOLD, 14.0).tracking(1.1))
                        .color(p.text_faint),
                );
            for (entry_index, entry) in entries.iter().enumerate() {
                let glyph = match entry.status.as_str() {
                    "completed" => "✓",
                    "in_progress" => "●",
                    _ => "○",
                };
                let color = match entry.status.as_str() {
                    "completed" => p.success,
                    "in_progress" => p.accent,
                    _ => p.text_faint,
                };
                block = block.child(
                    row()
                        .key(format!("chat-plan-entry-{entry_index}"))
                        .w_full()
                        .items_start()
                        .gap(7.0)
                        .child(text(glyph).font(label_style()).color(color))
                        .child(
                            text(&entry.content)
                                .grow(1.0)
                                .min_w(0.0)
                                .wrap()
                                .font(caption_style())
                                .color(if entry.status == "completed" {
                                    p.text_muted
                                } else {
                                    p.text
                                }),
                        ),
                );
            }
            block
        }
        ChatItem::Notice { level, text: body } => {
            if level == "permission" {
                row()
                    .key(format!("chat-notice-{index}"))
                    .w_full()
                    .justify_center()
                    .child(
                        text(body)
                            .padding(5.0)
                            .px(9.0)
                            .radius(radius::PILL)
                            .fill(p.surface_overlay)
                            .font(caption_style())
                            .color(p.text_muted),
                    )
            } else {
                col()
                    .key(format!("chat-notice-{index}"))
                    .w_full()
                    .items_center()
                    .child(text(body).font(caption_style()).color(p.text_faint))
            }
        }
        ChatItem::Error {
            message,
            stderr_tail,
        } => {
            let mut block = col()
                .key(format!("chat-error-{index}"))
                .w_full()
                .gap(8.0)
                .padding(10.0)
                .radius(radius::SM)
                .fill(p.danger.alpha(0.12))
                .border(1.0, p.danger.alpha(0.35))
                .child(
                    row()
                        .items_center()
                        .gap(6.0)
                        .child(icons::render(&icons::WARNING, 14.0, p.danger))
                        .child(text("Agent error").font(label_style()).color(p.danger)),
                )
                .child(
                    text(message)
                        .key(format!("chat-error-message-{index}"))
                        .w_full()
                        .wrap()
                        .font(caption_style())
                        .color(p.text),
                );
            if !stderr_tail.trim().is_empty() {
                block = block.child(
                    text(stderr_tail.trim())
                        .key(format!("chat-error-stderr-{index}"))
                        .w_full()
                        .wrap_anywhere()
                        .font(
                            TextStyle::new(font_size::CAPTION, weight::REGULAR)
                                .lh(16.0)
                                .mono(),
                        )
                        .color(p.text_muted),
                );
            }
            let error_copy = if stderr_tail.trim().is_empty() {
                message.clone()
            } else {
                format!("{message}\n{}", stderr_tail.trim())
            };
            block = block.child(
                row()
                    .gap(6.0)
                    .flex_wrap()
                    .child(
                        widgets::secondary_button(
                            "Restart session",
                            Some(&icons::REFRESH),
                            k,
                            *p,
                            |s: &mut AppState, _| s.agent_restart_after_crash(),
                        )
                        .key("dock-restart"),
                    )
                    .child(
                        widgets::ghost_button(
                            "Copy error",
                            Some(&icons::COPY),
                            k,
                            *p,
                            move |s: &mut AppState, tx: &mut Tx| {
                                tx.copy(&error_copy);
                                s.push_toast(
                                    ToastKind::Success,
                                    "Error copied",
                                    Some("The agent error is on your clipboard.".into()),
                                );
                            },
                        )
                        .key(format!("chat-error-copy-{index}")),
                    ),
            );
            block
        }
        ChatItem::Usage { used, size } => row()
            .key(format!("chat-usage-{index}"))
            .w_full()
            .justify_end()
            .child(
                text(format!("{used} / {size} tokens"))
                    .font(TextStyle::new(font_size::CAPTION, weight::MEDIUM).mono())
                    .color(p.text_faint),
            ),
    }
}

fn truncate_text(value: &str, max: usize) -> String {
    if value.chars().count() <= max {
        return value.to_string();
    }
    let mut out: String = value.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

fn permission_card(permission: &PermissionRequestUi, responding: bool, p: &Palette, k: &Kit) -> El {
    let has_allow_once = permission
        .options
        .iter()
        .any(|option| option.kind == "allow_once");
    let has_allow_always = permission
        .options
        .iter()
        .any(|option| option.kind == "allow_always");
    let has_reject = permission
        .options
        .iter()
        .any(|option| option.kind == "reject_once" || option.kind == "reject_always");

    let mut card = col()
        .key("permission-card")
        .w_full()
        .gap(8.0)
        .padding(11.0)
        .radius(radius::MD)
        .fill(p.warning.alpha(0.12))
        .border(1.0, p.warning.alpha(0.45))
        .child(
            row()
                .items_center()
                .gap(7.0)
                .child(icons::render(&icons::WARNING, 14.0, p.warning))
                .child(
                    text("Permission needed")
                        .key("permission-heading")
                        .font(style(font_size::LABEL, weight::SEMIBOLD, 17.0))
                        .color(p.warning),
                )
                .child(el().grow(1.0).min_w(0.0))
                .child(
                    text(permission.kind.clone().unwrap_or_else(|| "tool".into()))
                        .font(caption_style())
                        .color(p.text_faint),
                ),
        )
        .child(
            text(&permission.title)
                .key("permission-title")
                .w_full()
                .wrap()
                .font(style(font_size::BODY, weight::SEMIBOLD, 20.0))
                .color(p.text),
        );
    if !permission.raw_input.trim().is_empty() {
        card = card.child(
            text(truncate_text(&permission.raw_input, 700))
                .key("permission-input")
                .w_full()
                .wrap_anywhere()
                .font(
                    TextStyle::new(font_size::CAPTION, weight::REGULAR)
                        .lh(16.0)
                        .mono(),
                )
                .color(p.text_muted),
        );
    }
    if responding {
        card = card.child(
            text("Sending your decision…")
                .font(caption_style())
                .color(p.text_muted),
        );
    } else {
        let mut buttons = row().w_full().gap(6.0).flex_wrap();
        if has_allow_once {
            buttons = buttons.child(
                widgets::ember_button("Allow once", None, k, *p, |s: &mut AppState, _| {
                    s.agent_allow_permission("allow_once")
                })
                .key("permission-allow-once"),
            );
        }
        if has_allow_always {
            buttons = buttons.child(
                widgets::secondary_button("Always allow", None, k, *p, |s: &mut AppState, _| {
                    s.agent_allow_permission("allow_always")
                })
                .key("permission-allow-always"),
            );
        }
        if has_reject {
            let reject_kind = permission
                .options
                .iter()
                .find(|option| option.kind == "reject_once")
                .map(|option| option.kind.clone())
                .unwrap_or_else(|| "reject_always".into());
            buttons = buttons.child(
                widgets::danger_button("Deny", None, k, *p, move |s: &mut AppState, _| {
                    s.agent_allow_permission(&reject_kind)
                })
                .key("permission-deny"),
            );
        }
        buttons = buttons.child(
            widgets::ghost_button("Dismiss", None, k, *p, |s: &mut AppState, _| {
                s.agent_dismiss_permission()
            })
            .key("permission-dismiss"),
        );
        card = card.child(buttons);
    }
    card.child(
        text("Always allow applies to this agent session only; Framekit never saves it globally.")
            .font(caption_style())
            .color(p.text_faint)
            .wrap(),
    )
}

fn open_code_mode_selector(dock: &AgentDock, p: &Palette) -> El {
    let selected = dock.selected_open_code_mode();
    let disabled = dock.running || dock.stopping || dock.loading || dock.mode_changing;
    row()
        .key("dock-mode-selector")
        .w_full()
        .items_center()
        .gap(4.0)
        .role("group")
        .label("Agent mode")
        .child(text("Mode").font(caption_style()).color(p.text_muted))
        .child(
            widgets::selected_button("Plan", selected == "plan", *p, |s, _| {
                s.agent_set_open_code_mode("plan")
            })
            .key("dock-mode-plan")
            .disabled(disabled),
        )
        .child(
            widgets::selected_button("Build", selected == "build", *p, |s, _| {
                s.agent_set_open_code_mode("build")
            })
            .key("dock-mode-build")
            .disabled(disabled),
        )
}

const COMPOSER_HINT_FULL: &str = "⌘↵ send · Enter for a new line";
const COMPOSER_HINT_SHORT: &str = "⌘↵ send";

/// Conservative trailing-button width so the hint can shrink or drop before the
/// footer row would push the send button past the composer box.
fn composer_action_width(dock: &AgentDock, can_type: bool) -> f32 {
    if dock.running || dock.stopping {
        if dock.stopping { 100.0 } else { 86.0 }
    } else if dock.loading {
        146.0
    } else if !can_type {
        76.0
    } else if dock.restored {
        136.0
    } else {
        76.0
    }
}

fn composer_hint(dock: &AgentDock, can_type: bool, dock_px_width: f32) -> Option<&'static str> {
    if !can_type {
        return None;
    }
    let inner_width = (dock_px_width - 40.0).max(0.0);
    let fixed_width = 20.0 + 20.0 + composer_action_width(dock, can_type) + 3.0 * 4.0;
    let hint_budget = inner_width - fixed_width;
    if hint_budget >= 150.0 {
        Some(COMPOSER_HINT_FULL)
    } else if hint_budget >= 58.0 {
        Some(COMPOSER_HINT_SHORT)
    } else {
        None
    }
}

fn composer(state: &AppState, dock: &AgentDock, p: &Palette, k: &Kit) -> El {
    let card_ready = dock
        .harness
        .as_deref()
        .and_then(|id| state.agent_card(id))
        .is_some_and(HarnessCard::is_ready);
    let can_type = card_ready;

    let mut box_col = col()
        .key("dock-composer-box")
        .w_full()
        .gap(7.0)
        .padding(10.0)
        .radius(radius::MD)
        .fill(p.surface_raised)
        .border(1.0, p.border);

    if let Some(selection) = state.current_agent_selection() {
        let summary = selection.summary();
        box_col = box_col.child(
            row()
                .key("dock-selection-chip")
                .w_full()
                .h(24.0)
                .items_center()
                .gap(6.0)
                .child(
                    text("TIMELINE")
                        .font(style(font_size::CAPTION, weight::SEMIBOLD, 13.0))
                        .color(p.accent),
                )
                .child(
                    text(summary)
                        .key("dock-selection-text")
                        .grow(1.0)
                        .min_w(0.0)
                        .font(caption_style())
                        .color(p.text)
                        .truncate(),
                )
                .child(
                    el().key("dock-selection-remove")
                        .size(18.0, 18.0)
                        .radius(radius::SM)
                        .center()
                        .cursor(Cursor::Pointer)
                        .focusable(true)
                        .role("button")
                        .label("Clear timeline selection")
                        .on_press(|s: &mut AppState, _tx: &mut Tx| s.clear_timeline_selection())
                        .child(text("×").font(label_style()).color(p.text_muted)),
                ),
        );
    }
    if !dock.attachments.is_empty() {
        let mut chips = row().key("dock-attachments").w_full().gap(5.0).flex_wrap();
        for (index, attachment) in dock.attachments.iter().enumerate() {
            chips = chips.child(
                row()
                    .key(format!("dock-attachment-{index}"))
                    .h(24.0)
                    .px(7.0)
                    .items_center()
                    .gap(5.0)
                    .radius(radius::SM)
                    .fill(p.surface_overlay)
                    .border(1.0, p.border)
                    .child(
                        text(attachment.short_label())
                            .font(caption_style())
                            .color(p.text)
                            .truncate(),
                    )
                    .child(
                        el().key(format!("dock-attachment-remove-{index}"))
                            .size(16.0, 16.0)
                            .radius(radius::SM)
                            .center()
                            .cursor(Cursor::Pointer)
                            .focusable(true)
                            .role("button")
                            .label(format!("Remove {}", attachment.name))
                            .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                                s.agent_remove_attachment(index)
                            })
                            .child(text("×").font(label_style()).color(p.text_muted)),
                    ),
            );
        }
        box_col = box_col.child(chips);
    }
    if card_ready && dock.has_open_code_mode_selector() {
        box_col = box_col.child(open_code_mode_selector(dock, p));
    }

    let input = TextArea::new(&dock.composer)
        .label("Message to your agent")
        .placeholder("Ask your agent to edit the video…")
        .plain()
        .auto_grow(2, 7)
        .width(None)
        .return_inserts_newline(true)
        .on_edit(|s: &mut AppState| &mut s.agent_ui.dock.as_mut().expect("dock").composer)
        .on_change(|s: &mut AppState, _tx| {
            if let Some(dock) = &mut s.agent_ui.dock {
                dock.error = None;
            }
        })
        .on_submit(|s: &mut AppState, _tx| s.agent_send_prompt())
        .build(k);
    let input = if can_type {
        input
    } else {
        input.disabled(true)
    };
    box_col = box_col.child(input);

    let mut footer = row().w_full().items_center().gap(4.0);
    let attach = widgets::icon_action(
        &icons::PAPERCLIP,
        "Attach references",
        rune_kit::IconButtonVariant::Ghost,
        k,
        |s: &mut AppState, tx: &mut Tx| s.agent_open_file_picker(tx),
    )
    .key("dock-attach");
    let add_link = widgets::icon_action(
        &icons::LINK,
        "Add a link reference",
        rune_kit::IconButtonVariant::Ghost,
        k,
        |s: &mut AppState, _| s.agent_open_add_reference(),
    )
    .key("dock-add-link");
    footer = footer.child(attach).child(add_link);
    if let Some(hint) = composer_hint(dock, can_type, dock_width(state)) {
        footer = footer.child(
            row().grow(1.0).min_w(0.0).items_center().child(
                text(hint)
                    .key("dock-composer-hint")
                    .shrink()
                    .min_w(0.0)
                    .truncate()
                    .pl(4.0)
                    .font(caption_style())
                    .color(p.text_faint),
            ),
        );
    } else {
        footer = footer.child(el().grow(1.0).min_w(0.0));
    }
    if dock.running || dock.stopping {
        footer = footer.child(if dock.stopping {
            widgets::secondary_button("Stopping…", None, k, *p, |_, _| {}).key("dock-stop")
        } else {
            widgets::danger_button("Stop", Some(&icons::STOP), k, *p, |s: &mut AppState, _| {
                s.agent_cancel_prompt()
            })
            .key("dock-stop")
        });
    } else if dock.loading {
        footer = footer.child(
            widgets::secondary_button("Opening session…", None, k, *p, |_, _| {}).key("dock-send"),
        );
    } else {
        let label = if dock.restored {
            "Resume & send"
        } else {
            "Send"
        };
        let send = widgets::ember_button(label, Some(&icons::SEND), k, *p, |s, _| {
            s.agent_send_prompt()
        })
        .key("dock-send");
        footer = footer.child(if can_type { send } else { send.disabled(true) });
    }
    box_col = box_col.child(footer);

    if let Some(error) = &dock.error
        && dock.items.is_empty()
        && !dock
            .items
            .iter()
            .any(|item| matches!(item, ChatItem::Error { message, .. } if message == error))
    {
        box_col = box_col.child(widgets::field_error(error, p).key("dock-composer-error"));
    }

    row()
        .key("dock-composer")
        .w_full()
        .shrink()
        .px(10.0)
        .pb(10.0)
        .pt(6.0)
        .child(box_col)
}

/// Searchable model picker dialog overlay (built from the workspace view into `layer`).
pub fn build_overlays(state: &AppState, k: &Kit, p: &Palette, layer: &mut Vec<El>) {
    let Some(dock) = &state.agent_ui.dock else {
        return;
    };
    if !dock.model_picker_open {
        return;
    }
    let catalog = state
        .agent_ui
        .catalog
        .as_ref()
        .filter(|catalog| dock.harness.as_deref() == Some(catalog.harness.as_str()));
    let search = TextInput::new(&dock.model_query)
        .label("Search models")
        .placeholder("Search by name or id…")
        .width(None)
        .on_edit(|s: &mut AppState| &mut s.agent_ui.dock.as_mut().expect("dock").model_query)
        .build(k);

    let query = dock.model_query.text.trim().to_lowercase();
    let current = dock
        .model
        .clone()
        .or_else(|| catalog.and_then(|catalog| catalog.current_model.clone()))
        .unwrap_or_default();

    let mut body = col()
        .key("model-picker-body")
        .w_full()
        .gap(10.0)
        .child(col().key("model-picker-search").w_full().child(search));

    let model_option = catalog.and_then(|catalog| {
        catalog
            .config_options
            .iter()
            .find(|option| option.category.as_deref() == Some("model") || option.id == "model")
    });
    if let Some(option) = model_option {
        let filtered: Vec<_> = option
            .options
            .iter()
            .filter(|choice| {
                query.is_empty()
                    || choice.name.to_lowercase().contains(&query)
                    || choice.value.to_lowercase().contains(&query)
                    || choice
                        .group
                        .as_deref()
                        .unwrap_or_default()
                        .to_lowercase()
                        .contains(&query)
            })
            .collect();
        body = body.child(
            text(format!(
                "{} of {} models{}",
                filtered.len(),
                option.options.len(),
                if query.is_empty() {
                    String::new()
                } else {
                    format!(" matching “{}”", dock.model_query.text.trim())
                }
            ))
            .key("model-picker-count")
            .font(caption_style())
            .color(p.text_muted),
        );
        if catalog.is_some_and(|catalog| catalog.from_cache) {
            body = body.child(
                text("Showing the cached catalog. Use refresh on the dock header to re-read the harness.")
                    .font(caption_style())
                    .color(p.text_faint)
                    .wrap(),
            );
        }
        let mut list = col()
            .key("model-picker-list")
            .w_full()
            .max_h(360.0)
            .gap(2.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            });
        if filtered.is_empty() {
            list = list.child(
                text("No models match that search.")
                    .key("model-picker-empty")
                    .font(caption_style())
                    .color(p.text_muted),
            );
        } else {
            let mut last_group: Option<String> = None;
            let mut group_ordinal = 0usize;
            for choice in filtered {
                if let Some(group) = &choice.group
                    && last_group.as_deref() != Some(group.as_str())
                {
                    group_ordinal += 1;
                    list = list.child(
                        text(group)
                            .key(format!(
                                "model-picker-group-{group_ordinal}-{}",
                                key_safe(group)
                            ))
                            .font(style(font_size::CAPTION, weight::SEMIBOLD, 14.0).tracking(1.0))
                            .color(p.text_faint)
                            .pt(6.0),
                    );
                }
                last_group = choice.group.clone();
                let selected = current == choice.value;
                let value = choice.value.clone();
                let mut label = choice.name.clone();
                if selected {
                    label.push_str("  · current");
                }
                let mut choice_col = col().grow(1.0).min_w(0.0).gap(1.0).child(
                    text(&label)
                        .font(style(font_size::LABEL, weight::SEMIBOLD, 17.0))
                        .color(p.text)
                        .truncate(),
                );
                if let Some(description) = &choice.description {
                    choice_col = choice_col.child(
                        text(description)
                            .font(caption_style())
                            .color(p.text_faint)
                            .wrap(),
                    );
                }
                list = list.child(
                    row()
                        .key(format!("model-option-{}", key_safe(&choice.value)))
                        .w_full()
                        .px(9.0)
                        .py(7.0)
                        .items_center()
                        .gap(8.0)
                        .radius(radius::SM)
                        .fill(if selected {
                            p.accent_soft
                        } else {
                            Color::TRANSPARENT
                        })
                        .border(
                            1.0,
                            if selected {
                                p.accent.alpha(0.35)
                            } else {
                                Color::TRANSPARENT
                            },
                        )
                        .cursor(Cursor::Pointer)
                        .focusable(true)
                        .role("button")
                        .label(label.clone())
                        .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                            s.agent_select_model(&value)
                        })
                        .child(el().size(14.0, 14.0).shrink().center().child(if selected {
                            icons::render(&icons::CHECK, 13.0, p.accent)
                        } else {
                            el().size(0.0, 0.0)
                        }))
                        .child(choice_col),
                );
            }
        }
        body = body.child(list);
    } else if state.agent_ui.catalog_loading
        || state.agent_ui.catalog_harness.as_deref() == Some(dock.harness.as_deref().unwrap_or(""))
    {
        body = body.child(
            text("Loading models from the harness…")
                .key("model-picker-loading")
                .font(body_style_safe())
                .color(p.text_muted),
        );
    } else {
        body = body.child(
            text(
                catalog
                    .and_then(|catalog| catalog.error.clone())
                    .unwrap_or_else(|| "This harness did not report a model picker.".into()),
            )
            .key("model-picker-empty")
            .wrap()
            .font(caption_style())
            .color(p.text_muted),
        );
    }

    let footer = row().w_full().justify_end().child(
        widgets::secondary_button("Close", None, k, *p, |s: &mut AppState, _| {
            s.agent_close_model_picker()
        })
        .key("model-picker-close"),
    );
    let _ = state;
    Dialog::new("model-picker-dialog", "Choose model")
        .description("Models and options come directly from the connected harness.")
        .open(true)
        .fit()
        .width(520.0)
        .body_padded(true)
        .footer(footer)
        .on_close(|s: &mut AppState| s.agent_close_model_picker())
        .on_key(|s: &mut AppState, ev: &KeyEvent, _tx| {
            if matches!(ev.key, Key::Escape) {
                s.agent_close_model_picker();
                true
            } else {
                false
            }
        })
        .child(body)
        .build(k, layer);
}

fn body_style_safe() -> TextStyle {
    crate::views::widgets::body_style()
}

#[allow(dead_code)]
fn _permission_option_label(option: &PermissionOptionDto) -> &str {
    &option.name
}
