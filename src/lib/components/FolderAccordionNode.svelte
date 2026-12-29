<script lang="ts">
    import { tick } from 'svelte';
    import type { Folder, PhotoMeta } from '../types';
    import { activeFolderId } from '../stores/folderView';
    import { isScanning, photoDropTarget, photos } from '../stores/app';
    import { IconName } from '../types/icons';
    import Icon from './Icon.svelte';
    import PhotoTile from './PhotoTile.svelte';
    import { notifyError } from '../stores/notifications';
    import { tooltip } from '../actions/tooltip';
    import '../styles/folder-tree.css';

    export let folder: Folder;
    export let depth = 0;
    export let children: Map<number | null, Folder[]>;
    export let expanded: Set<number>;
    export let searchExpanded: Set<number>;
    export let searchPhotosByFolder: Map<number, PhotoMeta[]>;
    export let isSearching: boolean;
    export let photosByFolder: Map<number, PhotoMeta[]>;
    export let photoCountsByFolder: Map<number, number>;
    export let loading: Set<number>;
    export let failedFolders: Set<number>;
    export let onToggle: (folderId: number) => void;
    export let onMove: (photoIds: number[], folderId: number) => Promise<void>;
    export let onOpenPhoto: (folderId: number, photoId: number) => void;
    export let onRenameFolder: (folder: Folder, newName: string) => void | Promise<void>;
    export let onDeleteFolder: (folder: Folder, fromDisk: boolean) => void;
    export let onRenamePhoto: (
        photo: PhotoMeta,
        newName: string
    ) => void | Promise<void>;
    export let onDeletePhoto: (photo: PhotoMeta, fromDisk: boolean) => void;
    export let onScan: (folderId: number) => Promise<void>;

    $: subFolders = children.get(folder.id) ?? [];
    $: photoById = new Map($photos.map((photo) => [photo.id, photo]));
    $: folderPhotos = (photosByFolder.get(folder.id) ?? []).map(
        (photo) => photoById.get(photo.id) ?? photo
    );
    $: visiblePhotos = (
        isSearching ? searchPhotosByFolder.get(folder.id) ?? [] : folderPhotos
    ).map((photo) => photoById.get(photo.id) ?? photo);
    $: isExpanded = expanded.has(folder.id) || searchExpanded.has(folder.id);
    let editingName = false;
    let savingRename = false;
    let scanning = false;
    let draftName = '';
    let nameInput: HTMLInputElement | null = null;

    function handleDragOver(event: DragEvent) {
        event.preventDefault();
        event.stopPropagation();
        photoDropTarget.set({ folderId: folder.id, surface: 'accordion' });
        if (event.dataTransfer) event.dataTransfer.dropEffect = 'move';
    }

    function handleDragLeave(event: DragEvent) {
        event.stopPropagation();
        const nextTarget = event.relatedTarget as Node | null;
        if (!nextTarget || !(event.currentTarget as HTMLElement).contains(nextTarget)) {
            photoDropTarget.set(null);
        }
    }

    async function handleDrop(event: DragEvent) {
        event.preventDefault();
        event.stopPropagation();
        photoDropTarget.set(null);
        const transfer = event.dataTransfer;
        if (!transfer) return;
        const selectedIds = transfer.getData('application/x-mappo-photo-ids');
        let candidateIds: unknown;
        try {
            candidateIds = selectedIds
                ? JSON.parse(selectedIds)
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
        await onMove(photoIds, folder.id);
    }

    async function beginRename() {
        draftName = folder.name;
        editingName = true;
        await tick();
        nameInput?.focus();
        nameInput?.select();
    }

    async function saveRename() {
        if (savingRename) return;
        const newName = draftName.trim();
        if (!newName || newName === folder.name) {
            editingName = false;
            return;
        }

        savingRename = true;
        try {
            await onRenameFolder(folder, newName);
            editingName = false;
        } catch (error) {
            notifyError(error);
            nameInput?.focus();
        } finally {
            savingRename = false;
        }
    }

    function cancelRename() {
        if (savingRename) return;
        editingName = false;
    }

    function handleRenameKeydown(event: KeyboardEvent) {
        if (event.key === 'Escape') {
            event.preventDefault();
            editingName = false;
        }
    }

    function handleHeaderPointerUp(event: PointerEvent) {
        const target = event.target as HTMLElement;
        if (target.closest('.folder-actions, .folder-rename')) return;
        onToggle(folder.id);
    }

    function handleToggleKeydown(event: KeyboardEvent) {
        if (event.key !== 'Enter' && event.key !== ' ' && event.key !== 'Spacebar') return;
        event.preventDefault();
        event.stopPropagation();
        onToggle(folder.id);
    }

    async function handleScan(event: MouseEvent) {
        event.stopPropagation();
        if (scanning || $isScanning) return;
        scanning = true;
        try {
            await onScan(folder.id);
        } catch (error) {
            notifyError(error);
        } finally {
            scanning = false;
        }
    }
</script>

<section
    class="folder-section"
    data-folder-id={folder.id}
    class:drop-target={
        $photoDropTarget?.folderId === folder.id &&
        $photoDropTarget.surface === 'accordion'
    }
    style="--depth: {depth};"
    aria-label={`Contents of folder ${folder.name}`}
    ondragover={handleDragOver}
    ondragleave={handleDragLeave}
    ondrop={handleDrop}
>
    <div
        class="folder-header folder-interactive"
        data-folder-id={folder.id}
        class:active={$activeFolderId === folder.id}
        role="group"
        aria-label={`Folder ${folder.name}`}
        onpointerup={handleHeaderPointerUp}
    >
        {#if editingName}
            <form
                class="folder-rename"
                onsubmit={(event) => {
                    event.preventDefault();
                    void saveRename();
                }}
            >
                <input
                    bind:this={nameInput}
                    bind:value={draftName}
                    disabled={savingRename}
                    aria-label={`Name of folder ${folder.name}`}
                    onkeydown={handleRenameKeydown}
                />
                <button
                    class="button button-primary"
                    type="submit"
                    disabled={savingRename}
                    use:tooltip
                >
                    {savingRename ? 'Saving…' : 'Save'}
                </button>
                <button
                    class="button button-secondary"
                    type="button"
                    disabled={savingRename}
                    use:tooltip
                    onclick={cancelRename}
                >Cancel</button>
            </form>
        {:else}
            <div
                class="folder-toggle"
                role="button"
                tabindex="0"
                aria-expanded={isExpanded}
                onkeydown={handleToggleKeydown}
            >
                <span class="folder-caret" class:expanded={isExpanded}>
                    <Icon name={IconName.ChevronRight} size="sm" />
                </span>
                <span class="folder-icon">
                    <Icon
                        name={isExpanded ? IconName.OpenedFolder : IconName.Folder}
                        size="md"
                    />
                </span>
                <span class="folder-name">{folder.name}</span>
                <span class="count">
                    {isSearching
                        ? visiblePhotos.length
                        : photoCountsByFolder.get(folder.id) ?? 0}
                </span>
            </div>
            <div class="folder-actions">
                <button
                    class="button-icon scan-btn"
                    type="button"
                    title="Scan folder"
                    aria-label={`Scan ${folder.name}`}
                    disabled={scanning || $isScanning}
                    use:tooltip
                    onclick={handleScan}
                >
                    <Icon name={IconName.Refresh} size="md" />
                </button>
                <button
                    class="button-icon"
                    type="button"
                    title="Rename folder"
                    aria-label={`Rename ${folder.name}`}
                    use:tooltip
                    onclick={(event) => {
                        event.stopPropagation();
                        void beginRename();
                    }}
                >
                    <Icon name={IconName.EditPencil} size="md" />
                </button>
                <button
                    class="button-icon button-icon-warning"
                    type="button"
                    title="Remove from MAPO"
                    aria-label={`Remove ${folder.name} from MAPO`}
                    use:tooltip
                    onclick={(event) => {
                        event.stopPropagation();
                        onDeleteFolder(folder, false);
                    }}
                >
                    <Icon name={IconName.Close} size="md" />
                </button>
                <button
                    class="button-icon button-icon-danger"
                    type="button"
                    title="Delete from disk"
                    aria-label={`Delete ${folder.name} from disk`}
                    use:tooltip
                    onclick={(event) => {
                        event.stopPropagation();
                        onDeleteFolder(folder, true);
                    }}
                >
                    <Icon name={IconName.TrashCan} size="md" />
                </button>
            </div>
        {/if}
    </div>
    {#if isExpanded}
        <div class="folder-content">
            {#if isSearching}
                {#if visiblePhotos.length > 0}
                    <div class="photo-grid">
                        {#each visiblePhotos as photo (photo.id)}
                            <PhotoTile
                                {photo}
                                selectionOrder={visiblePhotos}
                                selectionContext={`folder:${folder.id}:${isSearching ? 'search' : 'all'}`}
                                variant="grid"
                                draggable={true}
                                onOpen={(photoId) => onOpenPhoto(folder.id, photoId)}
                                onRename={onRenamePhoto}
                                onDelete={onDeletePhoto}
                            />
                        {/each}
                    </div>
                {/if}
            {:else}
                {#if loading.has(folder.id)}
                    <p class="status">Loading…</p>
                {:else if failedFolders.has(folder.id)}
                    <p class="status">Could not load photos. Check notifications.</p>
                {:else if folderPhotos.length > 0}
                    <div class="photo-grid">
                        {#each folderPhotos as photo (photo.id)}
                            <PhotoTile
                                {photo}
                                selectionOrder={folderPhotos}
                                selectionContext={`folder:${folder.id}:all`}
                                variant="grid"
                                draggable={true}
                                onOpen={(photoId) => onOpenPhoto(folder.id, photoId)}
                                onRename={onRenamePhoto}
                                onDelete={onDeletePhoto}
                            />
                        {/each}
                    </div>
                {:else}
                    <p class="status">No photos in this folder.</p>
                {/if}
            {/if}

            {#if subFolders.length > 0}
                <div class="folder-children accordion-folder-children">
                    {#each subFolders as child (child.id)}
                        <svelte:self
                            folder={child}
                            depth={depth + 1}
                            {children}
                            {expanded}
                            {searchExpanded}
                            {searchPhotosByFolder}
                            {isSearching}
                            {photosByFolder}
                            {photoCountsByFolder}
                            {loading}
                            {failedFolders}
                            {onToggle}
                            {onMove}
                            {onOpenPhoto}
                            {onRenameFolder}
                            {onDeleteFolder}
                            {onRenamePhoto}
                            {onDeletePhoto}
                            {onScan}
                        />
                    {/each}
                </div>
            {/if}
        </div>
    {/if}
</section>

<style>
    .folder-section {
        position: relative;
        overflow: hidden;
        background: var(--color-surface);
        border: 1px solid var(--color-border);
    }

    .folder-section.drop-target {
        border-color: var(--color-accent);
        outline: 2px solid var(--color-accent);
        outline-offset: -2px;
        box-shadow: inset 0 0 0 1px var(--color-accent);
    }

    .folder-section.drop-target > .folder-header {
        background: var(--color-brand-container);
        border: 1px solid var(--color-border);
    }

    .folder-header {
        width: 100%;
        display: flex;
        align-items: center;
        gap: var(--space-2-25);
        padding: var(--space-3) var(--space-3-5) var(--space-3) calc(var(--space-3-5) + var(--depth) * var(--space-3));
        background: var(--color-surface-raised);
        color: var(--color-text-secondary);
        font-size: var(--font-size-md);
        line-height: var(--line-height-tight);
        cursor: pointer;
        user-select: none;
    }

    .folder-header:hover {
        background: var(--color-surface-hover);
        color: var(--color-selection-text);
    }

    .folder-toggle {
        min-width: 0;
        flex: 1;
        display: flex;
        align-items: center;
        justify-content: flex-start;
        gap: var(--space-2-25);
        padding: 0;
        background: transparent;
        color: inherit;
        cursor: pointer;
        font: inherit;
        text-align: left;
    }

    .folder-rename {
        min-width: 0;
        display: flex;
        align-items: center;
        gap: var(--space-2);
    }

    .folder-rename input {
        min-width: 0;
        flex: 1;
        padding: var(--space-2) var(--space-2-5);
        border: 1px solid var(--color-accent);
        background: var(--color-surface-inset);
        color: var(--color-text);
        font-size: var(--font-size-md);
        line-height: var(--line-height-tight);
    }

    .folder-rename .button {
        padding: var(--space-2) var(--space-2-5);
        white-space: nowrap;
    }

    .folder-header .folder-actions {
        display: flex;
        align-items: center;
        gap: var(--space-1);
        opacity: 0;
        transition: opacity 0.15s;
    }

    .scan-btn {
        color: var(--color-accent);
    }

    .scan-btn:hover:not(:disabled) {
        color: var(--color-accent-hover);
    }

    .folder-header:hover .folder-actions,
    .folder-header:focus-within .folder-actions {
        opacity: 1;
    }

    .folder-name {
        font-weight: var(--font-weight-semibold);
        font-size: var(--font-size-md);
        line-height: var(--line-height-tight);
    }

    .count {
        min-width: 24px;
        padding: var(--space-0-5) var(--space-1-75);
        background: var(--color-surface-selected);
        color: var(--color-text-muted);
        font-size: var(--font-size-xs);
        font-weight: var(--font-weight-medium);
        text-align: center;
    }

    .folder-content {
        padding: var(--space-3-5);
        border-top: 1px solid var(--color-border);
        background: var(--color-surface-);
    }

    .photo-grid {
        display: grid;
        grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
        gap: var(--space-3);
    }

    .accordion-folder-children {
        gap: var(--space-2-5);
        margin-top: var(--space-3-5);
    }

    .status {
        margin: var(--space-1-5);
        color: var(--color-text-muted);
        font-size: var(--font-size-md);
    }

</style>
