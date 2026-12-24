//! Native application menus backed by the shared state actions.

use framekit_core::settings::{Screen, ThemePreference};
use rune::MenuItem;

use crate::state::AppState;

fn shortcut(raw: &str) -> rune::Shortcut {
    raw.parse()
        .unwrap_or_else(|_| panic!("valid shortcut {raw}"))
}

pub fn items() -> Vec<MenuItem<AppState>> {
    let file = MenuItem::submenu(
        "File",
        vec![
            MenuItem::new("New Video…", |state: &mut AppState, _tx| {
                state.open_new_project_dialog();
            })
            .id("file-new")
            .key_equivalent(shortcut("mod+n")),
            MenuItem::separator(),
            MenuItem::new("Settings…", |state: &mut AppState, _tx| {
                state.navigate(Screen::Settings);
            })
            .id("file-settings")
            .key_equivalent(shortcut("mod+,")),
        ],
    )
    .id("file-menu");

    let edit = MenuItem::submenu(
        "Edit",
        vec![
            MenuItem::with_action("Undo", |state: &mut AppState, _tx| {
                state.timeline_undo();
            })
            .id("edit-undo")
            .key_equivalent(shortcut("mod+z")),
            MenuItem::with_action("Redo", |state: &mut AppState, _tx| {
                state.timeline_redo();
            })
            .id("edit-redo")
            .key_equivalent(shortcut("mod+shift+z")),
        ],
    )
    .id("edit-menu");

    let view = MenuItem::submenu(
        "View",
        vec![
            MenuItem::with_action("Appearance: System", |state: &mut AppState, _tx| {
                state.set_theme(ThemePreference::System);
            })
            .id("view-theme-system"),
            MenuItem::with_action("Appearance: Light", |state: &mut AppState, _tx| {
                state.set_theme(ThemePreference::Light);
            })
            .id("view-theme-light"),
            MenuItem::with_action("Appearance: Dark", |state: &mut AppState, _tx| {
                state.set_theme(ThemePreference::Dark);
            })
            .id("view-theme-dark"),
            MenuItem::separator(),
            MenuItem::with_action("Toggle Sidebar", |state: &mut AppState, _tx| {
                state.toggle_rail();
            })
            .id("view-toggle-sidebar")
            .key_equivalent(shortcut("mod+b")),
            MenuItem::with_action("Toggle Agent Dock", |state: &mut AppState, _tx| {
                state.agent_toggle_dock();
            })
            .id("view-toggle-agent-dock")
            .key_equivalent(shortcut("mod+j")),
        ],
    )
    .id("view-menu");

    let help = MenuItem::submenu(
        "Help",
        vec![
            MenuItem::about("About Framekit", |state: &mut AppState, _tx| {
                state.navigate(Screen::Settings);
            })
            .id("help-about"),
            MenuItem::with_action("Check for Updates", |state: &mut AppState, _tx| {
                state.check_updates_now();
            })
            .id("help-check-updates"),
            MenuItem::separator(),
            MenuItem::with_action("Diagnostics Report…", |state: &mut AppState, _tx| {
                state.open_diagnostics();
            })
            .id("help-diagnostics"),
            MenuItem::with_action("Third-party Licenses…", |state: &mut AppState, _tx| {
                state.open_licenses();
            })
            .id("help-licenses"),
            MenuItem::separator(),
            MenuItem::with_action("Run Setup Again", |state: &mut AppState, _tx| {
                state.open_onboarding();
            })
            .id("help-setup"),
        ],
    )
    .id("help-menu");

    vec![file, edit, view, help]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_shortcuts_parse() {
        assert!("mod+n".parse::<rune::Shortcut>().is_ok());
        assert!("mod+,".parse::<rune::Shortcut>().is_ok());
        assert!("mod+b".parse::<rune::Shortcut>().is_ok());
        assert!("mod+j".parse::<rune::Shortcut>().is_ok());
        assert!("mod+z".parse::<rune::Shortcut>().is_ok());
        assert!("mod+shift+z".parse::<rune::Shortcut>().is_ok());
        let items = items();
        assert_eq!(items.len(), 4);
    }
}
