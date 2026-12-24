//! Pure domain logic shared by the Framekit desktop app and runtime services.
//!
//! Phase 1 adds the persistent settings store, project store/scaffold, setup status stubs,
//! diagnostics, and the generated design tokens.

#![forbid(unsafe_code)]

pub mod agent_context;
pub mod agent_prefs;
pub mod audio;
pub mod audio_clip;
pub mod bridge;
pub mod components;
pub mod diagnostics;
pub mod error;
pub mod exports;
pub mod history;
pub mod licenses;
pub mod logging;
pub mod paths;
pub mod preview;
pub mod project;
pub mod references;
pub mod render_queue;
pub mod scaffold;
pub mod settings;
pub mod setup;
pub mod skills;
pub mod store;
pub mod templates;
pub mod timeline;
pub mod timeline_edit;
pub mod tokens;
pub mod tts;
pub mod update;
pub mod voiceover;
pub mod watcher;

/// Product name shown in window titles and generated metadata.
pub const APP_NAME: &str = "Framekit";

/// Desktop app version mirrored in generated project briefs and diagnostics.
pub const APP_VERSION: &str = "0.1.0";

/// Pinned Rune revision compiled into the desktop app.
pub const RUNE_REV: &str = "080b6271e3f0d3e15b2d7c0a718265217a6a8084";

/// Version of the stdio JSON-RPC protocol spoken with runtime sidecars.
pub const BRIDGE_PROTOCOL_VERSION: u32 = 1;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_populated_for_both_themes() {
        assert_eq!(tokens::FONT_SANS, "Outfit");
        assert_eq!(tokens::FONT_MONO, "IBM Plex Mono");
        assert_eq!(tokens::dark::BG, "#0B0D10");
        assert_eq!(tokens::light::BG, "#F6F3EC");
        assert_eq!(tokens::dark::ACCENT, tokens::track::VOICE);
        assert_eq!(tokens::layout::WINDOW_MIN_WIDTH, 1120.0);
        assert_eq!(tokens::layout::WINDOW_MIN_HEIGHT, 720.0);
        assert_eq!(tokens::layout::RAIL_WIDTH, 64.0);
        assert_eq!(tokens::layout::RAIL_WIDTH_MIN, 176.0);
        assert_eq!(tokens::layout::RAIL_WIDTH_MAX, 264.0);
    }

    #[test]
    fn app_name_and_protocol_version_are_stable() {
        assert_eq!(APP_NAME, "Framekit");
        assert_eq!(BRIDGE_PROTOCOL_VERSION, 1);
        assert_eq!(APP_VERSION, "0.1.0");
    }
}
