use mappo_lib::thumbnail;
use rusqlite::{Connection, OpenFlags};
use std::collections::{HashMap, HashSet};
use std::env;
use std::path::{Path, PathBuf};

struct PhotoRecord {
    id: i64,
    current_path: PathBuf,
    file_name: String,
    folder_id: Option<i64>,
    file_size: i64,
}

fn main() {
    if let Err(error) = run() {
        eprintln!("Database integrity check failed: {error}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), String> {
    let mut db_path = match env::var_os("MAPO_DB_PATH") {
        Some(path) => PathBuf::from(path),
        None => default_db_path()?,
    };
    let mut thumbnail_cache = match env::var_os("MAPO_THUMBNAIL_CACHE") {
        Some(path) => PathBuf::from(path),
        None => default_thumbnail_cache()?,
    };

    let mut args = env::args_os().skip(1);
    while let Some(argument) = args.next() {
        match argument.to_str() {
            Some("--db") => {
                db_path = args
                    .next()
                    .map(PathBuf::from)
                    .ok_or_else(|| "--db requires a database path".to_string())?;
            }
            Some("--thumbnail-cache") => {
                thumbnail_cache = args
                    .next()
                    .map(PathBuf::from)
                    .ok_or_else(|| "--thumbnail-cache requires a directory".to_string())?;
            }
            Some("--help" | "-h") => {
                println!(
                    "Usage: npm run db:check [-- --db PATH] [--thumbnail-cache DIRECTORY]\n\
                     Defaults to MAPO's platform data and thumbnail-cache directories.\n\
                     This command is read-only."
                );
                return Ok(());
            }
            Some(unknown) => return Err(format!("unknown argument: {unknown}")),
            None => return Err("arguments must be valid UTF-8".to_string()),
        }
    }

    if !db_path.is_file() {
        return Err(format!(
            "database not found at {} (override with --db PATH or MAPO_DB_PATH)",
            db_path.display()
        ));
    }

    println!("Database: {}", db_path.display());
    println!("Thumbnail cache: {}", thumbnail_cache.display());
    let connection = Connection::open_with_flags(
        &db_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|error| format!("cannot open database {}: {error}", db_path.display()))?;
    connection
        .busy_timeout(std::time::Duration::from_secs(5))
        .map_err(|error| error.to_string())?;

    let mut issues = 0;
    issues += check_sqlite(&connection)?;
    issues += check_records(&connection, &thumbnail_cache)?;

    if issues == 0 {
        println!("Integrity check passed: no database, path, or thumbnail issues found.");
    } else {
        println!("Integrity check found {issues} issue(s). No data was changed.");
        std::process::exit(1);
    }
    Ok(())
}

fn check_sqlite(connection: &Connection) -> Result<usize, String> {
    let mut issues = 0;
    let mut integrity = connection
        .prepare("PRAGMA integrity_check")
        .map_err(|error| error.to_string())?;
    let results = integrity
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|error| error.to_string())?;
    for result in results {
        let result = result.map_err(|error| error.to_string())?;
        if result != "ok" {
            println!("DATABASE: {result}");
            issues += 1;
        }
    }

    let mut foreign_keys = connection
        .prepare("PRAGMA foreign_key_check")
        .map_err(|error| error.to_string())?;
    let violations = foreign_keys
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Option<i64>>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
            ))
        })
        .map_err(|error| error.to_string())?;
    for violation in violations {
        let (table, row_id, parent, key) = violation.map_err(|error| error.to_string())?;
        println!("FOREIGN KEY: {table} row {row_id:?} references missing {parent} (key {key})");
        issues += 1;
    }
    Ok(issues)
}

fn check_records(connection: &Connection, thumbnail_cache: &Path) -> Result<usize, String> {
    let mut issues = 0;
    let mut sources: HashMap<i64, Vec<PathBuf>> = HashMap::new();
    {
        let mut statement = connection
            .prepare("SELECT folder_id, source_path FROM folder_sources ORDER BY id")
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    PathBuf::from(row.get::<_, String>(1)?),
                ))
            })
            .map_err(|error| error.to_string())?;
        for row in rows {
            let (folder_id, source_path) = row.map_err(|error| error.to_string())?;
            match std::fs::metadata(&source_path) {
                Ok(metadata) if metadata.is_dir() => {}
                Ok(_) => {
                    println!(
                        "FOLDER SOURCE: folder {folder_id} is not a directory: {}",
                        source_path.display()
                    );
                    issues += 1;
                }
                Err(error) => {
                    println!(
                        "FOLDER SOURCE: folder {folder_id} cannot access {}: {error}",
                        source_path.display()
                    );
                    issues += 1;
                }
            }
            sources.entry(folder_id).or_default().push(source_path);
        }
    }

    let photos = {
        let mut statement = connection
            .prepare(
                "SELECT id, current_path, file_name, folder_id, file_size
                 FROM photos ORDER BY id",
            )
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map([], |row| {
                Ok(PhotoRecord {
                    id: row.get(0)?,
                    current_path: PathBuf::from(row.get::<_, String>(1)?),
                    file_name: row.get(2)?,
                    folder_id: row.get(3)?,
                    file_size: row.get(4)?,
                })
            })
            .map_err(|error| error.to_string())?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| error.to_string())?
    };

    let known_ids: HashSet<i64> = photos.iter().map(|photo| photo.id).collect();
    let mut missing_thumbnails = 0;
    let mut unreadable_thumbnails = 0;
    for photo in &photos {
        match std::fs::metadata(&photo.current_path) {
            Ok(metadata) if metadata.is_file() => {
                if let Some(name) = photo.current_path.file_name() {
                    if name.to_string_lossy() != photo.file_name {
                        println!(
                            "PHOTO NAME: id {} stores {:?}, path ends in {:?}: {}",
                            photo.id,
                            photo.file_name,
                            name.to_string_lossy(),
                            photo.current_path.display()
                        );
                        issues += 1;
                    }
                }
                if i64::try_from(metadata.len()).ok() != Some(photo.file_size) {
                    println!(
                        "PHOTO SIZE: id {} stores {} bytes; file has {}: {}",
                        photo.id,
                        photo.file_size,
                        metadata.len(),
                        photo.current_path.display()
                    );
                    issues += 1;
                }
            }
            Err(error) => {
                println!(
                    "PHOTO PATH: id {} cannot access {}: {error}",
                    photo.id,
                    photo.current_path.display()
                );
                issues += 1;
            }
            Ok(_) => {
                println!(
                    "PHOTO PATH: id {} is not a file: {}",
                    photo.id,
                    photo.current_path.display()
                );
                issues += 1;
            }
        }

        if let Some(folder_id) = photo.folder_id {
            match sources.get(&folder_id) {
                Some(folder_sources) if !folder_sources.is_empty() => {
                    let photo_path = std::fs::canonicalize(&photo.current_path)
                        .unwrap_or_else(|_| photo.current_path.clone());
                    let matches_source = folder_sources.iter().any(|source| {
                        let source =
                            std::fs::canonicalize(source).unwrap_or_else(|_| source.clone());
                        photo_path.starts_with(source)
                    });
                    if !matches_source {
                        println!(
                            "FOLDER MAPPING: photo id {} is not under any source for folder \
                             {folder_id}: {}",
                            photo.id,
                            photo.current_path.display()
                        );
                        issues += 1;
                    }
                }
                _ => {
                    println!(
                        "FOLDER MAPPING: photo id {} references folder {folder_id}, which has no filesystem source",
                        photo.id
                    );
                    issues += 1;
                }
            }
        }

        let thumbnail_path = thumbnail_cache.join(format!("{}.jpg", photo.id));
        if !thumbnail_path.is_file() {
            println!(
                "THUMBNAIL MISSING: photo id {}: {}",
                photo.id,
                thumbnail_path.display()
            );
            missing_thumbnails += 1;
            issues += 1;
        } else if !thumbnail::is_cache_current(&photo.current_path, &thumbnail_path) {
            println!(
                "THUMBNAIL INVALID OR STALE: photo id {}: {}",
                photo.id,
                thumbnail_path.display()
            );
            unreadable_thumbnails += 1;
            issues += 1;
        }
    }

    let mut orphaned_thumbnails = 0;
    match std::fs::read_dir(thumbnail_cache) {
        Ok(entries) => {
            for entry in entries {
                let entry = entry.map_err(|error| error.to_string())?;
                let path = entry.path();
                let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
                    continue;
                };
                let Ok(photo_id) = stem.parse::<i64>() else {
                    continue;
                };
                if !known_ids.contains(&photo_id) {
                    println!(
                        "THUMBNAIL ORPHANED: no database photo id {photo_id}: {}",
                        path.display()
                    );
                    orphaned_thumbnails += 1;
                    issues += 1;
                }
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(format!(
                "cannot inspect thumbnail cache {}: {error}",
                thumbnail_cache.display()
            ));
        }
    }

    println!(
        "Checked {} photo(s), {} folder source(s): {missing_thumbnails} missing thumbnail(s), \
         {unreadable_thumbnails} invalid/stale thumbnail(s), {orphaned_thumbnails} orphaned thumbnail(s).",
        photos.len(),
        sources.values().map(Vec::len).sum::<usize>()
    );
    Ok(issues)
}

fn default_db_path() -> Result<PathBuf, String> {
    #[cfg(target_os = "macos")]
    let base = env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| "HOME is not set; pass --db PATH".to_string())?
        .join("Library/Application Support");
    #[cfg(target_os = "windows")]
    let base = env::var_os("APPDATA")
        .map(PathBuf::from)
        .ok_or_else(|| "APPDATA is not set; pass --db PATH".to_string())?;
    #[cfg(target_os = "linux")]
    let base = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
        .ok_or_else(|| "HOME and XDG_DATA_HOME are not set; pass --db PATH".to_string())?;

    Ok(base.join("com.user.mapo").join("mappo.db"))
}

fn default_thumbnail_cache() -> Result<PathBuf, String> {
    #[cfg(target_os = "macos")]
    let base = env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| "HOME is not set; pass --thumbnail-cache DIRECTORY".to_string())?
        .join("Library/Caches");
    #[cfg(target_os = "windows")]
    let base = env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .ok_or_else(|| "LOCALAPPDATA is not set; pass --thumbnail-cache DIRECTORY".to_string())?;
    #[cfg(target_os = "linux")]
    let base = env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache")))
        .ok_or_else(|| {
            "HOME and XDG_CACHE_HOME are not set; pass --thumbnail-cache DIRECTORY".to_string()
        })?;

    Ok(base.join("com.user.mapo").join("thumbnails"))
}
