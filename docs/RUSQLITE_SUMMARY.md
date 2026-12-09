# Summary: Rusqlite Analysis & Folder Architecture Issues

## Quick Reference

| Issue | Status | Severity | Details |
|-------|--------|----------|---------|
| **SQL INSERT has 4 `?` but 2 params** | ✅ FIXED | 🔴 CRITICAL | `db.rs:151` — Would crash at runtime |
| **Folders don't store filesystem paths** | 📋 DESIGNED | 🔴 CRITICAL | Schema missing `folder_sources` junction table |
| **Folder-photo linkage is broken** | 📋 DESIGNED | 🔴 CRITICAL | Can't assign scanned photos to folders by location |
| **Sidebar tree rendering is inline** | 📋 DESIGNED | 🟡 MEDIUM | Should extract to `FolderTreeView.svelte` component |

---

## What is Rusqlite?

**Rusqlite** = type-safe, compile-checked Rust wrapper around SQLite.

### Key Pattern (Used Throughout MAPPO)
```rust
// 1. Lock the connection (thread-safe via Mutex)
let conn = state.0.lock().map_err(|e| e.to_string())?;

// 2. Use parameterized queries (prevent SQL injection)
conn.execute(
    "INSERT INTO photos (path, file_name) VALUES (?, ?)",
    params![path, name],  // Type-checked, safe
)?;

// 3. Lazy load results with query_map
let mut stmt = conn.prepare("SELECT * FROM photos")?;
let photos = stmt.query_map([], |row| {
    Ok(PhotoMeta {
        id: row.get(0)?,
        path: row.get(1)?,
    })
})?;

// 4. Propagate errors with Result<T, E>
for result in photos {
    let photo = result?;  // Early return on error
}
```

### MAPPO's Rusqlite Usage Summary
- **Tables:** `folders` (organizational), `photos` (file metadata), `photos_index` (on folder_id)
- **Pattern:** Lock → Prepare → Execute/QueryMap → Return Result → Frontend consumes JSON
- **Thread Safety:** `Mutex<Connection>` wraps single connection, locked per request
- **Error Handling:** `rusqlite::Error` → `String` for IPC communication

---

## The Three Critical Issues

### 1️⃣ SQL Bug (NOW FIXED ✅)

**Before:**
```rust
"INSERT INTO folders (name, parent_folder_id) VALUES (?, ?, ?, ?)"
params![name, parent_folder_id]  // 2 values for 4 placeholders!
```

**After:**
```rust
"INSERT INTO folders (name, parent_folder_id) VALUES (?, ?)"
params![name, parent_folder_id]  // Match!
```

**Root cause:** Copy-paste error, didn't match SQL schema columns to VALUES count.

---

### 2️⃣ Architecture Issue: Folders Don't Store Paths

**Current Schema:**
```
folders table:
  id, name, color_hex, icon, parent_folder_id
  ↓
  Missing: which filesystem path(s) this folder represents
```

**Problem Flow:**
1. User clicks "Import folders" → picks `/Users/photos/2024`
2. `scanRoots()` finds 100 JPGs, inserts into `photos` table
3. User creates new folder "Vacation"
4. ❌ Photos can't be assigned to "Vacation" because the folder doesn't know it should track `/Users/photos/2024`
5. Result: "Vacation" folder is just an empty organizational tag

**Solution:** Add `folder_sources` junction table

```sql
folder_sources(id, folder_id, source_path)
```

Then:
- When user creates a folder, they pick which source directories it watches
- When scanning, photos get assigned to folders by matching their `current_path` against folder sources
- Folder knows its responsibilities: "I organize photos from `/Users/photos/2024` and `/Volumes/backup/archive`"

**See:** `FOLDER_ARCHITECTURE_PLAN.md` for full implementation.

---

### 3️⃣ Component Issue: Sidebar Has Inline Tree Logic

**Current (`Sidebar.svelte:93-110`):**
```svelte
<!-- Markup, styles, and logic all mixed in Sidebar -->
<div class="folder-tree-section">
    <div class="section-title">...</div>
    <div class="folder-tree">
        {#each $folderTree.get(null) ?? [] as folder}
            <FolderNode ... />
        {/each}
    </div>
</div>
```

**Problems:**
- ❌ Tree styles defined in Sidebar's `<style>` block, not reusable
- ❌ No way to test tree independently
- ❌ Hard to move tree elsewhere (e.g., to a modal, or split view)

**Solution:** Extract `FolderTreeView.svelte`

```svelte
<!-- FolderTreeView.svelte -->
<script lang="ts">
    export let folders: Folder[];
    export let folderTree: Map<number | null, Folder[]>;
    export let onDelete: (id: number) => void;
</script>

<div class="folder-tree-section">
    <!-- Tree rendering logic here -->
</div>

<style>
    /* Tree-specific styles here */
</style>
```

```svelte
<!-- Sidebar.svelte uses it -->
<FolderTreeView {$folders} {$folderTree} {handleDeleteFolder} />
```

---

## Rusqlite Usage in MAPPO: Database Layer Functions

| Function | Rusqlite Pattern | Use Case |
|----------|-----------------|----------|
| `init()` | `execute_batch()` | Create tables on first run |
| `insert_photo()` | `execute()` + `last_insert_rowid()` | Add photo from scan |
| `photo_exists()` | `query_row()` with `COUNT(*)` | Deduplication check |
| `fetch_all_photos()` | `query_map()` with row mapper | Load all photos (lazy) |
| `insert_folder()` | `execute()` with `params!` | Create folder |
| `fetch_all_folders()` | `query_map()` with closure | Load all folders (lazy) |
| `delete_folder()` | `execute()` × 2 with recursive CTE | Cascade delete to subfolders |
| `update_photo_color()` | `execute()` for UPDATE | Store computed LAB color |

---

## Files Created for Reference

1. **RUSQLITE_ANALYSIS.md** — Deep dive into rusqlite concepts, MAPPO's usage, and all three issues
2. **FOLDER_ARCHITECTURE_PLAN.md** — Step-by-step migration to add `folder_sources` table and fix linkage
3. **This summary** — Quick reference for all findings

---

## Next Steps (Optional)

### If implementing folder-source tracking:
1. Add `folder_sources` table (migration in `db.rs:init()`)
2. Write 3–4 new db functions: `add_folder_source()`, `get_folder_sources()`, `assign_photos_to_folder()`
3. Create new command: `scan_folder(folder_id)` instead of generic `scanRoots()`
4. Update frontend to pass folder context
5. Extract `FolderTreeView.svelte` for cleaner architecture

### If just fixing components:
1. Extract `FolderTreeView.svelte` (takes 10 min)
2. Update `Sidebar.svelte` to use it
3. All existing logic works unchanged

---

## Quick Test: Is Folder Creation Actually Broken?

Try this in the app:
1. Click "+ Nuova cartella"
2. Type a name, press OK

**If you see an error in the console:**
```
Error: Parameter Count Mismatch: expected 4, got 2
```

→ You hit the SQL bug we fixed. ✅ Now resolved.

**If it works:**
→ Good! But folder still has no source path association. Try assigning a photo to it—the UI/DB don't have a proper link.

