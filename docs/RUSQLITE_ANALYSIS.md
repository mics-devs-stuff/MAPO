# Rusqlite Usage Analysis & Issues in MAPPO

## How Rusqlite Works

**rusqlite** is a safe, typed Rust wrapper around SQLite. Key concepts:

### Core Components
1. **`Connection`** — Single database connection (wrapped in `Mutex` for thread safety in Tauri)
2. **`Statement`** — Pre-compiled SQL query (via `conn.prepare()`)
3. **`params!` macro** — Parameterized queries (prevents SQL injection)
4. **`query_map()`** — Lazy iterator over result rows
5. **`Result<T>`** — Error handling (rusqlite::Error wraps SQLite errors)

### Basic Pattern
```rust
// Execute single statement
conn.execute("INSERT INTO table (...) VALUES (?, ?)", params![val1, val2])?;

// Query with results
let mut stmt = conn.prepare("SELECT * FROM table WHERE id = ?")?;
let rows = stmt.query_map(params![id], |row| {
    Ok(MyStruct {
        field: row.get(0)?,
        // ...
    })
})?;
for result in rows {
    let item = result?;
}

// Single row
let value: i64 = conn.query_row(
    "SELECT COUNT(*) FROM table",
    [],
    |row| row.get(0),
)?;
```

---

## MAPPO's Rusqlite Usage

### Database Layer (`src-tauri/src/db.rs`)

| Function | Pattern | Purpose |
|----------|---------|---------|
| `init()` | `execute_batch()` | Create tables on startup |
| `insert_photo()` | `execute()` with `last_insert_rowid()` | Insert photo metadata |
| `photo_exists()` | `query_row()` with `COUNT(*)` | Check deduplication |
| `fetch_all_photos()` | `query_map()` with row mapper | Lazy load all photos |
| `insert_folder()` | `execute()` with params | Create organizational folder |
| `fetch_all_folders()` | `query_map()` with row closure | Lazy load folders |
| `delete_folder()` | `execute()` × 2 with recursive CTE | Cascade delete with CTEs |
| `update_photo_color()` | `execute()` for UPDATE | Store computed color data |

### Thread Safety Pattern
```rust
pub struct DbState(pub Mutex<Connection>);

// In commands:
let conn = state.0.lock().map_err(|e| e.to_string())?;
crate::db::fetch_all_photos(&conn).map_err(|e| e.to_string())?
```

⚠️ **Pattern Issue**: Commands lock the connection synchronously. For long-running operations, should use `tokio::task::spawn_blocking()`:
```rust
let photos = tokio::task::spawn_blocking(move || {
    let conn = state.0.lock().map_err(|e| e.to_string())?;
    crate::db::fetch_all_photos(&conn)
})
.await
.map_err(|e| e.to_string())??;
```

---

## 🚨 CRITICAL INCONSISTENCY: Broken INSERT INTO folders

**File:** `src-tauri/src/db.rs:150-154`

```rust
pub fn insert_folder(
    conn: &Connection,
    name: &str,
    parent_folder_id: Option<i64>,
) -> Result<i64> {
    conn.execute(
        "INSERT INTO folders (name, parent_folder_id) VALUES (?, ?, ?, ?)",
        //                                                     ^ 4 placeholders
        params![name, parent_folder_id],
        //      ^ 2 params — MISMATCH!
    )?;
    Ok(conn.last_insert_rowid())
}
```

**Expected SQL:**
```sql
INSERT INTO folders (name, parent_folder_id) VALUES (?, ?)
```

**Impact:** This query will fail at runtime when `create_folder` is called from the frontend. Folders cannot be created.

---

## 🚨 MAJOR DESIGN ISSUE: Folders Don't Store Paths

### Current State
- **Folders table** stores only: `id`, `name`, `color_hex`, `icon`, `parent_folder_id`
- **Photos table** stores: `current_path`, but `folder_id` is just an organizational tag

### The Problem
1. **No source tracking:** When you scan directories or create a folder, there's no record of which filesystem path(s) it represents
2. **Folders are orphaned labels:** A folder with ID 5 named "Vacation" has no association with any actual directory
3. **Photos can be assigned but not rediscovered:** If you move a photo file, the app has no way to know it should still be in that folder
4. **Missing link:** `scanRoots()` adds photos but can't associate them with logical folders

### The Intent (Inferred)
- **Folders** = organizational categories (like album/collection)
- **Photos** = individual image files with filesystem paths

### Required Schema Change
Add a **folder-to-sources mapping** to track which filesystem paths belong to which folder:

```sql
CREATE TABLE IF NOT EXISTS folder_sources (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    folder_id INTEGER NOT NULL REFERENCES folders(id) ON DELETE CASCADE,
    source_path TEXT NOT NULL,
    created_at TEXT DEFAULT CURRENT_TIMESTAMP,
    UNIQUE(folder_id, source_path)
);

-- Alternatively, store directly on folders (simpler but one path per folder):
ALTER TABLE folders ADD COLUMN source_path TEXT;
```

Then update scan logic to:
1. Assign scanned photos to the folder that owns their source directory
2. Track which folders have which source paths
3. Support re-scanning a folder's source paths

---

## 🚨 COMPONENT ARCHITECTURE ISSUE: Sidebar Folder Tree

### Current (`Sidebar.svelte:93-110`)
```svelte
<div class="folder-tree-section">
    <div class="section-title">Cartelle ({$folders.length})</div>
    <div class="folder-tree">
        {#each $folderTree.get(null) ?? [] as folder (folder.id)}
            <FolderNode
                {folder}
                depth={0}
                children={$folderTree}
                onDelete={handleDeleteFolder}
            />
        {/each}
        {#if $folders.length === 0}
            <p class="empty-hint">Nessuna cartella. Importa o creane una.</p>
        {/if}
    </div>
</div>
```

### Issue
- **Mixing concerns:** Layout CSS in Sidebar styles the tree container, but tree logic lives in inline markup
- **Hard to reuse:** FolderTreeView doesn't exist as a component; tree rendering is embedded in Sidebar
- **Hard to test:** Can't test tree logic independently from Sidebar

### Solution
Extract into `FolderTreeView.svelte`:

```svelte
<!-- FolderTreeView.svelte -->
<script lang="ts">
    import type { Folder } from '../types';
    import FolderNode from './FolderNode.svelte';

    export let folders: Folder[];
    export let folderTree: Map<number | null, Folder[]>;
    export let onDelete: (id: number) => void;
</script>

<div class="folder-tree-section">
    <div class="section-title">Cartelle ({folders.length})</div>
    <div class="folder-tree">
        {#each folderTree.get(null) ?? [] as folder (folder.id)}
            <FolderNode
                {folder}
                depth={0}
                children={folderTree}
                onDelete={onDelete}
            />
        {/each}
        {#if folders.length === 0}
            <p class="empty-hint">Nessuna cartella. Importa o creane una.</p>
        {/if}
    </div>
</div>

<style>
    .folder-tree-section {
        flex: 1;
        overflow-y: auto;
        padding: 0 12px 16px;
    }
    /* ... move styles from Sidebar ... */
</style>
```

Then in `Sidebar.svelte`:
```svelte
<FolderTreeView
    {$folders}
    folderTree={$folderTree}
    onDelete={handleDeleteFolder}
/>
```

---

## Summary of Issues

| Issue | Severity | File | Fix |
|-------|----------|------|-----|
| INSERT statement has 4 `?` but 2 params | 🔴 CRITICAL | `db.rs:151` | Change SQL to `(?, ?)` |
| Folders don't store paths | 🔴 CRITICAL | Schema | Add `folder_sources` table or `source_path` column |
| Folder creation will panic at runtime | 🔴 CRITICAL | `photos.rs:79` | Fix SQL or catch error handling |
| Tree rendering mixed in Sidebar | 🟡 MEDIUM | `Sidebar.svelte` | Extract `FolderTreeView.svelte` component |

