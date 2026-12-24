//! Templates gallery, detail panel and the use-template dialog.

use framekit_core::templates::{Template, TemplateVariableType, format_value};
use framekit_core::tokens::{font_size, radius, weight};
use rune::{Color, Cursor, El, Key, ScrollSpec, SurfaceFit, Tx, col, el, row, text};
use rune_kit::{Dialog, Kit, Switch, TextArea, TextInput};

use crate::icons;
use crate::state::{ActiveDialog, AppState};
use crate::templates_state::{TEMPLATE_SWATCHES, TemplateAspectFilter, TemplateDurationFilter};
use crate::theme::Palette;
use crate::views::widgets::{self, body_style, caption_style, label_style, style};

fn duration_label(duration: f64) -> String {
    if (duration - duration.round()).abs() < 0.05 {
        format!("{:.0} s", duration)
    } else {
        format!("{duration:.1} s")
    }
}

pub fn view(state: &AppState, p: &Palette, k: &Kit) -> El {
    let ui = &state.templates;
    let filtered = ui.filtered_ids();
    let selected = ui.selected();

    let header = row()
        .key("templates-header")
        .w_full()
        .items_end()
        .justify_between()
        .gap(12.0)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(5.0)
                .child(
                    text("Templates")
                        .key("page-title")
                        .font(widgets::heading_style())
                        .color(p.text),
                )
                .child(
                    text("Start from a finished film — fill in its variables and let your agent customize it.")
                        .key("page-subtitle")
                        .font(body_style())
                        .color(p.text_muted)
                        .wrap(),
                ),
        )
        .child(
            widgets::secondary_button(
                "Refresh",
                Some(&icons::REFRESH),
                k,
                *p,
                |s: &mut AppState, _tx| {
                    s.refresh_templates();
                    s.templates.sync_preview(true);
                },
            )
            .key("templates-refresh"),
        );

    let search = TextInput::new(&ui.search)
        .placeholder("Search templates, tags…")
        .width(None)
        .on_edit(|s: &mut AppState| &mut s.templates.search)
        .build(k);

    let mut aspect_row = row().w_full().items_center().gap(6.0);
    for filter in TemplateAspectFilter::ALL {
        let active = ui.aspect_filter == filter;
        aspect_row = aspect_row.child(
            widgets::selected_button(filter.label(), active, *p, move |s, _| {
                s.template_set_aspect_filter(filter)
            })
            .key(format!("templates-aspect-{}", filter.id())),
        );
    }
    let aspect_row = row()
        .w_full()
        .items_center()
        .gap(8.0)
        .child(
            text("Aspect")
                .font(style(font_size::CAPTION, weight::SEMIBOLD, 16.0))
                .color(p.text_faint),
        )
        .child(aspect_row);

    let mut duration_row = row().w_full().items_center().gap(6.0);
    for filter in TemplateDurationFilter::ALL {
        let active = ui.duration_filter == filter;
        duration_row = duration_row.child(
            widgets::selected_button(filter.label(), active, *p, move |s, _| {
                s.template_set_duration_filter(filter)
            })
            .key(format!("templates-duration-{}", filter.id())),
        );
    }
    let duration_row = row()
        .w_full()
        .items_center()
        .gap(8.0)
        .child(
            text("Length")
                .font(style(font_size::CAPTION, weight::SEMIBOLD, 16.0))
                .color(p.text_faint),
        )
        .child(duration_row);

    let filters_active = ui.aspect_filter != TemplateAspectFilter::All
        || ui.duration_filter != TemplateDurationFilter::Any
        || !ui.search.text.trim().is_empty();
    let mut toolbar_col = col().w_full().gap(10.0).child(search).child(aspect_row);
    if filters_active {
        toolbar_col = toolbar_col.child(
            row()
                .w_full()
                .items_center()
                .gap(8.0)
                .child(duration_row)
                .child(
                    widgets::ghost_button("Clear filters", None, k, *p, |s, _| {
                        s.template_clear_filters()
                    })
                    .key("templates-filter-clear"),
                ),
        );
    } else {
        toolbar_col = toolbar_col.child(duration_row);
    }

    let mut list = col().key("templates-list").w_full().gap(10.0);

    if !ui.failures.is_empty() {
        let mut failure_col = col().gap(4.0).child(
            text("Some templates could not be loaded")
                .font(label_style())
                .color(p.danger),
        );
        for failure in &ui.failures {
            failure_col = failure_col.child(
                text(format!("{} — {}", failure.folder, failure.reason))
                    .font(caption_style())
                    .color(p.text_muted)
                    .wrap(),
            );
        }
        list = list.child(
            widgets::shadow_card(p)
                .key("templates-failures")
                .w_full()
                .padding(14.0)
                .gap(6.0)
                .border(1.0, p.danger.alpha(0.4))
                .child(
                    row()
                        .w_full()
                        .items_center()
                        .gap(8.0)
                        .child(icons::render(&icons::WARNING, 16.0, p.danger))
                        .child(failure_col),
                ),
        );
    }

    if filtered.is_empty() {
        let title = if ui.catalog.templates.is_empty() {
            "Templates are unavailable"
        } else {
            "No templates match"
        };
        let detail_text = if ui.catalog.templates.is_empty() {
            "No bundled templates were loaded. Reinstall Framekit or check the app resources folder."
        } else {
            "Try another search, a different aspect ratio or clear the filters."
        };
        let mut empty = widgets::shadow_card(p)
            .key("templates-empty")
            .w_full()
            .padding(24.0)
            .gap(8.0)
            .child(
                row()
                    .items_center()
                    .gap(10.0)
                    .child(icons::render(&icons::TEMPLATES, 20.0, p.accent))
                    .child(
                        text(title)
                            .font(style(24.0, weight::SEMIBOLD, 30.0))
                            .color(p.text),
                    ),
            )
            .child(
                text(detail_text)
                    .font(body_style())
                    .color(p.text_muted)
                    .wrap(),
            );
        if !ui.catalog.templates.is_empty() {
            empty = empty.child(
                widgets::secondary_button("Clear filters", None, k, *p, |s, _| {
                    s.template_clear_filters()
                })
                .key("templates-empty-clear"),
            );
        }
        list = list.child(empty);
    } else {
        for id in &filtered {
            if let Some(template) = ui.catalog.find(id) {
                list = list.child(template_card(state, template, p));
            }
        }
    }

    let mut left = col()
        .key("templates-left")
        .grow(1.0)
        .min_w(0.0)
        .gap(14.0)
        .child(header)
        .child(toolbar_col);
    left = left.child(list);

    let mut layout = row()
        .key("templates-layout")
        .w_full()
        .max_w(1080.0)
        .px(34.0)
        .pt(22.0)
        .pb(36.0)
        .items_start()
        .gap(18.0)
        .child(left);
    if let Some(template) = selected {
        layout = layout.child(detail_panel(state, template, p, k));
    }
    crate::views::scroll_page(layout)
}

fn template_card(state: &AppState, template: &Template, p: &Palette) -> El {
    let selected = state.templates.selected_id.as_deref() == Some(template.id());
    let id = template.id().to_string();
    let manifest = &template.manifest;
    let cover = state.templates.covers.get(template.id());
    let thumbnail = match cover {
        Some(image) => el()
            .key("template-cover-image")
            .w(168.0)
            .h(100.0)
            .radius(radius::MD)
            .clip_rounded(radius::MD)
            .fill(p.surface_raised)
            .pixels_fit(image.pixels(), SurfaceFit::Fit),
        None => el()
            .w(168.0)
            .h(100.0)
            .radius(radius::MD)
            .fill(p.surface_raised)
            .center()
            .child(icons::render(&icons::TEMPLATES, 22.0, p.text_muted)),
    };
    let mut tags_row = row().items_center().gap(6.0);
    for tag in manifest.tags.iter().take(3) {
        tags_row = tags_row.child(widgets::meta_chip(tag, p));
    }
    row()
        .key(format!("template-card-{}", template.id()))
        .w_full()
        .items_center()
        .gap(14.0)
        .padding(10.0)
        .radius(radius::LG)
        .fill(if selected {
            p.surface_raised
        } else {
            p.surface
        })
        .border(1.0, if selected { p.accent } else { p.border })
        .shadow(8.0, 22.0, p.bg)
        .cursor(Cursor::Pointer)
        .focusable(true)
        .role("button")
        .label(format!("Select template {}", manifest.name))
        .on_press(move |s: &mut AppState, _tx: &mut Tx| s.template_select(&id))
        .child(thumbnail)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(5.0)
                .child(
                    row()
                        .w_full()
                        .items_center()
                        .gap(8.0)
                        .child(
                            text(&manifest.name)
                                .grow(1.0)
                                .min_w(0.0)
                                .font(style(21.0, weight::SEMIBOLD, 26.0))
                                .color(p.text)
                                .truncate(),
                        )
                        .child(widgets::meta_chip(&duration_label(manifest.duration), p)),
                )
                .child(
                    text(&manifest.tagline)
                        .font(caption_style())
                        .color(p.text_muted)
                        .wrap(),
                )
                .child(
                    row()
                        .w_full()
                        .items_center()
                        .gap(6.0)
                        .child(widgets::meta_chip(manifest.aspect.label(), p))
                        .child(widgets::meta_chip(&format!("{} fps", manifest.fps), p))
                        .child(tags_row),
                ),
        )
}

fn detail_panel(state: &AppState, template: &Template, p: &Palette, k: &Kit) -> El {
    let manifest = &template.manifest;
    let cover = state.templates.covers.get(template.id());
    let show_video = state
        .templates
        .preview_template_id
        .as_deref()
        .is_some_and(|id| id == template.id())
        && state
            .templates
            .preview_player
            .as_ref()
            .is_some_and(|player| {
                !matches!(
                    player.state(),
                    rune::PlayerState::Loading | rune::PlayerState::Failed(_)
                )
            });
    let mut preview_box = el()
        .key("template-preview")
        .w_full()
        .h(190.0)
        .radius(radius::MD)
        .clip_rounded(radius::MD)
        .fill(p.stage);
    if show_video {
        if let Some(player) = &state.templates.preview_player {
            preview_box = preview_box.child(
                el().key("template-preview-video")
                    .w_full()
                    .h_full()
                    .video(player, SurfaceFit::Fit),
            );
        }
    } else if let Some(image) = cover {
        preview_box = preview_box.child(
            el().key("template-preview-cover")
                .w_full()
                .h_full()
                .pixels_fit(image.pixels(), SurfaceFit::Fit),
        );
    } else {
        preview_box =
            preview_box
                .center()
                .child(icons::render(&icons::TEMPLATES, 24.0, p.text_muted));
    }

    let mut chips = row().flex_wrap().items_center().gap(6.0);
    chips = chips
        .child(widgets::meta_chip(manifest.aspect.label(), p))
        .child(widgets::meta_chip(&duration_label(manifest.duration), p))
        .child(widgets::meta_chip(&format!("{} fps", manifest.fps), p));
    for tag in manifest.tags.iter().take(3) {
        chips = chips.child(widgets::meta_chip(tag, p));
    }

    let mut panel = widgets::shadow_card(p)
        .key("template-detail")
        .w(340.0)
        .shrink()
        .padding(16.0)
        .gap(10.0)
        .child(preview_box)
        .child(
            text(&manifest.name)
                .key("template-detail-name")
                .font(style(24.0, weight::SEMIBOLD, 30.0))
                .color(p.text)
                .wrap(),
        )
        .child(
            text(&manifest.tagline)
                .font(label_style())
                .color(p.accent)
                .wrap(),
        )
        .child(
            text(&manifest.description)
                .font(caption_style())
                .color(p.text_muted)
                .wrap(),
        )
        .child(chips);

    if let Some(capability) = manifest
        .capabilities
        .iter()
        .find(|capability| capability.id == "tts")
    {
        panel = panel.child(
            row()
                .key("template-tts-note")
                .w_full()
                .items_start()
                .gap(8.0)
                .child(
                    el().mt(2.0)
                        .child(icons::render(&icons::VOICES, 14.0, p.accent_2)),
                )
                .child(
                    col().grow(1.0).min_w(0.0).child(
                        text(if capability.description.is_empty() {
                            "Optional local voiceover — install Kokoro in Voices or ask your agent."
                                .to_string()
                        } else {
                            capability.description.clone()
                        })
                        .font(caption_style())
                        .color(p.text_muted)
                        .wrap(),
                    ),
                ),
        );
    }

    let mut skills_col = col().w_full().gap(4.0).child(
        text("REQUIRED SKILLS")
            .font(style(font_size::CAPTION, weight::SEMIBOLD, 16.0).tracking(0.8))
            .color(p.text_faint),
    );
    for skill in &manifest.required_skills {
        skills_col = skills_col.child(
            row()
                .w_full()
                .items_center()
                .gap(6.0)
                .child(icons::render(&icons::CHECK, 12.0, p.accent_2))
                .child(
                    text(skill)
                        .font(caption_style())
                        .color(p.text_muted)
                        .truncate(),
                ),
        );
    }
    panel = panel.child(skills_col);

    let mut vars_col = col().w_full().gap(4.0).child(
        text(format!("VARIABLES ({})", manifest.variables.len()))
            .font(style(font_size::CAPTION, weight::SEMIBOLD, 16.0).tracking(0.8))
            .color(p.text_faint),
    );
    for variable in &manifest.variables {
        let default_text = match &variable.default {
            Some(value) => format_value(variable, value),
            None => "—".into(),
        };
        vars_col = vars_col.child(
            row()
                .w_full()
                .items_center()
                .gap(8.0)
                .child(
                    text(&variable.label)
                        .grow(1.0)
                        .min_w(0.0)
                        .font(caption_style())
                        .color(p.text)
                        .truncate(),
                )
                .child(
                    text(variable.kind.label())
                        .font(style(13.0, weight::MEDIUM, 15.0))
                        .color(p.text_faint),
                )
                .child(
                    text(default_text.chars().take(20).collect::<String>())
                        .font(caption_style())
                        .color(p.text_muted)
                        .truncate(),
                ),
        );
    }
    panel = panel.child(vars_col);

    let uid = template.id().to_string();
    panel.child(
        widgets::ember_button(
            "Use template",
            Some(&icons::PLUS),
            k,
            *p,
            move |s: &mut AppState, _tx| s.template_open_use_dialog(&uid),
        )
        .key("template-use")
        .w_full(),
    )
}

// ---------------------------------------------------------------------------
// Use-template dialog
// ---------------------------------------------------------------------------

pub fn build_use_dialog(state: &AppState, k: &Kit, p: &Palette, layer: &mut Vec<El>) {
    if !matches!(state.dialog, ActiveDialog::UseTemplate(_)) {
        return;
    }
    let Some(form) = &state.templates.form else {
        return;
    };
    let name_input = TextInput::new(&form.project_name)
        .label("Video name")
        .placeholder("Untitled video")
        .width(None)
        .large()
        .invalid(form.name_error.is_some())
        .on_edit(|s: &mut AppState| &mut s.templates.form.as_mut().expect("form").project_name)
        .on_change(|s: &mut AppState, _tx| {
            if let Some(form) = &mut s.templates.form {
                form.name_error = None;
                form.form_error = None;
            }
        })
        .build(k);

    let mut fields_col = col().key("template-form-fields").w_full().gap(12.0).child(
        col()
            .w_full()
            .gap(4.0)
            .child(text("Video name").font(label_style()).color(p.text))
            .child(name_input),
    );
    if let Some(error) = &form.name_error {
        fields_col =
            fields_col.child(widgets::field_error(error, p).key("template-form-name-error"));
    }

    let mut last_group: Option<String> = None;
    for (index, field) in form.fields.iter().enumerate() {
        let variable = &field.variable;
        let group = variable.group.clone();
        if group.is_some() && group != last_group {
            if let Some(label) = &group {
                fields_col = fields_col.child(
                    text(label.to_uppercase())
                        .key(format!("template-group-{index}"))
                        .font(style(font_size::CAPTION, weight::SEMIBOLD, 16.0).tracking(0.9))
                        .color(p.accent_2),
                );
            }
            last_group = group.clone();
        }
        let mut field_col = col()
            .key(format!("template-field-{}", variable.id))
            .w_full()
            .gap(4.0)
            .child(
                row()
                    .w_full()
                    .items_center()
                    .gap(6.0)
                    .child(
                        text(&variable.label)
                            .font(label_style())
                            .color(p.text)
                            .wrap(),
                    )
                    .child(if variable.required {
                        text("*")
                            .font(style(font_size::LABEL, weight::BOLD, 16.0))
                            .color(p.accent)
                    } else {
                        text("optional").font(caption_style()).color(p.text_faint)
                    }),
            );
        if !variable.description.is_empty() {
            field_col = field_col.child(
                text(&variable.description)
                    .font(caption_style())
                    .color(p.text_muted)
                    .wrap(),
            );
        }
        let input: El = match variable.kind {
            TemplateVariableType::Text
            | TemplateVariableType::Url
            | TemplateVariableType::Color
            | TemplateVariableType::Number => {
                let var_id = variable.id.clone();
                let placeholder = match variable.kind {
                    TemplateVariableType::Color => "#F2633A".to_string(),
                    TemplateVariableType::Url => "https://example.com".to_string(),
                    TemplateVariableType::Number => {
                        variable.placeholder.clone().unwrap_or_else(|| "0".into())
                    }
                    _ => variable
                        .placeholder
                        .clone()
                        .unwrap_or_else(|| variable.label.clone()),
                };
                let input = TextInput::new(&field.text)
                    .placeholder(placeholder)
                    .width(None)
                    .invalid(field.error.is_some())
                    .on_edit(move |s: &mut AppState| {
                        &mut s.templates.form.as_mut().expect("form").fields[index].text
                    })
                    .on_change(move |s: &mut AppState, _tx| {
                        s.template_form_clear_error(&var_id);
                    })
                    .build(k);
                if matches!(variable.kind, TemplateVariableType::Color) {
                    let mut swatches = row().items_center().gap(6.0);
                    for hex in TEMPLATE_SWATCHES {
                        let var_id = variable.id.clone();
                        let swatch_color = rune::hex(hex).unwrap_or(Color::WHITE);
                        swatches = swatches.child(
                            el().key(format!(
                                "template-swatch-{}-{}",
                                variable.id,
                                hex.trim_start_matches('#')
                            ))
                            .size(22.0, 22.0)
                            .shrink()
                            .radius(6.0)
                            .fill(swatch_color)
                            .border(1.0, p.border)
                            .cursor(Cursor::Pointer)
                            .focusable(true)
                            .role("button")
                            .label(format!("Use color {hex}"))
                            .on_press(
                                move |s: &mut AppState, _tx: &mut Tx| {
                                    s.template_form_set_color(&var_id, hex)
                                },
                            ),
                        );
                    }
                    col().w_full().gap(6.0).child(input).child(swatches)
                } else {
                    input
                }
            }
            TemplateVariableType::Longtext => {
                let var_id = variable.id.clone();
                let placeholder = variable
                    .placeholder
                    .clone()
                    .unwrap_or_else(|| variable.label.clone());
                TextArea::new(&field.text)
                    .placeholder(placeholder)
                    .plain()
                    .auto_grow(2, 5)
                    .width(None)
                    .return_inserts_newline(true)
                    .invalid(field.error.is_some())
                    .on_edit(move |s: &mut AppState| {
                        &mut s.templates.form.as_mut().expect("form").fields[index].text
                    })
                    .on_change(move |s: &mut AppState, _tx| {
                        s.template_form_clear_error(&var_id);
                    })
                    .build(k)
            }
            TemplateVariableType::Boolean => {
                let var_id = variable.id.clone();
                let label = if field.boolean { "Yes" } else { "No" };
                Switch::new(field.boolean)
                    .key(format!("template-switch-{}", variable.id))
                    .label(label)
                    .on_toggle(move |s: &mut AppState| s.template_form_toggle_bool(&var_id))
                    .build(k)
            }
            TemplateVariableType::Enum => {
                let mut options_row = row().w_full().flex_wrap().items_center().gap(6.0);
                for option in &variable.options {
                    let active = field.enum_value == option.value;
                    let var_id = variable.id.clone();
                    let value = option.value.clone();
                    options_row = options_row.child(
                        widgets::selected_button(&option.label, active, *p, move |s, _| {
                            s.template_form_set_enum(&var_id, &value)
                        })
                        .key(format!("template-enum-{}-{}", variable.id, option.value)),
                    );
                }
                options_row
            }
            TemplateVariableType::Media => {
                let var_id = variable.id.clone();
                let var_id_clear = variable.id.clone();
                let choose_label =
                    if variable.media_kind() == framekit_core::templates::MediaKind::Image {
                        "Choose image…"
                    } else {
                        "Choose video…"
                    };
                let mut media_row = row().w_full().items_center().gap(8.0);
                media_row = media_row.child(
                    row()
                        .key(format!("template-media-value-{}", variable.id))
                        .grow(1.0)
                        .min_w(0.0)
                        .h(34.0)
                        .px(10.0)
                        .items_center()
                        .radius(radius::SM)
                        .fill(p.surface_raised)
                        .border(
                            1.0,
                            if field.error.is_some() {
                                p.danger
                            } else {
                                p.border
                            },
                        )
                        .child(
                            text(field.media_display())
                                .font(caption_style())
                                .color(p.text_muted)
                                .truncate(),
                        ),
                );
                media_row = media_row.child(
                    widgets::secondary_button(choose_label, None, k, *p, move |s, tx| {
                        s.template_open_media_picker(&var_id, tx)
                    })
                    .key(format!("template-media-choose-{}", variable.id)),
                );
                if field.media.is_some() {
                    media_row = media_row.child(
                        widgets::ghost_button("Use default", None, k, *p, move |s, _| {
                            s.template_form_clear_media(&var_id_clear)
                        })
                        .key(format!("template-media-clear-{}", variable.id)),
                    );
                }
                media_row
            }
        };
        field_col = field_col.child(input);
        if let Some(error) = &field.error {
            field_col = field_col.child(
                widgets::field_error(error, p).key(format!("template-field-error-{}", variable.id)),
            );
        }
        fields_col = fields_col.child(field_col);
    }
    if let Some(error) = &form.form_error {
        fields_col = fields_col.child(widgets::field_error(error, p).key("template-form-error"));
    }
    let scrolled = col()
        .key("template-form-scroll")
        .w_full()
        .max_h(450.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(fields_col);

    let meta = state
        .templates
        .catalog
        .find(&form.template_id)
        .map(|template| template.manifest.aspect);
    let mut summary = row().w_full().items_center().gap(8.0);
    if let Some(aspect) = meta {
        summary = summary.child(widgets::meta_chip(aspect.label(), p));
    }
    if let Some(template) = state.templates.catalog.find(&form.template_id) {
        summary = summary
            .child(widgets::meta_chip(
                &duration_label(template.manifest.duration),
                p,
            ))
            .child(widgets::meta_chip(
                &format!("{} fps", template.manifest.fps),
                p,
            ));
    }
    let body = col()
        .key("template-form-body")
        .w_full()
        .gap(12.0)
        .child(summary)
        .child(scrolled);

    let footer = row()
        .w_full()
        .px(18.0)
        .py(12.0)
        .items_center()
        .justify_end()
        .gap(8.0)
        .child(
            widgets::ghost_button("Cancel", None, k, *p, |s, _| s.template_close_form())
                .key("template-form-cancel"),
        )
        .child(
            widgets::ember_button("Create video", Some(&icons::PLUS), k, *p, |s, _| {
                s.submit_template_form()
            })
            .key("template-form-create"),
        );

    let title = format!("Use {}", form.template_name);
    Dialog::new("template-dialog", title)
        .description("Fill in the variables. Framekit creates an editable project with your values applied and a prompt ready for your agent.")
        .open(true)
        .width(640.0)
        .fit()
        .body_padded(true)
        .footer(footer)
        .on_close(|s: &mut AppState| s.template_close_form())
        .on_key(|s: &mut AppState, ev: &rune::KeyEvent, _tx| match ev.key {
            Key::Escape => {
                s.template_close_form();
                true
            }
            Key::Enter => {
                s.submit_template_form();
                true
            }
            _ => false,
        })
        .child(body)
        .build(k, layer);
}
