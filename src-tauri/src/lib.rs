pub mod color;
pub mod commands;
pub mod db;
pub mod filesystem;
pub mod layout;
pub mod models;
pub mod scanner;
pub mod thumbnail;

use commands::photos::{
    add_folder_source, assign_photos_to_folder, assign_photos_to_folder_tree, compute_color_layout,
    create_folder, delete_folder, delete_folder_from_disk, delete_photo, delete_photo_record,
    ensure_folder_for_source, extract_colors_for_all, get_folder_sources, get_folders,
    get_photo_viewer_image, get_photos_in_folder, get_photos_metadata,
    get_recursive_folder_sources, get_thumbnail, import_external_photos, inspect_dropped_paths,
    move_photo_to_folder, reconcile_library, remove_folder_source, rename_folder, rename_photo,
    repair_missing_thumbnails, set_folder_badge, update_folder,
};
use commands::scan::scan_roots;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .setup(|app| {
            let state = db::init(&app.handle())?;
            app.manage(state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            scan_roots,
            reconcile_library,
            get_photos_metadata,
            inspect_dropped_paths,
            get_thumbnail,
            get_photo_viewer_image,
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
        ])
        .run(tauri::generate_context!())
        .unwrap_or_else(|err| {
            eprintln!("error while running Mappo: {err}");
            std::process::exit(1);
        });
}
