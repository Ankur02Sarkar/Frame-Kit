//! Shared UI primitives styled from Framekit tokens.

use framekit_core::tokens::{font_size, radius, weight};
use rune::{Color, El, Icon, TextStyle, Tx, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Kit};

use crate::icons;
use crate::state::AppState;
use crate::theme::Palette;

pub fn style(size: f32, weight_value: f32, line: f32) -> TextStyle {
    TextStyle::new(size, weight_value).lh(line)
}

pub fn body_style() -> TextStyle {
    style(font_size::BODY, weight::REGULAR, 21.0)
}

pub fn label_style() -> TextStyle {
    style(font_size::LABEL, weight::MEDIUM, 16.0)
}

pub fn caption_style() -> TextStyle {
    style(font_size::CAPTION, weight::MEDIUM, 15.0)
}

pub fn heading_style() -> TextStyle {
    style(font_size::HEADING, weight::SEMIBOLD, 30.0)
}

pub fn brand_mark(p: Palette, size: f32) -> El {
    el().key("brand-mark")
        .size(size, size)
        .radius(size * 0.29)
        .fill(p.accent)
        .center()
        .child(
            text("F")
                .font(style(size * 0.56, weight::BOLD, size * 0.7))
                .color(p.on_accent),
        )
}

pub fn ember_button(
    label: &str,
    icon: Option<&'static Icon>,
    k: &Kit,
    p: Palette,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let (accent, hover, ink) = (p.accent, p.accent_hover, p.on_accent);
    let mut button = Button::new(label)
        .variant(ButtonVariant::Neutral)
        .control_size(ControlSize::Regular)
        .skin_with(move |skin| {
            skin.fill(accent)
                .ink(ink)
                .icon(ink)
                .hover(hover)
                .pressed(hover)
                .sheen(None)
                .shadows(Vec::new())
        })
        .on_press(on_press);
    if let Some(icon_def) = icon {
        button = button.leading_with(move |color| icons::render(icon_def, 14.0, color));
    }
    button.build(k)
}

pub fn secondary_button(
    label: &str,
    icon: Option<&'static Icon>,
    k: &Kit,
    p: Palette,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let (fill, hover, ink, border) = (p.surface, p.text.alpha(0.06), p.text, p.border);
    let mut button = Button::new(label)
        .variant(ButtonVariant::Neutral)
        .control_size(ControlSize::Regular)
        .skin_with(move |skin| {
            skin.fill(fill)
                .ink(ink)
                .icon(ink)
                .hover(hover)
                .pressed(hover)
                .ring(Some((1.0, border)))
                .sheen(None)
                .shadows(Vec::new())
        })
        .on_press(on_press);
    if let Some(icon_def) = icon {
        button = button.leading_with(move |color| icons::render(icon_def, 14.0, color));
    }
    button.build(k)
}

pub fn ghost_button(
    label: &str,
    icon: Option<&'static Icon>,
    k: &Kit,
    p: Palette,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let mut button = Button::new(label)
        .variant(ButtonVariant::Ghost)
        .control_size(ControlSize::Regular)
        .on_press(on_press);
    if let Some(icon_def) = icon {
        button = button.leading_with(move |color| icons::render(icon_def, 14.0, color));
    }
    let _ = p;
    button.build(k)
}

pub fn danger_button(
    label: &str,
    icon: Option<&'static Icon>,
    k: &Kit,
    p: Palette,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let (fill, hover, ink, border) = (
        p.danger.alpha(0.14),
        p.danger.alpha(0.24),
        p.danger,
        p.danger.alpha(0.35),
    );
    let mut button = Button::new(label)
        .variant(ButtonVariant::Danger)
        .control_size(ControlSize::Regular)
        .skin_with(move |skin| {
            skin.fill(fill)
                .ink(ink)
                .icon(ink)
                .hover(hover)
                .pressed(hover)
                .ring(Some((1.0, border)))
                .sheen(None)
                .shadows(Vec::new())
        })
        .on_press(on_press);
    if let Some(icon_def) = icon {
        button = button.leading_with(move |color| icons::render(icon_def, 14.0, color));
    }
    button.build(k)
}

pub fn selected_button(
    label: &str,
    selected: bool,
    p: Palette,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let kit = crate::theme::kit(p.dark);
    if selected {
        let (fill, ink, border) = (p.accent_soft, p.accent, p.accent);
        Button::new(label)
            .variant(ButtonVariant::Ghost)
            .control_size(ControlSize::Regular)
            .skin_with(move |skin| {
                skin.fill(fill)
                    .ink(ink)
                    .icon(ink)
                    .ring(Some((1.0, border)))
                    .sheen(None)
                    .shadows(Vec::new())
            })
            .on_press(on_press)
            .build(&kit)
    } else {
        let (ink, hover) = (p.text_muted, p.text.alpha(0.06));
        Button::new(label)
            .variant(ButtonVariant::Ghost)
            .control_size(ControlSize::Regular)
            .skin_with(move |skin| skin.ink(ink).icon(ink).hover(hover))
            .on_press(on_press)
            .build(&kit)
    }
}

pub fn icon_action(
    icon_def: &'static Icon,
    label: &str,
    variant: IconButtonVariant,
    k: &Kit,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    IconButton::new(icon_def)
        .label(label)
        .help(label)
        .variant(variant)
        .control_size(ControlSize::Small)
        .on_press(on_press)
        .build(k)
}

pub fn icon_action_enabled(
    icon_def: &'static Icon,
    label: &str,
    variant: IconButtonVariant,
    k: &Kit,
    enabled: bool,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    IconButton::new(icon_def)
        .label(label)
        .help(label)
        .variant(variant)
        .control_size(ControlSize::Small)
        .disabled(!enabled)
        .on_press(on_press)
        .build(k)
}

/// A pill badge without intrinsic width surprises (Escape from flex growth).
pub fn pill(_p: &Palette, fill: Color, ink: Color, label: &str) -> El {
    row()
        .h(22.0)
        .px(9.0)
        .items_center()
        .justify_center()
        .radius(radius::PILL)
        .fill(fill)
        .child(
            text(label)
                .font(style(font_size::CAPTION, weight::SEMIBOLD, 14.0))
                .color(ink),
        )
}

pub fn phase_badge(p: &Palette, phase: &str) -> El {
    pill(p, p.accent_soft, p.accent, phase)
}

pub fn divider(p: &Palette) -> El {
    el().w_full().h(1.0).fill(p.border)
}

pub fn meta_chip(label: &str, p: &Palette) -> El {
    row()
        .h(24.0)
        .px(8.0)
        .items_center()
        .radius(radius::SM)
        .fill(p.surface_raised)
        .child(text(label).font(caption_style()).color(p.text_muted))
}

pub fn field_error(message: &str, p: &Palette) -> El {
    row()
        .w_full()
        .items_center()
        .gap(7.0)
        .child(icons::render(&icons::WARNING, 14.0, p.danger))
        .child(
            text(message)
                .font(style(font_size::LABEL, weight::MEDIUM, 17.0))
                .color(p.danger)
                .wrap(),
        )
}

pub fn shadow_card(p: &Palette) -> El {
    col()
        .fill(p.surface)
        .border(1.0, p.border)
        .radius(radius::LG)
        .shadow(10.0, 28.0, p.bg)
}
