# MAPO photo and folder bug-fix report

Date: 2026-10-15

## Outcome

The main folder view now renders the folder hierarchy as an accordion. Expanding a folder loads its photos from SQLite, renders cached thumbnails in a responsive grid, and allows a photo to be dragged to another folder header. The sidebar and main view use the same stores and backend operations.

Folders can also be dragged from Finder or a Linux file manager onto the MAPO window. The drop uses the same centralized import and scanning flow as the import button.

Drop routing distinguishes the payload and destination:

- External directory: imported as a folder source.
- External supported photo: copied into the filesystem source of the folder under the pointer (or the selected folder as fallback), then indexed in SQLite.
- Photo dragged inside MAPO: physically moved between the two folder sources and updated in SQLite.
- Unsupported file: ignored with a visible message.

## Bugs found and fixes

### Photos were stored but never displayed

- `get_photos_metadata` existed, but the frontend never populated the global `photos` store.
- `PhotoTile` used image width and height as screen coordinates, so tiles overlapped.
- Grid tiles were absolutely positioned.
- Thumbnail paths used raw `file://` URLs, which are not portable across Tauri webviews.

Fixes:

- Added centralized library refresh operations in `src/lib/stores/library.ts`.
- Added explicit mosaic coordinates and a separate responsive grid variant to `PhotoTile`.
- Switched thumbnail URLs to Tauri's `convertFileSrc`.
- Enabled the Tauri asset protocol only for `$APPCACHE/**`.
- Fixed the color layout panic and made its output deterministic.

### Folder updates and IDs were inconsistent

- The nested tree wrapped delete callbacks with a root-folder ID. Deleting a child could delete its root ancestor.
- IPC wrappers sent duplicate camelCase and snake_case keys.
- Folder-specific scanning was a no-op.
- Importing the same source repeatedly created duplicate folder records.
- SQLite foreign keys were declared but not enabled.

Fixes:

- Folder events now pass the clicked folder ID unchanged.
- IPC uses one camelCase contract, with Rust aliases at the boundary.
- Import, rescan, refresh, and move operations now live in one frontend library module.
- `ensure_folder_for_source` reuses an existing folder for an imported source.
- Enabled `foreign_keys`, WAL mode, and a five-second busy timeout.
- Added folder update CRUD and hierarchy-cycle validation.

### Browser-only development crashed on every command

Opening the Vite URL directly does not provide Tauri's native `invoke` bridge. Refresh and import therefore failed with `Cannot read properties of undefined (reading 'invoke')`.

Fix:

- Native calls now detect the Tauri runtime and return an actionable message.
- Native controls are disabled in browser-only mode.
- Desktop development must be started with `pnpm tauri dev`; `pnpm dev` runs only the frontend preview.

### Native and internal drag-and-drop were conflated

The window-level native drop listener previously treated an internally dragged photo path as a folder import.

Fix:

- Internal drags now carry a photo ID and are deduplicated if both DOM and native drop events fire.
- Native paths are inspected by Rust before routing.
- External photos are copied, not removed from their original location.
- The refresh action now rescans all linked filesystem sources before refreshing the stores.

### Rename and deletion actions were missing

Folder and photo cards now expose explicit actions:

- Rename a photo: renames the real file and updates its SQLite path/name.
- Remove a photo from MAPO: deletes metadata and the cached thumbnail only.
- Delete a photo from disk: deletes the real file, metadata, and cached thumbnail after confirmation.
- Rename a folder: the user chooses whether to rename only its MAPO label or also its filesystem directory; source and photo paths are updated transactionally.
- Remove a folder from MAPO: removes its folder/photo metadata while leaving filesystem contents untouched.
- Delete a folder from disk: recursively deletes linked directories and their SQLite photo records after a destructive confirmation.

Filesystem root and the user's home directory are protected from recursive deletion or rename.

Photo filenames are displayed below grid tiles and edited inline. Enter saves, Escape or blur cancels, double-click selects the basename without its extension, and triple-click selects the complete filename. Text selection suppresses photo drag-and-drop.

### Moves could collide with stale SQLite paths

A destination filename could be free on disk but still owned by an obsolete `photos.current_path` row, causing a UNIQUE constraint failure after the physical move.

Fix:

- Before updating the moved row, MAPO removes only a different metadata row that owns the newly created destination path.
- The obsolete row's thumbnail cache is removed.
- Thumbnail generation now resolves the current path from SQLite by photo ID instead of trusting a stale frontend path, and the tile retries once during a move.
- Folder headers and sidebar rows receive a green destination highlight while a photo is dragged over them.
- The complete accordion section, including an empty expanded folder, is a drop target.

### Files removed outside MAPO left stale photo rows

Photos deleted or moved directly in Finder/File Explorer remained registered in SQLite and later caused path-resolution or thumbnail errors.

Fix:

- Every centralized library refresh now reconciles SQLite with the filesystem first.
- Rows and cached thumbnails are removed only when filesystem metadata returns `NotFound`; permission and transient I/O errors do not delete metadata.
- A move attempted on an externally deleted photo immediately cleans its stale row and refreshes the UI.

### Folder assignment matched the wrong paths

The old SQL used `LIKE source || '%'`. A source such as `/photos/foo` also matched `/photos/foobar`.

Fix:

- Files and source directories are canonicalized with Rust `PathBuf`.
- Assignment compares a canonical directory prefix including the platform separator, using case-sensitive SQLite substring equality.

### Moving a photo corrupted application state

The old move command moved the file but did not update `photos.current_path` or `photos.folder_id`. It also trusted paths supplied by the frontend.

Fix:

- The frontend sends only `photoId` and `targetFolderId`.
- Rust resolves both paths from SQLite, performs a verified rename or copy/remove for cross-filesystem moves, updates the row, and invalidates the thumbnail.
- Filename collisions receive `name (n).ext` instead of overwriting an existing photo.

### Heavy photos and stale thumbnails

- The scanner previously omitted dimensions.
- Thumbnail cache entries never expired.
- The frontend attempted to use original-file URLs.

Fixes:

- The scanner reads dimensions from image headers and stores them without decoding pixels.
- Original images remain on disk; SQLite stores metadata only.
- Thumbnails are generated off the async runtime, bounded to 256×256 while preserving aspect ratio, cached as JPEG, and regenerated when the source is newer.
- Browser-side images use lazy loading.

## SQLite and thumbnail locations

Paths are resolved by Tauri rather than hardcoded:

- macOS SQLite: `~/Library/Application Support/com.user.mapo/mappo.db`
- Linux SQLite: `${XDG_DATA_HOME:-~/.local/share}/com.user.mapo/mappo.db`
- macOS thumbnails: `~/Library/Caches/com.user.mapo/thumbnails/<photo-id>.jpg`
- Linux thumbnails: `${XDG_CACHE_HOME:-~/.cache}/com.user.mapo/thumbnails/<photo-id>.jpg`

The exact base directory is selected by `app.path().app_data_dir()` and `app.path().app_cache_dir()`. The database is created on first successful application start.

MAPO does not depend on macOS Quick Look or a Linux desktop thumbnail cache. Those services do not have one portable API or cache format. It generates its own cache and exposes only that cache through Tauri's scoped asset protocol, so retrieval behaves consistently on macOS and Linux.

## CRUD coverage

- Photos: create through scanning, read all/by folder, update color/location/folder, and delete metadata.
- Folders: create, read, update name/parent/badge, and recursive delete.
- Folder sources: idempotent create, read, delete, rescan, and boundary-safe assignment.

Deleting a photo record is intentionally metadata-only. It does not silently delete the user's original file.

## Verification

- Ten passing Rust unit tests cover path-boundary assignment, idempotent imports, cascade cleanup, hierarchy-cycle detection, scanning/deduplication, verified moves, filename collisions, thumbnail dimensions, and color layout.
- An ignored integration test in `src-tauri/tests/external_photo_dataset.rs` scans and thumbnails a downloaded dataset when `MAPO_TEST_DATASET` is set.
- A three-image Picsum dataset (landscape, portrait, and larger progressive JPEG with EXIF) was downloaded to a temporary directory; the scanner/SQLite/thumbnail integration test passed.
- The frontend production build passed without warnings, verifying Svelte and TypeScript integration.

## Current format limitation

JPEG, PNG, WebP, TIFF, and TIF are supported. HEIC/HEIF is not enabled because the Rust `image` decoder used here does not provide a simple portable HEIC path. Adding it requires a separately packaged native decoder on both macOS and Linux.
