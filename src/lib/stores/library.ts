import { get } from 'svelte/store';
import {
    assignPhotosToFolderTree,
    deleteFolder,
    deleteFolderFromDisk,
    deletePhoto,
    ensureFolderForSource,
    getFolderSources,
    getFolders,
    getPhotosInFolder,
    getPhotosMetadata,
    getRecursiveFolderSources,
    importExternalPhotos,
    movePhotoToFolder,
    reconcileLibrary,
    renameFolder,
    renamePhoto,
    repairMissingThumbnails as repairMissingThumbnailsCommand,
    scanRoots,
} from '../api/tauri';
import type { ScanResult } from '../types';
import { photos, libraryVersion } from './app';
import { expandedFolders, folders } from './folders';
import { activeFolderId, activeFolderPhotos } from './folderView';

const movesInFlight = new Map<number, Promise<void>>();

export async function refreshLibrary(): Promise<void> {
    await reconcileLibrary();
    const [folderList, photoList] = await Promise.all([
        getFolders(),
        getPhotosMetadata(),
    ]);
    folders.set(folderList);
    photos.set(photoList);
    libraryVersion.update((version) => version + 1);
}

export async function refreshActiveFolder(): Promise<void> {
    const folderId = get(activeFolderId);
    if (folderId === null) {
        activeFolderPhotos.set([]);
        return;
    }
    activeFolderPhotos.set(await getPhotosInFolder(folderId));
}

export async function importFolderPaths(paths: string[]): Promise<ScanResult> {
    const folderIds = new Map<string, number>();
    for (const path of paths) {
        const folderName = path.split(/[\\/]/).filter(Boolean).pop() || path;
        const folderId = await ensureFolderForSource(folderName, path);
        folderIds.set(path, folderId);
    }

    const result = await scanRoots(paths);
    for (const folderId of folderIds.values()) {
        await assignPhotosToFolderTree(folderId);
    }

    await refreshLibrary();
    const firstFolderId = folderIds.values().next().value;
    if (typeof firstFolderId === 'number') {
        expandedFolders.update((ids) => new Set(ids).add(firstFolderId));
        activeFolderId.set(firstFolderId);
    }
    await refreshActiveFolder();
    return result;
}

export async function rescanFolder(folderId: number): Promise<ScanResult> {
    const folder = get(folders).find((entry) => entry.id === folderId);
    if (!folder) {
        throw new Error(`Folder ${folderId} was not found.`);
    }
    const directSources = await getFolderSources(folderId);
    if (directSources.length === 0) {
        throw new Error('This folder has no filesystem source.');
    }
    for (const source of directSources) {
        await ensureFolderForSource(folder.name, source, folder.parent_folder_id);
    }

    const sources = await getRecursiveFolderSources(folderId);
    const result = await scanRoots(sources);
    await assignPhotosToFolderTree(folderId);

    await refreshLibrary();
    await refreshActiveFolder();
    return result;
}

export async function rescanAllFolders(): Promise<ScanResult> {
    const currentFolders = get(folders);
    const currentFolderSources = await Promise.all(
        currentFolders.map(async (folder) => ({
            folder,
            sources: await getFolderSources(folder.id),
        }))
    );
    for (const entry of currentFolderSources) {
        for (const source of entry.sources) {
            await ensureFolderForSource(
                entry.folder.name,
                source,
                entry.folder.parent_folder_id
            );
        }
    }

    const folderSources = await Promise.all(
        get(folders).map(async (folder) => ({
            folderId: folder.id,
            sources: await getFolderSources(folder.id),
        }))
    );
    const sources = Array.from(
        new Set(folderSources.flatMap((entry) => entry.sources))
    );
    if (sources.length === 0) {
        await refreshLibrary();
        return {
            total_files: 0,
            new_photos: 0,
            skipped_duplicates: 0,
            errors: [],
        };
    }

    const result = await scanRoots(sources);
    for (const entry of folderSources) {
        if (entry.sources.length > 0) await assignPhotosToFolderTree(entry.folderId);
    }
    await refreshLibrary();
    await refreshActiveFolder();
    return result;
}

export async function importExternalPhotoPaths(
    folderId: number,
    paths: string[]
): Promise<void> {
    await importExternalPhotos(folderId, paths);
    expandedFolders.update((ids) => new Set(ids).add(folderId));
    activeFolderId.set(folderId);
    await refreshLibrary();
    await refreshActiveFolder();
}

export async function renamePhotoItem(photoId: number, newName: string): Promise<void> {
    await renamePhoto(photoId, newName);
    await refreshLibrary();
    await refreshActiveFolder();
}

export async function removePhoto(
    photoId: number,
    deleteFromDisk: boolean
): Promise<void> {
    await deletePhoto(photoId, deleteFromDisk);
    await refreshLibrary();
    await refreshActiveFolder();
}

export async function renameFolderItem(
    folderId: number,
    newName: string,
    renameOnDisk: boolean
): Promise<void> {
    await renameFolder(folderId, newName, renameOnDisk);
    await refreshLibrary();
    await refreshActiveFolder();
}

export async function removeFolder(
    folderId: number,
    deleteFromDisk: boolean
): Promise<void> {
    if (deleteFromDisk) await deleteFolderFromDisk(folderId);
    else await deleteFolder(folderId);

    expandedFolders.update((ids) => {
        const next = new Set(ids);
        next.delete(folderId);
        return next;
    });
    await refreshLibrary();
    const selectedId = get(activeFolderId);
    if (selectedId !== null && !get(folders).some((folder) => folder.id === selectedId)) {
        activeFolderId.set(null);
        activeFolderPhotos.set([]);
    } else {
        await refreshActiveFolder();
    }
}

export async function movePhoto(photoId: number, targetFolderId: number): Promise<void> {
    const existing = movesInFlight.get(photoId);
    if (existing) return existing;

    const operation = (async () => {
        try {
            await movePhotoToFolder(photoId, targetFolderId);
        } finally {
            await refreshLibrary();
            await refreshActiveFolder();
        }
    })();
    movesInFlight.set(photoId, operation);
    try {
        await operation;
    } finally {
        if (movesInFlight.get(photoId) === operation) movesInFlight.delete(photoId);
    }
}

export async function regenerateMissingThumbnails(): Promise<number> {
    return await repairMissingThumbnailsCommand();
}
