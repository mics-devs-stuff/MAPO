use crate::{db, thumbnail};
use rusqlite::Connection;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const CACHE_BUDGET_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const RECENTLY_ACCESSED_SECS: i64 = 5 * 60;

#[derive(Default)]
pub struct CacheState {
    active_viewer_photos: Mutex<HashSet<i64>>,
}

impl CacheState {
    pub fn set_viewer_photo_active(&self, photo_id: i64, active: bool) -> Result<(), String> {
        let mut active_photos = self
            .active_viewer_photos
            .lock()
            .map_err(|error| format!("cache state lock error: {error}"))?;
        if active {
            active_photos.insert(photo_id);
        } else {
            active_photos.remove(&photo_id);
        }
        Ok(())
    }

    pub fn active_viewer_photos(&self) -> Result<HashSet<i64>, String> {
        self.active_viewer_photos
            .lock()
            .map(|photos| photos.clone())
            .map_err(|error| format!("cache state lock error: {error}"))
    }
}

#[derive(Clone)]
struct GeneratedPhoto {
    paths: [PathBuf; 2],
    preferred_path: PathBuf,
    size_bytes: u64,
}

fn photo_paths(cache_dir: &Path, photo_id: i64) -> [PathBuf; 2] {
    [
        cache_dir.join(format!("{photo_id}.jpg")),
        cache_dir.join("viewer").join(format!("{photo_id}.jpg")),
    ]
}

fn cache_path_aliases(path: &Path) -> Vec<String> {
    let mut aliases = vec![path.to_string_lossy().into_owned()];
    let canonical = std::fs::canonicalize(path).or_else(|_| {
        let parent = path.parent().ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::NotFound, "path has no parent")
        })?;
        let name = path.file_name().ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::NotFound, "path has no filename")
        })?;
        std::fs::canonicalize(parent).map(|parent| parent.join(name))
    });
    if let Ok(canonical) = canonical {
        let canonical = canonical.to_string_lossy().into_owned();
        if !aliases.contains(&canonical) {
            aliases.push(canonical);
        }
    }
    aliases
}

pub fn is_original_photo_path(conn: &Connection, path: &Path) -> Result<bool, String> {
    for alias in cache_path_aliases(path) {
        if db::photo_uses_path(conn, &alias).map_err(|error| error.to_string())? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn any_path_is_original(conn: &Connection, paths: &[PathBuf]) -> Result<bool, String> {
    for path in paths {
        if is_original_photo_path(conn, path)? {
            return Ok(true);
        }
    }
    Ok(false)
}

pub fn prepare_cache_directory(cache_dir: &Path, viewer: bool) -> Result<PathBuf, String> {
    create_safe_directory(cache_dir)?;
    if viewer {
        let viewer_dir = cache_dir.join("viewer");
        create_safe_directory(&viewer_dir)?;
        Ok(viewer_dir)
    } else {
        Ok(cache_dir.to_path_buf())
    }
}

fn create_safe_directory(path: &Path) -> Result<(), String> {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_dir() => Ok(()),
        Ok(_) => Err(format!(
            "refusing to use cache directory that is not a real directory: {}",
            path.display()
        )),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => std::fs::create_dir_all(path)
            .map_err(|error| format!("cannot create cache directory {}: {error}", path.display())),
        Err(error) => Err(format!(
            "cannot inspect cache directory {}: {error}",
            path.display()
        )),
    }
}

fn safe_cache_directories(cache_dir: &Path) -> Result<Vec<PathBuf>, String> {
    let root_metadata = match std::fs::symlink_metadata(cache_dir) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => {
            return Err(format!(
                "cannot inspect cache directory {}: {error}",
                cache_dir.display()
            ));
        }
    };
    if !root_metadata.file_type().is_dir() {
        return Err(format!(
            "refusing to clean cache path that is not a real directory: {}",
            cache_dir.display()
        ));
    }

    let mut directories = vec![cache_dir.to_path_buf()];
    let viewer_dir = cache_dir.join("viewer");
    match std::fs::symlink_metadata(&viewer_dir) {
        Ok(metadata) if metadata.file_type().is_dir() => directories.push(viewer_dir),
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(format!(
                "cannot inspect viewer cache directory {}: {error}",
                viewer_dir.display()
            ));
        }
    }
    Ok(directories)
}

fn discover_generated_photos(cache_dir: &Path) -> Result<BTreeMap<i64, GeneratedPhoto>, String> {
    let mut photos = BTreeMap::<i64, GeneratedPhoto>::new();
    for directory in safe_cache_directories(cache_dir)? {
        let entries = std::fs::read_dir(&directory).map_err(|error| {
            format!(
                "cannot read cache directory {}: {error}",
                directory.display()
            )
        })?;
        for entry in entries {
            let entry = entry.map_err(|error| {
                format!(
                    "cannot read cache entry in {}: {error}",
                    directory.display()
                )
            })?;
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            let Some(photo_id) = name
                .strip_suffix(".jpg")
                .and_then(|stem| stem.parse::<i64>().ok())
                .filter(|id| *id > 0)
            else {
                continue;
            };
            let metadata = match std::fs::symlink_metadata(&path) {
                Ok(metadata) if metadata.file_type().is_file() => metadata,
                Ok(_) => continue,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(error) => {
                    return Err(format!(
                        "cannot inspect cached image {}: {error}",
                        path.display()
                    ));
                }
            };
            let paths = photo_paths(cache_dir, photo_id);
            let photo = photos.entry(photo_id).or_insert_with(|| GeneratedPhoto {
                paths,
                preferred_path: path.clone(),
                size_bytes: 0,
            });
            if directory == cache_dir.join("viewer") {
                photo.preferred_path = path;
            }
            photo.size_bytes = photo.size_bytes.saturating_add(metadata.len());
        }
    }
    Ok(photos)
}

fn reconcile_entries(
    conn: &Connection,
    photos: &mut BTreeMap<i64, GeneratedPhoto>,
    now: i64,
) -> Result<(), String> {
    let existing = db::cache_entries(conn).map_err(|error| error.to_string())?;
    let mut orphan_ids = Vec::new();
    for (photo_id, photo) in photos.iter() {
        if any_path_is_original(conn, &photo.paths)? {
            continue;
        }
        if !db::photo_is_registered(conn, *photo_id).map_err(|error| error.to_string())? {
            if thumbnail::remove_photo_cache_files_if_idle(&photo.paths)?.is_some() {
                orphan_ids.push(*photo_id);
            }
            continue;
        }
        db::reconcile_cache_entry(
            conn,
            *photo_id,
            &photo.preferred_path.to_string_lossy(),
            photo.size_bytes,
            now,
        )
        .map_err(|error| error.to_string())?;
    }
    for photo_id in orphan_ids {
        photos.remove(&photo_id);
    }
    for entry in existing {
        if !photos.contains_key(&entry.photo_id) {
            db::delete_cache_entry(conn, entry.photo_id).map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

fn record_photo_access(
    conn: &Connection,
    cache_dir: &Path,
    photo_id: i64,
    accessed_path: &Path,
    now: i64,
) -> Result<(), String> {
    let paths = photo_paths(cache_dir, photo_id);
    if !paths.iter().any(|path| path == accessed_path) {
        return Err(format!(
            "generated cache path is outside MAPO's cache directory: {}",
            accessed_path.display()
        ));
    }
    for path in &paths {
        if is_original_photo_path(conn, path)? {
            return Err(format!(
                "cache path overlaps the photo library: {}",
                path.display()
            ));
        }
    }
    let _ = safe_cache_directories(cache_dir)?;
    let mut size_bytes = 0u64;
    for path in &paths {
        match std::fs::symlink_metadata(path) {
            Ok(metadata) if metadata.file_type().is_file() => {
                size_bytes = size_bytes.saturating_add(metadata.len());
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(format!(
                    "cannot inspect cached image {}: {error}",
                    path.display()
                ));
            }
        }
    }
    if size_bytes == 0 {
        return Err(format!(
            "generated cache image is missing for photo {photo_id}"
        ));
    }
    db::record_cache_access(
        conn,
        photo_id,
        &accessed_path.to_string_lossy(),
        size_bytes,
        now,
    )
    .map_err(|error| error.to_string())
}

pub fn record_generated_image_access(
    conn: &Connection,
    cache_dir: &Path,
    photo_id: i64,
    accessed_path: &Path,
    active_photos: &HashSet<i64>,
) -> Result<(), String> {
    let now = chrono::Utc::now().timestamp();
    record_photo_access(conn, cache_dir, photo_id, accessed_path, now)?;

    if db::cache_total_bytes(conn).map_err(|error| error.to_string())? > CACHE_BUDGET_BYTES {
        if let Err(error) =
            clean_generated_cache(cache_dir, conn, active_photos, Some(CACHE_BUDGET_BYTES))
        {
            eprintln!("generated cache cleanup failed: {error}");
        }
    }
    Ok(())
}

pub fn reclaimable_bytes(
    cache_dir: &Path,
    conn: &Connection,
    active_photos: &HashSet<i64>,
) -> Result<u64, String> {
    let mut photos = discover_generated_photos(cache_dir)?;
    let now = chrono::Utc::now().timestamp();
    reconcile_entries(conn, &mut photos, now)?;
    let entries = db::cache_entries(conn).map_err(|error| error.to_string())?;
    let mut total = 0u64;
    for entry in entries {
        if active_photos.contains(&entry.photo_id)
            || now.saturating_sub(entry.last_accessed) < RECENTLY_ACCESSED_SECS
        {
            continue;
        }
        if let Some(photo) = photos.get(&entry.photo_id) {
            if any_path_is_original(conn, &photo.paths)? {
                continue;
            }
            if !thumbnail::photo_cache_is_generating(&photo.paths) {
                total = total.saturating_add(photo.size_bytes);
            }
        }
    }
    Ok(total)
}

pub fn clean_generated_cache(
    cache_dir: &Path,
    conn: &Connection,
    active_photos: &HashSet<i64>,
    target_bytes: Option<u64>,
) -> Result<u64, String> {
    let mut photos = discover_generated_photos(cache_dir)?;
    let now = chrono::Utc::now().timestamp();
    reconcile_entries(conn, &mut photos, now)?;

    let mut entries = db::cache_entries(conn).map_err(|error| error.to_string())?;
    entries.sort_by_key(|entry| (entry.last_accessed, entry.photo_id));
    let mut total_bytes = photos
        .values()
        .fold(0u64, |total, photo| total.saturating_add(photo.size_bytes));
    let mut reclaimed = 0u64;

    for entry in entries {
        if target_bytes.is_some_and(|target| total_bytes <= target) {
            break;
        }
        if active_photos.contains(&entry.photo_id)
            || now.saturating_sub(entry.last_accessed) < RECENTLY_ACCESSED_SECS
        {
            continue;
        }
        if let Some(photo) = photos.get(&entry.photo_id) {
            if any_path_is_original(conn, &photo.paths)? {
                continue;
            }
        }
        if photos.get(&entry.photo_id).is_none() {
            continue;
        }
        let Some(photo) = photos.remove(&entry.photo_id) else {
            continue;
        };
        match thumbnail::remove_photo_cache_files_if_idle(&photo.paths) {
            Ok(Some(bytes)) => {
                db::delete_cache_entry(conn, entry.photo_id).map_err(|error| error.to_string())?;
                reclaimed = reclaimed.saturating_add(bytes);
                total_bytes = total_bytes.saturating_sub(bytes);
            }
            Ok(None) => {
                photos.insert(entry.photo_id, photo);
            }
            Err(error) => {
                photos.insert(entry.photo_id, photo);
                return Err(error);
            }
        }
    }
    Ok(reclaimed)
}

pub fn clean_at_startup(
    cache_dir: &Path,
    conn: &Connection,
    active_photos: &HashSet<i64>,
) -> Result<u64, String> {
    clean_generated_cache(cache_dir, conn, active_photos, Some(CACHE_BUDGET_BYTES))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static TEST_DIRECTORY_SEQUENCE: AtomicU64 = AtomicU64::new(0);

    fn test_directory() -> PathBuf {
        let suffix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock should be after Unix epoch")
            .as_nanos();
        let sequence = TEST_DIRECTORY_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "mappo-cache-{}-{suffix}-{sequence}",
            std::process::id()
        ))
    }

    fn test_db() -> Connection {
        let conn = Connection::open_in_memory().expect("open in-memory database");
        db::initialize_connection(&conn).expect("initialize test database");
        conn
    }

    fn add_photo(conn: &Connection, photo_id: i64) {
        conn.execute(
            "INSERT INTO photos (id, current_path, original_path, file_name, file_size)
             VALUES (?, ?, ?, ?, 10)",
            rusqlite::params![
                photo_id,
                format!("/library/{photo_id}.jpg"),
                format!("/library/{photo_id}.jpg"),
                format!("{photo_id}.jpg")
            ],
        )
        .expect("insert test photo");
    }

    #[test]
    fn clear_removes_only_old_generated_files_and_database_entries() {
        let root = test_directory();
        let cache_dir = root.join("cache").join("thumbnails");
        let viewer_dir = cache_dir.join("viewer");
        let library_dir = root.join("library");
        fs::create_dir_all(&viewer_dir).expect("create cache directories");
        fs::create_dir_all(&library_dir).expect("create library directory");
        let thumbnail_path = cache_dir.join("1.jpg");
        let viewer_path = viewer_dir.join("1.jpg");
        let original_path = library_dir.join("1.jpg");
        fs::write(&thumbnail_path, b"thumb").expect("write thumbnail cache");
        fs::write(&viewer_path, b"viewer").expect("write viewer cache");
        fs::write(&original_path, b"original").expect("write original photo");

        let conn = test_db();
        add_photo(&conn, 1);
        let old_access = chrono::Utc::now().timestamp() - RECENTLY_ACCESSED_SECS - 10;
        db::record_cache_access(
            &conn,
            1,
            viewer_path.to_str().expect("viewer path"),
            11,
            old_access,
        )
        .expect("record cache entry");

        let reclaimed = clean_generated_cache(&cache_dir, &conn, &HashSet::new(), None)
            .expect("clear generated cache");

        assert_eq!(reclaimed, 11);
        assert!(!thumbnail_path.exists());
        assert!(!viewer_path.exists());
        assert!(original_path.exists());
        assert!(db::cache_entries(&conn)
            .expect("read cache entries")
            .is_empty());
        fs::remove_dir_all(root).expect("remove test directory");
    }

    #[test]
    fn active_and_recent_images_are_not_reclaimed() {
        let root = test_directory();
        let cache_dir = root.join("thumbnails");
        fs::create_dir_all(&cache_dir).expect("create cache directory");
        let active_path = cache_dir.join("2.jpg");
        let recent_path = cache_dir.join("3.jpg");
        fs::write(&active_path, b"active").expect("write active thumbnail cache");
        fs::write(&recent_path, b"recent").expect("write recent thumbnail cache");

        let conn = test_db();
        add_photo(&conn, 2);
        add_photo(&conn, 3);
        let old_access = chrono::Utc::now().timestamp() - RECENTLY_ACCESSED_SECS - 10;
        db::record_cache_access(
            &conn,
            2,
            active_path.to_str().expect("active path"),
            6,
            old_access,
        )
        .expect("record active cache entry");
        db::record_cache_access(
            &conn,
            3,
            recent_path.to_str().expect("recent path"),
            6,
            chrono::Utc::now().timestamp(),
        )
        .expect("record recent cache entry");

        let active = HashSet::from([2]);
        let reclaimed =
            clean_generated_cache(&cache_dir, &conn, &active, None).expect("clear generated cache");

        assert_eq!(reclaimed, 0);
        assert!(active_path.exists());
        assert!(recent_path.exists());
        fs::remove_dir_all(root).expect("remove test directory");
    }

    #[test]
    fn budget_cleanup_evicts_least_recently_used_files_first() {
        let root = test_directory();
        let cache_dir = root.join("thumbnails");
        fs::create_dir_all(&cache_dir).expect("create cache directory");
        let oldest_path = cache_dir.join("4.jpg");
        let newest_path = cache_dir.join("5.jpg");
        fs::write(&oldest_path, b"old!").expect("write oldest cache");
        fs::write(&newest_path, b"newer").expect("write newer cache");

        let conn = test_db();
        add_photo(&conn, 4);
        add_photo(&conn, 5);
        let now = chrono::Utc::now().timestamp();
        db::record_cache_access(
            &conn,
            4,
            oldest_path.to_str().expect("oldest path"),
            4,
            now - RECENTLY_ACCESSED_SECS - 20,
        )
        .expect("record oldest cache entry");
        db::record_cache_access(
            &conn,
            5,
            newest_path.to_str().expect("newest path"),
            5,
            now - RECENTLY_ACCESSED_SECS - 10,
        )
        .expect("record newer cache entry");

        let reclaimed = clean_generated_cache(&cache_dir, &conn, &HashSet::new(), Some(5))
            .expect("run budget cleanup");

        assert_eq!(reclaimed, 4);
        assert!(!oldest_path.exists());
        assert!(newest_path.exists());
        fs::remove_dir_all(root).expect("remove test directory");
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_cache_root_is_never_cleaned() {
        let root = test_directory();
        let library_dir = root.join("library");
        fs::create_dir_all(&library_dir).expect("create library directory");
        let original_path = library_dir.join("3.jpg");
        fs::write(&original_path, b"original").expect("write original photo");
        let cache_link = root.join("thumbnails");
        std::os::unix::fs::symlink(&library_dir, &cache_link).expect("create cache symlink");
        let conn = test_db();
        add_photo(&conn, 3);

        assert!(clean_generated_cache(&cache_link, &conn, &HashSet::new(), None).is_err());
        assert!(original_path.exists());
        fs::remove_dir_all(root).expect("remove test directory");
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_viewer_cache_directory_does_not_touch_library_files() {
        let root = test_directory();
        let cache_dir = root.join("thumbnails");
        let library_dir = root.join("library");
        fs::create_dir_all(&cache_dir).expect("create cache directory");
        fs::create_dir_all(&library_dir).expect("create library directory");
        let thumbnail_path = cache_dir.join("6.jpg");
        let original_path = library_dir.join("6.jpg");
        fs::write(&thumbnail_path, b"thumb").expect("write thumbnail cache");
        fs::write(&original_path, b"original").expect("write original photo");
        std::os::unix::fs::symlink(&library_dir, cache_dir.join("viewer"))
            .expect("create viewer cache symlink");

        let conn = test_db();
        add_photo(&conn, 6);
        let old_access = chrono::Utc::now().timestamp() - RECENTLY_ACCESSED_SECS - 10;
        db::record_cache_access(
            &conn,
            6,
            thumbnail_path.to_str().expect("thumbnail path"),
            5,
            old_access,
        )
        .expect("record cache entry");

        let reclaimed = clean_generated_cache(&cache_dir, &conn, &HashSet::new(), None)
            .expect("clear generated cache");

        assert_eq!(reclaimed, 5);
        assert!(!thumbnail_path.exists());
        assert!(original_path.exists());
        fs::remove_dir_all(root).expect("remove test directory");
    }

    #[test]
    fn cache_cleaner_does_not_remove_registered_photo_paths() {
        let root = test_directory();
        let cache_dir = root.join("thumbnails");
        fs::create_dir_all(&cache_dir).expect("create cache directory");
        let library_path = cache_dir.join("7.jpg");
        fs::write(&library_path, b"photo").expect("write library photo");

        let conn = test_db();
        conn.execute(
            "INSERT INTO photos (id, current_path, original_path, file_name, file_size)
             VALUES (7, ?, ?, '7.jpg', 5)",
            rusqlite::params![
                library_path.to_string_lossy(),
                library_path.to_string_lossy()
            ],
        )
        .expect("register library photo");

        let reclaimed = clean_generated_cache(&cache_dir, &conn, &HashSet::new(), None)
            .expect("clear generated cache");

        assert_eq!(reclaimed, 0);
        assert!(library_path.exists());
        fs::remove_dir_all(root).expect("remove test directory");
    }
}
