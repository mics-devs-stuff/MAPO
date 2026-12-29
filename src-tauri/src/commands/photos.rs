use crate::cache::{self, CacheState};
use crate::db::{DbState, PhotoHistoryAction};
use crate::models::{
    DroppedPath, DroppedPathKind, Folder, PhotoHistoryEntry, PhotoMeta, PositionedPhoto,
};
use crate::{color, filesystem, layout, scanner, thumbnail};
use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};
use rayon::prelude::*;
use serde::Deserialize;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, State};
use walkdir::WalkDir;

#[derive(Deserialize)]
pub struct FolderIdArgs {
    #[serde(alias = "folder_id", alias = "folderId")]
    pub folder_id: i64,
}

#[derive(Deserialize)]
pub struct CreateFolderArgs {
    pub name: String,
    #[serde(alias = "parent_folder_id", alias = "parentFolderId")]
    pub parent_folder_id: Option<i64>,
}

#[derive(Deserialize)]
pub struct EnsureFolderForSourceArgs {
    pub name: String,
    #[serde(alias = "parent_folder_id", alias = "parentFolderId")]
    pub parent_folder_id: Option<i64>,
    #[serde(alias = "source_path", alias = "sourcePath")]
    pub source_path: String,
}

#[derive(Deserialize)]
pub struct UpdateFolderArgs {
    #[serde(alias = "folder_id", alias = "folderId")]
    pub folder_id: i64,
    pub name: String,
    #[serde(alias = "parent_folder_id", alias = "parentFolderId")]
    pub parent_folder_id: Option<i64>,
}

#[derive(Deserialize)]
pub struct PhotoIdArgs {
    #[serde(alias = "photo_id", alias = "photoId")]
    pub photo_id: i64,
}

#[derive(Deserialize)]
pub struct SetFolderBadgeArgs {
    #[serde(alias = "folder_id", alias = "folderId")]
    pub folder_id: i64,
    #[serde(alias = "color_hex", alias = "colorHex")]
    pub color_hex: String,
    pub icon: String,
}

#[derive(Deserialize)]
pub struct FolderSourceArgs {
    #[serde(alias = "folder_id", alias = "folderId")]
    pub folder_id: i64,
    #[serde(alias = "source_path", alias = "sourcePath")]
    pub source_path: String,
}

#[derive(Deserialize)]
pub struct RemoveFolderSourceArgs {
    #[serde(alias = "folder_id", alias = "folderId")]
    pub folder_id: i64,
    #[serde(alias = "source_path", alias = "sourcePath")]
    pub source_path: String,
}

#[derive(Deserialize)]
pub struct ThumbnailArgs {
    #[serde(alias = "photo_id", alias = "photoId")]
    pub photo_id: i64,
}

#[derive(Deserialize)]
pub struct PhotoRatingArgs {
    #[serde(alias = "photo_id", alias = "photoId")]
    pub photo_id: i64,
    pub rating: i64,
}

#[derive(Deserialize)]
pub struct ViewerCacheActiveArgs {
    #[serde(alias = "photo_id", alias = "photoId")]
    pub photo_id: i64,
    pub active: bool,
}

#[derive(Deserialize)]
pub struct MovePhotoToFolderArgs {
    #[serde(alias = "photo_id", alias = "photoId")]
    pub photo_id: i64,
    #[serde(alias = "target_folder_id", alias = "targetFolderId")]
    pub target_folder_id: i64,
}

#[derive(Deserialize)]
pub struct DroppedPathsArgs {
    pub paths: Vec<String>,
}

#[derive(Deserialize)]
pub struct ImportExternalPhotosArgs {
    #[serde(alias = "folder_id", alias = "folderId")]
    pub folder_id: i64,
    pub paths: Vec<String>,
}

#[derive(Deserialize)]
pub struct RenamePhotoArgs {
    #[serde(alias = "photo_id", alias = "photoId")]
    pub photo_id: i64,
    #[serde(alias = "new_name", alias = "newName")]
    pub new_name: String,
}

#[derive(Deserialize)]
pub struct DeletePhotoArgs {
    #[serde(alias = "photo_id", alias = "photoId")]
    pub photo_id: i64,
    #[serde(alias = "delete_from_disk", alias = "deleteFromDisk")]
    pub delete_from_disk: bool,
}

#[derive(Deserialize)]
pub struct RenameFolderArgs {
    #[serde(alias = "folder_id", alias = "folderId")]
    pub folder_id: i64,
    #[serde(alias = "new_name", alias = "newName")]
    pub new_name: String,
    #[serde(alias = "rename_on_disk", alias = "renameOnDisk")]
    pub rename_on_disk: bool,
}

fn cache_dir(app: &AppHandle) -> PathBuf {
    let cache_dir = app.path().app_cache_dir().unwrap_or_else(|_| {
        eprintln!("cache directory unavailable; falling back to temp directory");
        std::env::temp_dir()
    });

    cache_dir.join("thumbnails")
}

fn remove_cached_photo_images(app: &AppHandle, photo_id: i64) {
    let cache_dir = cache_dir(app);
    let paths = [
        cache_dir.join(format!("{photo_id}.jpg")),
        cache_dir.join("viewer").join(format!("{photo_id}.jpg")),
    ];
    if let Err(error) = thumbnail::remove_photo_cache_files_if_idle(&paths) {
        eprintln!("failed to remove cached images for photo {photo_id}: {error}");
    }
}

fn is_protected_directory(path: &Path) -> bool {
    is_protected_directory_with_home(path, std::env::var_os("HOME").map(PathBuf::from))
}

fn is_protected_directory_with_home(path: &Path, home: Option<PathBuf>) -> bool {
    let Ok(canonical) = path.canonicalize() else {
        return true;
    };

    if canonical.parent().is_none() {
        return true;
    }

    let known_profile_parents: &[&str] = if cfg!(target_os = "macos") {
        &["/Users"]
    } else if cfg!(target_os = "windows") {
        &["C:\\Users"]
    } else {
        &["/home", "/root"]
    };
    if known_profile_parents.iter().any(|parent| {
        let parent = Path::new(parent);
        canonical == parent
            || canonical.starts_with(parent)
                && canonical.components().count() <= parent.components().count() + 1
    }) {
        return true;
    }

    let Some(home) = home else {
        return false;
    };
    let Ok(home) = home.canonicalize() else {
        return true;
    };
    canonical == home || home.starts_with(&canonical)
}

#[cfg(test)]
mod protected_directory_tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(name: &str) -> PathBuf {
        let suffix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("mapo-{name}-{suffix}"))
    }

    #[test]
    fn rejects_filesystem_root() {
        let root = if cfg!(target_os = "windows") {
            r"C:\"
        } else {
            "/"
        };
        assert!(is_protected_directory_with_home(Path::new(root), None));
    }

    #[test]
    fn rejects_home_and_its_parent() {
        let home = temp_dir("home");
        std::fs::create_dir_all(&home).unwrap();
        let parent = home.parent().unwrap();
        assert!(is_protected_directory_with_home(&home, Some(home.clone())));
        assert!(is_protected_directory_with_home(parent, Some(home.clone())));
        let _ = std::fs::remove_dir_all(&home);
    }
}

#[tauri::command]
pub async fn get_photos_metadata(state: State<'_, DbState>) -> Result<Vec<PhotoMeta>, String> {
    let conn = state.0.lock().map_err(|e| e.to_string())?;
    crate::db::fetch_all_photos(&conn).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_photo_history(
    state: State<'_, DbState>,
) -> Result<Vec<PhotoHistoryEntry>, String> {
    let conn = state.0.lock().map_err(|e| e.to_string())?;
    crate::db::fetch_photo_history(&conn).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn undo_photo_action(
    app: AppHandle,
    state: State<'_, DbState>,
) -> Result<PhotoHistoryEntry, String> {
    apply_photo_history_action(app, state, true).await
}

#[tauri::command]
pub async fn redo_photo_action(
    app: AppHandle,
    state: State<'_, DbState>,
) -> Result<PhotoHistoryEntry, String> {
    apply_photo_history_action(app, state, false).await
}

async fn apply_photo_history_action(
    app: AppHandle,
    state: State<'_, DbState>,
    undo: bool,
) -> Result<PhotoHistoryEntry, String> {
    let action = {
        let conn = state.0.lock().map_err(|error| error.to_string())?;
        crate::db::next_photo_history_action(&conn, undo)
            .map_err(|error| error.to_string())?
            .ok_or_else(|| {
                if undo {
                    "There are no photo actions to undo.".to_string()
                } else {
                    "There are no photo actions to redo.".to_string()
                }
            })?
    };

    match action.action.as_str() {
        "move" | "rename" => apply_history_location(&app, &state, &action, undo).await?,
        "remove" if undo => restore_removed_photo(&state, &action)?,
        "remove" => {
            let conn = state.0.lock().map_err(|error| error.to_string())?;
            crate::db::delete_photo_for_history_action(&conn, action.id, action.photo_id, false)
                .map_err(|error| error.to_string())?;
            remove_cached_photo_images(&app, action.photo_id);
        }
        "delete" if undo => restore_deleted_photo(&app, &state, &action).await?,
        "delete" => move_deleted_photo_to_trash(&app, &state, &action).await?,
        other => return Err(format!("unsupported photo history action: {other}")),
    }

    let conn = state.0.lock().map_err(|error| error.to_string())?;
    crate::db::fetch_photo_history(&conn)
        .map_err(|error| error.to_string())?
        .into_iter()
        .find(|entry| entry.id == action.id)
        .ok_or_else(|| format!("photo history entry {} disappeared", action.id))
}

async fn apply_history_location(
    app: &AppHandle,
    state: &State<'_, DbState>,
    action: &PhotoHistoryAction,
    undo: bool,
) -> Result<(), String> {
    let source = if undo {
        action.new_path.as_deref()
    } else {
        action.old_path.as_deref()
    }
    .ok_or_else(|| "history entry is missing its source path".to_string())?;
    let destination = if undo {
        action.old_path.as_deref()
    } else {
        action.new_path.as_deref()
    }
    .ok_or_else(|| "history entry is missing its destination path".to_string())?;
    let old_folder_id = if undo {
        action.old_folder_id
    } else {
        action.new_folder_id
    };
    let source_path = PathBuf::from(source);
    let destination_path = PathBuf::from(destination);
    if source_path != destination_path {
        let source_for_move = source_path.clone();
        let destination_for_move = destination_path.clone();
        tokio::task::spawn_blocking(move || {
            filesystem::move_photo_to_path(&source_for_move, &destination_for_move)
        })
        .await
        .map_err(|error| error.to_string())??;
    } else if !source_path.is_file() {
        return Err(format!("photo file is missing: {}", source_path.display()));
    }

    let file_name = destination_path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "history path has an invalid file name".to_string())?;
    let update = match state.0.lock() {
        Ok(conn) => crate::db::apply_history_location(
            &conn,
            action.id,
            action.photo_id,
            destination,
            file_name,
            old_folder_id,
            undo,
        )
        .map_err(|error| error.to_string()),
        Err(error) => Err(error.to_string()),
    };
    if let Err(error) = update {
        if source_path != destination_path {
            let rollback_source = destination_path;
            let rollback_destination = source_path.clone();
            let rollback = tokio::task::spawn_blocking(move || {
                filesystem::move_photo_to_path(&rollback_source, &rollback_destination)
            })
            .await
            .map_err(|rollback_error| rollback_error.to_string())?;
            if let Err(rollback_error) = rollback {
                return Err(format!(
                    "history database update failed: {error}; could not restore photo to {}: {rollback_error}",
                    source_path.display()
                ));
            }
        }
        return Err(error);
    }
    remove_cached_photo_images(app, action.photo_id);
    Ok(())
}

fn restore_removed_photo(
    state: &State<'_, DbState>,
    action: &PhotoHistoryAction,
) -> Result<(), String> {
    let path = action
        .old_path
        .as_deref()
        .ok_or_else(|| "history entry is missing the removed photo path".to_string())?;
    if !PathBuf::from(path).is_file() {
        return Err(format!(
            "photo file is missing and cannot be restored: {path}"
        ));
    }
    restore_photo_record(state, action, path)
}

async fn restore_deleted_photo(
    app: &AppHandle,
    state: &State<'_, DbState>,
    action: &PhotoHistoryAction,
) -> Result<(), String> {
    let trash_path = action
        .trash_path
        .as_deref()
        .ok_or_else(|| "this older disk deletion has no recoverable trash copy".to_string())?;
    let original_path = action
        .old_path
        .as_deref()
        .ok_or_else(|| "history entry is missing the deleted photo path".to_string())?;
    let source = PathBuf::from(trash_path);
    let destination = PathBuf::from(original_path);
    tokio::task::spawn_blocking({
        let source = source.clone();
        let destination = destination.clone();
        move || filesystem::move_photo_to_path(&source, &destination)
    })
    .await
    .map_err(|error| error.to_string())??;

    if let Err(error) = restore_photo_record(state, action, original_path) {
        let rollback_source = destination;
        let rollback_destination = source.clone();
        let rollback = tokio::task::spawn_blocking(move || {
            filesystem::move_photo_to_path(&rollback_source, &rollback_destination)
        })
        .await
        .map_err(|rollback_error| rollback_error.to_string())?;
        return match rollback {
            Ok(_) => Err(error),
            Err(rollback_error) => Err(format!(
                "{error}; could not return photo to trash at {}: {rollback_error}",
                source.display()
            )),
        };
    }
    remove_cached_photo_images(app, action.photo_id);
    Ok(())
}

fn restore_photo_record(
    state: &State<'_, DbState>,
    action: &PhotoHistoryAction,
    path: &str,
) -> Result<(), String> {
    let original_path = action
        .original_path
        .as_deref()
        .ok_or_else(|| "history entry has no photo metadata to restore".to_string())?;
    let file_size = action
        .file_size
        .ok_or_else(|| "history entry has no photo size to restore".to_string())?;
    let conn = state.0.lock().map_err(|error| error.to_string())?;
    crate::db::restore_photo_from_history(
        &conn,
        action.id,
        action.photo_id,
        path,
        action.old_folder_id,
        &action.file_name,
        original_path,
        action.dominant_color_lab.as_deref(),
        action.width,
        action.height,
        action.taken_at.as_deref(),
        file_size,
        action.rating.unwrap_or(0),
    )
    .map_err(|error| error.to_string())
}

async fn move_deleted_photo_to_trash(
    app: &AppHandle,
    state: &State<'_, DbState>,
    action: &PhotoHistoryAction,
) -> Result<(), String> {
    let original_path = action
        .old_path
        .as_deref()
        .ok_or_else(|| "history entry is missing the deleted photo path".to_string())?;
    let trash_path = action
        .trash_path
        .as_deref()
        .ok_or_else(|| "history entry has no recoverable trash path".to_string())?;
    let source = PathBuf::from(original_path);
    let destination = PathBuf::from(trash_path);
    tokio::task::spawn_blocking({
        let source = source.clone();
        let destination = destination.clone();
        move || filesystem::move_photo_to_path(&source, &destination)
    })
    .await
    .map_err(|error| error.to_string())??;

    let deletion = match state.0.lock() {
        Ok(conn) => {
            crate::db::delete_photo_for_history_action(&conn, action.id, action.photo_id, false)
                .map_err(|error| error.to_string())
        }
        Err(error) => Err(error.to_string()),
    };
    if let Err(error) = deletion {
        let rollback_source = destination;
        let rollback_destination = source.clone();
        let rollback = tokio::task::spawn_blocking(move || {
            filesystem::move_photo_to_path(&rollback_source, &rollback_destination)
        })
        .await
        .map_err(|rollback_error| rollback_error.to_string())?;
        return match rollback {
            Ok(_) => Err(error),
            Err(rollback_error) => Err(format!(
                "history database update failed: {error}; could not restore photo to {}: {rollback_error}",
                source.display()
            )),
        };
    }
    remove_cached_photo_images(app, action.photo_id);
    Ok(())
}

#[tauri::command]
pub async fn reconcile_library(app: AppHandle, state: State<'_, DbState>) -> Result<usize, String> {
    let photos = {
        let conn = state.0.lock().map_err(|e| e.to_string())?;
        crate::db::fetch_all_photos(&conn).map_err(|e| e.to_string())?
    };
    let missing_ids = tokio::task::spawn_blocking(move || {
        photos
            .into_iter()
            .filter_map(|photo| match std::fs::metadata(&photo.current_path) {
                Ok(metadata) if !metadata.is_file() => Some(photo.id),
                Ok(_) => None,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Some(photo.id),
                Err(_) => None,
            })
            .collect::<Vec<_>>()
    })
    .await
    .map_err(|e| e.to_string())?;

    if missing_ids.is_empty() {
        return Ok(0);
    }
    let conn = state.0.lock().map_err(|e| e.to_string())?;
    for photo_id in &missing_ids {
        crate::db::delete_photo(&conn, *photo_id).map_err(|e| e.to_string())?;
    }
    drop(conn);
    for photo_id in &missing_ids {
        remove_cached_photo_images(&app, *photo_id);
    }
    Ok(missing_ids.len())
}

#[tauri::command]
pub async fn inspect_dropped_paths(args: DroppedPathsArgs) -> Result<Vec<DroppedPath>, String> {
    tokio::task::spawn_blocking(move || {
        args.paths
            .into_iter()
            .map(|raw_path| {
                let raw = PathBuf::from(&raw_path);
                let normalized = filesystem::normalize_existing_path(&raw).unwrap_or(raw);
                let kind = if normalized.is_dir() {
                    DroppedPathKind::Directory
                } else if normalized.is_file() && scanner::is_supported_image(&normalized) {
                    DroppedPathKind::Photo
                } else {
                    DroppedPathKind::Unsupported
                };
                DroppedPath {
                    path: normalized.to_string_lossy().into_owned(),
                    kind,
                }
            })
            .collect()
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_thumbnail(
    app: AppHandle,
    state: State<'_, DbState>,
    args: ThumbnailArgs,
) -> Result<String, String> {
    let cache_root = cache_dir(&app);
    let source = {
        let conn = state.0.lock().map_err(|e| e.to_string())?;
        crate::db::photo_path(&conn, args.photo_id)
            .map_err(|e| e.to_string())?
            .map(PathBuf::from)
            .ok_or_else(|| format!("photo {} was not found", args.photo_id))?
    };

    let app_for_cache = app.clone();
    let photo_id = args.photo_id;
    let thumb_path = tokio::task::spawn_blocking(move || {
        let dir = cache::prepare_cache_directory(&cache_root, false)?;
        let path = dir.join(format!("{photo_id}.jpg"));
        let _generation = thumbnail::CacheGenerationGuard::new(&path);
        {
            let db_state = app_for_cache.state::<DbState>();
            let conn = db_state
                .0
                .lock()
                .map_err(|error| format!("database lock error: {error}"))?;
            if cache::is_original_photo_path(&conn, &path)? {
                return Err(format!(
                    "thumbnail cache path overlaps the photo library: {}",
                    path.display()
                ));
            }
        }
        let thumb_path = thumbnail::generate_thumbnail(&source, &dir, photo_id)?;
        let db_state = app_for_cache.state::<DbState>();
        let conn = db_state
            .0
            .lock()
            .map_err(|error| format!("database lock error: {error}"))?;
        let cache_state = app_for_cache.state::<CacheState>();
        let active_photos = cache_state.active_viewer_photos()?;
        cache::record_generated_image_access(
            &conn,
            &cache_root,
            photo_id,
            &thumb_path,
            &active_photos,
        )?;
        Ok::<_, String>(thumb_path)
    })
    .await
    .map_err(|e| e.to_string())??;

    Ok(thumb_path.to_string_lossy().to_string())
}

#[tauri::command]
pub async fn get_photo_viewer_image(
    app: AppHandle,
    state: State<'_, DbState>,
    args: ThumbnailArgs,
) -> Result<String, String> {
    let cache_root = cache_dir(&app);
    let source = {
        let conn = state.0.lock().map_err(|e| e.to_string())?;
        crate::db::photo_path(&conn, args.photo_id)
            .map_err(|e| e.to_string())?
            .map(PathBuf::from)
            .ok_or_else(|| format!("photo {} was not found", args.photo_id))?
    };
    let app_for_cache = app.clone();
    let photo_id = args.photo_id;
    let image_path = tokio::task::spawn_blocking(move || {
        let dir = cache::prepare_cache_directory(&cache_root, true)?;
        let path = dir.join(format!("{photo_id}.jpg"));
        let _generation = thumbnail::CacheGenerationGuard::new(&path);
        {
            let db_state = app_for_cache.state::<DbState>();
            let conn = db_state
                .0
                .lock()
                .map_err(|error| format!("database lock error: {error}"))?;
            if cache::is_original_photo_path(&conn, &path)? {
                return Err(format!(
                    "viewer cache path overlaps the photo library: {}",
                    path.display()
                ));
            }
        }
        let image_path = thumbnail::generate_viewer_image(&source, &dir, photo_id)?;
        let db_state = app_for_cache.state::<DbState>();
        let conn = db_state
            .0
            .lock()
            .map_err(|error| format!("database lock error: {error}"))?;
        let cache_state = app_for_cache.state::<CacheState>();
        let active_photos = cache_state.active_viewer_photos()?;
        cache::record_generated_image_access(
            &conn,
            &cache_root,
            photo_id,
            &image_path,
            &active_photos,
        )?;
        Ok::<_, String>(image_path)
    })
    .await
    .map_err(|e| e.to_string())??;

    Ok(image_path.to_string_lossy().to_string())
}

#[tauri::command]
pub async fn set_photo_rating(
    state: State<'_, DbState>,
    args: PhotoRatingArgs,
) -> Result<(), String> {
    if !(0..=5).contains(&args.rating) {
        return Err("photo rating must be between 0 and 5".to_string());
    }
    let conn = state.0.lock().map_err(|error| error.to_string())?;
    let updated = crate::db::set_photo_rating(&conn, args.photo_id, args.rating)
        .map_err(|error| error.to_string())?;
    if updated == 0 {
        return Err(format!("photo {} was not found", args.photo_id));
    }
    Ok(())
}

#[tauri::command]
pub async fn set_viewer_cache_photo_active(
    state: State<'_, CacheState>,
    args: ViewerCacheActiveArgs,
) -> Result<(), String> {
    if args.photo_id <= 0 {
        return Err("photo id must be positive".to_string());
    }
    state.set_viewer_photo_active(args.photo_id, args.active)
}

#[tauri::command]
pub async fn get_generated_cache_reclaimable_bytes(app: AppHandle) -> Result<u64, String> {
    let cache_root = cache_dir(&app);
    let app_for_cache = app.clone();
    tokio::task::spawn_blocking(move || {
        let db_state = app_for_cache.state::<DbState>();
        let conn = db_state
            .0
            .lock()
            .map_err(|error| format!("database lock error: {error}"))?;
        let cache_state = app_for_cache.state::<CacheState>();
        let active_photos = cache_state.active_viewer_photos()?;
        cache::reclaimable_bytes(&cache_root, &conn, &active_photos)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn clear_generated_cache(app: AppHandle) -> Result<u64, String> {
    let cache_root = cache_dir(&app);
    let app_for_cache = app.clone();
    tokio::task::spawn_blocking(move || {
        let db_state = app_for_cache.state::<DbState>();
        let conn = db_state
            .0
            .lock()
            .map_err(|error| format!("database lock error: {error}"))?;
        let cache_state = app_for_cache.state::<CacheState>();
        let active_photos = cache_state.active_viewer_photos()?;
        cache::clean_generated_cache(&cache_root, &conn, &active_photos, None)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn compute_color_layout(app: AppHandle) -> Result<Vec<PositionedPhoto>, String> {
    let app_clone = app.clone();

    let positions = tokio::task::spawn_blocking(move || {
        let db = app_clone.state::<DbState>();
        let conn = db.0.lock().map_err(|e| format!("db lock error: {}", e))?;
        let photos = crate::db::fetch_all_photos(&conn).map_err(|e| e.to_string())?;
        Ok::<_, String>(layout::compute_color_layout(&photos))
    })
    .await
    .map_err(|e| e.to_string())??;

    Ok(positions
        .into_iter()
        .map(|(id, (x, y))| PositionedPhoto { id, x, y })
        .collect())
}

#[tauri::command]
pub async fn get_folders(state: State<'_, DbState>) -> Result<Vec<Folder>, String> {
    let conn = state.0.lock().map_err(|e| e.to_string())?;
    crate::db::fetch_all_folders(&conn).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn create_folder(
    state: State<'_, DbState>,
    args: CreateFolderArgs,
) -> Result<i64, String> {
    let conn = state.0.lock().map_err(|e| e.to_string())?;
    crate::db::insert_folder(&conn, &args.name, args.parent_folder_id).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn ensure_folder_for_source(
    state: State<'_, DbState>,
    args: EnsureFolderForSourceArgs,
) -> Result<i64, String> {
    let source = filesystem::normalize_existing_path(&PathBuf::from(&args.source_path))?;
    if !source.is_dir() {
        return Err(format!("source is not a directory: {}", source.display()));
    }
    let root_name = args.name;
    let directories = tokio::task::spawn_blocking(move || {
        let mut directories = Vec::new();
        for entry in WalkDir::new(&source).follow_links(false) {
            let entry = entry.map_err(|error| error.to_string())?;
            if !entry.file_type().is_dir() {
                continue;
            }

            let path = filesystem::normalize_existing_path(entry.path())?;
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            directories.push((name, path.to_string_lossy().into_owned()));
        }
        Ok::<_, String>(directories)
    })
    .await
    .map_err(|error| error.to_string())??;

    let conn = state.0.lock().map_err(|e| e.to_string())?;
    crate::db::ensure_folder_tree_for_source(&conn, &root_name, args.parent_folder_id, &directories)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn update_folder(
    state: State<'_, DbState>,
    args: UpdateFolderArgs,
) -> Result<usize, String> {
    if args.parent_folder_id == Some(args.folder_id) {
        return Err("a folder cannot be its own parent".to_string());
    }
    let conn = state.0.lock().map_err(|e| e.to_string())?;
    if let Some(parent_id) = args.parent_folder_id {
        if crate::db::folder_is_descendant(&conn, args.folder_id, parent_id)
            .map_err(|e| e.to_string())?
        {
            return Err("a folder cannot be moved below one of its descendants".to_string());
        }
    }
    crate::db::update_folder(
        &conn,
        args.folder_id,
        args.name.trim(),
        args.parent_folder_id,
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn delete_folder(state: State<'_, DbState>, args: FolderIdArgs) -> Result<usize, String> {
    let conn = state.0.lock().map_err(|e| e.to_string())?;
    crate::db::delete_photos_in_folder_tree(&conn, args.folder_id).map_err(|e| e.to_string())?;
    crate::db::delete_folder(&conn, args.folder_id).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn set_folder_badge(
    state: State<'_, DbState>,
    args: SetFolderBadgeArgs,
) -> Result<(), String> {
    let conn = state.0.lock().map_err(|e| e.to_string())?;
    crate::db::update_folder_badge(&conn, args.folder_id, &args.color_hex, &args.icon)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_photos_in_folder(
    state: State<'_, DbState>,
    args: FolderIdArgs,
) -> Result<Vec<PhotoMeta>, String> {
    let conn = state.0.lock().map_err(|e| e.to_string())?;
    crate::db::get_photos_in_folder(&conn, args.folder_id).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn move_photo_to_folder(
    app: AppHandle,
    state: State<'_, DbState>,
    args: MovePhotoToFolderArgs,
) -> Result<String, String> {
    let (source, dest_dir) = {
        let conn = state.0.lock().map_err(|e| e.to_string())?;
        let source = crate::db::photo_path(&conn, args.photo_id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("photo {} was not found", args.photo_id))?;
        let destination = crate::db::first_folder_source(&conn, args.target_folder_id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("folder {} has no filesystem source", args.target_folder_id))?;
        (PathBuf::from(source), PathBuf::from(destination))
    };

    match std::fs::metadata(&source) {
        Ok(metadata) if metadata.is_file() => {}
        Ok(_) => return Err(format!("photo path is not a file: {}", source.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let conn = state.0.lock().map_err(|e| e.to_string())?;
            crate::db::delete_photo(&conn, args.photo_id).map_err(|e| e.to_string())?;
            drop(conn);
            remove_cached_photo_images(&app, args.photo_id);
            return Err(format!(
                "photo no longer exists and was removed from MAPO: {}",
                source.display()
            ));
        }
        Err(error) => {
            return Err(format!("cannot access photo {}: {error}", source.display()));
        }
    }

    let dest_dir = filesystem::normalize_existing_path(&dest_dir)?;
    let current_parent = source.parent().and_then(|path| path.canonicalize().ok());
    let (new_path, was_moved) = if current_parent.as_deref() == Some(dest_dir.as_path()) {
        (source.clone(), false)
    } else {
        let move_source = source.clone();
        (
            tokio::task::spawn_blocking(move || {
                filesystem::move_photo_with_verification(&move_source, &dest_dir)
            })
            .await
            .map_err(|e| e.to_string())??,
            true,
        )
    };

    let new_path = filesystem::normalize_existing_path(&new_path)?;
    let file_name = new_path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "moved photo has an invalid file name".to_string())?;
    let new_path_string = new_path.to_string_lossy().into_owned();
    let update_result = match state.0.lock() {
        Ok(conn) => crate::db::move_photo_location(
            &conn,
            args.photo_id,
            args.target_folder_id,
            &new_path_string,
            file_name,
        )
        .map_err(|e| e.to_string()),
        Err(error) => Err(error.to_string()),
    };
    let conflicting_id = match update_result {
        Ok(conflicting_id) => conflicting_id,
        Err(error) if was_moved => {
            let rollback_result = source
                .parent()
                .map(|parent| {
                    let moved_path = new_path.clone();
                    let parent = parent.to_path_buf();
                    tokio::task::spawn_blocking(move || {
                        filesystem::move_photo_with_verification(&moved_path, &parent)
                    })
                })
                .ok_or_else(|| "original photo path has no parent directory".to_string())?
                .await
                .map_err(|rollback_error| rollback_error.to_string())
                .and_then(|result| result);
            return match rollback_result {
                Ok(restored_path) if restored_path == source => Err(error),
                Ok(restored_path) => Err(format!(
                    "database update failed: {error}; photo was restored to unexpected path {}",
                    restored_path.display()
                )),
                Err(rollback_error) => Err(format!(
                    "database update failed: {error}; could not restore photo to {}: {rollback_error}",
                    source.display()
                )),
            };
        }
        Err(error) => return Err(error),
    };

    remove_cached_photo_images(&app, args.photo_id);
    if let Some(conflicting_id) = conflicting_id {
        remove_cached_photo_images(&app, conflicting_id);
    }
    Ok(new_path_string)
}

#[tauri::command]
pub async fn import_external_photos(
    state: State<'_, DbState>,
    args: ImportExternalPhotosArgs,
) -> Result<usize, String> {
    let folder_id = args.folder_id;
    let destination = {
        let conn = state.0.lock().map_err(|e| e.to_string())?;
        crate::db::first_folder_source(&conn, folder_id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("folder {folder_id} has no filesystem source"))?
    };
    let destination = filesystem::normalize_existing_path(&PathBuf::from(destination))?;
    let paths = args.paths;

    let imported = tokio::task::spawn_blocking(move || {
        let mut imported = Vec::with_capacity(paths.len());
        for raw_path in paths {
            let source = filesystem::normalize_existing_path(&PathBuf::from(&raw_path))?;
            if !source.is_file() || !scanner::is_supported_image(&source) {
                return Err(format!("unsupported photo: {}", source.display()));
            }

            let copied = filesystem::copy_photo_with_verification(&source, &destination)?;
            let copied = filesystem::normalize_existing_path(&copied)?;
            let file_size = i64::try_from(copied.metadata().map_err(|e| e.to_string())?.len())
                .map_err(|_| format!("photo is too large: {}", copied.display()))?;
            let dimensions = image::image_dimensions(&copied).ok();
            imported.push((source, copied, file_size, dimensions));
        }
        Ok::<_, String>(imported)
    })
    .await
    .map_err(|e| e.to_string())??;

    let conn = state.0.lock().map_err(|e| e.to_string())?;
    for (source, copied, file_size, dimensions) in &imported {
        let file_name = copied
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| format!("invalid file name: {}", copied.display()))?;
        let copied_path = copied.to_string_lossy();
        let original_path = source.to_string_lossy();
        let photo_id =
            crate::db::insert_photo(&conn, &copied_path, &original_path, file_name, *file_size)
                .map_err(|e| e.to_string())?;
        crate::db::update_photo_location(&conn, photo_id, folder_id, &copied_path, file_name)
            .map_err(|e| e.to_string())?;
        if let Some((width, height)) = dimensions {
            crate::db::update_photo_dimensions(&conn, photo_id, *width, *height)
                .map_err(|e| e.to_string())?;
        }
    }

    Ok(imported.len())
}

#[tauri::command]
pub async fn rename_photo(
    app: AppHandle,
    state: State<'_, DbState>,
    args: RenamePhotoArgs,
) -> Result<String, String> {
    if !scanner::is_supported_image(std::path::Path::new(args.new_name.trim())) {
        return Err("the renamed photo must keep a supported image extension".to_string());
    }
    let source = {
        let conn = state.0.lock().map_err(|e| e.to_string())?;
        crate::db::photo_path(&conn, args.photo_id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("photo {} was not found", args.photo_id))?
    };
    let source = PathBuf::from(source);
    let renamed = tokio::task::spawn_blocking({
        let new_name = args.new_name;
        let source = source.clone();
        move || filesystem::rename_item(&source, &new_name)
    })
    .await
    .map_err(|e| e.to_string())??;
    let file_name = renamed
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "renamed photo has an invalid file name".to_string())?;
    let renamed_string = renamed.to_string_lossy().into_owned();

    let update_result = match state.0.lock() {
        Ok(conn) => {
            crate::db::rename_photo_location(&conn, args.photo_id, &renamed_string, file_name)
                .map_err(|e| e.to_string())
        }
        Err(error) => Err(error.to_string()),
    };
    let conflicting_id = match update_result {
        Ok(conflicting_id) => conflicting_id,
        Err(error) => {
            return match std::fs::rename(&renamed, &source) {
                Ok(()) => Err(error),
                Err(rollback_error) => Err(format!(
                    "database update failed: {error}; could not restore photo to {}: {rollback_error}",
                    source.display()
                )),
            };
        }
    };
    if let Some(conflicting_id) = conflicting_id {
        remove_cached_photo_images(&app, conflicting_id);
    }
    Ok(renamed_string)
}

#[tauri::command]
pub async fn delete_photo(
    app: AppHandle,
    state: State<'_, DbState>,
    args: DeletePhotoArgs,
) -> Result<usize, String> {
    let path = {
        let conn = state.0.lock().map_err(|e| e.to_string())?;
        crate::db::photo_path(&conn, args.photo_id).map_err(|e| e.to_string())?
    };
    let Some(path) = path else {
        return Ok(0);
    };

    let trash_path = if args.delete_from_disk {
        let photo_id = args.photo_id;
        let trash_dir = app
            .path()
            .app_data_dir()
            .map_err(|error| format!("cannot resolve app data directory: {error}"))?
            .join("trash");
        tokio::fs::create_dir_all(&trash_dir)
            .await
            .map_err(|error| format!("cannot create app trash directory: {error}"))?;
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|error| error.to_string())?
            .as_nanos();
        let file_name = PathBuf::from(&path)
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| "photo has an invalid file name".to_string())?
            .to_string();
        let trash_dir_for_move = trash_dir.clone();
        let source = PathBuf::from(&path);
        let moved = tokio::task::spawn_blocking(move || {
            let filename = format!("{photo_id}-{timestamp}-{file_name}");
            let target = trash_dir_for_move.join(filename);
            filesystem::move_photo_to_path(&source, &target)
        })
        .await
        .map_err(|error| error.to_string())??;
        Some(moved.to_string_lossy().into_owned())
    } else {
        None
    };

    let deleted = match state.0.lock() {
        Ok(conn) => crate::db::delete_photo_with_history(
            &conn,
            args.photo_id,
            args.delete_from_disk,
            trash_path.as_deref(),
        )
        .map_err(|error| error.to_string()),
        Err(error) => Err(error.to_string()),
    };
    let deleted = match deleted {
        Ok(deleted) => deleted,
        Err(error) => {
            if let Some(trash_path) = trash_path {
                let source = PathBuf::from(trash_path);
                let destination = PathBuf::from(path);
                let destination_display = destination.display().to_string();
                let rollback = tokio::task::spawn_blocking(move || {
                    filesystem::move_photo_to_path(&source, &destination)
                })
                .await
                .map_err(|rollback_error| rollback_error.to_string())?;
                return match rollback {
                    Ok(_) => Err(format!(
                        "database update failed: {error}; photo was restored to its original path"
                    )),
                    Err(rollback_error) => Err(format!(
                        "database update failed: {error}; could not restore photo to {destination_display}: {rollback_error}"
                    )),
                };
            }
            return Err(error);
        }
    };
    if deleted > 0 {
        remove_cached_photo_images(&app, args.photo_id);
    }
    Ok(deleted)
}

#[tauri::command]
pub async fn rename_folder(
    state: State<'_, DbState>,
    args: RenameFolderArgs,
) -> Result<String, String> {
    let new_name = args.new_name.trim();
    if new_name.is_empty() {
        return Err("folder name cannot be empty".to_string());
    }
    let (folder, sources) = {
        let conn = state.0.lock().map_err(|e| e.to_string())?;
        let folder = crate::db::folder_by_id(&conn, args.folder_id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("folder {} was not found", args.folder_id))?;
        let sources =
            crate::db::get_folder_sources(&conn, args.folder_id).map_err(|e| e.to_string())?;
        (folder, sources)
    };

    if !args.rename_on_disk {
        let conn = state.0.lock().map_err(|e| e.to_string())?;
        crate::db::update_folder(&conn, folder.id, new_name, folder.parent_folder_id)
            .map_err(|e| e.to_string())?;
        return Ok(new_name.to_string());
    }
    if sources.len() != 1 {
        return Err("filesystem rename requires exactly one linked source".to_string());
    }

    let old_source = filesystem::normalize_existing_path(&PathBuf::from(&sources[0]))?;
    if is_protected_directory(&old_source) {
        return Err("refusing to rename a protected directory".to_string());
    }
    let renamed = tokio::task::spawn_blocking({
        let old_source = old_source.clone();
        let new_name = new_name.to_string();
        move || filesystem::rename_item(&old_source, &new_name)
    })
    .await
    .map_err(|e| e.to_string())??;
    let renamed_string = renamed.to_string_lossy().into_owned();
    let old_source_string = old_source.to_string_lossy().into_owned();

    let conn = state.0.lock().map_err(|e| e.to_string())?;
    if let Err(error) = crate::db::rename_folder_and_source(
        &conn,
        &folder,
        new_name,
        &old_source_string,
        &renamed_string,
    ) {
        return match std::fs::rename(&renamed, &old_source) {
            Ok(()) => Err(error.to_string()),
            Err(rollback_error) => Err(format!(
                "database update failed: {error}; could not restore folder to {}: {rollback_error}",
                old_source.display()
            )),
        };
    }
    Ok(renamed_string)
}

#[tauri::command]
pub async fn delete_folder_from_disk(
    state: State<'_, DbState>,
    args: FolderIdArgs,
) -> Result<usize, String> {
    let sources = {
        let conn = state.0.lock().map_err(|e| e.to_string())?;
        crate::db::get_recursive_folder_sources(&conn, args.folder_id).map_err(|e| e.to_string())?
    };
    if sources.is_empty() {
        return Err("folder has no linked filesystem source".to_string());
    }

    let mut top_level_sources: Vec<PathBuf> = Vec::new();
    for source in sources {
        let path = PathBuf::from(source);
        let normalized = filesystem::normalize_existing_path(&path)?;
        if is_protected_directory(&normalized) {
            return Err(format!(
                "refusing to delete protected directory {}",
                normalized.display()
            ));
        }
        if !top_level_sources
            .iter()
            .any(|parent| normalized.starts_with(parent))
        {
            top_level_sources.push(normalized);
        }
    }

    tokio::task::spawn_blocking(move || {
        for source in top_level_sources {
            match std::fs::remove_dir_all(&source) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => {
                    return Err(format!("cannot delete {}: {error}", source.display()));
                }
            }
        }
        Ok::<(), String>(())
    })
    .await
    .map_err(|e| e.to_string())??;

    let conn = state.0.lock().map_err(|e| e.to_string())?;
    crate::db::delete_photos_in_folder_tree(&conn, args.folder_id).map_err(|e| e.to_string())?;
    crate::db::delete_folder(&conn, args.folder_id).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn delete_photo_record(
    app: AppHandle,
    state: State<'_, DbState>,
    args: PhotoIdArgs,
) -> Result<usize, String> {
    let conn = state.0.lock().map_err(|e| e.to_string())?;
    let deleted = crate::db::delete_photo_with_history(&conn, args.photo_id, false, None)
        .map_err(|e| e.to_string())?;
    drop(conn);
    if deleted > 0 {
        remove_cached_photo_images(&app, args.photo_id);
    }
    Ok(deleted)
}

#[tauri::command]
pub async fn extract_colors_for_all(
    app: AppHandle,
    state: State<'_, DbState>,
) -> Result<usize, String> {
    let photos = {
        let conn = state.0.lock().map_err(|e| e.to_string())?;
        crate::db::fetch_all_photos(&conn).map_err(|e| e.to_string())?
    };

    let app_clone = app.clone();
    let photos_with_labs: Vec<(i64, [f32; 3])> = tokio::task::spawn_blocking(move || {
        photos
            .into_par_iter()
            .filter_map(|p| {
                let path = std::path::Path::new(&p.current_path);
                if !path.exists() {
                    return None;
                }
                color::extract_dominant_color_lab(path)
                    .map(|lab| (p.id, lab))
                    .ok()
            })
            .collect()
    })
    .await
    .map_err(|e| e.to_string())?;

    let count = photos_with_labs.len();
    tokio::task::spawn_blocking(move || {
        let db = app_clone.state::<DbState>();
        let conn = db.0.lock().map_err(|err| format!("db lock error: {err}"))?;

        for (photo_id, lab) in photos_with_labs {
            crate::db::update_photo_color(&conn, photo_id, lab)
                .map_err(|err| format!("failed to update photo color {photo_id}: {err}"))?;
        }

        Ok::<(), String>(())
    })
    .await
    .map_err(|e| e.to_string())??;

    Ok(count)
}

#[tauri::command]
pub async fn generate_fake_photos(
    state: State<'_, DbState>,
    count: usize,
) -> Result<usize, String> {
    let mut rng = StdRng::seed_from_u64(42);
    let conn = state.0.lock().map_err(|e| e.to_string())?;

    for i in 0..count {
        let r: u8 = rng.random();
        let g: u8 = rng.random();
        let b: u8 = rng.random();
        let path = format!("/fake/photos/img_{:06}.jpg", i);
        let name = format!("img_{:06}.jpg", i);
        let file_size = 1024i64 * (rng.random::<i64>() % 5000 + 500);
        let dominant_color = format!(
            "{},{},{}",
            (r as f32) / 255.0 * 100.0,
            g as f32 - 128.0,
            b as f32 - 128.0
        );

        conn.execute(
            "INSERT OR IGNORE INTO photos (current_path, original_path, file_name, file_size, dominant_color_lab) VALUES (?, ?, ?, ?, ?)",
            rusqlite::params![path, path, name, file_size, dominant_color],
        )
        .map_err(|err| format!("failed to insert fake photo {i}: {err}"))?;
    }
    Ok(count)
}

#[tauri::command]
pub async fn add_folder_source(
    state: State<'_, DbState>,
    args: FolderSourceArgs,
) -> Result<i64, String> {
    let source = filesystem::normalize_existing_path(&PathBuf::from(&args.source_path))?;
    if !source.is_dir() {
        return Err(format!("source is not a directory: {}", source.display()));
    }
    let source = source.to_string_lossy();
    let conn = state.0.lock().map_err(|e| e.to_string())?;
    crate::db::add_folder_source(&conn, args.folder_id, &source).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_folder_sources(
    state: State<'_, DbState>,
    args: FolderIdArgs,
) -> Result<Vec<String>, String> {
    let conn = state.0.lock().map_err(|e| e.to_string())?;
    crate::db::get_folder_sources(&conn, args.folder_id).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_recursive_folder_sources(
    state: State<'_, DbState>,
    args: FolderIdArgs,
) -> Result<Vec<String>, String> {
    let conn = state.0.lock().map_err(|e| e.to_string())?;
    crate::db::get_recursive_folder_sources(&conn, args.folder_id).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn remove_folder_source(
    state: State<'_, DbState>,
    args: RemoveFolderSourceArgs,
) -> Result<usize, String> {
    let source = PathBuf::from(&args.source_path);
    let source = filesystem::normalize_existing_path(&source)
        .unwrap_or(source)
        .to_string_lossy()
        .into_owned();
    let conn = state.0.lock().map_err(|e| e.to_string())?;
    crate::db::remove_folder_source(&conn, args.folder_id, &source).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn assign_photos_to_folder(
    state: State<'_, DbState>,
    args: FolderSourceArgs,
) -> Result<usize, String> {
    let source = filesystem::normalize_existing_path(&PathBuf::from(&args.source_path))?;
    let source = source.to_string_lossy();
    let conn = state.0.lock().map_err(|e| e.to_string())?;
    crate::db::assign_photos_to_folder(&conn, args.folder_id, &source).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn assign_photos_to_folder_tree(
    state: State<'_, DbState>,
    args: FolderIdArgs,
) -> Result<usize, String> {
    let conn = state.0.lock().map_err(|e| e.to_string())?;
    crate::db::assign_photos_to_folder_tree(&conn, args.folder_id).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn repair_missing_thumbnails(
    app: AppHandle,
    state: State<'_, DbState>,
) -> Result<usize, String> {
    let photos = {
        let conn = state.0.lock().map_err(|e| e.to_string())?;
        crate::db::fetch_all_photos(&conn).map_err(|e| e.to_string())?
    };
    let cache_dir = cache_dir(&app);
    let app_for_cleanup = app.clone();

    tokio::task::spawn_blocking(move || {
        std::fs::create_dir_all(&cache_dir)
            .map_err(|e| format!("cannot create thumbnail cache {}: {e}", cache_dir.display()))?;

        let mut regenerated = 0;
        let mut failures = Vec::new();
        for photo in photos {
            let thumbnail_path = cache_dir.join(format!("{}.jpg", photo.id));
            let source_path = std::path::Path::new(&photo.current_path);
            if thumbnail::is_cache_current(source_path, &thumbnail_path) {
                continue;
            }

            match thumbnail::generate_thumbnail(source_path, &cache_dir, photo.id) {
                Ok(_) => regenerated += 1,
                Err(error) => failures.push(format!("{}: {error}", photo.current_path)),
            }
        }

        let result = if failures.is_empty() {
            Ok(regenerated)
        } else {
            Err(format!(
                "regenerated {regenerated} thumbnail(s); failed to generate {}: {}",
                failures.len(),
                failures.join("; ")
            ))
        };

        let db_state = app_for_cleanup.state::<DbState>();
        match db_state.0.lock() {
            Ok(conn) => {
                let cache_state = app_for_cleanup.state::<CacheState>();
                match cache_state.active_viewer_photos() {
                    Ok(active_photos) => {
                        if let Err(error) =
                            cache::clean_at_startup(&cache_dir, &conn, &active_photos)
                        {
                            eprintln!("thumbnail repair cache cleanup failed: {error}");
                        }
                    }
                    Err(error) => {
                        eprintln!("thumbnail repair could not inspect active images: {error}");
                    }
                }
            }
            Err(error) => {
                eprintln!("thumbnail repair could not lock database for cache cleanup: {error}");
            }
        }

        result
    })
    .await
    .map_err(|e| format!("thumbnail repair task failed: {e}"))?
}
