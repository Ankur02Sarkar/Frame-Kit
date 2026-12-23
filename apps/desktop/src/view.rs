//! Phase 0 foundation screen: proves the Rune shell, generated tokens and Outfit font.

use framekit_core::tokens::{font_size, radius, weight};
use rune::{Cx, El, TextStyle, col, el, row, text};

use crate::theme::{Palette, palette};

/// Application state shared by the window and its scenes.
#[derive(Default)]
pub struct State {
    /// `None` follows the system appearance; scenes pin light or dark for snapshots.
    pub theme_override: Option<bool>,
}

struct Feature {
    key: &'static str,
    eyebrow: &'static str,
    title: &'static str,
    detail: &'static str,
}

const FEATURES: &[Feature] = &[
    Feature {
        key: "feature-rune",
        eyebrow: "SHELL",
        title: "Native by Rune",
        detail: "GPU-rendered Rust UI with headless PNG and tree checks from day one.",
    },
    Feature {
        key: "feature-video",
        eyebrow: "VIDEO",
        title: "HyperFrames inside",
        detail: "Your coding agent writes deterministic HTML films; Framekit previews them.",
    },
    Feature {
        key: "feature-voice",
        eyebrow: "VOICE",
        title: "Kokoro on device",
        detail: "One-click local TTS with curated voices, installed only when you choose.",
    },
];

fn eyebrow_style() -> TextStyle {
    TextStyle::new(font_size::CAPTION + 0.5, weight::SEMIBOLD)
        .tracking(1.4)
        .lh(16.0)
}

fn body_style() -> TextStyle {
    TextStyle::new(font_size::BODY, weight::REGULAR).lh(21.0)
}

fn title_style() -> TextStyle {
    TextStyle::new(font_size::TITLE, weight::SEMIBOLD).lh(24.0)
}

fn display_style() -> TextStyle {
    TextStyle::new(font_size::DISPLAY + 8.0, weight::BOLD).lh(46.0)
}

fn brand_mark(p: Palette) -> El {
    el().key("brand-mark")
        .size(30.0, 30.0)
        .radius(9.0)
        .fill(p.accent)
        .center()
        .child(
            text("F")
                .font(TextStyle::new(17.0, weight::BOLD).lh(20.0))
                .color(p.on_accent),
        )
}

fn top_bar(p: Palette) -> El {
    row()
        .key("top-bar")
        .w_full()
        .h(56.0)
        .px(22.0)
        .items_center()
        .justify_between()
        .child(
            row()
                .key("brand")
                .items_center()
                .gap(10.0)
                .child(brand_mark(p))
                .child(
                    text("Framekit")
                        .key("brand-title")
                        .font(title_style())
                        .color(p.text),
                ),
        )
        .child(
            row()
                .key("phase-pill")
                .role("status")
                .label("Phase 0 foundation")
                .h(26.0)
                .px(11.0)
                .items_center()
                .gap(7.0)
                .radius(radius::PILL)
                .fill(p.surface)
                .border(1.0, p.border)
                .child(el().size(6.0, 6.0).radius(3.0).fill(p.accent_2))
                .child(
                    text("Phase 0 · Foundation")
                        .font(TextStyle::new(font_size::LABEL, weight::MEDIUM).lh(16.0))
                        .color(p.text_muted),
                ),
        )
}

fn feature_card(p: Palette, feature: &Feature) -> El {
    col()
        .key(feature.key)
        .w(236.0)
        .gap(9.0)
        .px(18.0)
        .py(18.0)
        .radius(radius::LG)
        .fill(p.surface)
        .border(1.0, p.border)
        .shadow(10.0, 28.0, p.bg)
        .child(text(feature.eyebrow).font(eyebrow_style()).color(p.accent))
        .child(
            text(feature.title)
                .font(TextStyle::new(15.0, weight::SEMIBOLD).lh(20.0))
                .color(p.text),
        )
        .child(
            text(feature.detail)
                .font(body_style())
                .color(p.text_muted)
                .wrap(),
        )
}

fn footer_item(p: Palette, label: &str, value: &str) -> El {
    row()
        .items_center()
        .gap(7.0)
        .child(el().size(5.0, 5.0).radius(2.5).fill(p.success))
        .child(
            text(label)
                .font(TextStyle::new(font_size::LABEL, weight::MEDIUM).lh(16.0))
                .color(p.text_faint),
        )
        .child(
            text(value)
                .font(TextStyle::new(font_size::LABEL, weight::SEMIBOLD).lh(16.0))
                .color(p.text_muted),
        )
}

/// The root view of the Framekit desktop window.
pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let dark = s.theme_override.unwrap_or_else(|| cx.system_dark());
    let p = palette(dark);

    let hero = col()
        .key("hero")
        .w(744.0)
        .gap(16.0)
        .child(
            row()
                .key("eyebrow-row")
                .items_center()
                .gap(10.0)
                .child(el().w(24.0).h(1.0).fill(p.accent))
                .child(
                    text("QUIET STUDIO FOR AGENT-BUILT VIDEO")
                        .font(eyebrow_style())
                        .color(p.accent),
                ),
        )
        .child(
            text("Your agent makes the video.")
                .key("headline")
                .font(display_style())
                .color(p.text),
        )
        .child(
            text("You stay in the frame.")
                .key("headline-accent")
                .font(display_style())
                .color(p.accent),
        )
        .child(
            text(
                "Framekit connects the coding agent you already use to a native studio: prompt with references, review every frame in a precise player and timeline, and add titles, music and voiceovers locally.",
            )
            .key("lede")
            .w(620.0)
            .wrap()
            .font(TextStyle::new(16.0, weight::REGULAR).lh(26.0))
            .color(p.text_muted),
        );

    let features = row()
        .key("feature-row")
        .gap(14.0)
        .items_center()
        .child(feature_card(p, &FEATURES[0]))
        .child(feature_card(p, &FEATURES[1]))
        .child(feature_card(p, &FEATURES[2]));

    let stage = col()
        .key("stage")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .items_center()
        .justify_center()
        .gap(34.0)
        .px(32.0)
        .child(hero)
        .child(features);

    let footer = col()
        .key("footer")
        .w_full()
        .gap(0.0)
        .child(el().w_full().h(1.0).fill(p.border))
        .child(
            row()
                .key("footer-row")
                .w_full()
                .h(44.0)
                .px(22.0)
                .items_center()
                .justify_between()
                .child(
                    row()
                        .items_center()
                        .gap(18.0)
                        .child(footer_item(p, "Font", "Outfit Variable"))
                        .child(footer_item(p, "Tokens", "Generated"))
                        .child(footer_item(p, "Headless", "PNG + tree")),
                )
                .child(
                    text("Rune · HyperFrames · Kokoro-82M")
                        .font(TextStyle::new(font_size::LABEL, weight::MEDIUM).lh(16.0))
                        .color(p.text_faint),
                ),
        );

    col()
        .key("root")
        .w_full()
        .h_full()
        .fill(p.bg)
        .child(top_bar(p))
        .child(stage)
        .child(footer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use framekit_core::tokens::layout;
    use rune::{Env, Runtime};

    fn runtime(state: State, dark: bool) -> Runtime<State> {
        let env = Env {
            system_dark: dark,
            scale: 2.0,
        };
        let mut rt = Runtime::new(
            state,
            view,
            (layout::WINDOW_DEFAULT_WIDTH, layout::WINDOW_DEFAULT_HEIGHT),
            env,
        );
        rt.frame(0.0);
        rt
    }

    #[test]
    fn foundation_screen_renders_keyed_structure() {
        let rt = runtime(State::default(), true);
        for key in [
            "root",
            "top-bar",
            "brand-mark",
            "brand-title",
            "phase-pill",
            "headline",
            "headline-accent",
            "lede",
            "feature-row",
            "feature-rune",
            "feature-video",
            "feature-voice",
            "footer-row",
        ] {
            assert!(rt.find(key).is_some(), "missing keyed element: {key}");
        }
    }

    #[test]
    fn foundation_screen_fits_minimum_window() {
        let env = Env {
            system_dark: true,
            scale: 2.0,
        };
        let mut rt = Runtime::new(
            State::default(),
            view,
            (layout::WINDOW_MIN_WIDTH, layout::WINDOW_MIN_HEIGHT),
            env,
        );
        rt.frame(0.0);
        let (x, y, w, h) = layout_of(&rt, "feature-row");
        assert!(x >= 0.0 && y >= 0.0, "features start inside window");
        assert!(
            x + w <= layout::WINDOW_MIN_WIDTH + 0.5,
            "features fit horizontally: x={x} w={w}"
        );
        assert!(
            y + h <= layout::WINDOW_MIN_HEIGHT + 0.5,
            "features fit vertically: y={y} h={h}"
        );
    }

    #[test]
    fn theme_override_switches_light_and_dark_without_losing_structure() {
        let light = runtime(
            State {
                theme_override: Some(false),
            },
            true,
        );
        let dark = runtime(
            State {
                theme_override: Some(true),
            },
            false,
        );
        assert!(light.find("headline").is_some());
        assert!(dark.find("headline").is_some());
    }

    fn layout_of(rt: &Runtime<State>, key: &str) -> (f32, f32, f32, f32) {
        let rect = rt
            .presented(key)
            .unwrap_or_else(|| panic!("no rect for {key}"));
        (rect.0[0], rect.0[1], rect.0[2], rect.0[3])
    }
}
