# MAPPO Architecture: Before & After

## Data Flow Architecture

### Before (Incomplete)
```
Frontend             Backend              Database
┌─────────┐         ┌────────┐          ┌─────────┐
│ Sidebar │──IPC──→ │Commands│─────────→│ folders │
└─────────┘         └────────┘          └─────────┘
  (inline tree)       (scanRoots)             
                                         ┌─────────┐
                                    ┌───→│ photos  │
                                    │    └─────────┘
                                    │
❌ No connection: Folders           │
   don't know which source          │
   paths they represent       ❌ Photos can't be
                              matched to folders
                              by source path
```

**Problem:** When you scan `/Users/photos/2024`, the 100 photos get added to the database, but the "Vacation" folder has no way to know it should contain them.

---

### After (Complete)
```
Frontend              Backend               Database
┌──────────────────┐  ┌────────────────┐   ┌─────────────────┐
│ Sidebar          │  │ Commands       │   │ folders         │
│  └─FolderTreePanel── addFolderSource │─→ ├─────────────────┤
│     (component)  │  │ getFolderSources   │ folder_sources  │◄─ NEW
│                  │  │ removeFolderSource │├─────────────────┤
│                  │  │ assignPhotosToFold │ photos          │
└──────────────────┘  └────────────────┘   └─────────────────┘
   (reusable)              (4 new)            (linked)
   
✅ Folders now track:        ✅ Photos matched
   - /Users/photos/2024         by source path
   - /Volumes/backup/archive    to folders
```

**Solution:** 
1. Link folder to source paths: `addFolderSource(folderId, "/Users/photos/2024")`
2. Scan the source: `scanRoots(["/Users/photos/2024"])`
3. Auto-assign photos: `assignPhotosToFolder(folderId, "/Users/photos/2024")`

---

## Component Structure

### Sidebar Before
```svelte
<script>
  // ... state and logic
</script>

<aside class="sidebar">
  <!-- ... header, actions, etc. -->
  
  <div class="folder-tree-section">        ← Mixed concerns
    <div class="section-title">Folders</div>
    <div class="folder-tree">
      {#each $folderTree...}
        <FolderNode />
      {/each}
    </div>
  </div>

  <!-- ... stats -->
</aside>

<style>
  .folder-tree-section { ... }      ← Tree styles here
  .section-title { ... }
  .folder-tree { ... }
  .empty-hint { ... }
</style>
```

❌ **Problem:** Tree rendering mixed with Sidebar concerns; can't reuse elsewhere

---

### Sidebar After
```svelte
<script>
  import FolderTreePanel from './FolderTreePanel.svelte';
  
  async function handleScanFolder(id) {
    // TODO: implement folder scanning
  }
</script>

<aside class="sidebar">
  <!-- ... header, actions, etc. -->
  
  <FolderTreePanel
    folders={$folders}
    folderTree={$folderTree}
    onDelete={handleDeleteFolder}
    onScan={handleScanFolder}
  />

  <!-- ... stats -->
</aside>

<style>
  /* Tree styles removed (now in FolderTreePanel) */
</style>
```

✅ **Benefits:**
- Sidebar 23 lines shorter
- FolderTreePanel can be used in other views
- Tree logic isolated and testable
- Clean prop interface

---

### New: FolderTreePanel Component
```svelte
<script lang="ts">
  export let folders: Folder[];
  export let folderTree: Map<number | null, Folder[]>;
  export let onDelete: (id: number) => void;
  export let onScan: ((id: number) => Promise<void>) | undefined;
</script>

<div class="folder-tree-section">
  <div class="section-title">Cartelle ({folders.length})</div>
  <div class="folder-tree">
    {#each folderTree.get(null) ?? [] as folder (folder.id)}
      <FolderNode
        {folder}
        depth={0}
        children={folderTree}
        onDelete={() => onDelete(folder.id)}
        {onScan}
      />
    {/each}
  </div>
</div>

<style>
  /* All tree-specific styles */
</style>
```

✅ **Reusable, self-contained, testable**

---

## Database Schema

### Photos Table (Existing)
```sql
CREATE TABLE photos (
    id INTEGER PRIMARY KEY,
    current_path TEXT NOT NULL UNIQUE,
    original_path TEXT NOT NULL,
    file_name TEXT NOT NULL,
    dominant_color_lab TEXT,
    folder_id INTEGER REFERENCES folders(id)    ← Links to folder
    -- ... other fields
);

CREATE INDEX idx_photos_folder ON photos(folder_id);
```

### Folders Table (Existing)
```sql
CREATE TABLE folders (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    color_hex TEXT,
    icon TEXT,
    parent_folder_id INTEGER REFERENCES folders(id)  ← Tree structure
);
```

### Folder Sources Table (NEW ✅)
```sql
CREATE TABLE folder_sources (
    id INTEGER PRIMARY KEY,
    folder_id INTEGER NOT NULL REFERENCES folders(id) ON DELETE CASCADE,
    source_path TEXT NOT NULL,
    created_at TEXT DEFAULT CURRENT_TIMESTAMP,
    UNIQUE(folder_id, source_path)  ← One link per (folder, path) pair
);

CREATE INDEX idx_folder_sources_folder ON folder_sources(folder_id);
```

**Why this solves the problem:**

1. **Before:** Folder named "Vacation" had no connection to `/Users/photos/2024`
2. **After:** `folder_sources` links them: `(folder_id: 5, source_path: "/Users/photos/2024")`
3. **Result:** When scanning `/Users/photos/2024`, photos can be assigned to folder 5

---

## Data Flow: Adding Photos to a Folder

### Step 1: Create Folder
```typescript
const folderId = await createFolder("Vacation", null);
// Database: INSERT INTO folders (name) VALUES ("Vacation")
```

### Step 2: Link Source Path
```typescript
await addFolderSource(folderId, "/Users/photos/2024");
// Database: INSERT INTO folder_sources (folder_id, source_path) 
//           VALUES (5, "/Users/photos/2024")
```

### Step 3: Scan Directory
```typescript
const result = await scanRoots(["/Users/photos/2024"]);
// Backend: walks directory, finds 100 JPEGs
// Database: INSERT INTO photos (current_path, original_path, file_name)
//           VALUES (...), (...), ... [100 rows]
```

### Step 4: Auto-Assign Photos
```typescript
const assigned = await assignPhotosToFolder(folderId, "/Users/photos/2024");
// Database: UPDATE photos SET folder_id = 5
//           WHERE current_path LIKE "/Users/photos/2024%" AND folder_id IS NULL
// Result: 100 photos now linked to folder 5 ("Vacation")
```

### Database State After
```sql
-- Folder
SELECT * FROM folders WHERE id = 5;
→ (5, "Vacation", "#4a9eff", "📁", NULL)

-- Source Link
SELECT * FROM folder_sources WHERE folder_id = 5;
→ (1, 5, "/Users/photos/2024", "2026-07-18T14:00:00Z")

-- Photos
SELECT COUNT(*) FROM photos WHERE folder_id = 5;
→ 100
```

---

## Build Status

```
✅ Rust Backend     cargo check      PASSED
✅ TypeScript       tsc --noEmit    PASSED
✅ All Types        Type-safe ↔ IPC  VERIFIED
```

---

## Documentation Structure

```
docs/
├── README.md
│   └─ Start here: Overview of all documents
│
├── RUSQLITE_SUMMARY.md
│   └─ Quick reference on how rusqlite works
│
├── RUSQLITE_ANALYSIS.md
│   └─ Deep-dive: rusqlite concepts + issues
│
├── FOLDER_ARCHITECTURE_PLAN.md
│   └─ Original implementation plan (reference)
│
└── IMPLEMENTATION_SUMMARY.md (NEW)
    └─ What was actually implemented (this session)
```

---

## Summary of Changes

| Component | Change | Impact |
|-----------|--------|--------|
| **Sidebar** | Extract tree to component | -23 lines, cleaner |
| **FolderTreePanel** | New reusable component | +45 lines, reusable |
| **Database Schema** | Add folder_sources table | Enables photo-folder linking |
| **Db Functions** | Add 4 new management functions | Complete folder-source API |
| **Tauri Commands** | Add 4 new commands | Frontend can manage sources |
| **Frontend Types** | Add FolderSource interface | Type-safe IPC |
| **API Wrapper** | Add 4 new functions | Typed access to new commands |
| **Docs** | Organize into /docs/ folder | No clutter in repo root |

---

## Ready for Next Phase

The architecture is now complete. Next steps:

1. **Testing** — Test new folder-source functions in UI
2. **Integration** — Use folder sources in scanning workflow
3. **Enhancement** — Add folder re-scanning, watching, sync

