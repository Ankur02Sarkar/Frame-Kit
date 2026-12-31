//! Framekit desktop — Phase 1 shell, project library, settings and onboarding.
//!
//! Run with `rune dev` (or `cargo run -p framekit-desktop`). Headless checks:
//! `cargo run -p framekit-desktop -- --snap target/home.png --scene home-projects --tree target/home.json`.

#![forbid(unsafe_code)]

mod actions;
mod agent;
mod agent_mascot;
mod agent_redact;
mod agent_state;
mod audio_state;
mod desktop_integration;
mod templates_state;
mod timeline_state;
mod tts;
mod tts_state;

#[cfg(test)]
mod agent_tests;
#[cfg(all(test, feature = "spike"))]
mod capabilities_spike;
mod icons;
mod media;
mod menu;
#[cfg(test)]
mod phase3_tests;
#[cfg(test)]
mod phase4_tests;
#[cfg(test)]
mod phase5_tests;
#[cfg(test)]
mod phase6_tests;
#[cfg(test)]
mod phase7_tests;
#[cfg(test)]
mod phase8_tests;
#[cfg(test)]
mod phase8b_tests;
#[cfg(test)]
mod phase9_tests;
mod release_state;
mod runtime_paths;
mod state;
mod tabs;
#[cfg(test)]
mod tabs_tests;
#[cfg(test)]
mod tests;
mod theme;
mod views;
mod workspace;

use framekit_core::tokens::{FONT_MONO, FONT_SANS, layout};
use rune::{App, AppSpec, ColorScheme};

fn main() {
    let startup = state::Startup::resolve();
    let color_scheme = match startup.settings.theme {
        framekit_core::settings::ThemePreference::System => ColorScheme::System,
        framekit_core::settings::ThemePreference::Light => ColorScheme::Light,
        framekit_core::settings::ThemePreference::Dark => ColorScheme::Dark,
    };
    let spec = AppSpec::<state::AppState> {
        fonts: theme::FONTS,
        families: (FONT_SANS, FONT_MONO),
        scenes: state::scenes(),
        poll: Some(state::poll),
        on_key: Some(views::workspace::handle_key),
        setup: Some(|state: &mut state::AppState, waker: rune::Waker| {
            state.set_templates_waker(waker.clone());
            state.set_live_waker(waker);
        }),
        min_size: Some((layout::WINDOW_MIN_WIDTH, layout::WINDOW_MIN_HEIGHT)),
        ..AppSpec::new(
            framekit_core::APP_NAME,
            (layout::WINDOW_DEFAULT_WIDTH, layout::WINDOW_DEFAULT_HEIGHT),
            || state::AppState::bootstrap(startup_for_init()),
            views::view,
        )
    };
    let base = App::new(spec)
        .app_menu_title(framekit_core::APP_NAME)
        .color_scheme(color_scheme);
    let app = menu::items().into_iter().fold(base, App::menu_item);
    let handle = app.handle();
    let init_handle = handle.clone();
    app.init(move || {
        let mut app_state = state::AppState::bootstrap(state::Startup::resolve());
        app_state.app_handle = Some(init_handle.clone());
        app_state
    })
    .run();
}

fn startup_for_init() -> state::Startup {
    state::Startup::resolve()
}
