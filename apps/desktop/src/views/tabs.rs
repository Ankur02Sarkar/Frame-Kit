//! Scrollable project tab strip shown above the content area when tabs are open.

use framekit_core::settings::Screen;
use framekit_core::tokens::{font_size, radius, weight};
use rune::{Color, El, KeyEvent, el, row, text};

use crate::state::AppState;
use crate::theme::Palette;
use crate::views::widgets::style;

fn tab_title(value: &str, max: usize) -> String {
    if value.chars().count() <= max {
        return value.to_string();
    }
    let mut out: String = value.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TabAgentState {
    Idle,
    Running,
    Attention,
    Error,
}

fn tab_agent_state(state: &AppState, tab: &crate::tabs::ProjectTab) -> TabAgentState {
    let dock = if state.screen == Screen::Project
        && state.active_tab_project_id() == Some(tab.id.as_str())
    {
        state.agent_ui.dock.as_ref()
    } else {
        tab.state.as_ref().and_then(|packed| packed.dock.as_ref())
    };
    let workspace = if state.screen == Screen::Project
        && state.active_tab_project_id() == Some(tab.id.as_str())
    {
        state.workspace.as_ref()
    } else {
        tab.state
            .as_ref()
            .and_then(|packed| packed.workspace.as_ref())
    };
    if let Some(dock) = dock
        && !dock.pending_permissions.is_empty()
    {
        return TabAgentState::Attention;
    }
    if dock.is_some_and(|dock| dock.running || dock.stopping || dock.loading) {
        return TabAgentState::Running;
    }
    if workspace.is_some_and(|ws| ws.rendering || ws.export.running) {
        return TabAgentState::Running;
    }
    if dock.is_some_and(|dock| dock.error.is_some()) {
        TabAgentState::Error
    } else {
        TabAgentState::Idle
    }
}

fn tab_status_label(status: TabAgentState) -> Option<&'static str> {
    match status {
        TabAgentState::Idle => None,
        TabAgentState::Running => Some("working"),
        TabAgentState::Attention => Some("permission needed"),
        TabAgentState::Error => Some("agent error"),
    }
}

pub fn strip(state: &AppState, p: &Palette) -> Option<El> {
    if state.tabs.is_empty() {
        return None;
    }
    let active_id = state.active_tab_project_id();
    let mut inner = row()
        .key("tab-strip-scroll")
        .w_full()
        .h_full()
        .items_center()
        .gap(3.0)
        .px(8.0)
        .scroll_x()
        .scroll_edge_fade(18.0);
    for tab in &state.tabs {
        let id = tab.id.clone();
        let active = state.screen == Screen::Project && active_id == Some(id.as_str());
        let agent_state = tab_agent_state(state, tab);
        let status_text = tab_status_label(agent_state);
        let dot_color = match agent_state {
            TabAgentState::Running => p.accent,
            TabAgentState::Attention => p.warning,
            TabAgentState::Error => p.danger,
            TabAgentState::Idle => p.border_strong,
        };
        let label = tab_title(&tab.name, 22);
        let activate_id = id.clone();
        let activate_id_key = id.clone();
        let activate_key = format!("tab-{id}");
        let activate = row()
            .key(activate_key.clone())
            .h_full()
            .grow(1.0)
            .min_w(0.0)
            .items_center()
            .gap(7.0)
            .pl(10.0)
            .pr(2.0)
            .focusable(true)
            .role("tab")
            .label(format!(
                "{}{}{}",
                tab.name,
                if active { ", current tab" } else { "" },
                status_text
                    .map(|status| format!(", {status}"))
                    .unwrap_or_default()
            ))
            .help(tab.name.as_str())
            .on_press(move |s: &mut AppState, tx: &mut rune::Tx| {
                s.activate_tab(&activate_id);
                tx.scroll_into_view(activate_key.clone());
            })
            .on_key(move |s: &mut AppState, ev: &KeyEvent, _tx| {
                if crate::views::activation_key(ev) {
                    s.activate_tab(&activate_id_key);
                    true
                } else {
                    false
                }
            })
            .child(
                el().key(format!("tab-dot-{id}"))
                    .size(7.0, 7.0)
                    .radius(3.5)
                    .fill(dot_color),
            )
            .child(
                text(&label)
                    .key(format!("tab-title-{id}"))
                    .font(if active {
                        style(font_size::BODY, weight::SEMIBOLD, 18.0)
                    } else {
                        style(font_size::BODY, weight::MEDIUM, 18.0)
                    })
                    .color(if active { p.text } else { p.text_muted })
                    .truncate(),
            );
        let close_id = id.clone();
        let close_id_key = id.clone();
        let close = row()
            .key(format!("tab-close-{id}"))
            .w(24.0)
            .h(24.0)
            .mr(4.0)
            .items_center()
            .justify_center()
            .radius(radius::SM)
            .focusable(true)
            .role("button")
            .label(format!("Close {}", tab.name))
            .help("Close tab")
            .on_press(move |s: &mut AppState, _tx: &mut rune::Tx| {
                s.request_close_tab(&close_id);
            })
            .on_key(move |s: &mut AppState, ev: &KeyEvent, _tx| {
                if crate::views::activation_key(ev) {
                    s.request_close_tab(&close_id_key);
                    true
                } else {
                    false
                }
            })
            .child(
                text("×")
                    .font(style(18.0, weight::MEDIUM, 18.0))
                    .color(p.text_faint),
            );
        let item = row()
            .key(format!("tab-item-{id}"))
            .w(164.0)
            .h(30.0)
            .items_center()
            .radius(radius::MD)
            .fill(if active {
                p.surface_raised
            } else {
                Color::TRANSPARENT
            })
            .border(
                1.0,
                if active {
                    p.border_strong
                } else {
                    Color::TRANSPARENT
                },
            )
            .child(activate)
            .child(close);
        inner = inner.child(item);
    }
    Some(
        row()
            .key("tab-strip")
            .w_full()
            .h(38.0)
            .shrink()
            .items_center()
            .fill(p.surface)
            .child(inner),
    )
}
