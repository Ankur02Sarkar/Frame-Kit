//! Window shell: titlebar band, custom rail, content host, overlays and toasts.

use framekit_core::settings::Screen;
use framekit_core::tokens::{font_size, radius, weight};
use rune::{Color, Cx, El, Icon, Key, KeyEvent, ScrollSpec, Tx, col, el, row, text};
use rune_kit::{Kit, Toast, ToastRegion};

use crate::icons;
use crate::state::{AppState, ToastKind};
use crate::theme::{Palette, kit, palette};

pub mod agent_dock;
pub mod agents;
pub mod dialogs;
pub mod home;
pub mod music;
pub mod onboarding;
pub mod settings;
pub mod skills;
pub mod tabs;
pub mod templates;
pub mod voices;
pub mod widgets;
pub mod workspace;

use widgets::{body_style, brand_mark, style};

pub fn view(state: &AppState, cx: &mut Cx<AppState>) -> El {
    crate::agent_mascot::note_system_reduced_motion(cx.system_reduced_motion());
    let dark = state.display_theme(cx.system_dark());
    let p = palette(dark);
    let k = kit(dark);

    let mut screen_layer: Vec<El> = Vec::new();
    let content = match state.screen {
        Screen::Home => home::view(state, &p, &k, cx.window_size().0, &mut screen_layer),
        Screen::Project => workspace::view(state, &p, &k, cx.window_size().0, &mut screen_layer),
        Screen::Templates => templates::view(state, &p, &k),
        Screen::Voices => voices::view(state, &p, &k),
        Screen::Skills => skills::view(state, &p, &k),
        Screen::Agents => agents::view(state, &p, &k),
        Screen::Settings => settings::view(state, &p, &k, cx),
    };

    let shell = shell(state, cx, &p, &k, content);

    let mut layer: Vec<El> = screen_layer;
    if state.onboarding.is_some() {
        onboarding::build(state, &k, &p, &mut layer);
    } else {
        dialogs::build(state, &k, &p, &mut layer);
    }
    if let Some(toasts) = toasts_region(state, &k, &p) {
        layer.push(toasts);
    }
    rune_kit::root(shell, layer)
}

fn shell(state: &AppState, cx: &mut Cx<AppState>, p: &Palette, k: &Kit, content: El) -> El {
    let rail_width = if state.settings.rail_expanded {
        state.settings.rail_width.clamp(
            framekit_core::tokens::layout::RAIL_WIDTH_MIN,
            framekit_core::tokens::layout::RAIL_WIDTH_MAX,
        )
    } else {
        framekit_core::tokens::layout::RAIL_WIDTH
    };
    let inset = cx.titlebar_inset().max(0.0);
    let titlebar = titlebar(state, inset, p);
    let rail = rail(state, rail_width, p, k);
    let handle = if state.settings.rail_expanded {
        Some(resize_handle(state, p))
    } else {
        None
    };

    let mut body_row = row()
        .key("shell-body")
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .items_stretch()
        .child(rail);
    if let Some(handle) = handle {
        body_row = body_row.child(handle);
    }
    let mut content_col = col()
        .key("content-host")
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .min_h(0.0)
        .fill(p.bg);
    if let Some(strip) = tabs::strip(state, p) {
        content_col = content_col.child(strip).child(
            el().key("tab-strip-divider")
                .w_full()
                .h(1.0)
                .shrink()
                .fill(p.border),
        );
    }
    body_row = body_row.child(content_col.child(content));

    col()
        .key("root")
        .w_full()
        .h_full()
        .fill(p.bg)
        .child(titlebar)
        .child(body_row)
}

fn titlebar(state: &AppState, inset: f32, p: &Palette) -> El {
    let section = match state.screen {
        Screen::Home | Screen::Project => "Projects",
        Screen::Templates => "Templates",
        Screen::Voices => "Voices",
        Screen::Skills => "Skills",
        Screen::Agents => "Agents",
        Screen::Settings => "Settings",
    };
    row()
        .key("titlebar")
        .w_full()
        .h(44.0)
        .pl(inset + 12.0)
        .pr(18.0)
        .items_center()
        .gap(9.0)
        .window_drag()
        .child(brand_mark(*p, 22.0))
        .child(
            text("Framekit")
                .key("brand-title")
                .font(style(15.0, weight::SEMIBOLD, 20.0))
                .color(p.text),
        )
        .child(el().w(1.0).h(14.0).fill(p.border))
        .child(
            text(section)
                .key("titlebar-section")
                .font(style(font_size::LABEL, weight::MEDIUM, 16.0))
                .color(p.text_muted),
        )
}

fn rail(state: &AppState, width: f32, p: &Palette, k: &Kit) -> El {
    let expanded = state.settings.rail_expanded;
    let active = |screen: Screen| match screen {
        Screen::Home => matches!(state.screen, Screen::Home | Screen::Project),
        other => state.screen == other,
    };

    let toggle = if expanded {
        row().w_full().justify_between().items_center().child(
            widgets::icon_action(
                &icons::COLLAPSE,
                "Collapse sidebar",
                rune_kit::IconButtonVariant::Ghost,
                k,
                |s: &mut AppState, _| s.toggle_rail(),
            )
            .key("rail-toggle"),
        )
    } else {
        row().w_full().justify_center().items_center().child(
            widgets::icon_action(
                &icons::EXPAND,
                "Expand sidebar",
                rune_kit::IconButtonVariant::Ghost,
                k,
                |s: &mut AppState, _| s.toggle_rail(),
            )
            .key("rail-toggle"),
        )
    };

    let nav = col()
        .key("rail-nav")
        .w_full()
        .gap(4.0)
        .child(nav_item(
            state,
            Screen::Home,
            "Projects",
            &icons::PROJECTS,
            active(Screen::Home),
            expanded,
            p,
        ))
        .child(nav_item(
            state,
            Screen::Templates,
            "Templates",
            &icons::TEMPLATES,
            active(Screen::Templates),
            expanded,
            p,
        ))
        .child(nav_item(
            state,
            Screen::Voices,
            "Voices",
            &icons::VOICES,
            active(Screen::Voices),
            expanded,
            p,
        ))
        .child(nav_item(
            state,
            Screen::Skills,
            "Skills",
            &icons::SKILLS,
            active(Screen::Skills),
            expanded,
            p,
        ))
        .child(nav_item(
            state,
            Screen::Agents,
            "Agents",
            &icons::AGENTS,
            active(Screen::Agents),
            expanded,
            p,
        ));

    let mut rail_col = col()
        .key("rail")
        .w(width)
        .h_full()
        .shrink()
        .fill(p.surface)
        .pt(8.0)
        .pb(12.0)
        .px(if expanded { 10.0 } else { 8.0 })
        .gap(10.0)
        .child(toggle)
        .child(nav)
        .child(el().key("rail-spacer").grow(1.0).min_h(0.0))
        .child(nav_item(
            state,
            Screen::Settings,
            "Settings",
            &icons::SETTINGS,
            active(Screen::Settings),
            expanded,
            p,
        ));

    if expanded {
        rail_col = rail_col.child(
            text(format!("v{}", framekit_core::APP_VERSION))
                .key("rail-version")
                .font(style(font_size::CAPTION, weight::MEDIUM, 14.0))
                .color(p.text_faint)
                .pl(12.0),
        );
    }

    row()
        .key("rail-frame")
        .w(width + 1.0)
        .h_full()
        .shrink()
        .items_stretch()
        .child(rail_col)
        .child(el().key("rail-divider").w(1.0).h_full().fill(p.border))
}

fn nav_item(
    state: &AppState,
    screen: Screen,
    label: &'static str,
    icon_def: &'static Icon,
    active: bool,
    expanded: bool,
    p: &Palette,
) -> El {
    let key: &'static str = match screen {
        Screen::Home => "projects",
        Screen::Templates => "templates",
        Screen::Voices => "voices",
        Screen::Skills => "skills",
        Screen::Agents => "agents",
        Screen::Settings => "settings",
        Screen::Project => "project",
    };
    let hovered = state.hovered.as_deref() == Some(key);
    let fill = if active {
        p.surface_raised
    } else if hovered {
        p.text.alpha(0.05)
    } else {
        Color::TRANSPARENT
    };
    let ink = if active { p.text } else { p.text_muted };
    let icon_color = if active { p.accent } else { p.text_muted };

    let mut item = row()
        .key(format!("nav-{key}"))
        .w_full()
        .h(38.0)
        .px(if expanded { 10.0 } else { 0.0 })
        .items_center()
        .gap(10.0)
        .radius(radius::MD)
        .fill(fill)
        .focusable(true)
        .role("button")
        .label(match (screen, active) {
            (Screen::Skills, true) => "Skills, coming soon, current".to_string(),
            (Screen::Skills, false) => "Skills, coming soon".to_string(),
            (_, true) => format!("{label}, current"),
            (_, false) => label.to_string(),
        })
        .help(label)
        .focus_ring(2.0, 2.0, p.focus)
        .on_hover_change(move |s: &mut AppState, inside, _| {
            if inside {
                s.hovered = Some(key.to_string());
            } else if s.hovered.as_deref() == Some(key) {
                s.hovered = None;
            }
        })
        .on_press(move |s: &mut AppState, _tx: &mut Tx| s.navigate(screen))
        .on_key(move |s: &mut AppState, ev: &KeyEvent, _tx| {
            if activation_key(ev) {
                s.navigate(screen);
                true
            } else {
                false
            }
        });
    if !expanded {
        item = item.justify_center();
    }
    item = item.child(
        el().key(format!("nav-{key}-indicator"))
            .w(3.0)
            .h(18.0)
            .radius(1.5)
            .fill(if active { p.accent } else { Color::TRANSPARENT }),
    );
    item = item.child(icons::render(icon_def, 17.0, icon_color).key(format!("nav-{key}-icon")));
    if expanded {
        item = item.child(
            text(label)
                .key(format!("nav-{key}-label"))
                .font(if active {
                    style(font_size::BODY, weight::SEMIBOLD, 20.0)
                } else {
                    style(font_size::BODY, weight::MEDIUM, 20.0)
                })
                .color(ink),
        );
        if screen == Screen::Skills {
            item = item.child(
                widgets::pill(p, p.surface_overlay, p.text_muted, "Soon").key("nav-skills-soon"),
            );
        }
    }
    item
}

pub fn activation_key(ev: &KeyEvent) -> bool {
    matches!(ev.key, Key::Enter) || matches!(&ev.key, Key::Text(value) if value == " ")
}

fn resize_handle(state: &AppState, p: &Palette) -> El {
    let dragging = state.rail_drag_start.is_some();
    el().key("rail-resize")
        .w(5.0)
        .h_full()
        .fill(
            if dragging || state.hovered.as_deref() == Some("rail-resize") {
                p.accent.alpha(0.55)
            } else {
                Color::TRANSPARENT
            },
        )
        .cursor(rune::Cursor::ResizeEw)
        .role("separator")
        .label("Resize sidebar")
        .focusable(true)
        .on_hover_change(move |s: &mut AppState, inside, _| {
            if inside {
                s.hovered = Some("rail-resize".to_string());
            } else if s.hovered.as_deref() == Some("rail-resize") {
                s.hovered = None;
            }
        })
        .on_drag(|s: &mut AppState, drag, _tx| match drag.phase {
            rune::Phase::Down => {
                s.rail_drag_start = Some(s.settings.rail_width);
            }
            rune::Phase::Move => {
                if let Some(start) = s.rail_drag_start {
                    s.settings.rail_width = (start + drag.dx).clamp(
                        framekit_core::tokens::layout::RAIL_WIDTH_MIN,
                        framekit_core::tokens::layout::RAIL_WIDTH_MAX,
                    );
                }
            }
            rune::Phase::Up => {
                s.rail_drag_start = None;
                s.persist_settings();
            }
        })
}

fn toasts_region(state: &AppState, k: &Kit, p: &Palette) -> Option<El> {
    if state.toasts.is_empty() {
        return None;
    }
    let mut region = ToastRegion::new();
    for toast in &state.toasts {
        let id = toast.id;
        let (icon_def, role) = match toast.kind {
            ToastKind::Info => (&icons::INFO, "status"),
            ToastKind::Success => (&icons::CHECK, "status"),
            ToastKind::Error => (&icons::WARNING, "alert"),
        };
        let _ = p;
        let mut built = Toast::new(format!("toast-{id}"), toast.title.clone())
            .role(role)
            .icon(k, icon_def)
            .closable()
            .on_close(move |s: &mut AppState| s.dismiss_toast(id));
        if let Some(detail) = &toast.detail {
            built = built.description(detail.clone());
        }
        let el = built.build(k).key(format!("toast-{id}"));
        region = region.toast(el);
    }
    Some(region.build(k))
}

/// Constrained page scroll host used by every screen.
pub fn scroll_page(page: El) -> El {
    col()
        .key("page-scroll")
        .w_full()
        .h_full()
        .min_h(0.0)
        .items_center()
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(page)
}

/// Standard inner page column (max readable width, consistent padding).
pub fn page_column() -> El {
    col()
        .w_full()
        .max_w(1080.0)
        .px(34.0)
        .pt(22.0)
        .pb(36.0)
        .gap(22.0)
}

pub fn page_heading(p: &Palette, title: &str, subtitle: Option<&str>) -> El {
    let mut col = col().key("page-heading").gap(5.0).child(
        text(title)
            .key("page-title")
            .font(widgets::heading_style())
            .color(p.text),
    );
    if let Some(subtitle) = subtitle {
        col = col.child(
            text(subtitle)
                .key("page-subtitle")
                .font(body_style())
                .color(p.text_muted)
                .wrap(),
        );
    }
    col
}
