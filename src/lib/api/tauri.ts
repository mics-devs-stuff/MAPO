import { convertFileSrc, invoke, isTauri } from '@tauri-apps/api/core';
import type {
    DroppedPath,
    Folder,
    PhotoMeta,
    PhotoHistoryEntry,
    PositionedPhoto,
    ScanResult,
    AppSettings,
} from '../types';
import { open } from '@tauri-apps/plugin-dialog';

export const DESKTOP_RUNTIME_ERROR =
    'Questa funzione richiede l’app desktop. Avvia MAPO con `pnpm tauri dev`, non con il solo server Vite.';

export function isDesktopRuntime(): boolean {
    return isTauri();
}

function invokeDesktop<T>(
    command: string,
    args?: Record<string, unknown>
): Promise<T> {
    if (!isDesktopRuntime()) {
        return Promise.reject(new Error(DESKTOP_RUNTIME_ERROR));
    }
    return invoke<T>(command, args);
}

function invokeDesktopArgs<T>(
    command: string,
    args: Record<string, unknown>
): Promise<T> {
    return invokeDesktop<T>(command, { args });
}

export async function scanRoots(paths: string[]): Promise<ScanResult> {
    return await invokeDesktop<ScanResult>('scan_roots', { paths });
}

export async function getPhotosMetadata(): Promise<PhotoMeta[]> {
    return await invokeDesktop<PhotoMeta[]>('get_photos_metadata');
}

export async function getPhotoHistory(): Promise<PhotoHistoryEntry[]> {
    return await invokeDesktop<PhotoHistoryEntry[]>('get_photo_history');
}

export async function undoPhotoAction(): Promise<PhotoHistoryEntry> {
    return await invokeDesktop<PhotoHistoryEntry>('undo_photo_action');
}

export async function redoPhotoAction(): Promise<PhotoHistoryEntry> {
    return await invokeDesktop<PhotoHistoryEntry>('redo_photo_action');
}

export async function reconcileLibrary(): Promise<number> {
    return await invokeDesktop<number>('reconcile_library');
}

export async function inspectDroppedPaths(paths: string[]): Promise<DroppedPath[]> {
    return await invokeDesktopArgs<DroppedPath[]>('inspect_dropped_paths', { paths });
}

export async function getThumbnail(photoId: number): Promise<string> {
    return await invokeDesktopArgs<string>('get_thumbnail', {
        photoId,
    });
}

export async function getPhotoViewerImage(photoId: number): Promise<string> {
    return await invokeDesktopArgs<string>('get_photo_viewer_image', {
        photoId,
    });
}

export async function setPhotoRating(photoId: number, rating: number): Promise<void> {
    return await invokeDesktopArgs<void>('set_photo_rating', { photoId, rating });
}

export async function setViewerCachePhotoActive(
    photoId: number,
    active: boolean
): Promise<void> {
    return await invokeDesktopArgs<void>('set_viewer_cache_photo_active', {
        photoId,
        active,
    });
}

export async function getGeneratedCacheReclaimableBytes(): Promise<number> {
    return await invokeDesktop<number>('get_generated_cache_reclaimable_bytes');
}

export async function clearGeneratedCache(): Promise<number> {
    return await invokeDesktop<number>('clear_generated_cache');
}

export function thumbnailSrc(path: string): string {
    return convertFileSrc(path);
}

export async function computeColorLayout(): Promise<PositionedPhoto[]> {
    return await invokeDesktop<PositionedPhoto[]>('compute_color_layout');
}

export async function getFolders(): Promise<Folder[]> {
    return await invokeDesktop<Folder[]>('get_folders');
}

export async function createFolder(
    name: string,
    parentFolderId: number | null = null
): Promise<number> {
    return await invokeDesktopArgs<number>('create_folder', {
        name,
        parentFolderId,
    });
}

export async function ensureFolderForSource(
    name: string,
    sourcePath: string,
    parentFolderId: number | null = null
): Promise<number> {
    return await invokeDesktopArgs<number>('ensure_folder_for_source', {
        name,
        sourcePath,
        parentFolderId,
    });
}

export async function updateFolder(
    folderId: number,
    name: string,
    parentFolderId: number | null
): Promise<number> {
    return await invokeDesktopArgs<number>('update_folder', {
        folderId,
        name,
        parentFolderId,
    });
}

export async function deleteFolder(folderId: number): Promise<number> {
    return await invokeDesktopArgs<number>('delete_folder', {
        folderId,
    });
}

export async function deleteFolderFromDisk(folderId: number): Promise<number> {
    return await invokeDesktopArgs<number>('delete_folder_from_disk', {
        folderId,
    });
}

export async function renameFolder(
    folderId: number,
    newName: string,
    renameOnDisk: boolean
): Promise<string> {
    return await invokeDesktopArgs<string>('rename_folder', {
        folderId,
        newName,
        renameOnDisk,
    });
}

export async function getPhotosInFolder(folderId: number): Promise<PhotoMeta[]> {
    return await invokeDesktopArgs<PhotoMeta[]>('get_photos_in_folder', {
        folderId,
    });
}

export async function movePhotoToFolder(
    photoId: number,
    targetFolderId: number
): Promise<string> {
    return await invokeDesktopArgs<string>('move_photo_to_folder', {
        photoId,
        targetFolderId,
    });
}

export async function importExternalPhotos(
    folderId: number,
    paths: string[]
): Promise<number> {
    return await invokeDesktopArgs<number>('import_external_photos', {
        folderId,
        paths,
    });
}

export async function deletePhotoRecord(photoId: number): Promise<number> {
    return await invokeDesktopArgs<number>('delete_photo_record', { photoId });
}

export async function deletePhoto(
    photoId: number,
    deleteFromDisk: boolean
): Promise<number> {
    return await invokeDesktopArgs<number>('delete_photo', {
        photoId,
        deleteFromDisk,
    });
}

export async function renamePhoto(photoId: number, newName: string): Promise<string> {
    return await invokeDesktopArgs<string>('rename_photo', {
        photoId,
        newName,
    });
}

export async function setFolderBadge(
    folderId: number,
    colorHex: string,
    icon: string
): Promise<void> {
    return await invokeDesktopArgs<void>('set_folder_badge', {
        folderId,
        colorHex,
        icon,
    });
}

export async function extractColorsForAll(): Promise<number> {
    return await invokeDesktop<number>('extract_colors_for_all');
}

export async function pickFolders(): Promise<string[] | null> {
    if (!isDesktopRuntime()) throw new Error(DESKTOP_RUNTIME_ERROR);
    const result = await open({
        directory: true,
        multiple: true,
    });
    if (!result) return null;
    return Array.isArray(result) ? result : [result];
}

export async function addFolderSource(
    folderId: number,
    sourcePath: string
): Promise<number> {
    return await invokeDesktopArgs<number>('add_folder_source', {
        folderId,
        sourcePath,
    });
}

export async function getFolderSources(folderId: number): Promise<string[]> {
    return await invokeDesktopArgs<string[]>('get_folder_sources', {
        folderId,
    });
}

export async function getRecursiveFolderSources(folderId: number): Promise<string[]> {
    return await invokeDesktopArgs<string[]>('get_recursive_folder_sources', {
        folderId,
    });
}

export async function removeFolderSource(
    folderId: number,
    sourcePath: string
): Promise<number> {
    return await invokeDesktopArgs<number>('remove_folder_source', {
        folderId,
        sourcePath,
    });
}

export async function assignPhotosToFolder(
    folderId: number,
    sourcePath: string
): Promise<number> {
    return await invokeDesktopArgs<number>('assign_photos_to_folder', {
        folderId,
        sourcePath,
    });
}

export async function assignPhotosToFolderTree(folderId: number): Promise<number> {
    return await invokeDesktopArgs<number>('assign_photos_to_folder_tree', {
        folderId,
    });
}

export async function repairMissingThumbnails(): Promise<number> {
    return await invokeDesktop<number>('repair_missing_thumbnails');
}

export async function getAppSettings(): Promise<AppSettings> {
    return await invokeDesktop<AppSettings>('get_app_settings');
}

export async function saveAppSettings(settings: AppSettings): Promise<void> {
    return await invokeDesktop<void>('save_app_settings', { settings });
}