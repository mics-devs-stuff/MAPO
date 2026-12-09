# MAPO

MAPO is a desktop photo organizer built with [Tauri 2](https://tauri.app/), [Svelte](https://svelte.dev/), TypeScript, and Rust. It keeps its library metadata and thumbnail cache on the local machine and lets you browse photos by folder or in a color-based mosaic.

## Features

- Import and rescan photo folders, including nested folders.
- Browse photos in a folder tree or color mosaic.
- Search folders and photos by name.
- Move, rename, or remove photos and folders; disk-destructive actions ask for confirmation.
- View photos at full size and regenerate missing thumbnails.
- Drag photos between folders and import photos or folders by dropping them into the app.

## Requirements

- Node.js 18 or newer and npm.
- Rust 1.85 or newer (the minimum declared in `src-tauri/Cargo.toml`).
- Tauri platform prerequisites for your operating system:
  - macOS: Xcode Command Line Tools.
  - Windows: Microsoft C++ Build Tools and WebView2.
  - Linux: the Tauri WebKitGTK and build dependencies for your distribution. See the [Tauri prerequisites guide](https://tauri.app/start/prerequisites/).

## Get started

Install the JavaScript dependencies:

```sh
npm ci
```

Run the desktop app in development mode:

```sh
npm run tauri dev
```

This starts the Vite development server and the Rust/Tauri application. MAPO's library features require the desktop runtime; running only `npm run dev` in a browser does not provide Tauri commands.

## Build

Build the frontend:

```sh
npm run build
```

Build a distributable desktop app:

```sh
npm run tauri build
```

Desktop bundles are configured for macOS (`dmg`) and Linux (`appimage`, `deb`) in `src-tauri/tauri.conf.json`. Build output is generated under `dist/` and `src-tauri/target/`.

## Database and thumbnail diagnostics

Check the MAPO SQLite database, folder sources, photo paths and metadata, and thumbnail cache:

```sh
npm run db:check
```

The check is read-only. It exits with a non-zero status if it finds issues. To inspect a specific database or thumbnail cache:

```sh
npm run db:check -- --db /path/to/mappo.db --thumbnail-cache /path/to/thumbnails
```

You can also override the default paths with `MAPO_DB_PATH` and `MAPO_THUMBNAIL_CACHE`. Run `npm run db:check -- --help` for usage.

## Project structure

```text
src/
  lib/api/             Typed wrappers for Tauri commands
  lib/components/      Svelte UI components
  lib/stores/          Application, folder, library, and notification state
  lib/styles/          Design system, icons, and tooltips
  app.svelte           Application composition
src-tauri/
  src/                 Tauri commands, SQLite, scanning, and image processing
  tests/               Rust integration tests
  tauri.conf.json      Desktop window, build, and bundle configuration
```

The frontend calls Rust through typed functions in `src/lib/api/tauri.ts`. Tauri command handlers are registered in `src-tauri/src/lib.rs`; database access and image processing live in the Rust backend.

## Checks

```sh
npm run build
npx tsc --noEmit
cargo test --manifest-path src-tauri/Cargo.toml
```

The database diagnostic command is documented above. There is currently no separate JavaScript test script configured in `package.json`.
