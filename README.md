# MAPO

MAPO (Multiple Aspect Photo Organizer) is a desktop photo organizer built with [Tauri 2](https://tauri.app/), [Svelte](https://svelte.dev/), TypeScript, and Rust. It keeps photo metadata and generated thumbnails on your computer, while original photos remain in their source locations unless you explicitly move or delete them.

## Features

- Import and rescan photo folders, including nested directories.
- Browse photos in a folder hierarchy or a color-based mosaic.
- Search folders and photos by name.
- Organize photos into folders and manage linked filesystem sources.
- Rename, move, or remove photos and folders, with confirmation for destructive disk operations.
- Select photos with Cmd/Ctrl-click, extend a range with Cmd/Ctrl+Shift-click, select the active folder with Cmd/Ctrl+A, and clear selection with Esc.
- View and zoom photos with the mouse wheel, pan while zoomed, and rate them from 1 to 5 stars using the viewer controls or number keys; ratings also appear on thumbnails.
- Use Cmd/Ctrl+Z to undo and Cmd/Ctrl+Y (or Cmd/Ctrl+Shift+Z) to redo photo moves, renames, and removals.
- Disk-deleted photos are kept in MAPO's app-managed trash so a deletion can be undone.
- View photos at full size and regenerate missing thumbnails.
- Drag photos between folders or drop photos and folders from your file manager into MAPO.
- Customize the light and dark source palettes, font size, and typeface in Appearance settings (Cmd+, on macOS, Ctrl+, elsewhere).

Appearance preferences are saved as versioned JSON in MAPO's application config directory. Each mode's source palette contains brand, white, neutral-light, neutral, black, success, error, danger, and warning colors. Semantic interface roles (surfaces, text, borders, selection, accents, and status containers) are derived from those source colors; they are not individually editable. The settings panel reports derived text-contrast ratios against WCAG AA as optional feedback. Low-contrast colors are allowed and remain the user's choice.

Photo action history is stored in the application database. Disk-deleted photos are moved to the application data directory's `trash/` folder instead of being permanently removed, allowing undo; the recoverable copy remains there until the deletion is undone or the user removes it from the trash folder.

## Requirements

- Node.js 22 or newer with pnpm 11.
- Rust 1.85 or newer.
- Platform prerequisites from the [Tauri guide](https://tauri.app/start/prerequisites/):
  - macOS: Xcode Command Line Tools.
  - Windows: Microsoft C++ Build Tools and WebView2.
  - Linux: WebKitGTK and the build dependencies for your distribution.

## Get started

Install the JavaScript dependencies from the repository root:

```sh
pnpm install --frozen-lockfile
```

Run the desktop application in development mode:

```sh
pnpm tauri dev
```

`pnpm dev` starts only the frontend. MAPO's library features require the Tauri desktop runtime.

## Build

Build the frontend:

```sh
pnpm build
```

Build a distributable desktop app:

```sh
pnpm tauri build
```

The configured bundles are macOS `dmg` and Linux `appimage`/`deb`. Build output is written under `dist/` and `src-tauri/target/`.

## Database diagnostics

Inspect the MAPO SQLite database, linked folders, photo paths and metadata, and thumbnail cache:

```sh
pnpm db:check
```

This check is read-only and exits with a non-zero status if it finds issues. Use `pnpm db:check -- --help` to see options; a database or thumbnail cache path can be supplied explicitly or through `MAPO_DB_PATH` and `MAPO_THUMBNAIL_CACHE`.

## Project layout

```text
src/
  lib/api/             Typed wrappers for Tauri commands
  lib/components/      Svelte UI components
  lib/stores/          Application, folder, library, and notification state
  lib/styles/          Design system, icons, and tooltips
src-tauri/
  src/                 Tauri commands, SQLite, scanning, and image processing
  tests/               Rust integration tests
  tauri.conf.json      Desktop window, build, and bundle configuration
docs/                  Implementation reference and development history
```

The frontend calls Rust through `src/lib/api/tauri.ts`; command handlers are registered in `src-tauri/src/lib.rs`. Database and filesystem behavior is described in the [implementation reference](./docs/IMPLEMENTATION_SUMMARY.md).

## Checks

```sh
pnpm build
cargo test --manifest-path src-tauri/Cargo.toml
pnpm db:check
```

There is currently no separate JavaScript test script configured in `package.json`.
