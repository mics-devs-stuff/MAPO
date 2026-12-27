use crate::models::ScanResult;
use crate::{db, filesystem};
use rusqlite::Connection;
use std::path::Path;
use walkdir::WalkDir;

const SUPPORTED_EXT: &[&str] = &["jpg", "jpeg", "png", "webp", "tiff", "tif"];

pub fn scan_roots<F>(
    paths: Vec<String>,
    conn: &Connection,
    progress: F,
) -> Result<ScanResult, String>
where
    F: Fn(usize, usize, &str),
{
    let (all_files, mut errors) = collect_supported_files(&paths);
    let total = all_files.len();
    let mut new_photos = 0usize;
    let mut skipped = 0usize;

    for (idx, (path, file_name, size)) in all_files.iter().enumerate() {
        progress(idx + 1, total, file_name);

        match db::photo_exists(conn, path) {
            Ok(true) => skipped += 1,
            Ok(false) => match db::insert_photo(conn, path, path, file_name, *size as i64) {
                Ok(photo_id) => {
                    new_photos += 1;
                    if let Ok((width, height)) = image::image_dimensions(path) {
                        if let Err(e) = db::update_photo_dimensions(conn, photo_id, width, height) {
                            errors.push(format!("metadata update failed {path}: {e}"));
                        }
                    } else {
                        errors.push(format!("cannot read image dimensions {path}"));
                    }
                }
                Err(e) => errors.push(format!("{}: {}", path, e)),
            },
            Err(e) => errors.push(format!("check failed {}: {}", path, e)),
        }
    }

    Ok(ScanResult {
        total_files: total,
        new_photos,
        skipped_duplicates: skipped,
        errors,
    })
}

fn collect_supported_files(paths: &[String]) -> (Vec<(String, String, u64)>, Vec<String>) {
    let mut all_files = Vec::new();
    let mut errors = Vec::new();

    for root in paths {
        for entry in WalkDir::new(root).follow_links(false) {
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    let path = error
                        .path()
                        .map(|path| path.display().to_string())
                        .unwrap_or_else(|| root.clone());
                    errors.push(format!("filesystem traversal failed {path}: {error}"));
                    continue;
                }
            };

            let path = entry.path();
            if !entry.file_type().is_file() || !is_supported_image(path) {
                continue;
            }

            let size = match entry.metadata() {
                Ok(metadata) => metadata.len(),
                Err(error) => {
                    errors.push(format!(
                        "metadata lookup failed {}: {error}",
                        path.display()
                    ));
                    continue;
                }
            };
            let file_name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| "unknown".to_string());

            let normalized =
                filesystem::normalize_existing_path(path).unwrap_or_else(|_| path.to_path_buf());
            all_files.push((normalized.to_string_lossy().into_owned(), file_name, size));
        }
    }

    (all_files, errors)
}

pub fn is_supported_image(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| extension.to_lowercase())
        .unwrap_or_default();

    SUPPORTED_EXT.contains(&ext.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgb};
    use std::fs;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn test_dir() -> PathBuf {
        let suffix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock should be after Unix epoch")
            .as_nanos();
        std::env::temp_dir().join(format!("mappo-scan-{suffix}"))
    }

    fn connection() -> Connection {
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
            );",
        )
        .expect("create photos table");
        conn
    }

    #[test]
    fn recognizes_supported_extensions_case_insensitively() {
        assert!(is_supported_image(Path::new("photo.JPG")));
        assert!(is_supported_image(Path::new("photo.webp")));
        assert!(!is_supported_image(Path::new("notes.txt")));
    }

    #[test]
    fn scans_images_and_skips_duplicate_paths() {
        let root = test_dir();
        fs::create_dir_all(&root).expect("create test directory");
        let image_path = root.join("sample.png");
        ImageBuffer::<Rgb<u8>, Vec<u8>>::from_pixel(4, 3, Rgb([20, 40, 60]))
            .save(&image_path)
            .expect("save test image");
        fs::write(root.join("ignore.txt"), b"not an image").expect("write text file");
        let conn = connection();
        let root_string = root.to_string_lossy().into_owned();

        let first =
            scan_roots(vec![root_string.clone()], &conn, |_, _, _| {}).expect("scan images");
        let second = scan_roots(vec![root_string], &conn, |_, _, _| {}).expect("rescan images");

        assert_eq!(first.total_files, 1);
        assert_eq!(first.new_photos, 1);
        assert_eq!(second.new_photos, 0);
        assert_eq!(second.skipped_duplicates, 1);
        fs::remove_dir_all(root).expect("remove test directory");
    }
}
