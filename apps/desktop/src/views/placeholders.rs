//! Polished "coming in a later phase" screens for rail destinations without features yet.

use framekit_core::tokens::{font_size, radius, weight};
use rune::{El, Icon, col, el, row, text};
use rune_kit::Kit;

use crate::icons;
use crate::state::AppState;
use crate::theme::Palette;
use crate::views::widgets::{self, body_style, caption_style, label_style, style};
use crate::views::{page_column, page_heading, scroll_page};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placeholder {
    Templates,
    Voices,
    Skills,
    Agents,
}

struct PlaceholderCopy {
    title: &'static str,
    heading: &'static str,
    eyebrow: &'static str,
    detail: &'static str,
    phase: &'static str,
    icon: &'static Icon,
    bullets: [(&'static str, &'static str); 3],
}

fn copy(kind: Placeholder) -> PlaceholderCopy {
    match kind {
        Placeholder::Templates => PlaceholderCopy {
            title: "Templates",
            heading: "Start from a finished film",
            eyebrow: "START FROM A FINISHED IDEA",
            detail: "Pre-built HyperFrames videos you can replicate with your own content. Pick a template, fill in its variables and let your connected agent produce the first cut.",
            phase: "Coming in Phase 5",
            icon: &icons::TEMPLATES,
            bullets: [
                (
                    "Bundled starter films",
                    "Title cards, product reveals and social cuts that render offline.",
                ),
                (
                    "Editable variables",
                    "Swap headline, media and voiceover without touching timing code.",
                ),
                (
                    "Clone into Projects",
                    "One click creates a ready HyperFrames project you own.",
                ),
            ],
        },
        Placeholder::Voices => PlaceholderCopy {
            title: "Voices",
            heading: "Local voice, one click away",
            eyebrow: "LOCAL TEXT-TO-SPEECH",
            detail: "Install Kokoro-82M (ONNX) with one click, choose a default voice and let your agent generate voiceovers that stay on your machine.",
            phase: "Coming in Phase 6",
            icon: &icons::VOICES,
            bullets: [
                (
                    "One-click local install",
                    "Checksummed model download with progress and verification.",
                ),
                (
                    "Curated voice picker",
                    "Preview and set a default voice with speed and pitch controls.",
                ),
                (
                    "Agent voiceovers",
                    "A framekit tts command writes audio straight into assets/voice.",
                ),
            ],
        },
        Placeholder::Skills => PlaceholderCopy {
            title: "Skills",
            heading: "Teach your agent your workflow",
            eyebrow: "SCALABLE AGENT KNOW-HOW",
            detail: "Skills are folders of instructions your video agent loads on demand. Framekit bundles the official HyperFrames skills and lets you add more later.",
            phase: "Coming in Phase 4",
            icon: &icons::SKILLS,
            bullets: [
                (
                    "Bundled HyperFrames skills",
                    "Composition rules, CLI rendering, captions and media handling.",
                ),
                (
                    "Install from a folder or URL",
                    "Drop in a skill without updating the app.",
                ),
                (
                    "Always in agent context",
                    "The active skill catalogue is injected into every session.",
                ),
            ],
        },
        Placeholder::Agents => PlaceholderCopy {
            title: "Agents",
            heading: "Bring your own coding agent",
            eyebrow: "YOUR OWN CODING HARNESS",
            detail: "Connect OpenCode, Claude Code, Antigravity or Codex over ACP. Sign in through the harness you already use and pick from the models it exposes.",
            phase: "Coming in Phase 3",
            icon: &icons::AGENTS,
            bullets: [
                (
                    "ACP connections",
                    "Detect installed harnesses and launch them in ACP mode.",
                ),
                (
                    "Model picker",
                    "Read each session's available models and options.",
                ),
                (
                    "Native chat & permissions",
                    "Review tool calls and approve edits in one place.",
                ),
            ],
        },
    }
}

pub fn view(state: &AppState, kind: Placeholder, p: &Palette, k: &Kit) -> El {
    let _ = (state, k);
    let info = copy(kind);
    let page = page_column()
        .child(page_heading(p, info.title, None))
        .child(
            widgets::shadow_card(p)
                .key("placeholder-card")
                .w_full()
                .padding(28.0)
                .gap(18.0)
                .child(
                    row()
                        .w_full()
                        .items_start()
                        .gap(16.0)
                        .child(
                            el().size(56.0, 56.0)
                                .shrink()
                                .radius(radius::LG)
                                .fill(p.accent_soft)
                                .center()
                                .child(icons::render(info.icon, 24.0, p.accent)),
                        )
                        .child(
                            col()
                                .grow(1.0)
                                .min_w(0.0)
                                .gap(6.0)
                                .child(
                                    text(info.eyebrow)
                                        .font(
                                            style(font_size::CAPTION, weight::SEMIBOLD, 14.0)
                                                .tracking(1.2),
                                        )
                                        .color(p.accent_2),
                                )
                                .child(
                                    text(info.heading)
                                        .key("placeholder-title")
                                        .font(widgets::heading_style())
                                        .color(p.text),
                                )
                                .child(
                                    text(info.detail)
                                        .key("placeholder-detail")
                                        .w(620.0)
                                        .wrap()
                                        .font(body_style())
                                        .color(p.text_muted),
                                ),
                        )
                        .child(widgets::phase_badge(p, info.phase)),
                )
                .child(widgets::divider(p))
                .child(row().w_full().gap(12.0).items_start().children(
                    info.bullets.into_iter().map(|(title, detail)| {
                        col()
                            .grow(1.0)
                            .flex_basis(0.0)
                            .min_w(0.0)
                            .gap(5.0)
                            .padding(14.0)
                            .radius(radius::MD)
                            .fill(p.surface_raised)
                            .border(1.0, p.border)
                            .child(
                                text(title)
                                    .font(style(font_size::BODY, weight::SEMIBOLD, 19.0))
                                    .color(p.text),
                            )
                            .child(
                                text(detail)
                                    .font(caption_style())
                                    .color(p.text_muted)
                                    .wrap(),
                            )
                    }),
                ))
                .child(
                    row()
                        .items_center()
                        .gap(8.0)
                        .child(el().size(6.0, 6.0).radius(3.0).fill(p.accent_2))
                        .child(
                            text(format!(
                                "{} — this space is reserved and needs no setup yet.",
                                info.phase
                            ))
                            .font(label_style())
                            .color(p.text_muted),
                        ),
                ),
        );
    scroll_page(page)
}
