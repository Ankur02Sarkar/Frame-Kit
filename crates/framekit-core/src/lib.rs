//! Pure domain logic shared by the Framekit desktop app.
//!
//! Phase 0 starts with the generated design tokens; later phases add project storage,
//! timeline parsing, skills, component manifests and bridge types.

#![forbid(unsafe_code)]

pub mod tokens;

/// Product name shown in window titles and generated metadata.
pub const APP_NAME: &str = "Framekit";

/// Version of the stdio JSON-RPC protocol spoken with runtime sidecars.
pub const BRIDGE_PROTOCOL_VERSION: u32 = 1;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_populated_for_both_themes() {
        assert_eq!(tokens::FONT_SANS, "Outfit");
        assert_eq!(tokens::dark::BG, "#0B0D10");
        assert_eq!(tokens::light::BG, "#F6F3EC");
        assert_eq!(tokens::dark::ACCENT, tokens::track::VOICE);
        assert_eq!(tokens::layout::WINDOW_MIN_WIDTH, 1120.0);
        assert_eq!(tokens::layout::WINDOW_MIN_HEIGHT, 720.0);
        assert!(tokens::dark::TEXT.starts_with('#'));
        assert!(tokens::light::TEXT.starts_with('#'));
    }

    #[test]
    fn app_name_and_protocol_version_are_stable() {
        assert_eq!(APP_NAME, "Framekit");
        assert_eq!(BRIDGE_PROTOCOL_VERSION, 1);
    }
}
