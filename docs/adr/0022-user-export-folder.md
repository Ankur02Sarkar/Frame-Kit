# ADR 0022 — User-selected export folder and external export history

- **Status:** Accepted (fix pass 7a, 2026-12-28)

## Context

Exports were written to `<project>/renders/`, tying the user-visible MP4 to the project folder
and exposing project storage in the export dialog. Users need finished videos in a folder they
choose, separate from project files, with export history resolving only to output paths.

## Decisions

1. **Settings schema v7 adds `exportDir: Option<PathBuf>`.** `None` resolves to the platform
   default (`~/Movies/Framekit` on macOS, `~/Videos/Framekit` elsewhere). Validation rejects
   filesystem roots, files, read-only/unwritable folders, paths inside the app data directory
   or app bundle, and paths inside a Framekit project. A chosen folder is created and write-
   probed; the default folder is created lazily on first use. Settings exposes an Export folder
   card (`settings-export-dir`), and the export dialog shows the destination with a
   `Change folder…` action (`export-change-folder`) that persists the new default. A missing
   custom folder or unwritable destination produces inline error `export-folder-error` instead
   of falling back to another location.
2. **Export requests target the export folder directly.** `ExportRequest` carries an absolute
   `outputPath`; `next_export_target_in` produces unique timestamped names in the export
   folder. The desktop still hands `outputPath` to `media-host`'s `export.render`, which renders
   to a sibling `.part` file and renames only on success.
3. **Export history schema v2.** `ExportRecord` stores `outputDir` and `outputPath` (absolute)
   plus `filename`; legacy v1 `path` relative to the project still deserializes and is used only
   by migration. `resolved_output_path()` returns only external output paths; history reveal
   icons are omitted for unresolved legacy records. On startup `migrate_project_exports` moves
   legacy `renders/*.mp4` files into the export folder collision-safely (appending `-2`, …),
   rewrites matching history records to absolute paths, records a warning per failure, and is
   idempotent. It does not create the export folder when there is nothing to move.
4. **Generated project prose** no longer tells users or agents that exports live in `renders/`;
   `framekit render`'s internal `renders/` default remains only as an agent working path and
   never feeds desktop export history.

## Verification

- `framekit-core`: settings v6→v7 load, export folder validation, unique external targets,
  v1/v2 history compatibility, legacy migration (idempotence, collisions, no-op without files).
- `framekit-desktop`: export destination selection/validation, missing-folder inline error,
  startup migration, export dialog destination text, and the opt-in real media roundtrip
  asserting the MP4 lands in the chosen folder and not in `<project>/renders/`.
- Refreshed `docs/snapshots/ui-fixes/settings-*` and `export-dialog-*` at 1440×900 and
  1120×720 in dark and light themes.

## Consequences

- Export history in the project records absolute user-chosen output paths; changing the
  export folder does not break earlier history entries because records keep their own folder.
- Removing the `renders/` export convention makes the later private project library (ADR 0023)
  safe: users only ever need access to the export folder.
