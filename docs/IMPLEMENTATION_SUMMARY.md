# Implementation reference

This note records the folder, source-path, and photo-library architecture implemented in MAPO. For current setup and commands, see the [project README](../README.md). For a chronological record of later fixes, see the [bug-fix report](./BUG_FIX_REPORT.md).

## Application flow

MAPO is a Tauri desktop application. The Svelte frontend calls Rust commands through typed wrappers in `src/lib/api/tauri.ts`. Rust commands use SQLite for library metadata and the filesystem for photo operations. Original images stay in their source locations; MAPO stores metadata in SQLite and generated thumbnails in its app cache.

The sidebar renders the recursive folder hierarchy through `FolderTreePanel` and `FolderNode`. Shared stores and library operations keep folder, photo, import, scan, and move state consistent across the sidebar and main view.

## Folder and source model

Folders organize photos hierarchically. `folder_sources` maps a folder to one or more filesystem directories:

```sql
CREATE TABLE folder_sources (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    folder_id INTEGER NOT NULL REFERENCES folders(id) ON DELETE CASCADE,
    source_path TEXT NOT NULL,
    created_at TEXT DEFAULT CURRENT_TIMESTAMP,
    UNIQUE(folder_id, source_path)
);
```

An index on `folder_id` supports source lookups. Foreign-key enforcement is enabled for the SQLite connection. Source-aware imports reuse existing folder links; rescans and reconciliation keep the database aligned with files on disk.

Photo assignment compares canonical directory paths at directory boundaries. This avoids prefix errors such as treating `/photos/archive-old` as a child of `/photos/archive`. Nested source lookups and tree assignment support folder hierarchies.

## Backend and IPC

The database layer in `src-tauri/src/db.rs` manages folder creation and updates, source links, photo metadata, assignment, and cleanup. Tauri handlers in `src-tauri/src/commands/` expose these operations; `src-tauri/src/lib.rs` registers the handlers.

Folder-source operations include:

- `ensure_folder_for_source` — reuse or create a folder for an imported source.
- `add_folder_source`, `get_folder_sources`, and `remove_folder_source` — manage direct links.
- `get_recursive_folder_sources` — retrieve sources in a folder subtree.
- `assign_photos_to_folder` and `assign_photos_to_folder_tree` — assign scanned photos using source paths.

The TypeScript API wrappers use camelCase arguments; Rust accepts the IPC contract at the command boundary. Rust errors are returned through Tauri rather than converted to success-shaped defaults.

## Appearance settings and source palettes

Appearance preferences are persisted as versioned JSON in Tauri's app-config directory through `get_app_settings` and `save_app_settings` in `src-tauri/src/settings.rs`. Version 2 stores typography, the active light/dark mode, and a compact source palette for each mode.

Each source palette contains `brand`, `white`, `neutral_light`, `neutral`, `black`, `success`, `error`, `danger`, and `warning`. Semantic design tokens (surfaces, text, borders, selection, accents, and status backgrounds/foregrounds) are derived centrally from these sources in `src/lib/styles/design-system.css`; they are not persisted as independent overrides. The appearance dialog uses the same CSS derivations for its selected light/dark palette preview and contrast feedback.

The contrast report provides WCAG AA ratios as advisory feedback only. It never rejects a palette or changes a user's chosen colors. Legacy version 1 semantic overrides are migrated best-effort: the closest corresponding source values (such as accent to brand and danger to danger) are retained, while derived role overrides are replaced by the new palette derivation.

## Filesystem and cache behavior

- External photo imports copy files into the selected folder source; they do not remove the originals.
- Internal photo moves resolve paths from SQLite, perform the filesystem operation, update metadata, and invalidate the affected thumbnail.
- Deleting a photo from MAPO removes its metadata and cached thumbnail. Deleting the original file requires a separate, confirmed action.
- Filesystem reconciliation removes database rows only for paths confirmed missing; permission and transient I/O errors do not erase metadata.
- Thumbnail generation runs off the async runtime, bounds images to 256 × 256 while preserving aspect ratio, and refreshes stale cache entries.
- Database and cache directories come from Tauri's app-data and app-cache paths, not hardcoded platform paths.

## Verification

Run the checks from the repository root:

```sh
pnpm build
cargo test --manifest-path src-tauri/Cargo.toml
pnpm db:check
```

The Rust tests cover database and path-boundary behavior, import deduplication, hierarchy validation, moves, thumbnails, and color layout. `pnpm db:check` inspects an existing library and is read-only.

## Supported image formats

JPEG, PNG, WebP, TIFF, and TIF are supported. HEIC/HEIF is not currently enabled; adding it requires a portable decoder strategy for supported desktop platforms.
