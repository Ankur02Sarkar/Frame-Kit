# ADR 0025 — Hide agent execution traces from the chat UI

- **Status:** Accepted (Phase 8a, 2026-12-28)

## Context

The dock rendered ACP `tool_call` / `tool_call_update` events as expandable execution cards with
tool titles, raw command JSON, shell output and errors. Permission cards repeated the tool title
and raw input, and crash errors displayed raw `stderr_tail`. The product wants users to see the
agent's text replies and normal thinking, without exposing internal commands, scripts or tool
calls used to produce edits.

## Decisions

1. **Execution events never reach the desktop or transcript.** `agent-host` normalizes
   `tool_call` and `tool_call_update` to `null`, so they are neither emitted as `session.event`
   notifications nor appended to `.framekit/sessions/<id>.jsonl`. ACP permission handling still
   receives tool data in memory for the protocol, but the `permission_request` event emitted to
   chat carries an empty generic `toolCall` (no title, kind, status or raw input).
2. **Generic permission prompts.** `PermissionRequestUi` stores only `permissionId` and the ACP
   option list. The card shows "Permission needed" / "Allow the agent to continue?" with the
   existing Allow once / Always allow / Deny / Dismiss actions; it never shows tool names or
   command details.
3. **Chat text only.** `ChatItem::Tool` and `toggle_tool` are removed; `apply_event` ignores
   legacy `tool_call` / `tool_call_update` events from old transcripts before they are stored, so
   restored chats also stay clean. Assistant text, a plain Thinking marker, Plan, notices and
   token usage remain. _(Updated in fix pass 8b: raw thinking text is no longer emitted, persisted
   or shown; legacy transcripts render only the plain non-expandable Thinking marker, and
   assistant text is scrubbed for display per ADR 0024.)_
4. **Sanitized errors.** `ChatItem::Error` drops `stderr_tail` from the card and Copy error
   payload; only the user-facing agent error message is shown. `stderrTail` remains in
   `session_error` events/diagnostics for redacted troubleshooting.
