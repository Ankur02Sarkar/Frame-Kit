//! Skills screen placeholder — custom skills are coming soon.

use framekit_core::tokens::weight;
use rune::{El, el, text};
use rune_kit::Kit;

use crate::icons;
use crate::state::AppState;
use crate::theme::Palette;
use crate::views::widgets::{self, body_style, style};
use crate::views::{page_column, page_heading, scroll_page};

pub fn view(_state: &AppState, p: &Palette, _k: &Kit) -> El {
    let page = page_column()
        .child(page_heading(
            p,
            "Skills",
            Some("Extend how your agent works. Custom skills are coming soon."),
        ))
        .child(
            widgets::shadow_card(p)
                .key("skills-coming-soon")
                .w_full()
                .items_center()
                .py(64.0)
                .px(32.0)
                .gap(12.0)
                .child(
                    el().size(60.0, 60.0)
                        .radius(30.0)
                        .fill(p.accent_soft)
                        .center()
                        .child(icons::render(&icons::SKILLS, 24.0, p.accent)),
                )
                .child(widgets::pill(p, p.surface_overlay, p.text_muted, "Coming soon"))
                .child(
                    text("Skills are coming soon")
                        .key("skills-coming-soon-title")
                        .font(style(21.0, weight::SEMIBOLD, 28.0))
                        .color(p.text),
                )
                .child(
                    text("Custom and third-party skills are coming in a future update. Your agent already has what it needs to edit videos, add voiceovers and music, and follow your design brief.")
                        .w(470.0)
                        .wrap()
                        .align(rune::Align::Center)
                        .font(body_style())
                        .color(p.text_muted),
                ),
        );
    scroll_page(page)
}
