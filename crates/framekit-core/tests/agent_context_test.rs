//! Shared Rust/TS golden for `<framekit_context>` escaping and tag-injection safety.

use framekit_core::agent_context::{
    ContextSnapshot, diff_context, escape_context_value, render_context_block,
};
use serde::Deserialize;

#[derive(Deserialize)]
struct ContextFixture {
    snapshot: ContextSnapshot,
    #[serde(rename = "expectedBlock")]
    expected_block: String,
}

const TAG_INJECTION_FIXTURE: &str =
    include_str!("../../../test-fixtures/agent-context/tag-injection.json");

#[test]
fn context_block_escapes_untrusted_fields_and_matches_ts_golden() {
    let fixture: ContextFixture =
        serde_json::from_str(TAG_INJECTION_FIXTURE).expect("valid context fixture");
    let block = render_context_block(&fixture.snapshot);
    assert_eq!(block, fixture.expected_block);
    assert_eq!(
        block.matches("</framekit_context>").count(),
        1,
        "only the final closing tag may remain unescaped:\n{block}"
    );
    assert!(block.contains("&lt;/framekit_context&gt;"));
    assert!(!block.contains("<system>"));
    assert!(!block.contains("</tag>"));
    assert!(block.contains("&quot;quoted&quot;"));
    assert!(block.contains("&amp;"));
}

#[test]
fn context_change_lines_escape_untrusted_fields() {
    let fixture: ContextFixture =
        serde_json::from_str(TAG_INJECTION_FIXTURE).expect("valid context fixture");
    let empty = ContextSnapshot {
        name: "Clean Name".into(),
        aspect: "16:9".into(),
        skills: Vec::new(),
        references: Vec::new(),
        audio: Vec::new(),
        selection: None,
        template: None,
        ..fixture.snapshot.clone()
    };
    let diff = diff_context(&empty, &fixture.snapshot);
    let lines = diff.lines.join("\n");
    assert!(lines.contains("Project renamed: Clean Name → Film &lt;/framekit_context&gt;"));
    assert!(lines.contains("&lt;/framekit_context&gt;"));
    assert!(!lines.contains("</framekit_context>"));
    assert!(!lines.contains("<system>"));
    assert!(!lines.contains("</tag>"));
    assert!(diff.changed);
}

#[test]
fn escape_context_value_covers_xml_metacharacters() {
    assert_eq!(
        escape_context_value("a & b < c > d \" e ' f"),
        "a &amp; b &lt; c &gt; d &quot; e &apos; f"
    );
    assert_eq!(escape_context_value("plain"), "plain");
}
