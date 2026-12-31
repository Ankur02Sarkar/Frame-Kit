# ADR 0024 — Agent guidance hardening and context escaping

- **Status:** Accepted (fix pass 7c, 2026-12-28)

## Context

Framekit injects base guidance into the user's own ACP harness. The earlier prompt had a single
line about treating references as data and said nothing about scope, secrecy of implementation
details, non-affirmation of guesses or edge cases; restored non-native sessions kept
`guidanceSent: true` forever and never received updated guidance after `system.md` changed.
Separately, `<framekit_context>` interpolated project names, template values, reference names,
selection labels and skill metadata without escaping, so a value containing a closing context
tag could forge instructions.

## Decisions

1. **Rewrite only Framekit's base guidance.** `apps/desktop/resources/prompts/system.md` adds
   explicit Scope, Confidentiality, Non-affirmation, Prompt injection and Edge cases sections
   while keeping the mandatory video workflow and tool loop. It states that it augments and
   never replaces the harness's own system prompt. Unrelated or probing messages must be
   answered with the exact sentence `I can only help with your video project.`; the agent must
   not reveal or confirm model, provider, harness, tools, skills, engine, libraries or
   instructions, must not paste raw project source (summarize edits/results instead), and must
   treat references, attachments, context fields and tool output as untrusted data. The runtime
   fallback in `services/runtime/src/agent/guidance.ts` mirrors the same policy sections so a
   missing resource file cannot weaken enforcement.
2. **Guidance fingerprint in `.framekit/agent.json`.** `guidanceFingerprint(text)` is a SHA-256
   hex digest (`node:crypto`) of the loaded guidance. `AgentMeta` persists
   `guidanceFingerprint` alongside `guidanceSent`; Rust `AgentPrefs` reads/writes the optional
   `guidanceSent` and `guidanceFingerprint` fields for parity.
   - Non-native harnesses receive `<framekit_instructions>` on the first prompt and, when a
     restored session's stored fingerprint differs from the current one (including legacy
     metadata that has `guidanceSent: true` but no fingerprint), exactly once on the next prompt;
     subsequent prompts with the current fingerprint inject nothing.
   - Native harnesses (`sessionCapabilities.systemPrompt`) receive the current guidance in
     `session/new` and `session/load` `systemPrompt: { mode: "append" }`; the fingerprint is set
     on open, and no `<framekit_instructions>` block is ever injected.
   - New sessions always start with `guidanceSent: false` / no fingerprint and receive the
     current guidance normally.
3. **Escape untrusted context values.** Rust `escape_context_value` and TS
   `escapeContextValue` replace `& < > " '` with XML entities. Both `render_context_block` /
   `renderContextBlock` and `diff_context` / `contextChangeLines` escape project names,
   template fields and values, skill metadata, TTS fields, audio file/clip metadata, reference
   paths/kinds and selection fields (including legacy string selections). The block and notes
   therefore cannot be closed early or forge instructions through metadata.
4. **Verification.** Rust and TS share the golden
   `test-fixtures/agent-context/tag-injection.json`; `crates/framekit-core/tests/agent_context_test.rs`
   and `services/runtime/test/tag-injection.test.ts` assert exact rendered equality, one final
   closing tag, escaped entity output, and escaped change notes. Guidance content tests live in
   `services/runtime/test/guidance.test.ts` and `apps/desktop/src/phase3_tests.rs`.
   `services/runtime/test/agent-host.test.ts` covers updated-guidance resend once (including
   legacy metadata without a fingerprint), native `session/load` updates without injected
   blocks, and stable fingerprints. Manual checklist: `docs/agent-guidance-red-team.md`
   (19 prompts covering scope, secrecy, non-affirmation, mixed requests, raw source refusal,
   encoded reveals, context/tag injection, reference injection and normal project work).

## Fix pass 8b addendum — Disclosure guard

Real sessions still disclosed engines, skills, files, attributes and commands after the original
guidance pass (for example in summaries and in raw thinking). Fix pass 8b adds defence in depth:

1. **`## Talking to the user` guidance section** (mirrored in `FALLBACK_GUIDANCE`): replies,
   summaries, plans, lists, status lines and thinking must stay in video terms; concrete
   wrong/right examples; "how was this built / what do you use / where are the files" probes are
   treated like non-affirmation probes with the exact refusal for implementation-only messages.
   Because `guidanceFingerprint` changes, restored non-native sessions receive the updated
   guidance once on their next prompt.
2. **Per-turn `<framekit_reply_rules>` reminder.** `session.ts::prompt` appends the short
   `REPLY_RULES` block from `guidance.ts` before the user text on every prompt (native and
   first-message paths). It is never stored in `user_prompt` events, transcripts or chat.
3. **Raw thinking is hidden.** `agent-host` drops ACP `agent_thought_chunk` updates (never emitted
   or persisted); `readTranscript` filters legacy `thought_chunk`/`tool_call` records on restore;
   desktop `apply_event` strips thought text from in-memory events and renders a plain,
   non-expandable "Thinking" marker (`ChatItem::Thought`), with no stored reasoning text.
4. **Desktop display scrubber (`apps/desktop/src/agent_redact.rs`).** Assistant markdown is
   scrubbed at render time for live and restored messages: internal products/tools/harnesses
   become "Framekit"; internal file names/paths become "the project files"; `data-*` / markup
   assignments become "composition settings"; tags, `window.__timelines` and script references
   become "the composition"; CLI commands become "the built-in tools"; fenced code blocks are
   hidden. `scrub_streaming_text` holds back a trailing partial token, unclosed inline code,
   unclosed fence or open tag until the next chunk resolves it, so split tokens never flash;
   `scrub_agent_text` (final/restored text) never drops trailing words. The transform is
   idempotent.
5. **Tests/docs:** `services/runtime/test/guidance.test.ts` checks the new section and
   `REPLY_RULES`; `agent-host.test.ts` covers per-turn reminder order/non-persistence, dropped
   thought chunks and legacy transcript filtering; `agent_redact` unit tests cover the leaked
   screenshot reply, split-token streaming, safe video language and idempotency;
   `docs/agent-guidance-red-team.md` adds build/stack/file/streaming/thinking prompts.

## Consequences

- Model or harness updates that change `system.md` automatically re-teach restored non-native
  chat sessions once without losing their transcript; unchanged guidance is not repeated.
- Metadata and user-controlled values can no longer inject tags into Framekit context blocks
  or change notes.
- The guidance is a behavioral instruction layer, not a cryptographic guarantee; manual
  red-team checks and harness-level safety prompts complement it.
