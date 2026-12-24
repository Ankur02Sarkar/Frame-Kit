//! Skills screen: bundled Framekit/HyperFrames skills, installed extras, folder install and
//! SKILL.md detail preview.

use framekit_core::skills::{SkillEntry, SkillLayer};
use framekit_core::tokens::{font_size, radius, weight};
use rune::{El, FileDialogOptions, ScrollSpec, TextStyle, Tx, col, el, row, text};
use rune_kit::Kit;

use crate::icons;
use crate::state::AppState;
use crate::theme::Palette;
use crate::views::widgets::{self, body_style, caption_style, style};
use crate::views::{page_heading, scroll_page};

fn layer_label(layer: SkillLayer) -> &'static str {
    match layer {
        SkillLayer::Bundled => "Bundled",
        SkillLayer::User => "User installed",
        SkillLayer::Project => "Project",
    }
}

fn strip_front_matter(text: &str) -> &str {
    if let Some(rest) = text.strip_prefix("---")
        && let Some(index) = rest.find("\n---")
    {
        return rest[index + 4..].trim_start();
    }
    text
}

pub fn view(state: &AppState, p: &Palette, k: &Kit) -> El {
    let catalogue = &state.skills.catalogue;
    let bundled = catalogue
        .entries
        .iter()
        .filter(|entry| entry.layer == SkillLayer::Bundled)
        .count();
    let extras = catalogue
        .entries
        .iter()
        .filter(|entry| entry.layer != SkillLayer::Bundled)
        .count();

    let mut page = col()
        .key("skills-page")
        .w_full()
        .min_w(0.0)
        .gap(18.0)
        .child(page_heading(
            p,
            "Skills",
            Some("Skills are folders of instructions your agent loads on demand. Active skills are injected into every project session and read in full with framekit skill get."),
        ))
        .child(
            row()
                .key("skills-summary")
                .w_full()
                .items_center()
                .gap(10.0)
                .child(widgets::pill(
                    p,
                    p.accent_soft,
                    p.accent,
                    &format!("{} active", catalogue.active_count()),
                ))
                .child(
                    text(format!(
                        "{bundled} bundled · {extras} installed extra{}",
                        if extras == 1 { "" } else { "s" }
                    ))
                    .font(caption_style())
                    .color(p.text_muted),
                )
                .child(el().grow(1.0).min_w(0.0))
                .child(
                    widgets::ghost_button(
                        "Refresh",
                        Some(&icons::REFRESH),
                        k,
                        *p,
                        |s: &mut AppState, _tx: &mut Tx| {
                            s.skills.error = None;
                            s.refresh_skills();
                        },
                    )
                    .key("skills-refresh"),
                )
                .child(
                    widgets::ember_button(
                        "Add skill…",
                        Some(&icons::PLUS),
                        k,
                        *p,
                        |_s: &mut AppState, tx: &mut Tx| {
                            let options = FileDialogOptions {
                                title: "Choose a skill folder (SKILL.md + framekit.json)".into(),
                                directory: None,
                                confirm_label: Some("Add skill".into()),
                                ..FileDialogOptions::default()
                            };
                            tx.open_folder(options, |s: &mut AppState, result, _tx| {
                                match result {
                                    Ok(Some(path)) => s.install_skill_folder(&path),
                                    Ok(None) => {}
                                    Err(error) => {
                                        s.skills.error = Some(format!(
                                            "Could not open the folder picker: {error}"
                                        ));
                                    }
                                }
                            });
                        },
                    )
                    .key("skills-add"),
                ),
        );

    if let Some(error) = &state.skills.error {
        page = page.child(widgets::field_error(error, p).key("skills-error"));
    }
    for warning in &catalogue.warnings {
        page = page.child(
            text(warning)
                .key("skills-warning")
                .font(caption_style())
                .color(p.warning)
                .wrap(),
        );
    }

    page = page.child(
        text("BUNDLED · REQUIRED FOR VIDEO")
            .font(style(font_size::CAPTION, weight::SEMIBOLD, 14.0).tracking(1.1))
            .color(p.text_faint),
    );
    let bundled_entries: Vec<&SkillEntry> = catalogue
        .entries
        .iter()
        .filter(|entry| entry.layer == SkillLayer::Bundled)
        .collect();
    page = page.child(bundle_cards(&bundled_entries, state, p, k));

    page = page.child(
        text("INSTALLED EXTRAS")
            .font(style(font_size::CAPTION, weight::SEMIBOLD, 14.0).tracking(1.1))
            .color(p.text_faint),
    );

    let mut extras_list = col().key("skills-extras").w_full().gap(10.0);
    let extras_entries: Vec<&SkillEntry> = catalogue
        .entries
        .iter()
        .filter(|entry| entry.layer != SkillLayer::Bundled)
        .collect();
    if extras_entries.is_empty() {
        extras_list = extras_list.child(
            widgets::shadow_card(p)
                .key("skills-empty-extras")
                .w_full()
                .padding(22.0)
                .gap(8.0)
                .child(
                    text("No extra skills installed")
                        .font(style(font_size::TITLE, weight::SEMIBOLD, 20.0))
                        .color(p.text),
                )
                .child(
                    text("Add a folder containing SKILL.md (Agent Skills front matter) and an optional framekit.json. Framekit validates it, copies it into app data and enables it immediately — no code changes needed.")
                        .font(body_style())
                        .color(p.text_muted)
                        .wrap(),
                ),
        );
    } else {
        for entry in &extras_entries {
            extras_list = extras_list.child(extra_card(entry, state, p, k));
        }
    }
    page = page.child(extras_list);

    let detail = detail_panel(state, p, k);
    let layout = row()
        .key("skills-layout")
        .w_full()
        .max_w(1080.0)
        .px(34.0)
        .pt(22.0)
        .pb(36.0)
        .items_start()
        .gap(18.0)
        .child(col().grow(1.0).min_w(0.0).gap(18.0).child(page))
        .child(detail);
    scroll_page(layout)
}

fn bundle_cards(entries: &[&SkillEntry], state: &AppState, p: &Palette, k: &Kit) -> El {
    let mut cards = col().key("skills-bundles").w_full().gap(10.0);
    for (uid, title, detail, icon) in [
        (
            "framekit/core",
            "Framekit Core",
            "Project format, mandatory HyperFrames policy, offline CLI loop and file boundaries. Always on.",
            &icons::CHECK,
        ),
        (
            "framekit/hyperframes",
            "HyperFrames Skill Bundle",
            "Official HyperFrames 0.10.63 core skills: render contract, CLI, registry and media-use. Required for every video task.",
            &icons::FILM,
        ),
    ] {
        let entry = entries
            .iter()
            .find(|candidate| candidate.uid == uid)
            .copied();
        let selected = state.skills.selected_uid.as_deref() == Some(uid);
        let subtitle = match entry {
            Some(entry) => format!(
                "{} · v{} · {} · {} files",
                layer_label(entry.layer),
                entry.version.as_deref().unwrap_or("0.1.0"),
                entry.license.clone().unwrap_or_else(|| "Apache-2.0".into()),
                entry.files
            ),
            None => "Bundled skill unavailable".to_string(),
        };
        let mut card = widgets::shadow_card(p)
            .key(format!("skills-bundle-{}", uid.replace('/', "-")))
            .w_full()
            .padding(16.0)
            .gap(8.0)
            .border(
                1.0,
                if selected {
                    p.accent.alpha(0.6)
                } else {
                    p.border
                },
            )
            .child(
                row()
                    .w_full()
                    .items_center()
                    .gap(11.0)
                    .child(
                        el().size(34.0, 34.0)
                            .shrink()
                            .radius(radius::SM)
                            .fill(p.accent_soft)
                            .center()
                            .child(icons::render(icon, 16.0, p.accent)),
                    )
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .gap(2.0)
                            .child(
                                text(title)
                                    .grow(1.0)
                                    .min_w(0.0)
                                    .font(style(font_size::TITLE, weight::SEMIBOLD, 21.0))
                                    .color(p.text)
                                    .wrap(),
                            )
                            .child(
                                text(subtitle)
                                    .font(caption_style())
                                    .color(p.text_faint)
                                    .wrap(),
                            ),
                    )
                    .child(if uid == "framekit/core" {
                        widgets::pill(p, p.accent_soft, p.accent, "Core · locked")
                    } else {
                        widgets::pill(p, p.accent_soft, p.accent, "Version 0.10.63")
                    }),
            )
            .child(
                text(detail)
                    .font(caption_style())
                    .color(p.text_muted)
                    .wrap(),
            );
        if entry.is_some() {
            card = card.child(
                row().w_full().items_center().justify_end().child(
                    widgets::secondary_button(
                        if selected { "Viewing" } else { "View" },
                        None,
                        k,
                        *p,
                        move |s: &mut AppState, _tx: &mut Tx| s.select_skill(uid),
                    )
                    .key(format!("skills-view-{}", uid.replace('/', "-"))),
                ),
            );
        }
        cards = cards.child(card);
    }
    cards
}

fn extra_card(entry: &SkillEntry, state: &AppState, p: &Palette, k: &Kit) -> El {
    let uid = entry.uid.clone();
    let selected = state.skills.selected_uid.as_deref() == Some(entry.uid.as_str());
    widgets::shadow_card(p)
        .key(format!("skill-card-{}", entry.uid.replace('/', "-")))
        .w_full()
        .padding(15.0)
        .gap(8.0)
        .border(
            1.0,
            if selected {
                p.accent.alpha(0.6)
            } else {
                p.border
            },
        )
        .child(
            row()
                .w_full()
                .items_center()
                .gap(9.0)
                .child(
                    text(&entry.title)
                        .font(style(font_size::BODY, weight::SEMIBOLD, 19.0))
                        .color(if entry.enabled { p.text } else { p.text_muted }),
                )
                .child(
                    text(&entry.uid)
                        .font(TextStyle::new(font_size::CAPTION, weight::REGULAR).mono())
                        .color(p.text_faint),
                )
                .child(el().grow(1.0).min_w(0.0))
                .child(if entry.enabled {
                    widgets::pill(p, p.success.alpha(0.16), p.success, "Enabled")
                } else {
                    widgets::pill(p, p.surface_overlay, p.text_muted, "Disabled")
                }),
        )
        .child(
            text(&entry.description)
                .font(caption_style())
                .color(p.text_muted)
                .wrap(),
        )
        .child(
            row()
                .w_full()
                .items_center()
                .gap(6.0)
                .child(
                    text(format!(
                        "{} · v{} · {}",
                        layer_label(entry.layer),
                        entry.version.as_deref().unwrap_or("1.0.0"),
                        entry.source
                    ))
                    .font(caption_style())
                    .color(p.text_faint)
                    .grow(1.0)
                    .min_w(0.0)
                    .truncate(),
                )
                .child(
                    widgets::secondary_button(
                        if selected { "Viewing" } else { "View" },
                        None,
                        k,
                        *p,
                        {
                            let uid = uid.clone();
                            move |s: &mut AppState, _tx: &mut Tx| s.select_skill(&uid)
                        },
                    )
                    .key(format!("skill-view-{}", entry.uid.replace('/', "-"))),
                )
                .child(
                    widgets::secondary_button(
                        if entry.enabled { "Disable" } else { "Enable" },
                        None,
                        k,
                        *p,
                        {
                            let uid = uid.clone();
                            move |s: &mut AppState, _tx: &mut Tx| s.toggle_skill(&uid)
                        },
                    )
                    .key(format!("skill-toggle-{}", entry.uid.replace('/', "-"))),
                )
                .child(
                    widgets::ghost_button("Remove", Some(&icons::TRASH), k, *p, {
                        let uid = uid.clone();
                        move |s: &mut AppState, _tx: &mut Tx| s.remove_skill(&uid)
                    })
                    .key(format!("skill-remove-{}", entry.uid.replace('/', "-"))),
                ),
        )
}

fn detail_panel(state: &AppState, p: &Palette, k: &Kit) -> El {
    let mut panel = widgets::shadow_card(p)
        .key("skill-detail")
        .w(340.0)
        .shrink()
        .padding(18.0)
        .gap(10.0);
    let Some(uid) = state.skills.selected_uid.as_deref() else {
        return panel
            .child(
                text("Select a skill")
                    .font(style(font_size::BODY, weight::SEMIBOLD, 19.0))
                    .color(p.text),
            )
            .child(
                text("Bundled HyperFrames skills are always part of every session. Pick any skill to read its instructions.")
                    .font(caption_style())
                    .color(p.text_muted)
                    .wrap(),
            );
    };
    let Some(entry) = state.skills.catalogue.by_uid(uid) else {
        return panel.child(
            text("Skill unavailable")
                .font(body_style())
                .color(p.text_muted),
        );
    };
    panel = panel
        .child(
            row()
                .w_full()
                .items_center()
                .gap(8.0)
                .child(
                    text(&entry.title)
                        .grow(1.0)
                        .min_w(0.0)
                        .font(style(font_size::TITLE, weight::SEMIBOLD, 20.0))
                        .color(p.text),
                )
                .child(if entry.locked {
                    widgets::pill(p, p.accent_soft, p.accent, "Locked")
                } else if entry.enabled {
                    widgets::pill(p, p.success.alpha(0.16), p.success, "Enabled")
                } else {
                    widgets::pill(p, p.surface_overlay, p.text_muted, "Disabled")
                }),
        )
        .child(
            text(&entry.uid)
                .key("skill-detail-uid")
                .font(TextStyle::new(font_size::LABEL, weight::MEDIUM).mono())
                .color(p.accent),
        )
        .child(
            text(&entry.description)
                .font(caption_style())
                .color(p.text_muted)
                .wrap(),
        )
        .child(
            row()
                .w_full()
                .items_center()
                .gap(6.0)
                .child(widgets::meta_chip(layer_label(entry.layer), p))
                .child(widgets::meta_chip(
                    &format!("v{}", entry.version.as_deref().unwrap_or("1.0.0")),
                    p,
                ))
                .child(widgets::meta_chip(&format!("{} files", entry.files), p)),
        );
    if let Some(license) = &entry.license {
        panel = panel.child(
            text(format!("License: {license} · Source: {}", entry.source))
                .font(caption_style())
                .color(p.text_faint)
                .wrap(),
        );
    }
    if !entry.requires.is_empty() {
        panel = panel.child(
            text(format!("Requires: {}", entry.requires.join(", ")))
                .font(caption_style())
                .color(p.text_faint)
                .wrap(),
        );
    }
    if let Some(error) = &state.skills.loading_error {
        panel = panel.child(widgets::field_error(error, p));
    }
    if !state.skills.files.is_empty() {
        panel = panel.child(
            text(format!("Files: {}", state.skills.files.join(", ")))
                .key("skill-detail-files")
                .font(caption_style())
                .color(p.text_faint)
                .wrap(),
        );
    }
    if let Some(markdown) = &state.skills.markdown {
        let body = strip_front_matter(markdown);
        panel = panel.child(
            row()
                .key("skill-markdown-scroll")
                .w_full()
                .max_h(520.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(rune_kit::Markdown::new(body).key("skill-markdown").build(k)),
        );
    }
    panel
}

pub fn skills_chip(state: &AppState, p: &Palette, k: &Kit) -> El {
    let count = state.skills.catalogue.active_count();
    widgets::ghost_button(
        &format!("Skills {count}"),
        Some(&icons::SKILLS),
        k,
        *p,
        |s: &mut AppState, _tx: &mut Tx| {
            s.agent_ui.skills_popover_open = !s.agent_ui.skills_popover_open;
            if s.agent_ui.skills_popover_open {
                s.refresh_skills();
            }
        },
    )
    .key("dock-skills-chip")
    .help("Active skills in agent context")
    .label(format!("Active skills: {count}"))
}

pub fn skills_panel(state: &AppState, p: &Palette, k: &Kit) -> Option<El> {
    if !state.agent_ui.skills_popover_open {
        return None;
    }
    let entries = state.skills.catalogue.active_entries();
    let mut card = col()
        .key("dock-skills-popover")
        .w_full()
        .padding(12.0)
        .gap(7.0)
        .fill(p.surface_raised)
        .border(1.0, p.border)
        .child(
            row()
                .w_full()
                .items_center()
                .gap(8.0)
                .child(
                    text("Active skills")
                        .font(style(font_size::BODY, weight::SEMIBOLD, 19.0))
                        .color(p.text)
                        .grow(1.0)
                        .min_w(0.0),
                )
                .child(widgets::pill(
                    p,
                    p.accent_soft,
                    p.accent,
                    &format!("{} active", entries.len()),
                )),
        )
        .child(
            text("Injected into the agent context. Full instructions: `framekit skill get <uid>`.")
                .font(caption_style())
                .color(p.text_muted)
                .wrap(),
        );
    for entry in entries {
        card = card.child(
            row()
                .key(format!("dock-skill-{}", entry.uid.replace('/', "-")))
                .w_full()
                .items_start()
                .gap(7.0)
                .child(
                    text(&entry.uid)
                        .font(TextStyle::new(font_size::CAPTION, weight::MEDIUM).mono())
                        .color(p.accent)
                        .shrink(),
                )
                .child(
                    text(&entry.title)
                        .font(style(font_size::LABEL, weight::MEDIUM, 17.0))
                        .color(p.text)
                        .grow(1.0)
                        .min_w(0.0)
                        .wrap(),
                ),
        );
    }
    card = card.child(
        widgets::secondary_button(
            "Manage skills",
            Some(&icons::SKILLS),
            k,
            *p,
            |s: &mut AppState, _tx: &mut Tx| {
                s.agent_ui.skills_popover_open = false;
                s.navigate(framekit_core::settings::Screen::Skills);
            },
        )
        .key("dock-skills-manage"),
    );
    Some(
        col()
            .key("dock-skills-panel")
            .w_full()
            .px(10.0)
            .pb(8.0)
            .child(card),
    )
}
