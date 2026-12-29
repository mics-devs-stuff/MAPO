use crate::models::Folder;
use rusqlite::{params, Connection, OptionalExtension, Result, Row};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Manager};

pub struct DbState(pub Mutex<Connection>);

#[derive(Debug, Clone)]
pub struct CacheEntry {
    pub photo_id: i64,
    pub path: String,
    pub size_bytes: u64,
    pub last_accessed: i64,
    pub created_at: i64,
}

#[derive(Debug, Clone)]
pub struct PhotoHistoryAction {
    pub id: i64,
    pub action: String,
    pub photo_id: i64,
    pub file_name: String,
    pub old_path: Option<String>,
    pub new_path: Option<String>,
    pub old_folder_id: Option<i64>,
    pub new_folder_id: Option<i64>,
    pub trash_path: Option<String>,
    pub original_path: Option<String>,
    pub dominant_color_lab: Option<String>,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub taken_at: Option<String>,
    pub file_size: Option<i64>,
    pub rating: Option<i64>,
}

pub fn init(app: &AppHandle) -> Result<DbState> {
    let db_path = get_db_path(app);

    if let Some(parent) = db_path.parent() {
        if !parent.as_os_str().is_empty() {
            if let Err(err) = std::fs::create_dir_all(parent) {
                eprintln!(
                    "failed to create database directory {}: {err}",
                    parent.display()
                );
            }
        }
    }

    let conn = Connection::open(&db_path)?;

    initialize_connection(&conn)?;

    Ok(DbState(Mutex::new(conn)))
}

pub(crate) fn initialize_connection(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        r#"
        PRAGMA foreign_keys = ON;
        PRAGMA journal_mode = WAL;
        PRAGMA busy_timeout = 5000;

        CREATE TABLE IF NOT EXISTS folders (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL,
            color_hex TEXT NOT NULL DEFAULT '#888888',
            icon TEXT NOT NULL DEFAULT '📁',
            parent_folder_id INTEGER REFERENCES folders(id)
        );

        CREATE TABLE IF NOT EXISTS photos (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            current_path TEXT NOT NULL UNIQUE,
            original_path TEXT NOT NULL,
            file_name TEXT NOT NULL,
            dominant_color_lab TEXT,
            width INTEGER,
            height INTEGER,
            taken_at TEXT,
            folder_id INTEGER REFERENCES folders(id),
            file_size INTEGER NOT NULL DEFAULT 0,
            rating INTEGER NOT NULL DEFAULT 0 CHECK (rating BETWEEN 0 AND 5)
        );

        CREATE TABLE IF NOT EXISTS cache_entries (
            photo_id INTEGER PRIMARY KEY REFERENCES photos(id) ON DELETE CASCADE,
            path TEXT NOT NULL,
            size_bytes INTEGER NOT NULL,
            last_accessed INTEGER NOT NULL,
            created_at INTEGER NOT NULL
        );

        CREATE INDEX IF NOT EXISTS idx_cache_entries_last_accessed
            ON cache_entries(last_accessed);

        CREATE INDEX IF NOT EXISTS idx_photos_folder ON photos(folder_id);

        CREATE TABLE IF NOT EXISTS folder_sources (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            folder_id INTEGER NOT NULL REFERENCES folders(id) ON DELETE CASCADE,
            source_path TEXT NOT NULL,
            created_at TEXT DEFAULT CURRENT_TIMESTAMP,
            UNIQUE(folder_id, source_path)
        );

        CREATE INDEX IF NOT EXISTS idx_folder_sources_folder ON folder_sources(folder_id);

        CREATE TABLE IF NOT EXISTS photo_history (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            action TEXT NOT NULL,
            photo_id INTEGER NOT NULL,
            file_name TEXT NOT NULL,
            old_path TEXT,
            new_path TEXT,
            old_folder_id INTEGER,
            new_folder_id INTEGER,
            trash_path TEXT,
            original_path TEXT,
            dominant_color_lab TEXT,
            width INTEGER,
            height INTEGER,
            taken_at TEXT,
            file_size INTEGER,
            rating INTEGER,
            undone INTEGER NOT NULL DEFAULT 0,
            occurred_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
        );

        CREATE INDEX IF NOT EXISTS idx_photo_history_occurred_at
            ON photo_history(occurred_at DESC, id DESC);
        "#,
    )?;

    for (column, definition) in [
        ("trash_path", "TEXT"),
        ("original_path", "TEXT"),
        ("dominant_color_lab", "TEXT"),
        ("width", "INTEGER"),
        ("height", "INTEGER"),
        ("taken_at", "TEXT"),
        ("file_size", "INTEGER"),
        ("undone", "INTEGER NOT NULL DEFAULT 0"),
    ] {
        let exists: bool = conn.query_row(
            "SELECT EXISTS(
                SELECT 1 FROM pragma_table_info('photo_history') WHERE name = ?1
             )",
            params![column],
            |row| row.get(0),
        )?;
        if !exists {
            conn.execute(
                &format!("ALTER TABLE photo_history ADD COLUMN {column} {definition}"),
                [],
            )?;
        }
    }

    let has_photo_rating: bool = conn.query_row(
        "SELECT EXISTS(
            SELECT 1 FROM pragma_table_info('photos') WHERE name = 'rating'
         )",
        [],
        |row| row.get(0),
    )?;
    if !has_photo_rating {
        conn.execute(
            "ALTER TABLE photos ADD COLUMN rating INTEGER NOT NULL DEFAULT 0 CHECK (rating BETWEEN 0 AND 5)",
            [],
        )?;
    }

    let has_history_rating: bool = conn.query_row(
        "SELECT EXISTS(
            SELECT 1 FROM pragma_table_info('photo_history') WHERE name = 'rating'
         )",
        [],
        |row| row.get(0),
    )?;
    if !has_history_rating {
        conn.execute("ALTER TABLE photo_history ADD COLUMN rating INTEGER", [])?;
    }

    let has_parent_folder_id: bool = conn.query_row(
        "SELECT EXISTS(
            SELECT 1 FROM pragma_table_info('folders') WHERE name = 'parent_folder_id'
         )",
        [],
        |row| row.get(0),
    )?;
    if !has_parent_folder_id {
        conn.execute(
            "ALTER TABLE folders ADD COLUMN parent_folder_id INTEGER REFERENCES folders(id)",
            [],
        )?;
    }

    Ok(())
}

pub fn record_cache_access(
    conn: &Connection,
    photo_id: i64,
    path: &str,
    size_bytes: u64,
    accessed_at: i64,
) -> Result<()> {
    conn.execute(
        "INSERT INTO cache_entries (photo_id, path, size_bytes, last_accessed, created_at)
         VALUES (?, ?, ?, ?, ?)
         ON CONFLICT(photo_id) DO UPDATE SET
             path = excluded.path,
             size_bytes = excluded.size_bytes,
             last_accessed = excluded.last_accessed",
        params![
            photo_id,
            path,
            i64::try_from(size_bytes).unwrap_or(i64::MAX),
            accessed_at,
            accessed_at
        ],
    )?;
    Ok(())
}

pub fn reconcile_cache_entry(
    conn: &Connection,
    photo_id: i64,
    path: &str,
    size_bytes: u64,
    accessed_at: i64,
) -> Result<()> {
    conn.execute(
        "INSERT INTO cache_entries (photo_id, path, size_bytes, last_accessed, created_at)
         VALUES (?, ?, ?, ?, ?)
         ON CONFLICT(photo_id) DO UPDATE SET
             path = excluded.path,
             size_bytes = excluded.size_bytes",
        params![
            photo_id,
            path,
            i64::try_from(size_bytes).unwrap_or(i64::MAX),
            accessed_at,
            accessed_at
        ],
    )?;
    Ok(())
}

pub fn cache_entries(conn: &Connection) -> Result<Vec<CacheEntry>> {
    let mut stmt = conn.prepare(
        "SELECT photo_id, path, size_bytes, last_accessed, created_at
         FROM cache_entries ORDER BY last_accessed ASC, photo_id ASC",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(CacheEntry {
            photo_id: row.get(0)?,
            path: row.get(1)?,
            size_bytes: row.get::<_, i64>(2)?.max(0) as u64,
            last_accessed: row.get(3)?,
            created_at: row.get(4)?,
        })
    })?;
    rows.collect()
}

pub fn delete_cache_entry(conn: &Connection, photo_id: i64) -> Result<usize> {
    conn.execute(
        "DELETE FROM cache_entries WHERE photo_id = ?",
        params![photo_id],
    )
}

pub fn cache_total_bytes(conn: &Connection) -> Result<u64> {
    let bytes: i64 = conn.query_row(
        "SELECT COALESCE(SUM(size_bytes), 0) FROM cache_entries",
        [],
        |row| row.get(0),
    )?;
    Ok(bytes.max(0) as u64)
}

fn get_db_path(app: &AppHandle) -> PathBuf {
    app.path()
        .app_data_dir()
        .expect("MAPO could not resolve a persistent application data directory")
        .join("mappo.db")
}

pub fn insert_photo(
    conn: &Connection,
    current_path: &str,
    original_path: &str,
    file_name: &str,
    file_size: i64,
) -> Result<i64> {
    let changed = conn.execute(
        "INSERT OR IGNORE INTO photos (current_path, original_path, file_name, file_size) VALUES (?, ?, ?, ?)",
        params![current_path, original_path, file_name, file_size],
    )?;
    if changed == 0 {
        return conn.query_row(
            "SELECT id FROM photos WHERE current_path = ?",
            params![current_path],
            |row| row.get(0),
        );
    }
    Ok(conn.last_insert_rowid())
}

pub fn photo_exists(conn: &Connection, current_path: &str) -> Result<bool> {
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM photos WHERE current_path = ?",
        params![current_path],
        |row| row.get(0),
    )?;
    Ok(count > 0)
}

pub fn fetch_all_photos(conn: &Connection) -> Result<Vec<crate::models::PhotoMeta>> {
    let mut stmt = conn.prepare(
        "SELECT id, current_path, file_name, dominant_color_lab, width, height, taken_at, folder_id, file_size, rating
         FROM photos ORDER BY file_name, id",
    )?;
    let rows = stmt.query_map([], photo_meta_from_row)?;
    rows.collect()
}

fn photo_meta_from_row(row: &Row<'_>) -> Result<crate::models::PhotoMeta> {
    let lab_str: Option<String> = row.get(3)?;
    let lab = lab_str.as_deref().and_then(parse_lab);

    Ok(crate::models::PhotoMeta {
        id: row.get(0)?,
        current_path: row.get(1)?,
        file_name: row.get(2)?,
        dominant_color_lab: lab,
        width: row.get(4)?,
        height: row.get(5)?,
        taken_at: row.get(6)?,
        folder_id: row.get(7)?,
        file_size: row.get(8)?,
        rating: row.get(9)?,
    })
}

pub fn set_photo_rating(conn: &Connection, photo_id: i64, rating: i64) -> Result<usize> {
    conn.execute(
        "UPDATE photos SET rating = ? WHERE id = ?",
        params![rating, photo_id],
    )
}

fn parse_lab(s: &str) -> Option<[f32; 3]> {
    let parts: Vec<&str> = s.split(',').collect();
    if parts.len() != 3 {
        return None;
    }
    Some([
        parts[0].parse().ok()?,
        parts[1].parse().ok()?,
        parts[2].parse().ok()?,
    ])
}

pub fn update_photo_color(conn: &Connection, photo_id: i64, lab: [f32; 3]) -> Result<()> {
    let s = format!("{},{},{}", lab[0], lab[1], lab[2]);
    conn.execute(
        "UPDATE photos SET dominant_color_lab = ? WHERE id = ?",
        params![s, photo_id],
    )?;
    Ok(())
}

pub fn update_photo_dimensions(
    conn: &Connection,
    photo_id: i64,
    width: u32,
    height: u32,
) -> Result<()> {
    conn.execute(
        "UPDATE photos SET width = ?, height = ? WHERE id = ?",
        params![i64::from(width), i64::from(height), photo_id],
    )?;
    Ok(())
}

pub fn photo_path(conn: &Connection, photo_id: i64) -> Result<Option<String>> {
    conn.query_row(
        "SELECT current_path FROM photos WHERE id = ?",
        params![photo_id],
        |row| row.get(0),
    )
    .optional()
}

pub fn photo_is_registered(conn: &Connection, photo_id: i64) -> Result<bool> {
    conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM photos WHERE id = ?)",
        params![photo_id],
        |row| row.get(0),
    )
}

pub fn photo_uses_path(conn: &Connection, path: &str) -> Result<bool> {
    conn.query_row(
        "SELECT EXISTS(
            SELECT 1 FROM photos WHERE current_path = ? OR original_path = ?
         )",
        params![path, path],
        |row| row.get(0),
    )
}

pub fn update_photo_path_and_name(
    conn: &Connection,
    photo_id: i64,
    current_path: &str,
    file_name: &str,
) -> Result<usize> {
    conn.execute(
        "UPDATE photos SET current_path = ?, file_name = ? WHERE id = ?",
        params![current_path, file_name, photo_id],
    )
}

pub fn remove_conflicting_photo_at_path(
    conn: &Connection,
    photo_id: i64,
    current_path: &str,
) -> Result<Option<i64>> {
    let conflicting_id = conn
        .query_row(
            "SELECT id FROM photos WHERE current_path = ? AND id <> ?",
            params![current_path, photo_id],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(conflicting_id) = conflicting_id {
        conn.execute("DELETE FROM photos WHERE id = ?", params![conflicting_id])?;
    }
    Ok(conflicting_id)
}

pub fn rename_photo_location(
    conn: &Connection,
    photo_id: i64,
    current_path: &str,
    file_name: &str,
) -> Result<Option<i64>> {
    update_photo_location_transaction(conn, photo_id, None, current_path, file_name)
}

pub fn update_photo_location(
    conn: &Connection,
    photo_id: i64,
    folder_id: i64,
    current_path: &str,
    file_name: &str,
) -> Result<usize> {
    conn.execute(
        "UPDATE photos
         SET current_path = ?, file_name = ?, folder_id = ?
         WHERE id = ?",
        params![current_path, file_name, folder_id, photo_id],
    )
}

pub fn move_photo_location(
    conn: &Connection,
    photo_id: i64,
    folder_id: i64,
    current_path: &str,
    file_name: &str,
) -> Result<Option<i64>> {
    update_photo_location_transaction(conn, photo_id, Some(folder_id), current_path, file_name)
}

fn update_photo_location_transaction(
    conn: &Connection,
    photo_id: i64,
    folder_id: Option<i64>,
    current_path: &str,
    file_name: &str,
) -> Result<Option<i64>> {
    let transaction = conn.unchecked_transaction()?;
    let (old_path, old_file_name, old_folder_id): (String, String, Option<i64>) = transaction
        .query_row(
            "SELECT current_path, file_name, folder_id FROM photos WHERE id = ?",
            params![photo_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )?;
    let conflicting_id = transaction
        .query_row(
            "SELECT id FROM photos WHERE current_path = ? AND id <> ?",
            params![current_path, photo_id],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(conflicting_id) = conflicting_id {
        transaction.execute("DELETE FROM photos WHERE id = ?", params![conflicting_id])?;
    }

    let updated = if let Some(folder_id) = folder_id {
        transaction.execute(
            "UPDATE photos SET current_path = ?, file_name = ?, folder_id = ? WHERE id = ?",
            params![current_path, file_name, folder_id, photo_id],
        )?
    } else {
        transaction.execute(
            "UPDATE photos SET current_path = ?, file_name = ? WHERE id = ?",
            params![current_path, file_name, photo_id],
        )?
    };
    if updated == 0 {
        return Err(rusqlite::Error::QueryReturnedNoRows);
    }
    let new_folder_id = folder_id.or(old_folder_id);
    let action = if folder_id.is_some() {
        "move"
    } else {
        "rename"
    };
    if old_path != current_path || old_file_name != file_name || old_folder_id != new_folder_id {
        transaction.execute("DELETE FROM photo_history WHERE undone = 1", [])?;
        transaction.execute(
            "INSERT INTO photo_history
             (action, photo_id, file_name, old_path, new_path, old_folder_id, new_folder_id)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
            params![
                action,
                photo_id,
                old_file_name,
                old_path,
                current_path,
                old_folder_id,
                new_folder_id
            ],
        )?;
    }
    transaction.commit()?;
    Ok(conflicting_id)
}

pub fn delete_photo(conn: &Connection, photo_id: i64) -> Result<usize> {
    conn.execute("DELETE FROM photos WHERE id = ?", params![photo_id])
}

pub fn delete_photo_with_history(
    conn: &Connection,
    photo_id: i64,
    delete_from_disk: bool,
    trash_path: Option<&str>,
) -> Result<usize> {
    let transaction = conn.unchecked_transaction()?;
    let photo = transaction
        .query_row(
            "SELECT file_name, current_path, folder_id, original_path, dominant_color_lab,
                    width, height, taken_at, file_size, rating
             FROM photos WHERE id = ?",
            params![photo_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<i64>>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, Option<String>>(4)?,
                    row.get::<_, Option<i64>>(5)?,
                    row.get::<_, Option<i64>>(6)?,
                    row.get::<_, Option<String>>(7)?,
                    row.get::<_, i64>(8)?,
                    row.get::<_, i64>(9)?,
                ))
            },
        )
        .optional()?;
    let Some((
        file_name,
        path,
        folder_id,
        original_path,
        color,
        width,
        height,
        taken_at,
        size,
        rating,
    )) = photo
    else {
        transaction.commit()?;
        return Ok(0);
    };
    transaction.execute("DELETE FROM photo_history WHERE undone = 1", [])?;
    transaction.execute(
        "INSERT INTO photo_history
         (action, photo_id, file_name, old_path, old_folder_id, trash_path, original_path,
          dominant_color_lab, width, height, taken_at, file_size, rating)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        params![
            if delete_from_disk { "delete" } else { "remove" },
            photo_id,
            file_name,
            path,
            folder_id,
            trash_path,
            original_path,
            color,
            width,
            height,
            taken_at,
            size,
            rating
        ],
    )?;
    let deleted = transaction.execute("DELETE FROM photos WHERE id = ?", params![photo_id])?;
    transaction.commit()?;
    Ok(deleted)
}

pub fn fetch_photo_history(conn: &Connection) -> Result<Vec<crate::models::PhotoHistoryEntry>> {
    let mut stmt = conn.prepare(
        "SELECT id, action, photo_id, file_name, old_path, new_path,
                old_folder_id, new_folder_id, trash_path, undone, occurred_at
         FROM photo_history
         ORDER BY id DESC
         LIMIT 500",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(crate::models::PhotoHistoryEntry {
            id: row.get(0)?,
            action: row.get(1)?,
            photo_id: row.get(2)?,
            file_name: row.get(3)?,
            old_path: row.get(4)?,
            new_path: row.get(5)?,
            old_folder_id: row.get(6)?,
            new_folder_id: row.get(7)?,
            trash_path: row.get(8)?,
            undone: row.get::<_, i64>(9)? != 0,
            occurred_at: row.get(10)?,
        })
    })?;
    rows.collect()
}

pub fn next_photo_history_action(
    conn: &Connection,
    undo: bool,
) -> Result<Option<PhotoHistoryAction>> {
    let state = if undo { 0 } else { 1 };
    let ordering = if undo { "DESC" } else { "ASC" };
    let sql = format!(
        "SELECT id, action, photo_id, file_name, old_path, new_path, old_folder_id,
                new_folder_id, trash_path, original_path, dominant_color_lab, width,
               height, taken_at, file_size, rating
         FROM photo_history
         WHERE undone = ?
           AND (
               action IN ('move', 'rename')
               OR (action = 'remove' AND original_path IS NOT NULL AND file_size IS NOT NULL)
               OR (action = 'delete' AND trash_path IS NOT NULL
                   AND original_path IS NOT NULL AND file_size IS NOT NULL)
           )
         ORDER BY id {ordering} LIMIT 1"
    );
    conn.query_row(&sql, params![state], |row| {
        Ok(PhotoHistoryAction {
            id: row.get(0)?,
            action: row.get(1)?,
            photo_id: row.get(2)?,
            file_name: row.get(3)?,
            old_path: row.get(4)?,
            new_path: row.get(5)?,
            old_folder_id: row.get(6)?,
            new_folder_id: row.get(7)?,
            trash_path: row.get(8)?,
            original_path: row.get(9)?,
            dominant_color_lab: row.get(10)?,
            width: row.get(11)?,
            height: row.get(12)?,
            taken_at: row.get(13)?,
            file_size: row.get(14)?,
            rating: row.get(15)?,
        })
    })
    .optional()
}

pub fn restore_photo_from_history(
    conn: &Connection,
    history_id: i64,
    photo_id: i64,
    path: &str,
    folder_id: Option<i64>,
    file_name: &str,
    original_path: &str,
    dominant_color_lab: Option<&str>,
    width: Option<i64>,
    height: Option<i64>,
    taken_at: Option<&str>,
    file_size: i64,
    rating: i64,
) -> Result<()> {
    let transaction = conn.unchecked_transaction()?;
    transaction.execute(
        "INSERT INTO photos
         (id, current_path, original_path, file_name, dominant_color_lab, width, height,
          taken_at, folder_id, file_size, rating)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        params![
            photo_id,
            path,
            original_path,
            file_name,
            dominant_color_lab,
            width,
            height,
            taken_at,
            folder_id,
            file_size,
            rating
        ],
    )?;
    let changed = transaction.execute(
        "UPDATE photo_history SET undone = 1 WHERE id = ? AND undone = 0",
        params![history_id],
    )?;
    if changed == 0 {
        return Err(rusqlite::Error::QueryReturnedNoRows);
    }
    transaction.commit()
}

pub fn apply_history_location(
    conn: &Connection,
    history_id: i64,
    photo_id: i64,
    path: &str,
    file_name: &str,
    folder_id: Option<i64>,
    undone: bool,
) -> Result<()> {
    let transaction = conn.unchecked_transaction()?;
    let changed = transaction.execute(
        "UPDATE photos SET current_path = ?, file_name = ?, folder_id = ? WHERE id = ?",
        params![path, file_name, folder_id, photo_id],
    )?;
    if changed == 0 {
        return Err(rusqlite::Error::QueryReturnedNoRows);
    }
    let history_changed = transaction.execute(
        "UPDATE photo_history SET undone = ? WHERE id = ? AND undone = ?",
        params![i64::from(undone), history_id, i64::from(!undone)],
    )?;
    if history_changed == 0 {
        return Err(rusqlite::Error::QueryReturnedNoRows);
    }
    transaction.commit()
}

pub fn delete_photo_for_history_action(
    conn: &Connection,
    history_id: i64,
    photo_id: i64,
    undone: bool,
) -> Result<()> {
    let transaction = conn.unchecked_transaction()?;
    let changed = transaction.execute("DELETE FROM photos WHERE id = ?", params![photo_id])?;
    if changed == 0 {
        return Err(rusqlite::Error::QueryReturnedNoRows);
    }
    let history_changed = transaction.execute(
        "UPDATE photo_history SET undone = ? WHERE id = ? AND undone = ?",
        params![i64::from(undone), history_id, i64::from(!undone)],
    )?;
    if history_changed == 0 {
        return Err(rusqlite::Error::QueryReturnedNoRows);
    }
    transaction.commit()
}

pub fn fetch_all_folders(conn: &Connection) -> Result<Vec<Folder>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, color_hex, icon, parent_folder_id FROM folders ORDER BY name, id",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(Folder {
            id: row.get(0)?,
            name: row.get(1)?,
            color_hex: row.get(2)?,
            icon: row.get(3)?,
            parent_folder_id: row.get(4)?,
        })
    })?;
    rows.collect()
}

pub fn folder_by_id(conn: &Connection, folder_id: i64) -> Result<Option<Folder>> {
    conn.query_row(
        "SELECT id, name, color_hex, icon, parent_folder_id FROM folders WHERE id = ?",
        params![folder_id],
        |row| {
            Ok(Folder {
                id: row.get(0)?,
                name: row.get(1)?,
                color_hex: row.get(2)?,
                icon: row.get(3)?,
                parent_folder_id: row.get(4)?,
            })
        },
    )
    .optional()
}

pub fn insert_folder(conn: &Connection, name: &str, parent_folder_id: Option<i64>) -> Result<i64> {
    conn.execute(
        "INSERT INTO folders (name, parent_folder_id) VALUES (?, ?)",
        params![name, parent_folder_id],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn ensure_folder_for_source(
    conn: &Connection,
    name: &str,
    parent_folder_id: Option<i64>,
    source_path: &str,
) -> Result<i64> {
    let existing = conn
        .query_row(
            "SELECT folder_id FROM folder_sources WHERE source_path = ? LIMIT 1",
            params![source_path],
            |row| row.get(0),
        )
        .optional()?;

    if let Some(folder_id) = existing {
        conn.execute(
            "UPDATE folders SET name = ?, parent_folder_id = ? WHERE id = ?",
            params![name, parent_folder_id, folder_id],
        )?;
        return Ok(folder_id);
    }

    let folder_id = insert_folder(conn, name, parent_folder_id)?;
    add_folder_source(conn, folder_id, source_path)?;
    Ok(folder_id)
}

pub fn ensure_folder_tree_for_source(
    conn: &Connection,
    root_name: &str,
    parent_folder_id: Option<i64>,
    directories: &[(String, String)],
) -> Result<i64> {
    let transaction = conn.unchecked_transaction()?;
    let mut ids_by_path = HashMap::with_capacity(directories.len());
    let mut root_id = None;

    for (index, (name, source_path)) in directories.iter().enumerate() {
        let parent_id = if index == 0 {
            parent_folder_id
        } else {
            let parent_path = Path::new(source_path)
                .parent()
                .map(|path| path.to_string_lossy().into_owned())
                .ok_or(rusqlite::Error::QueryReturnedNoRows)?;
            Some(
                *ids_by_path
                    .get(&parent_path)
                    .ok_or(rusqlite::Error::QueryReturnedNoRows)?,
            )
        };
        let folder_name = if index == 0 { root_name } else { name };
        let folder_id =
            ensure_folder_for_source(&transaction, folder_name, parent_id, source_path)?;
        ids_by_path.insert(source_path.clone(), folder_id);
        if index == 0 {
            root_id = Some(folder_id);
        }
    }

    transaction.commit()?;
    root_id.ok_or(rusqlite::Error::QueryReturnedNoRows)
}

pub fn delete_folder(conn: &Connection, folder_id: i64) -> Result<usize> {
    // Scollega foto (folder_id = NULL) ed elimina ricorsivamente sotto-cartelle
    conn.execute(
        "UPDATE photos SET folder_id = NULL WHERE folder_id = ?1
         OR folder_id IN (WITH RECURSIVE sub(id) AS (
             SELECT id FROM folders WHERE parent_folder_id = ?1
             UNION ALL
             SELECT f.id FROM folders f JOIN sub ON f.parent_folder_id = sub.id
         ) SELECT id FROM sub)",
        params![folder_id],
    )?;

    conn.execute(
        "DELETE FROM folders WHERE id = ?1
         OR id IN (WITH RECURSIVE sub(id) AS (
             SELECT id FROM folders WHERE parent_folder_id = ?1
             UNION ALL
             SELECT f.id FROM folders f JOIN sub ON f.parent_folder_id = sub.id
         ) SELECT id FROM sub)",
        params![folder_id],
    )
}

pub fn delete_photos_in_folder_tree(conn: &Connection, folder_id: i64) -> Result<usize> {
    conn.execute(
        "DELETE FROM photos WHERE folder_id = ?1
         OR folder_id IN (WITH RECURSIVE sub(id) AS (
             SELECT id FROM folders WHERE parent_folder_id = ?1
             UNION ALL
             SELECT f.id FROM folders f JOIN sub ON f.parent_folder_id = sub.id
         ) SELECT id FROM sub)",
        params![folder_id],
    )
}

pub fn update_folder_badge(
    conn: &Connection,
    folder_id: i64,
    color_hex: &str,
    icon: &str,
) -> Result<()> {
    conn.execute(
        "UPDATE folders SET color_hex = ?, icon = ? WHERE id = ?",
        params![color_hex, icon, folder_id],
    )?;
    Ok(())
}

pub fn update_folder(
    conn: &Connection,
    folder_id: i64,
    name: &str,
    parent_folder_id: Option<i64>,
) -> Result<usize> {
    conn.execute(
        "UPDATE folders SET name = ?, parent_folder_id = ? WHERE id = ?",
        params![name, parent_folder_id, folder_id],
    )
}

pub fn rename_folder_and_source(
    conn: &Connection,
    folder: &Folder,
    name: &str,
    old_source: &str,
    new_source: &str,
) -> Result<()> {
    let separator = std::path::MAIN_SEPARATOR;
    let old_prefix = if old_source.ends_with(separator) {
        old_source.to_string()
    } else {
        format!("{old_source}{separator}")
    };
    let transaction = conn.unchecked_transaction()?;
    transaction.execute(
        "UPDATE folders SET name = ?, parent_folder_id = ? WHERE id = ?",
        params![name, folder.parent_folder_id, folder.id],
    )?;
    transaction.execute(
        "UPDATE folder_sources
         SET source_path = ?1 || substr(source_path, length(?2) + 1)
         WHERE source_path = ?2 OR substr(source_path, 1, length(?3)) = ?3",
        params![new_source, old_source, old_prefix],
    )?;
    transaction.execute(
        "UPDATE photos
         SET current_path = ?1 || substr(current_path, length(?2) + 1)
         WHERE current_path = ?2 OR substr(current_path, 1, length(?3)) = ?3",
        params![new_source, old_source, old_prefix],
    )?;
    transaction.commit()
}

pub fn folder_is_descendant(
    conn: &Connection,
    folder_id: i64,
    candidate_parent_id: i64,
) -> Result<bool> {
    conn.query_row(
        "WITH RECURSIVE descendants(id) AS (
            SELECT id FROM folders WHERE parent_folder_id = ?1
            UNION ALL
            SELECT folders.id
            FROM folders JOIN descendants ON folders.parent_folder_id = descendants.id
        )
        SELECT EXISTS(SELECT 1 FROM descendants WHERE id = ?2)",
        params![folder_id, candidate_parent_id],
        |row| row.get(0),
    )
}

pub fn get_photos_in_folder(
    conn: &Connection,
    folder_id: i64,
) -> Result<Vec<crate::models::PhotoMeta>> {
    let mut stmt = conn.prepare(
        "SELECT id, current_path, file_name, dominant_color_lab, width, height, taken_at, folder_id, \
         file_size, rating FROM photos WHERE folder_id = ?",
    )?;
    let rows = stmt.query_map(params![folder_id], photo_meta_from_row)?;
    rows.collect()
}

/// Link a source directory to a folder
pub fn add_folder_source(conn: &Connection, folder_id: i64, source_path: &str) -> Result<i64> {
    conn.execute(
        "INSERT OR IGNORE INTO folder_sources (folder_id, source_path) VALUES (?, ?)",
        params![folder_id, source_path],
    )?;
    conn.query_row(
        "SELECT id FROM folder_sources WHERE folder_id = ? AND source_path = ?",
        params![folder_id, source_path],
        |row| row.get(0),
    )
}

/// Get all source paths for a folder
pub fn get_folder_sources(conn: &Connection, folder_id: i64) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT source_path FROM folder_sources WHERE folder_id = ? ORDER BY created_at",
    )?;
    let paths = stmt.query_map(params![folder_id], |row| row.get(0))?;
    paths.collect()
}

pub fn get_recursive_folder_sources(conn: &Connection, folder_id: i64) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "WITH RECURSIVE descendants(id) AS (
            SELECT ?1
            UNION ALL
            SELECT folders.id
            FROM folders JOIN descendants ON folders.parent_folder_id = descendants.id
        )
        SELECT source_path
        FROM folder_sources
        WHERE folder_id IN (SELECT id FROM descendants)
        ORDER BY length(source_path), source_path",
    )?;
    let paths = stmt.query_map(params![folder_id], |row| row.get(0))?;
    paths.collect()
}

pub fn first_folder_source(conn: &Connection, folder_id: i64) -> Result<Option<String>> {
    conn.query_row(
        "SELECT source_path FROM folder_sources
         WHERE folder_id = ? ORDER BY created_at, id LIMIT 1",
        params![folder_id],
        |row| row.get(0),
    )
    .optional()
}

/// Remove a source path from a folder
pub fn remove_folder_source(conn: &Connection, folder_id: i64, source_path: &str) -> Result<usize> {
    conn.execute(
        "DELETE FROM folder_sources WHERE folder_id = ? AND source_path = ?",
        params![folder_id, source_path],
    )
}

/// Assign photos directly inside a source directory to its folder.
pub fn assign_photos_to_folder(
    conn: &Connection,
    folder_id: i64,
    source_path: &str,
) -> Result<usize> {
    let separator = std::path::MAIN_SEPARATOR;
    let source_prefix = if source_path.ends_with(separator) {
        source_path.to_string()
    } else {
        format!("{source_path}{separator}")
    };

    conn.execute(
        "UPDATE photos SET folder_id = ?1
         WHERE current_path = ?2
            OR (substr(current_path, 1, length(?3)) = ?3
                AND instr(substr(current_path, length(?3) + 1), ?4) = 0)",
        params![folder_id, source_path, source_prefix, separator.to_string()],
    )
}

pub fn assign_photos_to_folder_tree(conn: &Connection, folder_id: i64) -> Result<usize> {
    let mut stmt = conn.prepare(
        "WITH RECURSIVE descendants(id) AS (
            SELECT ?1
            UNION ALL
            SELECT folders.id
            FROM folders JOIN descendants ON folders.parent_folder_id = descendants.id
         )
         SELECT folder_sources.folder_id, folder_sources.source_path
         FROM folder_sources
         WHERE folder_sources.folder_id IN (SELECT id FROM descendants)",
    )?;
    let source_rows = stmt.query_map(params![folder_id], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
    })?;
    let sources = source_rows.collect::<Result<Vec<_>>>()?;

    sources
        .into_iter()
        .try_fold(0, |assigned, (source_folder_id, source_path)| {
            assign_photos_to_folder(conn, source_folder_id, &source_path)
                .map(|count| assigned + count)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn connection() -> Connection {
        let conn = Connection::open_in_memory().expect("open in-memory database");
        initialize_connection(&conn).expect("initialize schema");
        conn
    }

    #[test]
    fn initialization_migrates_existing_folders_without_parent_ids() {
        let conn = Connection::open_in_memory().expect("open in-memory database");
        conn.execute_batch(
            "CREATE TABLE folders (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                color_hex TEXT NOT NULL DEFAULT '#888888',
                icon TEXT NOT NULL DEFAULT '📁'
            );",
        )
        .expect("create legacy folders table");

        initialize_connection(&conn).expect("initialize legacy database");

        let has_parent_folder_id: bool = conn
            .query_row(
                "SELECT EXISTS(
                    SELECT 1 FROM pragma_table_info('folders')
                    WHERE name = 'parent_folder_id'
                 )",
                [],
                |row| row.get(0),
            )
            .expect("check migrated column");
        assert!(has_parent_folder_id);
    }

    #[test]
    fn initialization_adds_rating_to_existing_photo_records() {
        let conn = Connection::open_in_memory().expect("open in-memory database");
        conn.execute_batch(
            "CREATE TABLE photos (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                current_path TEXT NOT NULL UNIQUE,
                original_path TEXT NOT NULL,
                file_name TEXT NOT NULL,
                dominant_color_lab TEXT,
                width INTEGER,
                height INTEGER,
                taken_at TEXT,
                folder_id INTEGER,
                file_size INTEGER NOT NULL DEFAULT 0
            );
            INSERT INTO photos (current_path, original_path, file_name, file_size)
            VALUES ('/tmp/photo.jpg', '/tmp/photo.jpg', 'photo.jpg', 10);",
        )
        .expect("create legacy photo schema");

        initialize_connection(&conn).expect("migrate legacy database");

        let rating: i64 = conn
            .query_row(
                "SELECT rating FROM photos WHERE current_path = '/tmp/photo.jpg'",
                [],
                |row| row.get(0),
            )
            .expect("read migrated rating");
        assert_eq!(rating, 0);
    }

    #[test]
    fn cache_entry_access_updates_path_size_and_last_accessed() {
        let conn = connection();
        let photo_id = insert_test_photo(&conn, "/tmp/photo.jpg");

        record_cache_access(&conn, photo_id, "/cache/viewer/1.jpg", 200, 10)
            .expect("record first cache access");
        record_cache_access(&conn, photo_id, "/cache/thumbnails/1.jpg", 300, 20)
            .expect("record second cache access");

        let entry = cache_entries(&conn)
            .expect("read cache entries")
            .pop()
            .expect("cache entry exists");
        assert_eq!(entry.photo_id, photo_id);
        assert_eq!(entry.path, "/cache/thumbnails/1.jpg");
        assert_eq!(entry.size_bytes, 300);
        assert_eq!(entry.last_accessed, 20);
        assert_eq!(entry.created_at, 10);
        assert_eq!(cache_total_bytes(&conn).expect("sum cache bytes"), 300);
    }

    #[test]
    fn deleting_photo_cascades_to_cache_entry() {
        let conn = connection();
        let photo_id = insert_test_photo(&conn, "/tmp/photo.jpg");
        record_cache_access(&conn, photo_id, "/cache/photo.jpg", 200, 10)
            .expect("record cache entry");

        delete_photo(&conn, photo_id).expect("delete photo");

        assert!(cache_entries(&conn).expect("read cache entries").is_empty());
    }

    #[test]
    fn photo_history_records_moves_renames_and_removals() {
        let conn = connection();
        let photo_id = insert_test_photo(&conn, "/tmp/photo.jpg");
        let folder_id = insert_folder(&conn, "destination", None).expect("insert folder");

        move_photo_location(
            &conn,
            photo_id,
            folder_id,
            "/tmp/destination/photo.jpg",
            "photo.jpg",
        )
        .expect("move photo location");
        rename_photo_location(
            &conn,
            photo_id,
            "/tmp/destination/renamed.jpg",
            "renamed.jpg",
        )
        .expect("rename photo location");
        delete_photo_with_history(&conn, photo_id, false, None).expect("remove photo");

        let history = fetch_photo_history(&conn).expect("fetch photo history");
        assert_eq!(history.len(), 3);
        assert_eq!(history[0].action, "remove");
        assert_eq!(
            history[0].old_path.as_deref(),
            Some("/tmp/destination/renamed.jpg")
        );
        assert_eq!(history[1].action, "rename");
        assert_eq!(history[1].file_name, "photo.jpg");
        assert_eq!(
            history[1].new_path.as_deref(),
            Some("/tmp/destination/renamed.jpg")
        );
        assert_eq!(history[2].action, "move");
        assert_eq!(history[2].old_path.as_deref(), Some("/tmp/photo.jpg"));
        assert_eq!(
            history[2].new_path.as_deref(),
            Some("/tmp/destination/photo.jpg")
        );
        assert_eq!(history[2].new_folder_id, Some(folder_id));
    }

    #[test]
    fn photo_history_location_supports_undo_and_redo() {
        let conn = connection();
        let photo_id = insert_test_photo(&conn, "/tmp/photo.jpg");
        let folder_id = insert_folder(&conn, "destination", None).expect("insert folder");
        move_photo_location(
            &conn,
            photo_id,
            folder_id,
            "/tmp/destination/photo.jpg",
            "photo.jpg",
        )
        .expect("move photo location");

        let history = next_photo_history_action(&conn, true)
            .expect("query undo action")
            .expect("undo action exists");
        apply_history_location(
            &conn,
            history.id,
            photo_id,
            "/tmp/photo.jpg",
            "photo.jpg",
            None,
            true,
        )
        .expect("undo photo move");
        assert_eq!(
            photo_path(&conn, photo_id)
                .expect("read photo path")
                .as_deref(),
            Some("/tmp/photo.jpg")
        );

        let history = next_photo_history_action(&conn, false)
            .expect("query redo action")
            .expect("redo action exists");
        apply_history_location(
            &conn,
            history.id,
            photo_id,
            "/tmp/destination/photo.jpg",
            "photo.jpg",
            Some(folder_id),
            false,
        )
        .expect("redo photo move");
        assert_eq!(
            photo_path(&conn, photo_id)
                .expect("read photo path")
                .as_deref(),
            Some("/tmp/destination/photo.jpg")
        );
    }

    #[test]
    fn removed_photo_history_restores_metadata_for_undo_and_redo() {
        let conn = connection();
        let photo_id = insert_test_photo(&conn, "/tmp/photo.jpg");
        set_photo_rating(&conn, photo_id, 4).expect("set photo rating");
        delete_photo_with_history(&conn, photo_id, false, None).expect("remove rated photo");

        let action = next_photo_history_action(&conn, true)
            .expect("query rated undo action")
            .expect("rated undo action exists");
        restore_photo_from_history(
            &conn,
            action.id,
            action.photo_id,
            action.old_path.as_deref().expect("old path"),
            action.old_folder_id,
            &action.file_name,
            action.original_path.as_deref().expect("original path"),
            action.dominant_color_lab.as_deref(),
            action.width,
            action.height,
            action.taken_at.as_deref(),
            action.file_size.expect("file size"),
            action.rating.expect("rating"),
        )
        .expect("restore removed photo");
        assert!(photo_path(&conn, photo_id)
            .expect("read restored photo path")
            .is_some());
        let rating: i64 = conn
            .query_row(
                "SELECT rating FROM photos WHERE id = ?",
                params![photo_id],
                |row| row.get(0),
            )
            .expect("read restored rating");
        assert_eq!(rating, 4);

        delete_photo_for_history_action(&conn, action.id, photo_id, false)
            .expect("redo photo removal");
        assert!(photo_path(&conn, photo_id)
            .expect("read removed photo path")
            .is_none());
    }

    #[test]
    fn disk_delete_history_keeps_trash_path_and_photo_metadata() {
        let conn = connection();
        let photo_id = insert_test_photo(&conn, "/tmp/photo.jpg");
        let trash_path = "/app-data/trash/photo.jpg";

        delete_photo_with_history(&conn, photo_id, true, Some(trash_path))
            .expect("delete photo to trash");
        let action = next_photo_history_action(&conn, true)
            .expect("query undo action")
            .expect("undo action exists");

        assert_eq!(action.action, "delete");
        assert_eq!(action.trash_path.as_deref(), Some(trash_path));
        assert_eq!(action.original_path.as_deref(), Some("/tmp/photo.jpg"));
        assert_eq!(action.file_size, Some(10));
    }

    fn insert_test_photo(conn: &Connection, path: &str) -> i64 {
        insert_photo(conn, path, path, "photo.jpg", 10).expect("insert photo")
    }

    #[test]
    fn assignment_respects_directory_boundaries() {
        let conn = connection();
        let folder_id = insert_folder(&conn, "foo", None).expect("insert folder");
        let inside_id = insert_test_photo(&conn, "/tmp/foo/photo.jpg");
        let sibling_id = insert_test_photo(&conn, "/tmp/foobar/photo.jpg");

        let changed = assign_photos_to_folder(&conn, folder_id, "/tmp/foo").expect("assign photos");

        assert_eq!(changed, 1);
        let inside_folder: Option<i64> = conn
            .query_row(
                "SELECT folder_id FROM photos WHERE id = ?",
                params![inside_id],
                |row| row.get(0),
            )
            .expect("read assigned photo");
        let sibling_folder: Option<i64> = conn
            .query_row(
                "SELECT folder_id FROM photos WHERE id = ?",
                params![sibling_id],
                |row| row.get(0),
            )
            .expect("read sibling photo");
        assert_eq!(inside_folder, Some(folder_id));
        assert_eq!(sibling_folder, None);
    }

    #[test]
    fn ensuring_a_source_is_idempotent() {
        let conn = connection();

        let first =
            ensure_folder_for_source(&conn, "Photos", None, "/tmp/photos").expect("ensure source");
        let second =
            ensure_folder_for_source(&conn, "Photos", None, "/tmp/photos").expect("ensure source");

        assert_eq!(first, second);
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM folders", [], |row| row.get(0))
            .expect("count folders");
        assert_eq!(count, 1);
    }

    #[test]
    fn ensuring_a_source_tree_persists_nested_folders_and_parents() {
        let conn = connection();
        let directories = vec![
            ("Root".to_string(), "/tmp/photos".to_string()),
            ("Trips".to_string(), "/tmp/photos/trips".to_string()),
            ("2025".to_string(), "/tmp/photos/trips/2025".to_string()),
        ];

        let root_id = ensure_folder_tree_for_source(&conn, "Photos", None, &directories)
            .expect("ensure folder tree");
        let folders = fetch_all_folders(&conn).expect("fetch folders");

        assert_eq!(folders.len(), 3);
        let trips = folders
            .iter()
            .find(|folder| folder.name == "Trips")
            .unwrap();
        let year = folders.iter().find(|folder| folder.name == "2025").unwrap();
        assert_eq!(trips.parent_folder_id, Some(root_id));
        assert_eq!(year.parent_folder_id, Some(trips.id));

        let repeated_root = ensure_folder_tree_for_source(&conn, "Photos", None, &directories)
            .expect("ensure folder tree again");
        assert_eq!(repeated_root, root_id);
        assert_eq!(fetch_all_folders(&conn).expect("fetch folders").len(), 3);
    }

    #[test]
    fn folder_tree_assignment_places_photos_in_their_directories() {
        let conn = connection();
        let root_id = insert_folder(&conn, "Photos", None).expect("insert root");
        let child_id = insert_folder(&conn, "Trips", Some(root_id)).expect("insert child");
        let grandchild_id =
            insert_folder(&conn, "2025", Some(child_id)).expect("insert grandchild");
        add_folder_source(&conn, root_id, "/tmp/photos").expect("add root source");
        add_folder_source(&conn, child_id, "/tmp/photos/trips").expect("add child source");
        add_folder_source(&conn, grandchild_id, "/tmp/photos/trips/2025")
            .expect("add grandchild source");
        let root_photo = insert_test_photo(&conn, "/tmp/photos/root.jpg");
        let child_photo = insert_test_photo(&conn, "/tmp/photos/trips/child.jpg");
        let grandchild_photo = insert_test_photo(&conn, "/tmp/photos/trips/2025/grandchild.jpg");
        conn.execute(
            "UPDATE photos SET folder_id = ? WHERE id IN (?, ?, ?)",
            params![root_id, root_photo, child_photo, grandchild_photo],
        )
        .expect("simulate legacy root assignments");

        assign_photos_to_folder_tree(&conn, root_id).expect("assign folder tree photos");

        let folder_for = |photo_id| {
            conn.query_row(
                "SELECT folder_id FROM photos WHERE id = ?",
                params![photo_id],
                |row| row.get::<_, Option<i64>>(0),
            )
            .expect("read photo folder")
        };
        assert_eq!(folder_for(root_photo), Some(root_id));
        assert_eq!(folder_for(child_photo), Some(child_id));
        assert_eq!(folder_for(grandchild_photo), Some(grandchild_id));
    }

    #[test]
    fn deleting_a_folder_cascades_its_sources() {
        let conn = connection();
        let folder_id = insert_folder(&conn, "Photos", None).expect("insert folder");
        add_folder_source(&conn, folder_id, "/tmp/photos").expect("add source");

        delete_folder(&conn, folder_id).expect("delete folder");

        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM folder_sources", [], |row| row.get(0))
            .expect("count sources");
        assert_eq!(count, 0);
    }

    #[test]
    fn detects_invalid_hierarchy_cycles() {
        let conn = connection();
        let root = insert_folder(&conn, "Root", None).expect("insert root");
        let child = insert_folder(&conn, "Child", Some(root)).expect("insert child");
        let grandchild =
            insert_folder(&conn, "Grandchild", Some(child)).expect("insert grandchild");

        assert!(folder_is_descendant(&conn, root, grandchild).expect("check descendant"));
        assert!(!folder_is_descendant(&conn, grandchild, root).expect("check ancestor"));
    }

    #[test]
    fn renaming_a_folder_source_updates_photo_paths() {
        let conn = connection();
        let folder_id = insert_folder(&conn, "Before", None).expect("insert folder");
        add_folder_source(&conn, folder_id, "/tmp/before").expect("add source");
        let photo_id = insert_test_photo(&conn, "/tmp/before/photo.jpg");
        update_photo_location(
            &conn,
            photo_id,
            folder_id,
            "/tmp/before/photo.jpg",
            "photo.jpg",
        )
        .expect("assign photo");
        let folder = folder_by_id(&conn, folder_id)
            .expect("read folder")
            .expect("folder exists");

        rename_folder_and_source(&conn, &folder, "After", "/tmp/before", "/tmp/after")
            .expect("rename folder source");

        assert_eq!(
            photo_path(&conn, photo_id)
                .expect("read photo path")
                .as_deref(),
            Some("/tmp/after/photo.jpg")
        );
        assert_eq!(
            first_folder_source(&conn, folder_id)
                .expect("read source")
                .as_deref(),
            Some("/tmp/after")
        );
        assert_eq!(
            folder_by_id(&conn, folder_id)
                .expect("read folder")
                .expect("folder exists")
                .name,
            "After"
        );
    }

    #[test]
    fn renaming_a_folder_source_updates_descendant_sources() {
        let conn = connection();
        let root_id = insert_folder(&conn, "Before", None).expect("insert root");
        let child_id = insert_folder(&conn, "Child", Some(root_id)).expect("insert child");
        add_folder_source(&conn, root_id, "/tmp/before").expect("add root source");
        add_folder_source(&conn, child_id, "/tmp/before/child").expect("add child source");
        let root = folder_by_id(&conn, root_id)
            .expect("read root")
            .expect("root exists");

        rename_folder_and_source(&conn, &root, "After", "/tmp/before", "/tmp/after")
            .expect("rename folder source");

        assert_eq!(
            first_folder_source(&conn, root_id)
                .expect("read root source")
                .as_deref(),
            Some("/tmp/after")
        );
        assert_eq!(
            first_folder_source(&conn, child_id)
                .expect("read child source")
                .as_deref(),
            Some("/tmp/after/child")
        );
    }

    #[test]
    fn removes_stale_path_conflicts_before_a_move() {
        let conn = connection();
        let folder_id = insert_folder(&conn, "Target", None).expect("insert folder");
        let moving_id = insert_test_photo(&conn, "/tmp/source/photo.jpg");
        let stale_id = insert_test_photo(&conn, "/tmp/target/photo.jpg");

        let removed = move_photo_location(
            &conn,
            moving_id,
            folder_id,
            "/tmp/target/photo.jpg",
            "photo.jpg",
        )
        .expect("update moved photo and remove stale conflict");

        assert_eq!(removed, Some(stale_id));
        assert_eq!(
            photo_path(&conn, moving_id)
                .expect("read moved photo")
                .as_deref(),
            Some("/tmp/target/photo.jpg")
        );
        assert_eq!(photo_path(&conn, stale_id).expect("read stale photo"), None);
    }

    #[test]
    fn failed_photo_location_update_does_not_remove_conflicting_record() {
        let conn = connection();
        let folder_id = insert_folder(&conn, "Target", None).expect("insert folder");
        let stale_id = insert_test_photo(&conn, "/tmp/target/photo.jpg");

        assert!(
            move_photo_location(&conn, 999, folder_id, "/tmp/target/photo.jpg", "photo.jpg")
                .is_err()
        );
        assert_eq!(
            photo_path(&conn, stale_id)
                .expect("read conflicting photo")
                .as_deref(),
            Some("/tmp/target/photo.jpg")
        );
    }
}
