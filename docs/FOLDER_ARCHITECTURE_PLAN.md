
# MAPPO Rusqlite Fixes & Folder Architecture Migration

## ✅ Fix Applied

### Critical SQL Bug (FIXED)
**File:** `src-tauri/src/db.rs:150`

```rust
// BEFORE ❌
"INSERT INTO folders (name, parent_folder_id) VALUES (?, ?, ?, ?)",
params![name, parent_folder_id],  // 2 params but 4 placeholders

// AFTER ✅
"INSERT INTO folders (name, parent_folder_id) VALUES (?, ?)",
params![name, parent_folder_id],  // Matches SQL signature
```

**Status:** ✅ Build verified, compiles cleanly

---

## Recommended: Folder-to-Source Mapping Architecture

### Problem Statement
Currently:
- Folders are purely organizational (just `name`, `icon`, `color_hex`)
- Photos have `current_path` but folders have no association with filesystem paths
- Scanning directories (`scanRoots`) adds photos but can't assign them to folders
- No way to know which folder a photo should belong to after scanning

### Solution: Track Source Directories

Add a junction table to map folders to their source directories:

```sql
CREATE TABLE IF NOT EXISTS folder_sources (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    folder_id INTEGER NOT NULL REFERENCES folders(id) ON DELETE CASCADE,
    source_path TEXT NOT NULL,
    created_at TEXT DEFAULT CURRENT_TIMESTAMP,
    UNIQUE(folder_id, source_path)
);
```

**What this enables:**
- ✅ Assign scanned photos to folders based on source path
- ✅ Know which folders have which source directories
- ✅ Re-scan a folder's sources on demand
- ✅ Move photos between source paths and update folder assignments
- ✅ Delete a folder without orphaning photos (ON DELETE CASCADE)

---

## Implementation Steps

### Step 1: Add Migration to Database Initialization

**File:** `src-tauri/src/db.rs` (in `init()`)

```rust
pub fn init(app: &AppHandle) -> Result<DbState> {
    // ... existing code ...
    
    conn.execute_batch(
        r#"
        -- Existing tables...
        CREATE TABLE IF NOT EXISTS folders ( ... );
        CREATE TABLE IF NOT EXISTS photos ( ... );

        -- NEW: Track which source paths belong to which folders
        CREATE TABLE IF NOT EXISTS folder_sources (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            folder_id INTEGER NOT NULL REFERENCES folders(id) ON DELETE CASCADE,
            source_path TEXT NOT NULL,
            created_at TEXT DEFAULT CURRENT_TIMESTAMP,
            UNIQUE(folder_id, source_path)
        );
        
        CREATE INDEX IF NOT EXISTS idx_folder_sources_folder 
            ON folder_sources(folder_id);
        "#,
    )?;

    Ok(DbState(Mutex::new(conn)))
}
```

### Step 2: Add Rust Functions to Link Sources

**File:** `src-tauri/src/db.rs`

```rust
/// Link a source directory to a folder
pub fn add_folder_source(
    conn: &Connection,
    folder_id: i64,
    source_path: &str,
) -> Result<i64> {
    conn.execute(
        "INSERT OR IGNORE INTO folder_sources (folder_id, source_path) VALUES (?, ?)",
        params![folder_id, source_path],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Get all source paths for a folder
pub fn get_folder_sources(conn: &Connection, folder_id: i64) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT source_path FROM folder_sources WHERE folder_id = ? ORDER BY created_at"
    )?;
    let paths = stmt.query_map(params![folder_id], |row| {
        row.get(0)
    })?;
    paths.collect()
}

/// Remove a source path from a folder
pub fn remove_folder_source(
    conn: &Connection,
    folder_id: i64,
    source_path: &str,
) -> Result<usize> {
    conn.execute(
        "DELETE FROM folder_sources WHERE folder_id = ? AND source_path = ?",
        params![folder_id, source_path],
    )
}

/// Assign photos from a source path to a folder (after scanning)
pub fn assign_photos_to_folder(
    conn: &Connection,
    folder_id: i64,
    source_path: &str,
) -> Result<usize> {
    // Photos whose current_path starts with source_path get assigned to folder_id
    conn.execute(
        "UPDATE photos SET folder_id = ? WHERE current_path LIKE ? || '%'",
        params![folder_id, source_path],
    )
}
```

### Step 3: Update Tauri Commands

**File:** `src-tauri/src/commands/photos.rs`

```rust
#[tauri::command]
pub async fn create_folder_with_sources(
    state: State<'_, DbState>,
    name: String,
    parent_folder_id: Option<i64>,
    source_paths: Vec<String>,  // NEW: Include source paths
) -> Result<i64, String> {
    let conn = state.0.lock().map_err(|e| e.to_string())?;
    
    // Create folder
    let folder_id = crate::db::insert_folder(&conn, &name, parent_folder_id)
        .map_err(|e| e.to_string())?;
    
    // Link source paths
    for path in source_paths {
        crate::db::add_folder_source(&conn, folder_id, &path)
            .map_err(|e| format!("failed to add source {path}: {e}"))?;
    }
    
    Ok(folder_id)
}

#[tauri::command]
pub async fn scan_folder(
    state: State<'_, DbState>,
    folder_id: i64,
) -> Result<ScanResult, String> {
    let conn = state.0.lock().map_err(|e| e.to_string())?;
    
    // Get source paths for this folder
    let sources = crate::db::get_folder_sources(&conn, folder_id)
        .map_err(|e| e.to_string())?;
    
    // Scan each source
    let mut total_result = ScanResult {
        total_files: 0,
        new_photos: 0,
        skipped_duplicates: 0,
        errors: vec![],
    };
    
    for source_path in sources {
        match crate::scanner::scan_roots(vec![source_path.clone()], &conn, |_, _, _| {}) {
            Ok(result) => {
                total_result.total_files += result.total_files;
                total_result.new_photos += result.new_photos;
                total_result.skipped_duplicates += result.skipped_duplicates;
                total_result.errors.extend(result.errors);
                
                // Assign new photos to this folder
                crate::db::assign_photos_to_folder(&conn, folder_id, &source_path)
                    .map_err(|e| format!("failed to assign photos: {e}"))?;
            }
            Err(e) => {
                total_result.errors.push(format!("scan failed for {source_path}: {e}"));
            }
        }
    }
    
    Ok(total_result)
}
```

### Step 4: Update Frontend Types

**File:** `src/lib/types/index.ts`

```typescript
export interface Folder {
    id: number;
    name: string;
    color_hex: string;
    icon: string;
    parent_folder_id: number | null;
    source_paths?: string[];  // NEW: Include source paths
}

export interface FolderSource {
    id: number;
    folder_id: number;
    source_path: string;
    created_at: string;
}
```

### Step 5: Update IPC Wrapper

**File:** `src/lib/api/tauri.ts`

```typescript
export async function createFolderWithSources(
    name: string,
    parentFolderId: number | null,
    sourcePaths: string[],
): Promise<number> {
    return invoke('create_folder_with_sources', {
        name,
        parent_folder_id: parentFolderId,
        source_paths: sourcePaths,
    });
}

export async function scanFolder(folderId: number): Promise<ScanResult> {
    return invoke('scan_folder', { folder_id: folderId });
}

export async function getFolderSources(folderId: number): Promise<string[]> {
    return invoke('get_folder_sources', { folder_id: folderId });
}
```

### Step 6: Update Sidebar Component Flow

**File:** `src/lib/components/Sidebar.svelte`

```svelte
<script lang="ts">
    // ... imports ...
    import { createFolderWithSources, scanFolder } from '../api/tauri';

    async function handleNewFolder() {
        const name = prompt('Folder name:');
        if (!name) return;
        
        // NEW: Optionally pick source paths for the folder
        const sourcePaths = await pickFolders();
        
        const id = await createFolderWithSources(
            name,
            null,
            sourcePaths ?? []
        );
        
        folders.update((arr) => [
            ...arr,
            { 
                id, 
                name, 
                color_hex: '#4a9eff', 
                icon: '📁', 
                parent_folder_id: null,
                source_paths: sourcePaths ?? [],
            },
        ]);
    }

    async function handleScanFolder(folderId: number) {
        // NEW: Scan a specific folder's sources
        const result = await scanFolder(folderId);
        console.log(`Scanned folder: ${result.new_photos} new photos`);
    }
</script>
```

---

## Component Architecture Fix

### Extract FolderTreeView Component

Currently `Sidebar.svelte` mixes styling, logic, and tree rendering. Extract to separate component:

**File:** `src/lib/components/FolderTreeView.svelte` (NEW)

```svelte
<script lang="ts">
    import type { Folder } from '../types';
    import FolderNode from './FolderNode.svelte';

    export let folders: Folder[];
    export let folderTree: Map<number | null, Folder[]>;
    export let onDelete: (id: number) => void;
    export let onScan: (id: number) => void;
</script>

<div class="folder-tree-section">
    <div class="section-title">
        Folders ({folders.length})
    </div>
    <div class="folder-tree">
        {#each folderTree.get(null) ?? [] as folder (folder.id)}
            <FolderNode
                {folder}
                depth={0}
                children={folderTree}
                onDelete={() => onDelete(folder.id)}
                onScan={() => onScan(folder.id)}
            />
        {/each}
        {#if folders.length === 0}
            <p class="empty-hint">No folders. Import or create one.</p>
        {/if}
    </div>
</div>

<style>
    .folder-tree-section {
        flex: 1;
        overflow-y: auto;
        padding: 0 12px 16px;
    }

    .section-title {
        font-size: 11px;
        text-transform: uppercase;
        color: #666;
        margin: 12px 8px 8px;
        letter-spacing: 0.5px;
    }

    .folder-tree {
        display: flex;
        flex-direction: column;
        gap: 2px;
    }

    .empty-hint {
        color: #555;
        font-size: 12px;
        padding: 12px 8px;
        text-align: center;
    }
</style>
```

**Update Sidebar.svelte:**

```svelte
<!-- Remove the inline folder-tree-section div -->
<FolderTreeView
    {$folders}
    folderTree={$folderTree}
    onDelete={handleDeleteFolder}
    onScan={handleScanFolder}
/>

<!-- Remove old CSS rules for .folder-tree-section, .section-title, etc. -->
```

---

## Testing Checklist

- [ ] Database migration doesn't break existing installations
- [ ] `cargo check` passes
- [ ] Frontend builds without TypeScript errors
- [ ] Create folder with source paths works
- [ ] Scan folder assigns photos correctly
- [ ] Delete folder cascades to folder_sources
- [ ] FolderTreeView component renders independently
- [ ] Sidebar uses FolderTreeView without inline markup

