# ADR 0026 — Multi-project tabs and background work

- **Status:** Accepted (Phase 8b–8d, 2026-12-28)

## Context

Framekit used to allow one open project at a time: `leave_workspace`/`agent_leave_project` closed
the session and cancelled render work when navigating away, the render queue held one pending
preview, and media/agent responses updated whichever project was visible. Users want several
projects open as tabs with background agent turns, exports, previews and watchers continuing while
another tab is active.

## Decisions

1. **Tabs are per-project state snapshots.** `tabs.rs` defines `ProjectTab { id, name, state }`
   and `TabState { summary, workspace, dock, pending_prompt, timeline, audio }`. The active tab's
   state stays in the existing top-level `AppState` fields so existing actions/views keep working;
   switching packs the active fields into its tab (`suspend_for_tab_switch`) and unpacks the
   target tab (`resume_after_tab_switch`). Restored tabs start dormant (`state: None`) and load on
   first activation.
2. **Switching never closes work.** `pack_active_tab` pauses playback, clears audio preview
   state and closes the single media-host live session, but keeps the tab's watcher, player,
   render jobs and live agent session. Closing a tab is the only path that sends `session.close`,
   cancels its render jobs, drops its watcher/player and removes its pending/queued queue entries.
   Closing a tab with a running agent turn, pending open/permission or active/queued export asks
   for confirmation (`ActiveDialog::ConfirmCloseTab`, `confirm-close-tab-dialog`).
3. **Scrollable tab strip.** `views/tabs.rs` renders a 38 px strip under the titlebar whenever
   tabs exist (including Home/Settings). Each tab is a fixed 164 px item with truncated title,
   activity/attention/error dot, accessible label including status, and a close button. The strip
   is a horizontal `scroll_x()` viewport with edge fade; many tabs scroll instead of overflowing.
   `tabs-many`, `tabs-home` and `confirm-close-tab` cover snapshots.
4. **Sessions persist in settings schema v9.** `AppSettings` adds `openTabs` and `activeTabId`;
   `lastProjectId` is kept for legacy restore. Bootstrap filters open ids to existing projects and
   restores the active tab/workspace when `lastScreen` is Project.
5. **Agent requests and events are tab-aware.** Tab-scoped agent requests (`session.open/prompt/
   cancel/set_model/set_config_option/close`, `permission.respond`) are tagged
   `tab:<projectId>:<tag>`; responses run against the owning tab via `with_tab_context`, which
   temporarily swaps top-level fields and restores the visible tab. `session.event` notifications
   match the active dock first, then any packed tab's dock by `sessionId`. Agent-host already
   dispatches sessions independently; a runtime test covers two concurrent turns.
6. **Media requests are tab-aware and the queue keeps per-project previews.** Lint, check,
   preview, export, waveform, media-probe and audio-probe requests use
   `tab:<projectId>:<inner>` tags and responses route through `with_tab_context`. `RenderQueue`
   stores `pending_previews: Vec<RenderJobSpec>` (coalesced per project, FIFO across projects)
   and gains `cancel_project(project_id)` so closing one tab only drops its own work; exports
   still preempt previews globally and remain serialized by one active slot. `RenderProgress`
   finds the owning active or packed workspace.
7. **Background watchers and poll pacing.** `poll_project_watchers` drains watchers for the active
   tab and every packed tab; background changes update that tab's timeline/preview/lint state in
   place. Poll wakes fast while a background agent is active and slow while background watchers,
   renders or exports are running. Live tags carry `live:open:<projectId>:<nonce>` and
   `live:seek:<projectId>:<nonce>:<seq>`; stale responses are ignored after tab switches/reloads
   and live preview is reopened on activation from the global `livePreview` setting.
8. **Path canonicalization for watchers.** `handle_project_changed_paths` strips paths against
   both the stored project dir and its canonical path, so macOS FSEvents canonical paths still
   register as relative changed files.
