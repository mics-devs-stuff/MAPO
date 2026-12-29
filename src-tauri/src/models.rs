use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanResult {
    pub total_files: usize,
    pub new_photos: usize,
    pub skipped_duplicates: usize,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhotoMeta {
    pub id: i64,
    pub current_path: String,
    pub file_name: String,
    pub dominant_color_lab: Option<[f32; 3]>,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub taken_at: Option<String>,
    pub folder_id: Option<i64>,
    pub file_size: i64,
    pub rating: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhotoHistoryEntry {
    pub id: i64,
    pub action: String,
    pub photo_id: i64,
    pub file_name: String,
    pub old_path: Option<String>,
    pub new_path: Option<String>,
    pub old_folder_id: Option<i64>,
    pub new_folder_id: Option<i64>,
    pub trash_path: Option<String>,
    pub undone: bool,
    pub occurred_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Folder {
    pub id: i64,
    pub name: String,
    pub color_hex: String,
    pub icon: String,
    pub parent_folder_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FolderSource {
    pub id: i64,
    pub folder_id: i64,
    pub source_path: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PositionedPhoto {
    pub id: i64,
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanProgress {
    pub current: usize,
    pub total: usize,
    pub current_file: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DroppedPathKind {
    Directory,
    Photo,
    Unsupported,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DroppedPath {
    pub path: String,
    pub kind: DroppedPathKind,
}
