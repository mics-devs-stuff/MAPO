import { writable, derived } from 'svelte/store';
import { photos } from './app';
import type { Folder, PhotoMeta } from '../types';

export const folders = writable<Folder[]>([]);
export const expandedFolders = writable<Set<number>>(new Set());
export interface FolderFilters {
    name: string;
}

export const folderFilters = writable<FolderFilters>({ name: '' });
const appliedFolderFilters = writable<FolderFilters>({ name: '' });
let filterDebounceTimer: ReturnType<typeof setTimeout> | undefined;

export function updateFolderNameFilter(name: string): void {
    folderFilters.update((filters) => ({ ...filters, name }));
    if (filterDebounceTimer !== undefined) clearTimeout(filterDebounceTimer);
    filterDebounceTimer = setTimeout(() => {
        appliedFolderFilters.update((filters) => ({ ...filters, name }));
        filterDebounceTimer = undefined;
    }, 120);
}

export const folderTree = derived(folders, ($folders) => {
    const map = new Map<number | null, Folder[]>();
    $folders.forEach((f) => {
        const key = f.parent_folder_id;
        if (!map.has(key)) map.set(key, []);
        map.get(key)!.push(f);
    });
    return map;
});

export const folderFilterResults = derived(
    [folderTree, appliedFolderFilters, photos],
    ([$folderTree, $filters, $photos]) => {
        const totalFolderCount = Array.from($folderTree.values()).reduce(
            (total, entries) => total + entries.length,
            0
        );
        const query = $filters.name.trim().toLowerCase();

        if (!query) {
            return {
                tree: $folderTree,
                expandedFolderIds: new Set<number>(),
                matchingPhotosByFolder: new Map<number, PhotoMeta[]>(),
                folderMatchCount: totalFolderCount,
                photoMatchCount: 0,
                totalFolderCount,
                hasQuery: false,
            };
        }

        const foldersById = new Map<number, Folder>();
        for (const entries of $folderTree.values()) {
            for (const folder of entries) foldersById.set(folder.id, folder);
        }

        const includedIds = new Set<number>();
        const expandedFolderIds = new Set<number>();
        const matchingPhotosByFolder = new Map<number, PhotoMeta[]>();
        let folderMatchCount = 0;

        for (const folder of foldersById.values()) {
            if (!folder.name.toLowerCase().includes(query)) continue;

            folderMatchCount += 1;
            includedIds.add(folder.id);
            const visited = new Set<number>([folder.id]);
            let parentId = folder.parent_folder_id;

            while (parentId !== null && !visited.has(parentId)) {
                visited.add(parentId);
                const parent = foldersById.get(parentId);
                if (!parent) break;

                includedIds.add(parent.id);
                expandedFolderIds.add(parent.id);
                parentId = parent.parent_folder_id;
            }
        }

        let photoMatchCount = 0;
        for (const photo of $photos) {
            if (
                photo.folder_id === null ||
                !photo.file_name.toLowerCase().includes(query) ||
                !foldersById.has(photo.folder_id)
            ) {
                continue;
            }

            photoMatchCount += 1;
            const matches = matchingPhotosByFolder.get(photo.folder_id) ?? [];
            matches.push(photo);
            matchingPhotosByFolder.set(photo.folder_id, matches);

            let folderId: number | null = photo.folder_id;
            const visited = new Set<number>();
            while (folderId !== null && !visited.has(folderId)) {
                visited.add(folderId);
                const folder = foldersById.get(folderId);
                if (!folder) break;

                includedIds.add(folder.id);
                expandedFolderIds.add(folder.id);
                folderId = folder.parent_folder_id;
            }
        }

        const tree = new Map<number | null, Folder[]>();
        for (const [parentId, entries] of $folderTree) {
            const visibleEntries = entries.filter((folder) => includedIds.has(folder.id));
            if (visibleEntries.length > 0) tree.set(parentId, visibleEntries);
        }

        return {
            tree,
            expandedFolderIds,
            matchingPhotosByFolder,
            folderMatchCount,
            photoMatchCount,
            totalFolderCount,
            hasQuery: true,
        };
    }
);

export function toggleFolder(id: number) {
    expandedFolders.update((s) => {
        const next = new Set(s);
        if (next.has(id)) next.delete(id);
        else next.add(id);
        return next;
    });
}