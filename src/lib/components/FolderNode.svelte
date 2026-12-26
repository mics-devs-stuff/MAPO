<script lang="ts">
    import type { Folder } from '../types';
    import { expandedFolders, toggleFolder } from '../stores/folders';
    import { activeFolderId, onSelectFolder } from '../stores/folderView';
    import { movePhotos } from '../stores/library';
    import { photoDropTarget, selectedPhotoIds } from '../stores/app';
    import { folders } from '../stores/folders';
    import { IconName } from '../types/icons';
    import '../styles/folder-tree.css';
    import Icon from './Icon.svelte';
    import { notifyError } from '../stores/notifications';
    import { tooltip } from '../actions/tooltip';

    export let folder: Folder;
    export let depth: number = 0;
    export let children: Map<number | null, Folder[]>;
    export let searchExpanded: Set<number> = new Set();
    export let onDelete: (id: number) => void = () => {};
    export let onScan: ((id: number) => Promise<void>) | undefined = undefined;

    $: subFolders = children.get(folder.id) ?? [];
    $: isExpanded = searchExpanded.has(folder.id) || $expandedFolders.has(folder.id);

    function handleClick() {
        if (!folder?.id) {
            notifyError(new Error('Cannot open this folder because its identifier is missing.'));
            return;
        }
        toggleFolder(folder.id);
        onSelectFolder(folder.id);
    }

    function handleKeydown(event: KeyboardEvent) {
        if (event.key === 'Enter' || event.key === ' ' || event.key === 'Spacebar') {
            event.preventDefault();
            handleClick();
        }
    }

    function handleRowPointerUp(event: PointerEvent) {
        const target = event.target as HTMLElement;
        if (target.closest('.folder-actions')) return;
        handleClick();
    }

    async function handleDelete() {
        if (!folder?.id) {
            notifyError(new Error('Cannot remove this folder because its identifier is missing.'));
            return;
        }
        try {
            await onDelete(folder.id);
        } catch (error) {
            notifyError(error);
        }
    }

    async function handleScan() {
        if (!folder?.id) {
            notifyError(new Error('Cannot scan this folder because its identifier is missing.'));
            return;
        }
        if (onScan) {
            try {
                await onScan(folder.id);
            } catch (error) {
                notifyError(error);
            }
        }
    }

    function handleDragOver(event: DragEvent) {
        event.preventDefault();
        photoDropTarget.set({ folderId: folder.id, surface: 'sidebar' });
        if (event.dataTransfer) event.dataTransfer.dropEffect = 'move';
    }

    function handleDragLeave(event: DragEvent) {
        const nextTarget = event.relatedTarget as Node | null;
        if (!nextTarget || !(event.currentTarget as HTMLElement).contains(nextTarget)) {
            photoDropTarget.set(null);
        }
    }

    async function handleDrop(event: DragEvent) {
        event.preventDefault();
        photoDropTarget.set(null);
        const transfer = event.dataTransfer;
        if (!transfer) return;
        const rawIds = transfer.getData('application/x-mappo-photo-ids');
        let candidateIds: unknown;
        try {
            candidateIds = rawIds
                ? JSON.parse(rawIds)
                : [Number(transfer.getData('application/x-mappo-photo-id'))];
        } catch {
            notifyError(new Error('The dragged photo selection is invalid.'));
            return;
        }
        if (!Array.isArray(candidateIds)) {
            notifyError(new Error('The dragged photo selection is invalid.'));
            return;
        }
        const photoIds = Array.from(
            new Set(
                candidateIds.filter(
                    (id): id is number => typeof id === 'number' && Number.isInteger(id) && id > 0
                )
            )
        );
        if (photoIds.length === 0) return;
        try {
            const target = $folders.find((entry) => entry.id === folder.id);
            if (!target) throw new Error('The destination folder no longer exists.');
            await movePhotos(photoIds, folder.id);
            onSelectFolder(folder.id);
        } catch (error) {
            notifyError(error);
        }
    }
</script>

<div
    class="folder-node"
    class:drop-target={
        $photoDropTarget?.folderId === folder.id &&
        $photoDropTarget.surface === 'sidebar'
    }
    style="padding-left: {depth * 16}px;"
>
    <div
        class="folder-row folder-interactive ds-border"
        class:active={$activeFolderId === folder.id}
        class:drop-target={
            $photoDropTarget?.folderId === folder.id &&
            $photoDropTarget.surface === 'sidebar'
        }
        data-folder-id={folder.id}
        role="group"
        onpointerup={handleRowPointerUp}
        ondragover={handleDragOver}
        ondragleave={handleDragLeave}
        ondrop={handleDrop}
        title={folder.name}
    >
        <div
            class="folder-main"
            role="button"
            tabindex="0"
            aria-expanded={isExpanded}
            onkeydown={handleKeydown}
        >
            {#if subFolders.length > 0}
                <span class="folder-caret" class:expanded={isExpanded}>
                    <Icon name={IconName.ChevronRight} size="sm" />
                </span>
            {/if}
            <span class="folder-icon">
                <Icon
                    name={isExpanded ? IconName.OpenedFolder : IconName.Folder}
                    size="md"
                />
            </span>
            <span class="folder-name">{folder.name}</span>
        </div>
        <div class="folder-actions">
            <button
                class="button-icon scan-btn"
                type="button"
                onclick={(event) => {
                    event.stopPropagation();
                    void handleScan();
                }}
                title="Scan folder"
                aria-label={`Scan ${folder.name}`}
                use:tooltip
            >
                <Icon name={IconName.Refresh} size="md" />
            </button>
            <button
                class="button-icon button-icon-warning delete-btn"
                type="button"
                onclick={(event) => {
                    event.stopPropagation();
                    void handleDelete();
                }}
                title="Remove from MAPO"
                aria-label={`Remove ${folder.name} from MAPO`}
                use:tooltip
            >
                <Icon name={IconName.Close} size="md" />
            </button>
        </div>
    </div>

    {#if isExpanded && subFolders.length > 0}
        <div class="folder-children tree-folder-children">
            {#each subFolders as child (child.id)}
                <svelte:self
                    folder={child}
                    depth={depth + 1}
                    {children}
                    {searchExpanded}
                    {onDelete}
                    {onScan}
                />
            {/each}
        </div>
    {/if}
</div>

<style>
    .folder-node {
        display: flex;
        flex-direction: column;
    }

    .folder-node.drop-target {
        outline: 2px solid var(--color-accent);
        outline-offset: -2px;
        background: var(--color-brand-container);
    }

    .folder-row {
        display: flex;
        align-items: center;
        gap: var(--space-1-5);
        width: 100%;
        background: transparent;
        color: var(--color-text-secondary);
        padding: var(--space-1-5) var(--space-2);
        cursor: pointer;
        font-size: var(--font-size-md);
        text-align: left;
        transition: background-color 0.15s, color 0.15s;
    }

    .folder-main {
        display: flex;
        flex: 1;
        min-width: 0;
        align-items: center;
        gap: var(--space-1-5);
        cursor: pointer;
    }

    .folder-row:hover {
        background: var(--color-surface-hover);
    }

    .scan-btn,
    .delete-btn {
        opacity: 0;
        transition: opacity 0.2s;
    }

    .scan-btn {
        color: var(--color-accent);
    }

    .scan-btn:hover {
        color: var(--color-accent-hover);
    }

    .folder-row:hover .scan-btn,
    .folder-row:focus-within .scan-btn {
        opacity: 1;
    }

    .delete-btn {
        transition: opacity 0.15s, background-color 0.15s, color 0.15s;
    }

    .folder-row:hover .delete-btn,
    .folder-row:focus-within .delete-btn {
        opacity: 1;
    }

    .tree-folder-children {
        margin-top: var(--space-2);
        gap: var(--space-2);
    }
</style>