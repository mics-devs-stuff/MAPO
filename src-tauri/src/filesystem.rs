use std::fs;
use std::path::{Path, PathBuf};

pub fn normalize_existing_path(path: &Path) -> Result<PathBuf, String> {
    fs::canonicalize(path).map_err(|e| format!("cannot resolve {}: {e}", path.display()))
}

pub fn move_photo_with_verification(source: &Path, dest_dir: &Path) -> Result<PathBuf, String> {
    if !source.exists() {
        return Err("Source file not found".into());
    }
    fs::create_dir_all(dest_dir).map_err(|e| e.to_string())?;

    let file_name = source.file_name().ok_or("Invalid file name")?;
    let dest = dest_dir.join(file_name);
    let final_dest = unique_path(&dest);

    let source_size = fs::metadata(source)
        .map_err(|e| format!("cannot read {}: {e}", source.display()))?
        .len();

    match fs::rename(source, &final_dest) {
        Ok(()) => return Ok(final_dest),
        Err(error) if error.kind() == std::io::ErrorKind::CrossesDevices => {
            let copied_size = match fs::copy(source, &final_dest) {
                Ok(size) => size,
                Err(copy_error) => {
                    let message = format!(
                        "cannot copy {} to {}: {copy_error}",
                        source.display(),
                        final_dest.display()
                    );
                    return match fs::remove_file(&final_dest) {
                        Ok(()) => Err(message),
                        Err(cleanup_error)
                            if cleanup_error.kind() == std::io::ErrorKind::NotFound =>
                        {
                            Err(message)
                        }
                        Err(cleanup_error) => Err(format!(
                            "{message}; cannot remove incomplete copy {}: {cleanup_error}",
                            final_dest.display()
                        )),
                    };
                }
            };
            if copied_size != source_size {
                if let Err(cleanup_error) = fs::remove_file(&final_dest) {
                    return Err(format!(
                        "verification failed: size mismatch; cannot remove incomplete copy {}: {cleanup_error}",
                        final_dest.display()
                    ));
                }
                return Err("verification failed: size mismatch".into());
            }
            if let Err(remove_error) = fs::remove_file(source) {
                if let Err(cleanup_error) = fs::remove_file(&final_dest) {
                    return Err(format!(
                        "cannot remove source {} after copying: {remove_error}; \
                         rollback failed for {}: {cleanup_error}",
                        source.display(),
                        final_dest.display()
                    ));
                }
                return Err(format!(
                    "cannot remove source {} after copying: {remove_error}",
                    source.display()
                ));
            }
            return Ok(final_dest);
        }
        Err(error) => {
            return Err(format!(
                "cannot move {} to {}: {}",
                source.display(),
                final_dest.display(),
                operation_error_context(error)
            ));
        }
    }
}

pub fn move_photo_to_path(source: &Path, destination: &Path) -> Result<PathBuf, String> {
    if source == destination {
        return normalize_existing_path(source);
    }
    if destination.exists() {
        return Err(format!(
            "destination already exists: {}",
            destination.display()
        ));
    }
    let destination_dir = destination
        .parent()
        .ok_or_else(|| "destination has no parent directory".to_string())?;
    if !destination_dir.is_dir() {
        return Err(format!(
            "destination directory does not exist: {}",
            destination_dir.display()
        ));
    }
    let destination_name = destination
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "destination has an invalid file name".to_string())?;
    if source.parent() == Some(destination_dir) {
        return rename_item(source, destination_name);
    }

    let moved = move_photo_with_verification(source, destination_dir)?;
    if moved == destination {
        return Ok(moved);
    }
    match rename_item(&moved, destination_name) {
        Ok(path) => Ok(path),
        Err(error) => {
            let source_dir = source
                .parent()
                .ok_or_else(|| "source has no parent directory".to_string())?;
            let rollback = move_photo_with_verification(&moved, source_dir)?;
            if rollback.file_name() != source.file_name() {
                return Err(format!(
                    "{error}; rollback restored the file with an unexpected name at {}",
                    rollback.display()
                ));
            }
            Err(error)
        }
    }
}

pub fn copy_photo_with_verification(source: &Path, dest_dir: &Path) -> Result<PathBuf, String> {
    if !source.is_file() {
        return Err(format!("source file not found: {}", source.display()));
    }
    fs::create_dir_all(dest_dir).map_err(|e| e.to_string())?;

    let source = normalize_existing_path(source)?;
    let dest_dir = normalize_existing_path(dest_dir)?;
    if source.parent() == Some(dest_dir.as_path()) {
        return Ok(source);
    }

    let file_name = source.file_name().ok_or("invalid file name")?;
    let final_dest = unique_path(&dest_dir.join(file_name));
    let source_size = fs::metadata(&source).map_err(|e| e.to_string())?.len();
    fs::copy(&source, &final_dest).map_err(|e| e.to_string())?;
    let dest_size = fs::metadata(&final_dest).map_err(|e| e.to_string())?.len();

    if dest_size != source_size {
        let _ = fs::remove_file(&final_dest);
        return Err("verification failed: size mismatch".into());
    }

    Ok(final_dest)
}

pub fn rename_item(source: &Path, new_name: &str) -> Result<PathBuf, String> {
    let trimmed = new_name.trim();
    if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || Path::new(trimmed)
            .file_name()
            .and_then(|name| name.to_str())
            != Some(trimmed)
    {
        return Err("invalid name".to_string());
    }

    let source = normalize_existing_path(source)?;
    let destination = source.with_file_name(trimmed);
    if destination == source {
        return Ok(source);
    }
    if destination.exists() {
        return Err(format!(
            "destination already exists: {}",
            destination.display()
        ));
    }

    fs::rename(&source, &destination).map_err(|e| {
        format!(
            "cannot rename {} to {}: {}",
            source.display(),
            destination.display(),
            operation_error_context(e)
        )
    })?;
    normalize_existing_path(&destination)
}

fn operation_error_context(error: std::io::Error) -> String {
    if error.kind() == std::io::ErrorKind::PermissionDenied {
        #[cfg(target_os = "macos")]
        let guidance =
            "check macOS Privacy & Security > Files & Folders for MAPO and verify both folders are writable";
        #[cfg(not(target_os = "macos"))]
        let guidance = "verify the application can access both folders and that they are writable";
        format!("{error}; {guidance}")
    } else {
        error.to_string()
    }
}

fn unique_path(path: &Path) -> PathBuf {
    if !path.exists() {
        return path.to_path_buf();
    }
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("file");
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
    let parent = path.parent().unwrap_or_else(|| Path::new("."));

    for i in 1..=9999 {
        let new_name = if ext.is_empty() {
            format!("{} ({})", stem, i)
        } else {
            format!("{} ({}).{}", stem, i, ext)
        };
        let candidate = parent.join(new_name);
        if !candidate.exists() {
            return candidate;
        }
    }
    path.to_path_buf()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn test_dir(name: &str) -> PathBuf {
        let suffix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock should be after Unix epoch")
            .as_nanos();
        std::env::temp_dir().join(format!("mappo-{name}-{suffix}"))
    }

    #[test]
    fn moves_a_photo_and_preserves_its_bytes() {
        let root = test_dir("move");
        let source_dir = root.join("source");
        let target_dir = root.join("target");
        fs::create_dir_all(&source_dir).expect("create source directory");
        let source = source_dir.join("photo.jpg");
        fs::write(&source, b"test photo bytes").expect("write source");

        let moved = move_photo_with_verification(&source, &target_dir).expect("move photo");

        assert!(!source.exists());
        assert_eq!(
            fs::read(moved).expect("read moved photo"),
            b"test photo bytes"
        );
        fs::remove_dir_all(root).expect("remove test directory");
    }

    #[test]
    fn moves_a_photo_to_an_exact_path_for_history_restore() {
        let root = test_dir("history-move");
        let source_dir = root.join("source");
        let target_dir = root.join("target");
        fs::create_dir_all(&source_dir).expect("create source directory");
        fs::create_dir_all(&target_dir).expect("create target directory");
        let source = source_dir.join("new-name.jpg");
        let destination = target_dir.join("original-name.jpg");
        fs::write(&source, b"history photo bytes").expect("write source");

        let moved = move_photo_to_path(&source, &destination).expect("move photo");

        assert_eq!(
            moved,
            normalize_existing_path(&destination).expect("resolve destination")
        );
        assert!(!source.exists());
        assert_eq!(
            fs::read(&destination).expect("read moved photo"),
            b"history photo bytes"
        );
        fs::remove_dir_all(root).expect("remove test directory");
    }

    #[test]
    fn avoids_overwriting_an_existing_photo() {
        let root = test_dir("collision");
        let source_dir = root.join("source");
        let target_dir = root.join("target");
        fs::create_dir_all(&source_dir).expect("create source directory");
        fs::create_dir_all(&target_dir).expect("create target directory");
        let source = source_dir.join("photo.jpg");
        fs::write(&source, b"new").expect("write source");
        fs::write(target_dir.join("photo.jpg"), b"old").expect("write existing target");

        let moved = move_photo_with_verification(&source, &target_dir).expect("move photo");

        assert_eq!(
            moved.file_name().and_then(|name| name.to_str()),
            Some("photo (1).jpg")
        );
        assert_eq!(
            fs::read(target_dir.join("photo.jpg")).expect("read original"),
            b"old"
        );
        fs::remove_dir_all(root).expect("remove test directory");
    }

    #[test]
    fn copies_an_external_photo_without_deleting_the_source() {
        let root = test_dir("copy");
        let source_dir = root.join("source");
        let target_dir = root.join("target");
        fs::create_dir_all(&source_dir).expect("create source directory");
        let source = source_dir.join("photo.jpg");
        fs::write(&source, b"photo bytes").expect("write source");

        let copied = copy_photo_with_verification(&source, &target_dir).expect("copy photo");

        assert!(source.exists());
        assert_eq!(fs::read(copied).expect("read copied photo"), b"photo bytes");
        fs::remove_dir_all(root).expect("remove test directory");
    }

    #[test]
    fn renames_a_file_without_changing_its_contents() {
        let root = test_dir("rename");
        fs::create_dir_all(&root).expect("create test directory");
        let source = root.join("before.jpg");
        fs::write(&source, b"photo bytes").expect("write source");

        let renamed = rename_item(&source, "after.jpg").expect("rename file");

        assert!(!source.exists());
        assert_eq!(
            renamed.file_name().and_then(|name| name.to_str()),
            Some("after.jpg")
        );
        assert_eq!(
            fs::read(renamed).expect("read renamed file"),
            b"photo bytes"
        );
        fs::remove_dir_all(root).expect("remove test directory");
    }

    #[test]
    fn rejects_names_that_escape_the_parent_directory() {
        let root = test_dir("invalid-rename");
        fs::create_dir_all(&root).expect("create test directory");
        let source = root.join("photo.jpg");
        fs::write(&source, b"photo bytes").expect("write source");

        assert!(rename_item(&source, "../outside.jpg").is_err());
        assert!(source.exists());
        fs::remove_dir_all(root).expect("remove test directory");
    }
}
