//! Framekit's dark and light palettes, derived from the generated design tokens.

use framekit_core::tokens;
use rune::{Color, hex};

/// The Outfit variable font, bundled into the app (SIL Open Font License 1.1).
pub const OUTFIT_FONT: &[u8] = include_bytes!("../resources/fonts/Outfit-Variable.ttf");

/// Custom font files handed to `AppSpec::fonts`.
pub const FONTS: &[&[u8]] = &[OUTFIT_FONT];

/// Snapshot of the semantic colors used by a view.
///
/// Phase 0 uses a subset of the generated palette; the remaining semantic roles are read by
/// later screens as the shell grows.
#[allow(dead_code)]
#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color,
    pub surface: Color,
    pub surface_raised: Color,
    pub border: Color,
    pub border_strong: Color,
    pub text: Color,
    pub text_muted: Color,
    pub text_faint: Color,
    pub accent: Color,
    pub accent_soft: Color,
    pub accent_2: Color,
    pub on_accent: Color,
    pub success: Color,
    pub focus: Color,
    pub selection: Color,
}

fn token(hex_color: &str) -> Color {
    hex(hex_color).unwrap_or(Color::WHITE)
}

/// Returns the Framekit palette for the requested appearance.
pub fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            bg: token(tokens::dark::BG),
            surface: token(tokens::dark::SURFACE),
            surface_raised: token(tokens::dark::SURFACE_RAISED),
            border: token(tokens::dark::BORDER),
            border_strong: token(tokens::dark::BORDER_STRONG),
            text: token(tokens::dark::TEXT),
            text_muted: token(tokens::dark::TEXT_MUTED),
            text_faint: token(tokens::dark::TEXT_FAINT),
            accent: token(tokens::dark::ACCENT),
            accent_soft: token(tokens::dark::ACCENT_SOFT),
            accent_2: token(tokens::dark::ACCENT2),
            on_accent: token(tokens::dark::ON_ACCENT),
            success: token(tokens::dark::SUCCESS),
            focus: token(tokens::dark::FOCUS),
            selection: token(tokens::dark::SELECTION),
        }
    } else {
        Palette {
            bg: token(tokens::light::BG),
            surface: token(tokens::light::SURFACE),
            surface_raised: token(tokens::light::SURFACE_RAISED),
            border: token(tokens::light::BORDER),
            border_strong: token(tokens::light::BORDER_STRONG),
            text: token(tokens::light::TEXT),
            text_muted: token(tokens::light::TEXT_MUTED),
            text_faint: token(tokens::light::TEXT_FAINT),
            accent: token(tokens::light::ACCENT),
            accent_soft: token(tokens::light::ACCENT_SOFT),
            accent_2: token(tokens::light::ACCENT2),
            on_accent: token(tokens::light::ON_ACCENT),
            success: token(tokens::light::SUCCESS),
            focus: token(tokens::light::FOCUS),
            selection: token(tokens::light::SELECTION),
        }
    }
}
