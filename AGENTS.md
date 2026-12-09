# MAPPO Agents Guide

MAPPO is a Tauri + SvelteKit + Rust photo management application with a dual-layer architecture: a TypeScript/Svelte frontend and a Rust backend.

## Quick Start

### Development Commands
- `npm run dev` — Start Vite dev server (SvelteKit) on localhost:1420 with HMR
- `npm run tauri dev` — Build and run the Tauri desktop app with hot reload
- `npm run build` — Production build (frontend + Tauri)
- `cargo check` (in `src-tauri/`) — Check Rust compilation
- `cargo test` (in `src-tauri/`) — Run Rust tests

### Project Structure
```
MAPPO/
├── src/                    # SvelteKit frontend (TypeScript + Svelte)
│   ├── lib/
│   │   ├── api/tauri.ts    # Tauri IPC commands (exported functions)
│   │   ├── components/     # Svelte UI components
│   │   ├── stores/         # SvelteKit stores (app, folders, folderView)
│   │   └── types/index.ts  # TypeScript interfaces
│   ├── routes/+layout.ts   # Global layout (SSR disabled)
│   ├── App.svelte          # Root component
│   └── main.ts             # Entry point
├── src-tauri/              # Rust backend (Tauri 2.x)
│   ├── src/
│   │   ├── main.rs         # Tauri app setup
│   │   ├── lib.rs          # Library exports
│   │   ├── commands/       # Tauri command handlers
│   │   ├── db.rs           # SQLite database layer
│   │   ├── scanner.rs      # Directory scanning
│   │   ├── thumbnail.rs    # Thumbnail generation
│   │   ├── color.rs        # Color extraction
│   │   ├── layout.rs       # Layout computation
│   │   └── filesystem.rs   # File operations
│   └── Cargo.toml
├── vite.config.js          # Vite configuration
├── tsconfig.json           # TypeScript config (strict mode enabled)
└── AGENTS.md               # This file
```

## Architecture & Data Flow

### Frontend Layer (TypeScript/Svelte)
- **Entry point**: `src/main.ts` mounts `App.svelte`
- **IPC layer**: `src/lib/api/tauri.ts` wraps Tauri `invoke()` commands with typed signatures
- **State management**: Svelte stores in `src/lib/stores/` (reactive, no Redux)
- **Components**: UI rendered in `src/lib/components/` with `.svelte` files

### Backend Layer (Rust/Tauri)
- **Entry point**: `src-tauri/src/main.rs` initializes Tauri app and sets up command handlers
- **Commands**: Each command in `src-tauri/src/commands/` maps to a frontend `invoke()` call
- **Database**: SQLite connection pooled via `Mutex<Connection>` in `DbState`
- **Heavy lifting**: Async tasks use Tokio; CPU-intensive tasks use Rayon (`par_iter()`)

### IPC Pattern
Frontend calls → `tauri.ts` (typed wrapper) → Tauri `invoke()` → Rust command handler → DB/filesystem → response

## Key Conventions

### TypeScript/SvelteKit
- **Strict mode**: All TypeScript files compile with `strict: true`
- **No SSR**: SvelteKit has `ssr = false` (desktop app, not web)
- **Async everywhere**: Tauri commands are async; use `await` consistently
- **Type exports**: All data types live in `src/lib/types/index.ts` and are shared with Rust via serde
- **Naming**: PascalCase for types/interfaces, camelCase for functions/variables
- **Store usage**: Svelte stores are reactive; avoid manual state mutations

### Rust/Tauri
- **Error handling**: Uses `Result<T, E>` throughout; prefer `?` operator over unwrap/expect in production code
- **Async runtime**: Tokio for all async operations; never block the main thread
- **Database**: Wrapped in `Mutex<Connection>` for thread-safe access
- **Concurrency**: Use `rayon::par_iter()` for CPU-intensive operations (e.g., color extraction)
- **Memory**: Minimize allocations; use `&str` over `&String`, `&[T]` over `&Vec<T>`
- **Naming**: snake_case for functions/variables, SCREAMING_SNAKE_CASE for constants
- **Guidelines**: Follow [RUST SKILL.md](.skills/RUST%20SKILL.md) for best practices (265 rules across 26 categories)

### Frontend-Backend Contract
All TypeScript types in `src/lib/types/index.ts` must be serializable via `serde` for Rust Tauri commands:
- Simple types: `number`, `string`, `boolean` → Rust primitives
- Objects: `interface` → Rust `struct` with `#[derive(serde::Serialize, Deserialize)]`
- Optional fields: `field?: T` → `Option<T>` in Rust
- Arrays: `T[]` → `Vec<T>` in Rust

## Common Tasks

### Adding a New Tauri Command
1. Define return type in `src/lib/types/index.ts`
2. Implement handler in `src-tauri/src/commands/mod.rs` or a new submodule
3. Register in `src-tauri/src/lib.rs` via `.invoke_handler(tauri::generate_handler![ ... ])`
4. Export wrapper function in `src/lib/api/tauri.ts` using `invoke('command_name', { args })`
5. Call from frontend component: `await commandName(args)`

### Database Operations
- Connection access: `let conn = state.0.lock().map_err(|e| e.to_string())?;`
- Async queries: Use `tokio::task::spawn_blocking()` for DB I/O to avoid blocking async runtime
- Error handling: Return `Err(String)` from commands; convert `rusqlite::Error` via `.map_err(|e| e.to_string())`

### Image Processing
- **Thumbnail generation**: `src-tauri/src/thumbnail.rs` uses `image` crate
- **Color extraction**: `src-tauri/src/color.rs` extracts dominant color in LAB color space
- **Parallelization**: `extract_colors_for_all()` uses `rayon::par_iter()` for batch processing

### Async Patterns
- **Short operations**: Direct `await` in command handler
- **Long operations**: Use `tokio::task::spawn_blocking()` to offload to thread pool
- **Cancellation**: Not yet implemented; consider `tokio_util::sync::CancellationToken` for future work

## Development Environment

### Prerequisites
- Node.js 18+
- Rust 1.70+ (installed via rustup)
- Tauri CLI: `npm install -g @tauri-apps/cli@2`
- macOS/Linux/Windows with dev tools (XCode on macOS, build-essential on Linux)

### First-Time Setup
```bash
npm install
npm run tauri
# This downloads Tauri deps and compiles Rust backend
```

### Hot Reload (Development)
- Frontend: Vite HMR watches `src/` and reloads browser (port 1421)
- Backend: `npm run tauri dev` watches `src-tauri/src/` and rebuilds on change
- Note: Vite config ignores `src-tauri/` to avoid unnecessary rebuilds

### Build for Distribution
```bash
npm run build
npm run tauri build
```
Output in `src-tauri/target/release/` or platform-specific app bundle.

## Testing

### TypeScript/Frontend
- Currently no test setup; Jest/Vitest can be added if needed
- Manual testing via `npm run tauri dev`

### Rust/Backend
- Run `cargo test` in `src-tauri/` directory
- Tests use standard Rust `#[test]` attribute
- Mock database with in-memory SQLite: `:memory:` connection string

## Performance Considerations

### Frontend
- **Large photo grids**: Use virtualization (windowing) in `FolderTreeView` to render only visible items
- **Color layout**: Compute server-side (Rust) via `computeColorLayout()`; frontend just displays

### Backend
- **Photo scanning**: Sequential walk using `walkdir` with error recovery; skips duplicates
- **Color extraction**: Parallelized via Rayon; batched updates to database
- **Thumbnail caching**: Cached in `app_cache_dir()/thumbnails/`; filename: `photo_{id}.webp`

## Common Pitfalls

1. **Blocking the async runtime**: Don't call blocking I/O directly in async handlers; use `tokio::task::spawn_blocking()`
2. **Mutex deadlock**: Lock order: `DbState` → other mutexes; never await while holding a lock
3. **Type mismatches**: Svelte types and Rust types must match exactly for serde; verify `invoke()` args
4. **Missing command registration**: New commands must be added to `.invoke_handler(tauri::generate_handler![...])`
5. **Path issues on different OSes**: Use `PathBuf` and `Path::join()`; don't hardcode `/` or `\`

## Related Documentation

- [README.md](README.md) — Project overview and IDE setup
- [.skills/RUST SKILL.md](.skills/RUST%20SKILL.md) — 265 Rust best practices rules
- [Tauri Docs](https://tauri.app/v2/) — Official Tauri 2.x documentation
- [SvelteKit Docs](https://kit.svelte.dev/) — SvelteKit framework guide
- [Rust Book](https://doc.rust-lang.org/book/) — Rust language reference

## Notes for AI Agents

- Always check build status with `cargo check` after Rust changes before suggesting code
- Prefer `Result<T, E>` with `?` operator over panics in production code
- Use `impl Into<T>` for flexible function signatures in Rust
- Svelte reactivity is automatic; avoid manual state mutation
- TypeScript strict mode catches many errors early; keep it enabled
- When optimizing, profile first (use `cargo flamegraph` or browser DevTools)
