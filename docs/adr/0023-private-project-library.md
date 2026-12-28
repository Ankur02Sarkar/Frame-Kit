# ADR 0023 — Private project library and removal of project-folder access

- **Status:** Accepted (fix pass 7b, 2026-12-28)

## Context

Framekit projects contain source compositions that are not meant to be browsed or shared as
files. Until now the library lived in a user-selectable Projects folder (default
`<dataDir>/projects`) with slug-named directories, reveal-in-Finder controls in Home and the
workspace, a Projects folder settings card, project/trash paths in onboarding, delete dialogs
and diagnostics, and slug-based folder renames. Users only need finished MP4s, which since
ADR 0022 live in a separate export folder.

## Decisions

1. **App-private library.** Projects live under
   `<dataDir>/.library/projects/<project-id>/`; project trash lives under
   `<dataDir>/.library/trash/`. Directories are created with owner-only permissions
   (`0700` on Unix) at the library root, projects root, each project folder and trash entries.
   `ProjectStore::from_paths` resolves the private location; `Paths::default_projects_dir()`
   is the private path and `Paths::legacy_default_projects_dir()` only describes the old
   `<dataDir>/projects` location for migration discovery.
2. **Opaque folders.** A project folder is always its UUID id (never a display name or slug).
   `ProjectMeta::folder_name()` returns the id. Creating, duplicating and cloning templates all
   reserve an opaque folder; renaming changes metadata (`name`, `slug`) only and never moves
   the directory.
3. **One-time migration.** `ProjectStore::migrate_legacy_library` scans the old default
   `<dataDir>/projects` and any legacy `projectsDir` read from the pre-v8 settings file by
   `SettingsStore::legacy_projects_dir()`. Valid projects move to their id-named destination
   preserving all files (including `.framekit/sessions`, caches, history); broken entries and
   legacy project trash move to fresh opaque folders; old trash entries under
   `<dataDir>/trash` are moved except `skills`. Same-volume moves use rename; cross-volume
   moves copy completely, verify the copied tree byte-for-byte, then remove the source, with
   destination cleanup on any failure. Empty
   legacy folders are removed, warnings are surfaced without paths, and a successful run
   writes `.library/migration-v1.json` so it runs once. Settings schema v8 removes
   `projectsDir`; the legacy value is only read for migration and dropped when settings are
   saved.
4. **No project-folder exposure.** Settings removes the Projects folder card/actions and the
   AppState `settings_input`/`settings_error` fields; onboarding no longer prints the library
   path; Home removes `project-action-reveal`, the workspace removes `project-reveal`, and
   broken-project entries lose their Reveal button and show the generic title
   `Unreadable video` instead of folder names. Delete dialogs no longer print the trash path.
   Diagnostics no longer prints data/project directories, reports `Projects: N (private
   library)`, accepts `private_paths` to scrub from log tails (longest prefix first), and
   the desktop snapshot supplies the private library, projects root, canonical path and
   legacy default. Project-store errors pass through `AppState::project_error` before
   appearing in UI fields/toasts, replacing private library paths with `[private library]`.
5. **Export-folder actions stay visible.** Revealing outputs and the chosen export folder is
   still allowed because it never reveals project source.

## Verification

- `framekit-core`: opaque folders/UUID parity and `0700` permissions (Unix), rename keeps
  folder, duplicate/trash under private library, migration of valid projects, broken entries,
  legacy trash and `.framekit/sessions` preservation, idempotent second run; settings v7→v8
  legacy read-only migration and `projectsDir` dropped on save; diagnostics omit paths and
  scrub private prefixes.
- `framekit-desktop`: privacy surface assertions (no reveal controls, no onboarding/delete
  path text), legacy custom-folder migration via bootstrap (moves project, removes old folder,
  clears `projectsDir`, writes marker, idempotent second launch), diagnostics scrub test.
- Refreshed `docs/snapshots/ui-fixes/` captures for settings, settings repair, home, workspace,
  onboarding finish, delete confirmation, broken entries and diagnostics dialog.

## Consequences

- A casual user cannot reach project source through the app, Finder links, Settings,
  onboarding, delete dialogs or Diagnostics. The same OS account can still locate
  `.library` with terminal/filesystem tools; encryption at rest remains out of scope.
- Existing custom Projects folders are moved automatically on first launch; if a move fails
  the legacy setting is preserved so the next launch retries.
