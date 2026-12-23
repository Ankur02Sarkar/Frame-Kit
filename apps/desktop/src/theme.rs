//! Framekit's dark and light palettes + `rune-kit` theme derived from generated design tokens.

use framekit_core::settings::ThemePreference;
use framekit_core::tokens::{dark, font_size, light, radius, weight};
use rune::{Color, TextStyle, hex};
use rune_kit::{Kit, Palette as KitPalette, Radius as KitRadius, StateColors, Type as KitType};

/// Outfit Variable (SIL Open Font License 1.1), bundled into the app.
pub const OUTFIT_FONT: &[u8] = include_bytes!("../resources/fonts/Outfit-Variable.ttf");
/// IBM Plex Mono Regular/Medium (SIL Open Font License 1.1).
pub const IBM_PLEX_REGULAR: &[u8] = include_bytes!("../resources/fonts/IBMPlexMono-Regular.ttf");
pub const IBM_PLEX_MEDIUM: &[u8] = include_bytes!("../resources/fonts/IBMPlexMono-Medium.ttf");

/// Custom font files handed to `AppSpec::fonts`.
pub const FONTS: &[&[u8]] = &[OUTFIT_FONT, IBM_PLEX_REGULAR, IBM_PLEX_MEDIUM];

/// Snapshot of the semantic colors used by views.
#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub bg: Color,
    pub surface: Color,
    pub surface_raised: Color,
    pub surface_overlay: Color,
    pub border: Color,
    pub border_strong: Color,
    pub text: Color,
    pub text_muted: Color,
    pub text_faint: Color,
    pub accent: Color,
    pub accent_hover: Color,
    pub accent_soft: Color,
    pub accent_2: Color,
    pub on_accent: Color,
    pub success: Color,
    pub warning: Color,
    pub danger: Color,
    pub focus: Color,
    pub stage: Color,
    pub stage_grid: Color,
    pub scrim: Color,
}

fn token(hex_color: &str) -> Color {
    hex(hex_color).unwrap_or(Color::WHITE)
}

/// Returns the Framekit palette for the requested appearance.
pub fn palette(dark_mode: bool) -> Palette {
    if dark_mode {
        Palette {
            dark: true,
            bg: token(dark::BG),
            surface: token(dark::SURFACE),
            surface_raised: token(dark::SURFACE_RAISED),
            surface_overlay: token(dark::SURFACE_OVERLAY),
            border: token(dark::BORDER),
            border_strong: token(dark::BORDER_STRONG),
            text: token(dark::TEXT),
            text_muted: token(dark::TEXT_MUTED),
            text_faint: token(dark::TEXT_FAINT),
            accent: token(dark::ACCENT),
            accent_hover: token(dark::ACCENT_HOVER),
            accent_soft: token(dark::ACCENT_SOFT),
            accent_2: token(dark::ACCENT2),
            on_accent: token(dark::ON_ACCENT),
            success: token(dark::SUCCESS),
            warning: token(dark::WARNING),
            danger: token(dark::DANGER),
            focus: token(dark::FOCUS),
            stage: token(dark::STAGE),
            stage_grid: token(dark::STAGE_GRID),
            scrim: token(dark::SCRIM),
        }
    } else {
        Palette {
            dark: false,
            bg: token(light::BG),
            surface: token(light::SURFACE),
            surface_raised: token(light::SURFACE_RAISED),
            surface_overlay: token(light::SURFACE_OVERLAY),
            border: token(light::BORDER),
            border_strong: token(light::BORDER_STRONG),
            text: token(light::TEXT),
            text_muted: token(light::TEXT_MUTED),
            text_faint: token(light::TEXT_FAINT),
            accent: token(light::ACCENT),
            accent_hover: token(light::ACCENT_HOVER),
            accent_soft: token(light::ACCENT_SOFT),
            accent_2: token(light::ACCENT2),
            on_accent: token(light::ON_ACCENT),
            success: token(light::SUCCESS),
            warning: token(light::WARNING),
            danger: token(light::DANGER),
            focus: token(light::FOCUS),
            stage: token(light::STAGE),
            stage_grid: token(light::STAGE_GRID),
            scrim: token(light::SCRIM),
        }
    }
}

/// Resolves an appearance preference against the current system appearance.
pub fn effective_dark(preference: ThemePreference, system_dark: bool) -> bool {
    match preference {
        ThemePreference::System => system_dark,
        ThemePreference::Light => false,
        ThemePreference::Dark => true,
    }
}

fn state(base: Color, fg: Color) -> StateColors {
    StateColors {
        bg: base,
        fg,
        border: fg.alpha(0.35),
        icon: fg,
    }
}

/// Builds the `rune-kit` theme used by inputs, dialogs, menus and toasts from tokens.
pub fn kit(dark_mode: bool) -> Kit {
    let p = palette(dark_mode);
    let mut kit = Kit::neutral(dark_mode);
    kit.c = KitPalette {
        page: p.bg,
        bg_base: if dark_mode { p.surface_raised } else { p.bg },
        bg_deep: p.bg,
        layer_01: p.surface,
        layer_02: p.surface_raised,
        layer_03: p.surface_overlay,
        layer_04: p.surface_overlay,
        bg_inverse: p.text,
        bg_contrast: p.text,
        bg_button_neutral: p.surface_raised,
        bg_icon_button_contrast: p.text,
        bg_accent: p.accent,
        submit_highlight: Color::WHITE.alpha(0.2),
        submit_hover: Color::WHITE.alpha(0.12),
        submit_fg: p.on_accent,
        submit_icon: p.on_accent,
        text_base: p.text,
        text_muted: p.text_muted,
        text_faint: p.text_faint,
        text_inverse: p.on_accent,
        text_contrast: p.on_accent,
        text_accent: p.accent,
        icon_base: p.text,
        icon_muted: p.text_muted,
        icon_faint: p.text_faint,
        icon_inverse: p.on_accent,
        icon_contrast: p.on_accent,
        icon_accent: p.accent,
        border_muted: p.border,
        border_base: p.border,
        border_strong: p.border_strong,
        border_focus: p.focus,
        hover: p.text.alpha(0.06),
        pressed: p.text.alpha(0.10),
        contrast_hover: Color::WHITE.alpha(0.10),
        contrast_pressed: Color::WHITE.alpha(0.20),
        scrim: p.scrim,
        depth_top: Color::WHITE,
        depth_bottom: Color::WHITE.alpha(0.0),
        white: Color::WHITE,
        black: Color::BLACK,
        knob: p.surface_raised,
        knob_on: p.on_accent,
        success: state(p.success.alpha(0.14), p.success),
        warning: state(p.warning.alpha(0.14), p.warning),
        danger: state(p.danger.alpha(0.14), p.danger),
        info: state(p.accent_2.alpha(0.14), p.accent_2),
        surface_base: p.surface,
        surface_weak: p.surface_raised,
        surface_hover: p.text.alpha(0.06),
        surface_raised: p.surface_raised,
        surface_raised_base: p.surface_raised,
        surface_raised_hover: p.surface_overlay,
        surface_float: p.surface_overlay,
        surface_disabled: p.surface_raised,
        border_weak: p.border,
        border_hover: p.border_strong,
        border_active: p.accent,
        border_disabled: p.border,
        text_strong: p.text,
        text_weak: p.text_muted,
        text_invert_strong: p.on_accent,
        icon_weaker: p.text_faint,
        std_border: p.border,
        std_icon: p.text_muted,
        std_icon_invert: p.on_accent,
        std_icon_strong: p.text,
        std_text: p.text,
    };
    kit.radius = KitRadius {
        xs: 4.0,
        sm: radius::SM,
        md: radius::MD,
        lg: radius::LG,
        xl: radius::XL,
    };
    kit.ty = KitType {
        ui: TextStyle::new(font_size::BODY, weight::REGULAR).lh(20.0),
        ui_medium: TextStyle::new(font_size::BODY, weight::SEMIBOLD).lh(20.0),
        ui_compact: TextStyle::new(font_size::LABEL, weight::MEDIUM).lh(16.0),
        small: TextStyle::new(font_size::LABEL, weight::MEDIUM).lh(16.0),
        small_medium: TextStyle::new(font_size::LABEL, weight::SEMIBOLD).lh(16.0),
        body: TextStyle::new(font_size::BODY, weight::REGULAR).lh(21.0),
        body_medium: TextStyle::new(font_size::BODY, weight::SEMIBOLD).lh(21.0),
        text_small: TextStyle::new(font_size::LABEL, weight::REGULAR).lh(16.0),
        text_small_medium: TextStyle::new(font_size::LABEL, weight::SEMIBOLD).lh(16.0),
        text_xsmall: TextStyle::new(font_size::CAPTION, weight::MEDIUM).lh(14.0),
        text_xsmall_medium: TextStyle::new(font_size::CAPTION, weight::SEMIBOLD).lh(14.0),
        mono: TextStyle::new(font_size::LABEL, weight::REGULAR)
            .lh(18.0)
            .mono(),
    };
    kit
}

#[cfg(test)]
pub fn hex_to_rgb(hex_color: &str) -> (f64, f64, f64) {
    let raw = hex_color.trim_start_matches('#');
    let channel =
        |index: usize| u8::from_str_radix(&raw[index..index + 2], 16).unwrap_or(0) as f64 / 255.0;
    (channel(0), channel(2), channel(4))
}

#[cfg(test)]
pub fn relative_luminance(hex_color: &str) -> f64 {
    let (r, g, b) = hex_to_rgb(hex_color);
    let linear = |c: f64| {
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
}

#[cfg(test)]
pub fn contrast_ratio(foreground: &str, background: &str) -> f64 {
    let first = relative_luminance(foreground);
    let second = relative_luminance(background);
    let (lighter, darker) = if first > second {
        (first, second)
    } else {
        (second, first)
    };
    (lighter + 0.05) / (darker + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;
    use framekit_core::tokens::{dark, light};

    #[test]
    fn palette_values_match_generated_tokens() {
        let dark_palette = palette(true);
        assert_eq!(dark_palette.bg, token(dark::BG));
        assert_eq!(dark_palette.surface, token(dark::SURFACE));
        assert_eq!(dark_palette.text, token(dark::TEXT));
        assert_eq!(dark_palette.accent, token(dark::ACCENT));
        assert_eq!(dark_palette.accent_2, token(dark::ACCENT2));
        assert_eq!(dark_palette.focus, token(dark::FOCUS));
        let light_palette = palette(false);
        assert_eq!(light_palette.bg, token(light::BG));
        assert_eq!(light_palette.surface, token(light::SURFACE));
        assert_eq!(light_palette.text, token(light::TEXT));
        assert_eq!(light_palette.accent, token(light::ACCENT));
        assert_eq!(light_palette.accent_2, token(light::ACCENT2));
        assert_eq!(light_palette.danger, token(light::DANGER));
    }

    #[test]
    fn kit_palette_uses_tokens() {
        let dark_kit = kit(true);
        assert_eq!(dark_kit.c.page, token(dark::BG));
        assert_eq!(dark_kit.c.bg_accent, token(dark::ACCENT));
        assert_eq!(dark_kit.c.text_base, token(dark::TEXT));
        assert_eq!(dark_kit.c.border_focus, token(dark::FOCUS));
        let light_kit = kit(false);
        assert_eq!(light_kit.c.page, token(light::BG));
        assert_eq!(light_kit.c.bg_base, token(light::BG));
        assert_eq!(light_kit.c.text_base, token(light::TEXT));
    }

    #[test]
    fn effective_dark_resolves_preferences() {
        assert!(effective_dark(ThemePreference::System, true));
        assert!(!effective_dark(ThemePreference::System, false));
        assert!(effective_dark(ThemePreference::Dark, false));
        assert!(!effective_dark(ThemePreference::Light, true));
    }

    #[test]
    fn primary_contrast_meets_wcag_aa() {
        for (label, fg, bg) in [
            ("dark text/bg", dark::TEXT, dark::BG),
            ("dark text/surface", dark::TEXT, dark::SURFACE),
            ("dark muted/surface", dark::TEXT_MUTED, dark::SURFACE),
            ("dark button", dark::ON_ACCENT, dark::ACCENT),
            ("light text/bg", light::TEXT, light::BG),
            ("light text/surface", light::TEXT, light::SURFACE),
            ("light muted/surface", light::TEXT_MUTED, light::SURFACE),
            ("light button", light::ON_ACCENT, light::ACCENT),
            ("light accent on bg", light::ACCENT, light::BG),
        ] {
            let ratio = contrast_ratio(fg, bg);
            assert!(ratio >= 4.5, "{label} contrast {ratio:.2} < 4.5");
        }
    }
}
