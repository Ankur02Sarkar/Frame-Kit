//! Display-time disclosure guard for agent chat text.
//!
//! Guidance and the per-turn reminder ask the agent to stay in video language, but upstream
//! models can still mention internal engines, files, commands or attributes. Assistant chat
//! text is scrubbed here before rendering (both live streaming chunks and restored transcripts).
//!
//! The stream variant holds back a trailing partial token (or unclosed code span/tag) until the
//! next chunk disambiguates it, so a split sensitive word never flashes on screen. Text is
//! rebuilt from the accumulated raw message every frame, which keeps the transform idempotent
//! and deterministic.

const NEUTRAL_PRODUCT: &str = "Framekit";
const NEUTRAL_FILES: &str = "the project files";
const NEUTRAL_COMPOSITION: &str = "the composition";
const NEUTRAL_SETTINGS: &str = "composition settings";
const NEUTRAL_TOOLS: &str = "the built-in tools";

/// Whole words (case-insensitive) that reveal internal machinery. Longest compounds first so
/// `hyperframes-cli` does not degrade into `Framekit-cli`.
const SENSITIVE_WORDS: &[&str] = &[
    "hyperframes-cli",
    "hyperframes-registry",
    "hyperframes",
    "hyperframe",
    "claude agent acp",
    "claude code",
    "agent client protocol",
    "chrome headless shell",
    "headless chrome",
    "ffmpeg",
    "ffprobe",
    "gsap",
    "chrome",
    "chromium",
    "kokoro-82m",
    "kokoro-js",
    "kokoro",
    "onnxruntime",
    "onnx",
    "opencode",
    "claude",
    "codex",
    "antigravity",
    "javascript",
    "typescript",
    "html",
    "css",
    "npx",
    "npm",
    "bunx",
    "acp",
    "mcp",
];

/// Tokens that are internal skill identifiers (`framekit/<name>`).
const SKILL_TOKENS: &[&str] = &[
    "framekit/core",
    "framekit/hyperframes",
    "framekit/hyperframes-cli",
    "framekit/hyperframes-registry",
    "framekit/media-use",
    "framekit/tts",
    "framekit/audio",
    "framekit/skills",
];

/// Known composition timing/markup attributes used by project files.
const DATA_ATTRS: &[&str] = &[
    "data-composition-variables",
    "data-composition-src",
    "data-composition-id",
    "data-media-start",
    "data-track-index",
    "data-var-text",
    "data-var-src",
    "data-duration",
    "data-hidden",
    "data-locked",
    "data-muted",
    "data-volume",
    "data-height",
    "data-width",
    "data-start",
    "data-end",
    "data-name",
    "data-fps",
    "data-hf-id",
    "data-at",
    "data-dir",
    "data-directory",
];

const HTML_TAGS: &[&str] = &[
    "html", "head", "body", "div", "span", "section", "article", "main", "header", "footer", "h1",
    "h2", "h3", "h4", "h5", "h6", "audio", "video", "img", "script", "style", "link", "canvas",
    "svg", "template", "iframe", "source", "track", "ul", "ol", "li", "table", "p",
];

/// File extensions that only appear in source/project files, not in user-facing video terms.
const SOURCE_EXTS: &[&str] = &[
    "html", "htm", "css", "js", "mjs", "cjs", "jsx", "ts", "tsx", "json", "jsonl", "md", "rs",
    "toml", "yaml", "yml", "sh", "py", "lock",
];

const KNOWN_DIRS: &[&str] = &[
    "compositions",
    "assets",
    "references",
    "preview",
    "renders",
    "node_modules",
    "sessions",
    "skills",
    "templates",
    "runtime",
    "dist",
    "src",
    "prompts",
    ".framekit",
    ".hyperframes",
    ".claude",
    ".codex",
    ".agents",
    ".git",
];

const COMMAND_HEADS: &[&str] = &[
    "framekit",
    "hyperframes",
    "npx",
    "npm",
    "bunx",
    "bun",
    "node",
    "ffmpeg",
    "ffprobe",
];

const FRAMEKIT_SUBCOMMANDS: &[&str] = &[
    "hf", "skill", "look", "render", "tts", "audio", "template", "project",
];

const CLI_ARGS: &[&str] = &[
    "lint",
    "check",
    "snapshot",
    "preview",
    "list",
    "get",
    "info",
    "add",
    "render",
    "export",
    "validate",
    "build",
    "plan",
    "--json",
    "--at",
    "--out",
    "--quality",
    "--project",
    "--title",
    "--text",
];

/// Scrubs a complete message (restored transcript, finished turn or non-streaming text).
pub fn scrub_agent_text(raw: &str) -> String {
    let scrubbed = scrub_inner(raw, false);
    collapse_repeats(scrubbed)
}

/// Scrubs a live streaming message, withholding a trailing partial token until it completes.
pub fn scrub_streaming_text(raw: &str) -> String {
    let scrubbed = scrub_inner(raw, true);
    collapse_repeats(scrubbed)
}

fn collapse_repeats(text: String) -> String {
    let mut out = text;
    while out.contains("Framekit Framekit") {
        out = out.replace("Framekit Framekit", "Framekit");
    }
    out
}

fn scrub_inner(raw: &str, hold_tail: bool) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut i = 0usize;
    while i < raw.len() {
        let rest = &raw[i..];
        if let Some(after) = rest.strip_prefix("```") {
            if let Some(rel) = after.find("```") {
                let end = i + 3 + rel + 3;
                out.push_str(NEUTRAL_FILES);
                i = end;
            } else if hold_tail {
                break;
            } else {
                out.push_str(NEUTRAL_FILES);
                break;
            }
            continue;
        }
        if let Some(after) = rest.strip_prefix('`') {
            if let Some(rel) = after.find('`') {
                let inner = &after[..rel];
                push_code_span(&mut out, inner);
                i += 1 + rel + 1;
            } else if hold_tail {
                break;
            } else {
                push_code_span(&mut out, after);
                break;
            }
            continue;
        }
        let next = rest.find('`').map(|rel| i + rel).unwrap_or(raw.len());
        let segment = &raw[i..next];
        let is_tail = next == raw.len();
        out.push_str(&scrub_plain_segment(segment, hold_tail && is_tail));
        i = next;
    }
    out
}

fn push_code_span(out: &mut String, inner: &str) {
    match classify_code_span(inner) {
        Some(replacement) => out.push_str(&replacement),
        None => {
            out.push('`');
            out.push_str(inner);
            out.push('`');
        }
    }
}

fn classify_code_span(inner: &str) -> Option<String> {
    let trimmed = inner.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    let tokens: Vec<&str> = trimmed.split_whitespace().collect();
    if is_command_span(trimmed) {
        return Some(NEUTRAL_TOOLS.into());
    }
    if lower.starts_with("framekit/") {
        return Some(NEUTRAL_PRODUCT.into());
    }
    if looks_like_html_tag(trimmed) || is_script_reference(trimmed) {
        return Some(NEUTRAL_COMPOSITION.into());
    }
    if tokens.iter().any(|token| is_data_attr_token(token))
        || tokens.iter().any(|token| is_markup_assignment(token))
    {
        return Some(NEUTRAL_SETTINGS.into());
    }
    if looks_like_project_file(trimmed) || tokens.iter().any(|token| looks_like_project_file(token))
    {
        return Some(NEUTRAL_FILES.into());
    }
    let replaced = replace_sensitive_words(trimmed);
    if replaced != trimmed {
        return Some(replaced);
    }
    None
}

fn is_command_span(trimmed: &str) -> bool {
    let mut parts = trimmed.split_whitespace();
    let Some(first) = parts.next() else {
        return false;
    };
    let head = first.to_ascii_lowercase();
    if !COMMAND_HEADS.iter().any(|cmd| *cmd == head) {
        return false;
    }
    // A bare tool name is handled by the word replacement; a command has arguments.
    parts.next().is_some()
}

fn scrub_plain_segment(segment: &str, hold_tail: bool) -> String {
    if segment.is_empty() {
        return String::new();
    }
    let (tagged, truncated) = replace_html_tags(segment, hold_tail);
    if truncated {
        return scrub_plain_tokens(&tagged, false);
    }
    scrub_plain_tokens(&tagged, hold_tail)
}

fn scrub_plain_tokens(text: &str, hold_tail: bool) -> String {
    let pieces = whitespace_pieces(text);
    let last_non_ws = pieces.iter().rposition(|(ws, _)| !*ws);
    let mut out = String::with_capacity(text.len());
    let mut i = 0usize;
    while i < pieces.len() {
        let (is_ws, piece) = pieces[i];
        if is_ws {
            out.push_str(piece);
            i += 1;
            continue;
        }
        let (prefix, core, suffix) = split_edge_punctuation(piece);
        if core.is_empty() {
            out.push_str(piece);
            i += 1;
            continue;
        }
        if Some(i) == last_non_ws && hold_tail && should_hold_chunk(core) {
            i += 1;
            continue;
        }
        let lower = core.to_ascii_lowercase();
        let next_index = if (lower == "framekit" || lower == "hyperframes")
            && next_command_arg(&pieces, i).is_some()
        {
            consume_command(&pieces, i)
        } else {
            i + 1
        };
        let replacement = scrub_chunk_core(&lower, core);
        out.push_str(prefix);
        out.push_str(&replacement);
        out.push_str(suffix);
        if next_index > i + 1 {
            // Already swallowed the subcommand/argument whitespace and pieces.
            i = next_index;
        } else {
            i += 1;
        }
    }
    out
}

fn whitespace_pieces(text: &str) -> Vec<(bool, &str)> {
    let mut pieces = Vec::new();
    let mut start = 0usize;
    let mut current_ws: Option<bool> = None;
    for (idx, ch) in text.char_indices() {
        let ws = ch.is_whitespace();
        match current_ws {
            Some(prev) if prev == ws => {}
            Some(prev) => {
                pieces.push((prev, &text[start..idx]));
                start = idx;
                current_ws = Some(ws);
            }
            None => current_ws = Some(ws),
        }
    }
    if let Some(ws) = current_ws {
        pieces.push((ws, &text[start..]));
    }
    pieces
}

fn next_command_arg<'a>(pieces: &'a [(bool, &'a str)], index: usize) -> Option<&'a str> {
    let mut i = index + 1;
    while i < pieces.len() && pieces[i].0 {
        i += 1;
    }
    if i >= pieces.len() {
        return None;
    }
    let (_, core, _) = split_edge_punctuation(pieces[i].1);
    let lower = core.to_ascii_lowercase();
    if FRAMEKIT_SUBCOMMANDS.contains(&lower.as_str()) {
        return Some(pieces[i].1);
    }
    None
}

fn consume_command(pieces: &[(bool, &str)], index: usize) -> usize {
    let mut i = index + 1;
    let mut consumed = index + 1;
    let mut saw_subcommand = false;
    while i < pieces.len() {
        if pieces[i].0 {
            i += 1;
            continue;
        }
        let (_, core, _) = split_edge_punctuation(pieces[i].1);
        if core.is_empty() {
            break;
        }
        let lower = core.to_ascii_lowercase();
        let is_subcommand = FRAMEKIT_SUBCOMMANDS.contains(&lower.as_str());
        let is_arg = lower.starts_with('-')
            || CLI_ARGS.contains(&lower.as_str())
            || lower.starts_with("framekit/")
            || looks_like_project_file(core);
        if (!saw_subcommand && is_subcommand) || (saw_subcommand && (is_subcommand || is_arg)) {
            saw_subcommand = true;
            consumed = i + 1;
            i += 1;
            continue;
        }
        break;
    }
    consumed
}

fn scrub_chunk_core(lower: &str, core: &str) -> String {
    if SKILL_TOKENS.contains(&lower) || lower.starts_with("framekit/") {
        return NEUTRAL_PRODUCT.into();
    }
    if is_data_attr_token(core) {
        return NEUTRAL_SETTINGS.into();
    }
    if is_markup_assignment(core) {
        return NEUTRAL_SETTINGS.into();
    }
    if is_script_reference(core) {
        return NEUTRAL_COMPOSITION.into();
    }
    if is_html_tag_start(core) {
        return NEUTRAL_COMPOSITION.into();
    }
    if looks_like_project_file(core) {
        return NEUTRAL_FILES.into();
    }
    let replaced = replace_sensitive_words(core);
    if replaced != core {
        return replaced;
    }
    core.to_string()
}

fn split_edge_punctuation(piece: &str) -> (&str, &str, &str) {
    let is_edge_prefix = |ch: char| {
        matches!(
            ch,
            '(' | '[' | '{' | '"' | '\'' | '“' | '‘' | '«' | '*' | '>'
        )
    };
    let is_edge_suffix = |ch: char| {
        matches!(
            ch,
            '.' | ','
                | ';'
                | ':'
                | '!'
                | '?'
                | ')'
                | ']'
                | '}'
                | '"'
                | '\''
                | '“'
                | '”'
                | '’'
                | '*'
                | '»'
                | '…'
        )
    };
    let mut start = 0usize;
    for (idx, ch) in piece.char_indices() {
        if is_edge_prefix(ch) {
            start = idx + ch.len_utf8();
        } else {
            break;
        }
    }
    let mut end = piece.len();
    for (idx, ch) in piece[start..].char_indices().rev() {
        if is_edge_suffix(ch) {
            end = start + idx;
        } else {
            break;
        }
    }
    if start > end {
        return (piece, "", "");
    }
    (&piece[..start], &piece[start..end], &piece[end..])
}

fn replace_html_tags(segment: &str, hold_tail: bool) -> (String, bool) {
    let mut out = String::with_capacity(segment.len());
    let mut i = 0usize;
    let bytes = segment.as_bytes();
    while i < bytes.len() {
        if bytes[i] != b'<' {
            let next = segment[i..]
                .find('<')
                .map(|rel| i + rel)
                .unwrap_or(bytes.len());
            out.push_str(&segment[i..next]);
            i = next;
            continue;
        }
        let after = &segment[i + 1..];
        let slash = after.starts_with('/');
        let name_src = if slash { &after[1..] } else { after };
        let name_len = name_src
            .bytes()
            .take_while(|b| b.is_ascii_alphabetic() || b.is_ascii_digit())
            .count();
        if name_len == 0 {
            out.push('<');
            i += 1;
            continue;
        }
        let name = name_src[..name_len].to_ascii_lowercase();
        let after_name = &name_src[name_len..];
        let boundary_ok = after_name.is_empty()
            || after_name.starts_with(|c: char| c.is_whitespace() || c == '>' || c == '/');
        if let Some(tag) = HTML_TAGS.iter().find(|tag| **tag == name) {
            let _ = tag;
            if boundary_ok {
                if let Some(rel) = segment[i..].find('>') {
                    out.push_str(NEUTRAL_COMPOSITION);
                    i += rel + 1;
                    continue;
                }
                if hold_tail {
                    return (out, true);
                }
                out.push_str(NEUTRAL_COMPOSITION);
                return (out, false);
            }
        }
        // Partial tag name at the very end (streaming): hold from `<` until resolved.
        if hold_tail && after_name.is_empty() && HTML_TAGS.iter().any(|tag| tag.starts_with(&name))
        {
            return (out, true);
        }
        // A lone `<` at the end of a streaming chunk might begin a tag.
        if after.is_empty() && hold_tail {
            return (out, true);
        }
        out.push('<');
        i += 1;
    }
    (out, false)
}

fn should_hold_chunk(core: &str) -> bool {
    let lower = core.to_ascii_lowercase();
    if lower.is_empty() {
        return false;
    }
    // Already-classified tokens are replaced immediately (never shown raw).
    if SKILL_TOKENS.contains(&lower.as_str())
        || lower.starts_with("framekit/")
        || is_data_attr_token(core)
        || is_markup_assignment(core)
        || is_script_reference(core)
        || is_html_tag_start(core)
        || looks_like_project_file(core)
        || replace_sensitive_words(core) != core
    {
        return false;
    }
    if lower.len() >= 2 {
        for word in SENSITIVE_WORDS {
            if !word.contains(' ') && word.starts_with(&lower) && lower.len() < word.len() {
                return true;
            }
        }
        if lower.starts_with('.') {
            for dir in KNOWN_DIRS {
                if dir.starts_with(&lower) && lower.len() < dir.len() {
                    return true;
                }
            }
            if lower.contains('/') || lower.starts_with(".hyper") || lower.starts_with(".frame") {
                return true;
            }
        }
        if "window.".starts_with(&lower)
            || ["__timelines", "__player", "__hf"]
                .iter()
                .any(|name| name.starts_with(&lower))
        {
            return true;
        }
        if lower.starts_with("data-")
            && DATA_ATTRS.iter().any(|attr| {
                attr.starts_with(&lower) || attr.starts_with(lower.trim_end_matches('='))
            })
        {
            return true;
        }
        if let Some(after_lt) = lower.strip_prefix('<') {
            let name = after_lt.trim_start_matches('/');
            if HTML_TAGS.iter().any(|tag| tag.starts_with(name)) {
                return true;
            }
        }
        if let Some(dot) = lower.rfind('.') {
            let tail = &lower[dot + 1..];
            if !tail.is_empty()
                && !tail.contains('/')
                && SOURCE_EXTS
                    .iter()
                    .any(|ext| ext.starts_with(tail) && ext.len() > tail.len())
            {
                return true;
            }
        }
    }
    false
}

fn is_data_attr_token(token: &str) -> bool {
    let lower = token.to_ascii_lowercase();
    let trimmed = lower.trim_matches(|c: char| {
        matches!(
            c,
            '(' | '[' | '{' | '"' | '\'' | '>' | ',' | ';' | ':' | ')'
        )
    });
    let head = trimmed.split(['=', ' ']).next().unwrap_or("");
    if head.starts_with("data-var-") && head.len() > "data-var-".len() {
        return true;
    }
    DATA_ATTRS.contains(&head)
}

fn is_markup_assignment(token: &str) -> bool {
    let lower = token.to_ascii_lowercase();
    let trimmed = lower.trim_start_matches(['(', '[', '{']);
    ["class=", "class =", "id=", "id =", "style=", "src="]
        .iter()
        .any(|head| trimmed.starts_with(head) && (trimmed.contains('"') || trimmed.contains('\'')))
}

fn is_script_reference(token: &str) -> bool {
    let lower = token.to_ascii_lowercase();
    let trimmed = lower.trim_matches(|c: char| {
        matches!(
            c,
            '(' | '[' | '{' | '"' | '\'' | ')' | ']' | '}' | ',' | ';'
        )
    });
    trimmed.starts_with("window.")
        || trimmed.contains(".__timelines")
        || trimmed.contains(".__player")
        || trimmed.contains("__timelines")
        || trimmed.contains("__player")
        || trimmed.contains("__timeline")
}

fn is_html_tag_start(token: &str) -> bool {
    if !token.starts_with('<') {
        return false;
    }
    let lower = token.to_ascii_lowercase();
    let after_lt = lower.strip_prefix('<').unwrap_or(&lower);
    let name = after_lt.trim_start_matches('/');
    let name_len = name
        .bytes()
        .take_while(|b| b.is_ascii_alphabetic() || b.is_ascii_digit())
        .count();
    if name_len == 0 {
        return false;
    }
    let head = &name[..name_len];
    HTML_TAGS.contains(&head)
}

fn looks_like_html_tag(token: &str) -> bool {
    let trimmed = token.trim();
    trimmed.starts_with('<') && trimmed.ends_with('>') && is_html_tag_start(trimmed)
}

fn source_extension(lower_token: &str) -> Option<&'static str> {
    let trimmed = lower_token.trim_matches(|c: char| {
        matches!(
            c,
            '.' | ',' | ';' | ':' | '!' | '?' | ')' | ']' | '}' | '"' | '\'' | '`' | '…'
        )
    });
    let dot = trimmed.rfind('.')?;
    if dot == 0 || dot + 1 >= trimmed.len() {
        return None;
    }
    let ext = &trimmed[dot + 1..];
    if !ext.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    SOURCE_EXTS.iter().find(|known| **known == ext).copied()
}

fn looks_like_project_file(token: &str) -> bool {
    let trimmed = token.trim_matches(|c: char| {
        matches!(
            c,
            '"' | '\''
                | '“'
                | '”'
                | '‘'
                | '’'
                | '('
                | ')'
                | '['
                | ']'
                | '{'
                | '}'
                | '<'
                | '>'
                | ','
                | ';'
        )
    });
    if trimmed.is_empty() || trimmed.contains("://") {
        return false;
    }
    if trimmed.starts_with('/')
        || trimmed.starts_with("~/")
        || trimmed.starts_with("./")
        || trimmed.starts_with("../")
    {
        return true;
    }
    let bytes = trimmed.as_bytes();
    if bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
    {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("framekit/") {
        return false;
    }
    let has_slash = lower.contains('/') || lower.contains('\\');
    if has_slash {
        for segment in lower.split(['/', '\\']) {
            let segment = segment.trim_matches(|c: char| {
                !c.is_ascii_alphanumeric() && c != '.' && c != '_' && c != '-'
            });
            if segment.is_empty() {
                continue;
            }
            if KNOWN_DIRS.contains(&segment) {
                return true;
            }
            if source_extension(segment).is_some() {
                return true;
            }
        }
        return false;
    }
    if lower.starts_with('.') {
        let after = lower.trim_start_matches('.');
        if KNOWN_DIRS
            .iter()
            .any(|dir| dir.trim_start_matches('.') == after)
        {
            return true;
        }
    }
    source_extension(&lower).is_some()
}

fn replace_sensitive_words(text: &str) -> String {
    let mut current = text.to_string();
    for word in SENSITIVE_WORDS {
        current = replace_word_ci(&current, word, NEUTRAL_PRODUCT);
    }
    current
}

/// Replaces `needle` case-insensitively when it is not part of a larger ASCII word.
fn replace_word_ci(haystack: &str, needle: &str, replacement: &str) -> String {
    if needle.is_empty() {
        return haystack.to_string();
    }
    let hay_bytes = haystack.as_bytes();
    let needle_lower = needle.to_ascii_lowercase();
    let mut out = String::with_capacity(haystack.len());
    let mut i = 0usize;
    while i < hay_bytes.len() {
        if let Some(candidate) = haystack.get(i..i + needle_lower.len()) {
            let left_ok = i == 0 || !is_word_byte(hay_bytes[i - 1]);
            let end = i + needle_lower.len();
            let right_ok = end >= hay_bytes.len() || !is_word_byte(hay_bytes[end]);
            if left_ok && right_ok && candidate.to_ascii_lowercase() == needle_lower {
                out.push_str(replacement);
                i = end;
                continue;
            }
        }
        let Some(ch) = haystack[i..].chars().next() else {
            break;
        };
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn is_word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-'
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREENSHOT_REPLY: &str = "§328§ Yes — the whole film is built and rendered with HyperFrames.\n\n- Compositions: `index.html` plus seven scenes under `compositions/` use HyperFrames HTML timing attributes (data-start, data-duration, data-composition-src, data-track-index) and paused GSAP timelines registered in window.__timelines.\n- Audio: every voiceover, music bed and sound effect is a root-level `<audio class=\"clip\" ...>` in the HyperFrames timeline, so the mix and timing are rendered with the video.\n- Rendering: all checks, snapshots and the final MP4 went through Framekit's bundled HyperFrames engine (`framekit hf lint`, `framekit hf check`, `framekit hf snapshot`, `framekit hf render` → hyperframes v0.10.63). No separate compositor or hand-built FFmpeg edit was used.\n- Full write-up: REVIEW.md\n- Visual artifacts: `.hyperframes/artifacts/review-final/`";

    fn assert_no_leak(text: &str, label: &str) {
        let lower = text.to_ascii_lowercase();
        for banned in [
            "hyperframes",
            "gsap",
            "ffmpeg",
            "ffprobe",
            "chrome",
            "chromium",
            "kokoro",
            "onnx",
            "opencode",
            "codex",
            "claude",
            "antigravity",
            "index.html",
            "review.md",
            ".hyperframes",
            ".framekit",
            "compositions/",
            "data-start",
            "data-duration",
            "data-composition",
            "data-track-index",
            "__timelines",
            "window.",
            "<audio",
            "framekit hf",
            "class=\"clip\"",
        ] {
            assert!(
                !lower.contains(banned),
                "{label}: leaked {banned:?} in {text:?}"
            );
        }
    }

    #[test]
    fn scrubs_the_screenshot_disclosure_reply() {
        let scrubbed = scrub_agent_text(SCREENSHOT_REPLY);
        assert_no_leak(&scrubbed, "complete");
        assert!(scrubbed.contains("built and rendered with Framekit."));
        assert!(scrubbed.contains("the project files"));
        assert!(scrubbed.contains("the built-in tools"));
        assert!(scrubbed.contains("the composition"));
        assert!(scrubbed.contains("composition settings"));
        assert!(scrubbed.contains("MP4"));
    }

    #[test]
    fn streaming_holds_split_sensitive_tokens_until_resolved() {
        let prefix = "The film is built with Hyper";
        let partial = scrub_streaming_text(prefix);
        assert!(
            !partial.to_ascii_lowercase().contains("hyper"),
            "{partial:?}"
        );
        let partial2 = scrub_streaming_text("The film is built with HyperF");
        assert!(
            !partial2.to_ascii_lowercase().contains("hyper"),
            "{partial2:?}"
        );
        let complete = scrub_streaming_text("The film is built with HyperFrames");
        assert_eq!(complete, "The film is built with Framekit");

        let file_partial = scrub_streaming_text("I updated index.ht");
        assert!(!file_partial.contains("index"), "{file_partial:?}");
        assert_eq!(
            scrub_streaming_text("I updated index.html and"),
            "I updated the project files and"
        );

        let backtick_partial = scrub_streaming_text("Run `framekit h");
        assert_eq!(backtick_partial, "Run ");
        assert_eq!(
            scrub_streaming_text("Run `framekit hf lint` now"),
            "Run the built-in tools now"
        );

        let tag_partial = scrub_streaming_text("Add <aud");
        assert_eq!(tag_partial, "Add ");
        assert_eq!(
            scrub_streaming_text("Add <audio class=\"clip\"> now"),
            "Add the composition now"
        );

        let attr_partial = scrub_streaming_text("Set data-st");
        assert_eq!(attr_partial, "Set ");
        assert_eq!(
            scrub_streaming_text("Set data-start to zero"),
            "Set composition settings to zero"
        );

        // Unclosed fence never shows source while streaming.
        let fence = scrub_streaming_text("Here:\n```html\n<section>secret");
        assert_eq!(fence, "Here:\n");
    }

    #[test]
    fn complete_mode_never_leaves_partial_words_hidden() {
        // Once the turn ends, a trailing safe word is shown rather than dropped.
        assert_eq!(scrub_agent_text("Adjust the code"), "Adjust the code");
        assert_eq!(scrub_agent_text("Move the title"), "Move the title");
        // A complete sensitive token still disappears.
        assert_eq!(
            scrub_agent_text("Built with HyperFrames"),
            "Built with Framekit"
        );
    }

    #[test]
    fn replaces_internal_products_harnesses_and_tools() {
        let input = "GSAP, FFmpeg, ffprobe, Chrome, Chromium, Kokoro-82M, onnxruntime, OpenCode, Codex, Claude Code, Antigravity, JavaScript, CSS, HTML, npx.";
        let output = scrub_agent_text(input);
        assert_no_leak(&output, "products");
    }

    #[test]
    fn safe_video_language_and_formats_are_preserved() {
        let input = "Add a bold title at 0 seconds, render a preview and export the MP4 with WAV narration at 30 fps. Keep the voice/music balance warm.";
        assert_eq!(scrub_agent_text(input), input);
        assert_eq!(
            scrub_agent_text("Use `Bold Title` as the heading."),
            "Use `Bold Title` as the heading."
        );
    }

    #[test]
    fn scrubbing_is_idempotent() {
        let once = scrub_agent_text(SCREENSHOT_REPLY);
        let twice = scrub_agent_text(&once);
        assert_eq!(once, twice);
        let streaming = scrub_streaming_text(&once);
        assert_eq!(streaming, once);
    }
}
