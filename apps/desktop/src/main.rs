//! Framekit desktop — Phase 0 foundation window.
//!
//! Run with `rune dev` (or `cargo run -p framekit-desktop`). Headless checks:
//! `cargo run -p framekit-desktop -- --snap target/foundation.png --scene dark --tree target/foundation.json`.

#![forbid(unsafe_code)]

#[cfg(all(test, feature = "spike"))]
mod capabilities_spike;
mod theme;
mod view;

use framekit_core::tokens::{FONT_MONO, FONT_SANS, layout};
use rune::AppSpec;

fn main() {
    rune::run(AppSpec::<view::State> {
        fonts: theme::FONTS,
        families: (FONT_SANS, FONT_MONO),
        scenes: &[
            ("dark", |s: &mut view::State| s.theme_override = Some(true)),
            ("light", |s: &mut view::State| {
                s.theme_override = Some(false)
            }),
        ],
        min_size: Some((layout::WINDOW_MIN_WIDTH, layout::WINDOW_MIN_HEIGHT)),
        ..AppSpec::new(
            framekit_core::APP_NAME,
            (layout::WINDOW_DEFAULT_WIDTH, layout::WINDOW_DEFAULT_HEIGHT),
            view::State::default,
            view::view,
        )
    });
}
