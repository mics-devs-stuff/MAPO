use crate::db::DbState;
use crate::models::{ScanProgress, ScanResult};
use tauri::{AppHandle, Emitter, Manager, State};

#[tauri::command]
pub async fn scan_roots(
    app: AppHandle,
    _state: State<'_, DbState>,
    paths: Vec<String>,
) -> Result<ScanResult, String> {
    let app_clone = app.clone();

    let result = tokio::task::spawn_blocking(move || {
        let db = app_clone.state::<DbState>();
        let conn = db.0.lock().map_err(|e| format!("db lock error: {}", e))?;
        crate::scanner::scan_roots(paths, &conn, |current, total, file| {
            let _ = app_clone.emit(
                "scan:progress",
                ScanProgress {
                    current,
                    total,
                    current_file: file.to_string(),
                },
            );
        })
    })
    .await
    .map_err(|e| e.to_string())??;

    Ok(result)
}
