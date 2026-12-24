//! Small inline SVG icon set used by the shell (all inherit `currentColor`).

use rune::{Color, El, Icon, icon};

macro_rules! icon_def {
    ($name:ident, $slug:expr, $body:expr) => {
        pub static $name: Icon = Icon {
            name: $slug,
            view: 16.0,
            body: $body,
        };
    };
}

icon_def!(
    PROJECTS,
    "fk-projects",
    r#"<rect x="2" y="2.5" width="5" height="4.5" rx="1.2" stroke="currentColor" stroke-width="1.3" fill="none"/><rect x="9" y="2.5" width="5" height="4.5" rx="1.2" stroke="currentColor" stroke-width="1.3" fill="none"/><rect x="2" y="9" width="5" height="4.5" rx="1.2" stroke="currentColor" stroke-width="1.3" fill="none"/><rect x="9" y="9" width="5" height="4.5" rx="1.2" stroke="currentColor" stroke-width="1.3" fill="none"/>"#
);
icon_def!(
    TEMPLATES,
    "fk-templates",
    r#"<rect x="2" y="2.5" width="12" height="11" rx="2" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M2.5 6.2H13.5M6.2 6.5V13" stroke="currentColor" stroke-width="1.3"/>"#
);
icon_def!(
    VOICES,
    "fk-voices",
    r#"<path d="M2 8H3.6L5 4.5L7 11.5L9 5.5L10.5 9L11.8 8H14" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon_def!(
    SKILLS,
    "fk-skills",
    r#"<path d="M8 1.8L9.5 5.4L13.3 5.7L10.4 8.2L11.3 12L8 10L4.7 12L5.6 8.2L2.7 5.7L6.5 5.4Z" stroke="currentColor" stroke-width="1.25" stroke-linejoin="round" fill="none"/>"#
);
icon_def!(
    AGENTS,
    "fk-agents",
    r#"<rect x="2.5" y="3.5" width="11" height="8.5" rx="2.2" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M8 1.5V3.5M5.5 7.2V8.4M10.5 7.2V8.4" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/><path d="M5.8 10.3C6.5 10.9 7.2 11.1 8 11.1C8.8 11.1 9.5 10.9 10.2 10.3" stroke="currentColor" stroke-width="1.1" stroke-linecap="round" fill="none"/>"#
);
icon_def!(
    SETTINGS,
    "fk-settings",
    r#"<path d="M2.5 4.5H13.5M2.5 11.5H13.5" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/><circle cx="6" cy="4.5" r="1.8" fill="none" stroke="currentColor" stroke-width="1.3"/><circle cx="10.5" cy="11.5" r="1.8" fill="none" stroke="currentColor" stroke-width="1.3"/>"#
);
icon_def!(
    PLUS,
    "fk-plus",
    r#"<path d="M8 3V13M3 8H13" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/>"#
);
icon_def!(
    COLLAPSE,
    "fk-collapse",
    r#"<rect x="2" y="2.5" width="12" height="11" rx="2" stroke="currentColor" stroke-width="1.2" fill="none"/><path d="M5.5 3V13" stroke="currentColor" stroke-width="1.2"/><path d="M10.8 6.2L8.8 8L10.8 9.8" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon_def!(
    EXPAND,
    "fk-expand",
    r#"<rect x="2" y="2.5" width="12" height="11" rx="2" stroke="currentColor" stroke-width="1.2" fill="none"/><path d="M5.5 3V13" stroke="currentColor" stroke-width="1.2"/><path d="M8.8 6.2L10.8 8L8.8 9.8" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon_def!(
    MORE,
    "fk-more",
    r#"<circle cx="3.5" cy="8" r="1.2" fill="currentColor"/><circle cx="8" cy="8" r="1.2" fill="currentColor"/><circle cx="12.5" cy="8" r="1.2" fill="currentColor"/>"#
);
icon_def!(
    CHECK,
    "fk-check",
    r#"<path d="M3 8.5L6.5 12L13 4.5" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon_def!(
    PENCIL,
    "fk-pencil",
    r#"<path d="M3 13L3.6 10.2L10.8 3L13 5.2L5.8 12.4Z" stroke="currentColor" stroke-width="1.25" stroke-linejoin="round" fill="none"/>"#
);
icon_def!(
    COPY,
    "fk-copy",
    r#"<rect x="5.5" y="5.5" width="8" height="8" rx="1.6" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M10.5 5.5V4.2C10.5 3.4 9.9 2.8 9.1 2.8H4.2C3.4 2.8 2.8 3.4 2.8 4.2V9.1C2.8 9.9 3.4 10.5 4.2 10.5H5.5" stroke="currentColor" stroke-width="1.3" fill="none"/>"#
);
icon_def!(
    FOLDER,
    "fk-folder",
    r#"<path d="M2 4.6C2 3.7 2.7 3 3.6 3H6.4L7.8 4.6H12.4C13.3 4.6 14 5.3 14 6.2V11.4C14 12.3 13.3 13 12.4 13H3.6C2.7 13 2 12.3 2 11.4Z" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round" fill="none"/>"#
);
icon_def!(
    TRASH,
    "fk-trash",
    r#"<path d="M3 4.5H13M6.2 4.5V3.2C6.2 2.7 6.6 2.3 7.1 2.3H8.9C9.4 2.3 9.8 2.7 9.8 3.2V4.5M4.4 4.5L5 12.3C5.1 13 5.6 13.5 6.3 13.5H9.7C10.4 13.5 10.9 13 11 12.3L11.6 4.5" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon_def!(
    ARROW_LEFT,
    "fk-arrow-left",
    r#"<path d="M13 8H3M7 4L3 8L7 12" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon_def!(
    ARROW_RIGHT,
    "fk-arrow-right",
    r#"<path d="M3 8H13M9 4L13 8L9 12" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon_def!(
    INFO,
    "fk-info",
    r#"<circle cx="8" cy="8" r="6" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M8 7.2V11M8 5V5.1" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/>"#
);
icon_def!(
    WARNING,
    "fk-warning",
    r#"<path d="M8 2.2L14.2 13H1.8Z" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round" fill="none"/><path d="M8 6.2V9.2M8 11V11.1" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/>"#
);
icon_def!(
    PLAY,
    "fk-play",
    r#"<path d="M4.5 2.8L13 8L4.5 13.2Z" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round" fill="none"/>"#
);
icon_def!(
    FILM,
    "fk-film",
    r#"<rect x="2" y="3" width="12" height="10" rx="2" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M5 3V13M11 3V13M2.4 6.3H5M2.4 9.7H5M11 6.3H13.6M11 9.7H13.6" stroke="currentColor" stroke-width="1.1"/>"#
);
icon_def!(
    MIC,
    "fk-mic",
    r#"<rect x="5.6" y="1.8" width="4.8" height="7.2" rx="2.4" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M3.5 7.5C3.5 10 5.5 12 8 12C10.5 12 12.5 10 12.5 7.5M8 12V14.2M5.8 14.2H10.2" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" fill="none"/>"#
);
icon_def!(
    SPARKLE,
    "fk-sparkle",
    r#"<path d="M8 2L9.4 6.2L13.6 7.6L9.4 9L8 13.2L6.6 9L2.4 7.6L6.6 6.2Z" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round" fill="none"/>"#
);
icon_def!(
    REFRESH,
    "fk-refresh",
    r#"<path d="M13 8C13 10.8 10.8 13 8 13C5.2 13 3 10.8 3 8C3 5.2 5.2 3 8 3C10.1 3 11.8 4.2 12.6 6M12.6 3V6H9.6" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);

/// Renders an icon with a color.
pub fn render(icon_def: &'static Icon, size: f32, color: Color) -> El {
    icon(icon_def, size).color(color)
}

icon_def!(
    PAUSE,
    "fk-pause",
    r#"<rect x="4" y="3" width="2.8" height="10" rx="0.8" fill="currentColor"/><rect x="9.2" y="3" width="2.8" height="10" rx="0.8" fill="currentColor"/>"#
);
icon_def!(
    STEP_BACK,
    "fk-step-back",
    r#"<path d="M4 3.5V12.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/><path d="M12 3.5L6 8L12 12.5Z" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round" fill="none"/>"#
);
icon_def!(
    STEP_FORWARD,
    "fk-step-forward",
    r#"<path d="M12 3.5V12.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/><path d="M4 3.5L10 8L4 12.5Z" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round" fill="none"/>"#
);
icon_def!(
    SKIP_START,
    "fk-skip-start",
    r#"<path d="M3 3.5V12.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/><path d="M13 3.5L6.5 8L13 12.5Z" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round" fill="none"/><path d="M9 3.5L5 6.5V9.5L9 12.5Z" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round" fill="none"/>"#
);
icon_def!(
    SKIP_END,
    "fk-skip-end",
    r#"<path d="M13 3.5V12.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/><path d="M3 3.5L9.5 8L3 12.5Z" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round" fill="none"/><path d="M7 3.5L11 6.5V9.5L7 12.5Z" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round" fill="none"/>"#
);
icon_def!(
    VOLUME,
    "fk-volume",
    r#"<path d="M2.5 6H5L8 3.5V12.5L5 10H2.5Z" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round" fill="none"/><path d="M10.5 6C11.3 6.7 11.3 9.3 10.5 10M12.3 4.3C14 6 14 10 12.3 11.7" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" fill="none"/>"#
);
icon_def!(
    MUTE,
    "fk-mute",
    r#"<path d="M2.5 6H5L8 3.5V12.5L5 10H2.5Z" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round" fill="none"/><path d="M10.8 6L14 9.2M14 6L10.8 9.2" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#
);
icon_def!(
    LOOP,
    "fk-loop",
    r#"<path d="M3 8C3 5.5 5 4 7.5 4H12M12 4L10 2.2M12 4L10 5.8M13 8C13 10.5 11 12 8.5 12H4M4 12L6 10.2M4 12L6 13.8" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon_def!(
    FULLSCREEN,
    "fk-fullscreen",
    r#"<path d="M2.5 6V2.5H6M10 2.5H13.5V6M13.5 10V13.5H10M6 13.5H2.5V10" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon_def!(
    MINUS,
    "fk-minus",
    r#"<path d="M3 8H13" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/>"#
);
icon_def!(
    DOWNLOAD,
    "fk-download",
    r#"<path d="M8 2.5V10M8 10L4.8 6.8M8 10L11.2 6.8M3 13H13" stroke="currentColor" stroke-width="1.45" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon_def!(
    EXPORT,
    "fk-export",
    r#"<path d="M8 10.5V3M8 3L4.8 6.2M8 3L11.2 6.2M3 10V13H13V10" stroke="currentColor" stroke-width="1.45" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon_def!(
    CHEVRON_DOWN,
    "fk-chevron-down",
    r#"<path d="M4 6L8 10L12 6" stroke="currentColor" stroke-width="1.45" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon_def!(
    CHEVRON_UP,
    "fk-chevron-up",
    r#"<path d="M4 10L8 6L12 10" stroke="currentColor" stroke-width="1.45" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon_def!(
    CHEVRON_LEFT,
    "fk-chevron-left",
    r#"<path d="M10 4L6 8L10 12" stroke="currentColor" stroke-width="1.45" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon_def!(
    CHEVRON_RIGHT,
    "fk-chevron-right",
    r#"<path d="M6 4L10 8L6 12" stroke="currentColor" stroke-width="1.45" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon_def!(
    LOCK,
    "fk-lock",
    r#"<rect x="3.5" y="7" width="9" height="6.5" rx="1.5" stroke="currentColor" stroke-width="1.2" fill="none"/><path d="M5.5 7V5.2C5.5 3.7 6.6 2.6 8 2.6C9.4 2.6 10.5 3.7 10.5 5.2V7" stroke="currentColor" stroke-width="1.2" fill="none"/>"#
);
icon_def!(
    EYE_OFF,
    "fk-eye-off",
    r#"<path d="M2.5 8C4 5.2 5.9 4 8 4C10.1 4 12 5.2 13.5 8C12.7 9.4 11.8 10.4 10.8 11M5.2 11C4.3 10.4 3.4 9.4 2.5 8M2.5 2.5L13.5 13.5" stroke="currentColor" stroke-width="1.25" stroke-linecap="round" fill="none"/>"#
);

icon_def!(
    PAPERCLIP,
    "fk-paperclip",
    r#"<path d="M5.2 8.6 8.8 5a2.1 2.1 0 0 1 3 3l-4.6 4.6a3.2 3.2 0 0 1-4.5-4.5l4.7-4.7a1.2 1.2 0 0 1 1.7 1.7L5 9.2" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#
);
icon_def!(
    UNDO,
    "fk-undo",
    r#"<path d="M5.5 4L2.5 7L5.5 10" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M2.8 7H9.2C11.3 7 12.8 8.4 12.8 10.2C12.8 12 11.3 13.2 9.2 13.2H6.8" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" fill="none"/>"#
);
icon_def!(
    REDO,
    "fk-redo",
    r#"<path d="M10.5 4L13.5 7L10.5 10" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M13.2 7H6.8C4.7 7 3.2 8.4 3.2 10.2C3.2 12 4.7 13.2 6.8 13.2H9.2" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" fill="none"/>"#
);
icon_def!(
    LINK,
    "fk-link",
    r#"<path d="M6.8 9.2a2.6 2.6 0 0 0 3.7 0l2-2a2.6 2.6 0 1 0-3.7-3.7l-1 1" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linecap="round"/><path d="M9.2 6.8a2.6 2.6 0 0 0-3.7 0l-2 2a2.6 2.6 0 1 0 3.7 3.7l1-1" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linecap="round"/>"#
);
icon_def!(
    SEND,
    "fk-send",
    r#"<path d="M2.2 8 13.6 2.8 10.9 13.4 8 9.3 2.2 8Z" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linejoin="round"/><path d="m8 9.3 5.6-6.5" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#
);
icon_def!(
    STOP,
    "fk-stop",
    r#"<rect x="3.6" y="3.6" width="8.8" height="8.8" rx="1.6" fill="currentColor"/>"#
);
