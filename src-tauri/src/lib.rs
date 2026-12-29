pub mod cache;
pub mod color;
pub mod commands;
pub mod db;
pub mod filesystem;
pub mod layout;
pub mod models;
pub mod scanner;
pub mod settings;
pub mod thumbnail;

use commands::photos::{
    add_folder_source, assign_photos_to_folder, assign_photos_to_folder_tree,
    clear_generated_cache, compute_color_layout, create_folder, delete_folder,
    delete_folder_from_disk, delete_photo, delete_photo_record, ensure_folder_for_source,
    extract_colors_for_all, get_folder_sources, get_folders, get_generated_cache_reclaimable_bytes,
    get_photo_history, get_photo_viewer_image, get_photos_in_folder, get_photos_metadata,
    get_recursive_folder_sources, get_thumbnail, import_external_photos, inspect_dropped_paths,
    move_photo_to_folder, reconcile_library, redo_photo_action, remove_folder_source,
    rename_folder, rename_photo, repair_missing_thumbnails, set_folder_badge, set_photo_rating,
    set_viewer_cache_photo_active, undo_photo_action, update_folder,
};
use commands::scan::scan_roots;
use settings::{get_app_settings, save_app_settings};
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .setup(|app| {
            let state = db::init(&app.handle())?;
            app.manage(state);
            app.manage(cache::CacheState::default());

            let cache_dir = app
                .path()
                .app_cache_dir()
                .unwrap_or_else(|error| {
                    eprintln!("app cache directory unavailable during cleanup: {error}");
                    std::env::temp_dir()
                })
                .join("thumbnails");
            let app_handle = app.handle().clone();
            tauri::async_runtime::spawn_blocking(move || {
                let db_state = app_handle.state::<db::DbState>();
                let conn = match db_state.0.lock() {
                    Ok(conn) => conn,
                    Err(error) => {
                        eprintln!("startup cache cleanup could not lock database: {error}");
                        return;
                    }
                };
                let cache_state = app_handle.state::<cache::CacheState>();
                let active_photos = match cache_state.active_viewer_photos() {
                    Ok(photos) => photos,
                    Err(error) => {
                        eprintln!("startup cache cleanup could not inspect active images: {error}");
                        return;
                    }
                };
                if let Err(error) = cache::clean_at_startup(&cache_dir, &conn, &active_photos) {
                    eprintln!("startup cache cleanup failed: {error}");
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            scan_roots,
            reconcile_library,
            get_photos_metadata,
            get_photo_history,
            undo_photo_action,
            redo_photo_action,
            inspect_dropped_paths,
            get_thumbnail,
            get_photo_viewer_image,
            set_photo_rating,
            set_viewer_cache_photo_active,
            get_generated_cache_reclaimable_bytes,
            clear_generated_cache,
            compute_color_layout,
            get_folders,
            create_folder,
            ensure_folder_for_source,
            update_folder,
            delete_folder,
            delete_folder_from_disk,
            delete_photo_record,
            delete_photo,
            rename_photo,
            rename_folder,
            set_folder_badge,
            get_photos_in_folder,
            move_photo_to_folder,
            import_external_photos,
            extract_colors_for_all,
            add_folder_source,
            get_folder_sources,
            get_recursive_folder_sources,
            remove_folder_source,
            assign_photos_to_folder,
            assign_photos_to_folder_tree,
            repair_missing_thumbnails,
            get_app_settings,
            save_app_settings,
        ])
        .run(tauri::generate_context!())
        .unwrap_or_else(|err| {
            eprintln!("error while running Mappo: {err}");
            std::process::exit(1);
        });
}
