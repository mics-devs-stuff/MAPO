export interface PhotoMeta {
    id: number;
    current_path: string;
    file_name: string;
    dominant_color_lab: [number, number, number] | null;
    width: number | null;
    height: number | null;
    taken_at: string | null;
    folder_id: number | null;
    file_size: number;
    rating: number;
}

export interface PhotoHistoryEntry {
    id: number;
    action: 'move' | 'rename' | 'delete' | 'remove';
    photo_id: number;
    file_name: string;
    old_path: string | null;
    new_path: string | null;
    old_folder_id: number | null;
    new_folder_id: number | null;
    trash_path: string | null;
    undone: boolean;
    occurred_at: string;
}

export interface Folder {
    id: number;
    name: string;
    color_hex: string;
    icon: string;
    parent_folder_id: number | null;
}

export interface FolderSource {
    id: number;
    folder_id: number;
    source_path: string;
    created_at: string;
}


export interface PositionedPhoto {
    id: number;
    x: number;
    y: number;
}

export interface ScanProgress {
    current: number;
    total: number;
    current_file: string;
}

export type ViewMode = 'folders' | 'color';

export type ThemeMode = 'light' | 'dark';

export interface SourcePalette {
    brand: string;
    white: string;
    neutral_light: string;
    neutral: string;
    black: string;
    success: string;
    error: string;
    danger: string;
    warning: string;
}

export interface AppSettings {
    version: number;
    theme: ThemeMode;
    font_scale: number;
    font_family: 'geist' | 'sans' | 'serif' | 'monospace';
    palette: Record<ThemeMode, SourcePalette>;
}

export interface ScanResult {
    total_files: number;
    new_photos: number;
    skipped_duplicates: number;
    errors: string[];
}

export interface DroppedPath {
    path: string;
    kind: 'directory' | 'photo' | 'unsupported';
}