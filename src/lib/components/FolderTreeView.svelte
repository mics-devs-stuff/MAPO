<script lang="ts">
    import { untrack } from 'svelte';
    import { ask, confirm } from '@tauri-apps/plugin-dialog';
    import { getPhotosInFolder } from '../api/tauri';
    import { isScanning, libraryVersion, photos, scanProgress, selectedPhotoIds } from '../stores/app';
    import {
        expandedFolders,
        folderFilterResults,
        folders,
        toggleFolder,
    } from '../stores/folders';
    import { onSelectFolder } from '../stores/folderView';
    import { openPhotoViewer } from '../stores/photoViewer';
    import {
        movePhotos,
        removeFolder,
        removePhotos,
        renameFolderItem,
        renamePhotoItem,
        rescanFolder,
    } from '../stores/library';
    import type { Folder, PhotoMeta } from '../types';
    import FolderAccordionNode from './FolderAccordionNode.svelte';
    import FolderSearch from './FolderSearch.svelte';
    import { notifyError } from '../stores/notifications';

    let photosByFolder = $state<Map<number, PhotoMeta[]>>(new Map());
    let loading = $state<Set<number>>(new Set());
    let failedFolders = $state<Set<number>>(new Set());
    let requestSequence = new Map<number, number>();
    let previouslyExpanded = new Set<number>();
    let previousLibraryVersion = -1;
    let photoCountsByFolder = $derived.by(() => {
        const counts = new Map<number, number>();
        for (const photo of $photos) {
            if (photo.folder_id !== null) {
                counts.set(photo.folder_id, (counts.get(photo.folder_id) ?? 0) + 1);
            }
        }
        return counts;
    });

    $effect(() => {
        const ids = Array.from($expandedFolders);
        const version = $libraryVersion;
        const libraryChanged = version !== previousLibraryVersion;
        const foldersToLoad = libraryChanged
            ? ids
            : ids.filter((id) => !previouslyExpanded.has(id));
        previouslyExpanded = new Set(ids);
        previousLibraryVersion = version;
        untrack(() => {
            for (const id of foldersToLoad) void loadFolder(id, version);
        });
    });

    async function loadFolder(folderId: number, version: number) {
        const sequence = (requestSequence.get(folderId) ?? 0) + 1;
        requestSequence.set(folderId, sequence);
        loading = new Set(loading).add(folderId);
        const nextFailed = new Set(failedFolders);
        nextFailed.delete(folderId);
        failedFolders = nextFailed;
        try {
            const folderPhotos = await getPhotosInFolder(folderId);
            if (requestSequence.get(folderId) !== sequence || version !== $libraryVersion) {
                return;
            }
            const next = new Map(photosByFolder);
            next.set(folderId, folderPhotos);
            photosByFolder = next;
        } catch (error) {
            if (requestSequence.get(folderId) === sequence) {
                failedFolders = new Set(failedFolders).add(folderId);
                notifyError(error);
            }
        } finally {
            if (requestSequence.get(folderId) === sequence) {
                const next = new Set(loading);
                next.delete(folderId);
                loading = next;
            }
        }
    }

    function handleToggle(folderId: number) {
        toggleFolder(folderId);
        onSelectFolder(folderId);
    }

    async function handleMove(photoIds: number[], targetFolderId: number) {
        try {
            const target = $folders.find((folder) => folder.id === targetFolderId);
            if (!target) throw new Error('The destination folder no longer exists.');
            await movePhotos(photoIds, targetFolderId);
            expandedFolders.update((ids) => new Set(ids).add(targetFolderId));
            onSelectFolder(targetFolderId);
        } catch (error) {
            notifyError(error);
        }
    }

    async function handleScanFolder(folderId: number) {
        if ($isScanning) return;
        isScanning.set(true);
        scanProgress.set({ current: 0, total: 0, current_file: '' });
        try {
            await rescanFolder(folderId, false);
            const subtreeIds = new Set<number>([folderId]);
            const queue = [folderId];
            while (queue.length > 0) {
                const parentId = queue.shift();
                if (parentId === undefined) continue;
                for (const child of $folderFilterResults.tree.get(parentId) ?? []) {
                    subtreeIds.add(child.id);
                    queue.push(child.id);
                }
            }
            await Promise.all(
                Array.from(subtreeIds)
                    .filter((id) => $expandedFolders.has(id))
                    .map((id) => loadFolder(id, $libraryVersion))
            );
        } finally {
            isScanning.set(false);
            scanProgress.set(null);
        }
    }

    function handleOpenPhoto(folderId: number, photoId: number) {
        const searchResults = $folderFilterResults.matchingPhotosByFolder.get(folderId);
        const folderPhotos = searchResults?.length
            ? searchResults
            : photosByFolder.get(folderId) ?? [];
        openPhotoViewer(
            folderPhotos.map((photo) =>
                $photos.find((current) => current.id === photo.id) ?? photo
            ),
            photoId
        );
    }

    async function handleRenamePhoto(photo: PhotoMeta, newName: string) {
        await renamePhotoItem(photo.id, newName);
    }

    async function handleDeletePhoto(photo: PhotoMeta, fromDisk: boolean) {
        try {
            const selectedIds = $selectedPhotoIds.has(photo.id)
                ? Array.from($selectedPhotoIds)
                : [photo.id];
            const count = selectedIds.length;
            const approved = await confirm(
                fromDisk
                    ? `Move ${count === 1 ? `"${photo.file_name}"` : `${count} selected photos`} to MAPO trash? You can restore them with Undo.`
                    : `Remove ${count === 1 ? `"${photo.file_name}"` : `${count} selected photos`} only from MAPO? The files will remain on the disk.`,
                { title: 'MAPO', kind: fromDisk ? 'warning' : 'info' }
            );
            if (!approved) return;
            await removePhotos(selectedIds, fromDisk);
        } catch (error) {
            notifyError(error);
        }
    }

    async function handleRenameFolder(folder: Folder, newName: string) {
        const trimmedName = newName.trim();
        if (!trimmedName || trimmedName === folder.name) return;
        const renameOnDisk = await ask(
            'Rename this folder on disk too? Choose No to rename it only in MAPO.',
            { title: 'MAPO', kind: 'info' }
        );
        await renameFolderItem(folder.id, trimmedName, renameOnDisk);
    }

    async function handleDeleteFolder(folder: Folder, fromDisk: boolean) {
        try {
            const approved = await confirm(
                fromDisk
                    ? `ATTENTION: delete "${folder.name}" definitively from the disk?`
                    : `Remove "${folder.name}" only from MAPO? The files will remain on the disk.`,
                { title: 'MAPO', kind: 'warning' }
            );
            if (!approved) return;
            await removeFolder(folder.id, fromDisk);
        } catch (error) {
            notifyError(error);
        }
    }
</script>

<div class="folder-tree-view">
    <header>
        <div>
            <h2>Folders</h2>
            <p>Open a folder and drag photos to another folder to move them.</p>
        </div>
        <span>{$folders.length === 1 ? '1 Folder' : `${$folders.length} Folders`}</span>
    </header>

    <div class="search-wrap">
        <FolderSearch />
    </div>
    <p class="search-count" aria-live="polite">
        {$folderFilterResults.hasQuery
            ? `${$folderFilterResults.folderMatchCount} folders · ${$folderFilterResults.photoMatchCount} photos`
            : `${$folderFilterResults.totalFolderCount} folders`}
    </p>

    <div class="accordion">
        {#each $folderFilterResults.tree.get(null) ?? [] as folder (folder.id)}
            <FolderAccordionNode
                {folder}
                depth={0}
                children={$folderFilterResults.tree}
                expanded={$expandedFolders}
                searchExpanded={$folderFilterResults.expandedFolderIds}
                searchPhotosByFolder={$folderFilterResults.matchingPhotosByFolder}
                isSearching={$folderFilterResults.hasQuery}
                {photosByFolder}
                {photoCountsByFolder}
                {loading}
                {failedFolders}
                onToggle={handleToggle}
                onMove={handleMove}
                onOpenPhoto={handleOpenPhoto}
                onRenameFolder={handleRenameFolder}
                onDeleteFolder={handleDeleteFolder}
                onRenamePhoto={handleRenamePhoto}
                onDeletePhoto={handleDeletePhoto}
                onScan={handleScanFolder}
            />
        {/each}

        {#if $folderFilterResults.folderMatchCount === 0 &&
            $folderFilterResults.photoMatchCount === 0}
            <div class="empty">
                <h3>{$folders.length === 0 ? 'No folders' : 'No matching folders'}</h3>
                <p>
                    {$folders.length === 0
                        ? 'Import a folder from the sidebar to get started.'
                        : 'Try a different folder name.'}
                </p>
            </div>
        {/if}
    </div>
</div>

<style>
    .folder-tree-view {
        height: 100%;
        overflow-y: auto;
        padding: var(--space-6);
        background: var(--color-brand-container);
    }

    header {
        display: flex;
        align-items: flex-start;
        justify-content: space-between;
        gap: var(--space-5);
        margin-bottom: var(--space-4-5);
    }

    header h2 {
        margin: 0 0 var(--space-1-25);
        font-size: var(--font-size-xl);
    }

    header p,
    header span {
        margin: 0;
        color: var(--color-text-muted);
        font-size: var(--font-size-sm);
    }

    .search-wrap {
        margin-bottom: var(--space-2);
    }

    .search-count {
        margin: 0 0 var(--space-3);
        color: var(--color-text-muted);
        font-size: var(--font-size-sm);
    }

    .accordion {
        display: flex;
        flex-direction: column;
        gap: var(--space-3);
    }

    .empty {
        padding: var(--space-20) var(--space-5);
        color: var(--color-text-muted);
        text-align: center;
    }

    .empty h3 {
        margin: 0 0 var(--space-2);
        color: var(--color-text-secondary);
    }

    .empty p {
        margin: 0;
        font-size: var(--font-size-md);
    }
</style>