# Tauri + SvelteKit + TypeScript

This template should help get you started developing with Tauri, SvelteKit and TypeScript in Vite.

## Recommended IDE Setup

[VS Code](https://code.visualstudio.com/) + [Svelte](https://marketplace.visualstudio.com/items?itemName=svelte.svelte-vscode) + [Tauri](https://marketplace.visualstudio.com/items?itemName=tauri-apps.tauri-vscode) + [rust-analyzer](https://marketplace.visualstudio.com/items?itemName=rust-lang.rust-analyzer).

## Database and thumbnail diagnostics

Run `npm run db:check` to check SQLite integrity, foreign keys, photo and folder-source paths, and missing, stale, corrupt, or orphaned thumbnails. The command is read-only and exits with a non-zero status if it finds issues.

To check a specific database or thumbnail cache, pass paths after `--`:

```sh
npm run db:check -- --db /path/to/mappo.db --thumbnail-cache /path/to/thumbnails
```
