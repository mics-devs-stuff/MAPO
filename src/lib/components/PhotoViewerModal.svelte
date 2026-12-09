<script lang="ts">
    import { tick } from 'svelte';
    import { get } from 'svelte/store';
    import {
        getFolderSources,
        getPhotoViewerImage,
        thumbnailSrc,
    } from '../api/tauri';
    import { photos } from '../stores/app';
    import { folders } from '../stores/folders';
    import { IconName } from '../types/icons';
    import { movePhoto, renamePhotoItem } from '../stores/library';
    import Icon from './Icon.svelte';
    import { notifyError } from '../stores/notifications';
    import { tooltip } from '../actions/tooltip';
    import {
        closePhotoViewer,
        navigatePhotoViewer,
        photoViewer,
        updatePhotoViewerPhoto,
    } from '../stores/photoViewer';

    let dialogElement = $state<HTMLDialogElement | null>(null);
    let nameInput = $state<HTMLInputElement | null>(null);
    let destinationFolderId = $state('');
    let destinationFolderIds = $state<Set<number>>(new Set());
    let destinationsLoading = $state(false);
    let destinationsFailed = $state(false);
    let actionBusy = $state(false);
    let editingName = $state(false);
    let draftName = $state('');
    let imageError = $state(false);
    let imageLoading = $state(false);
    let viewerImageUrl = $state('');

    let currentPhoto = $derived(
        $photoViewer ? $photoViewer.photos[$photoViewer.currentIndex] : null
    );
    let viewerOpen = $derived($photoViewer !== null);
    $effect(() => {
        if ($photoViewer && dialogElement && !dialogElement.open) {
            dialogElement.showModal();
        }
    });

    $effect(() => {
        const folderList = $folders;
        if (!viewerOpen) return;

        let cancelled = false;
        destinationsLoading = true;
        destinationsFailed = false;
        void Promise.all(
            folderList.map(async (folder) => {
                const sources = await getFolderSources(folder.id);
                return sources.length > 0 ? folder.id : null;
            })
        )
            .then((ids) => {
                if (!cancelled) {
                    destinationFolderIds = new Set(
                        ids.filter((id): id is number => id !== null)
                    );
                }
            })
            .catch((error: unknown) => {
                if (!cancelled) {
                    destinationsFailed = true;
                    notifyError(error);
                }
            })
            .finally(() => {
                if (!cancelled) destinationsLoading = false;
            });

        return () => {
            cancelled = true;
        };
    });

    $effect(() => {
        const photo = currentPhoto;
        if (!photo) return;

        let cancelled = false;
        viewerImageUrl = '';
        imageError = false;
        imageLoading = true;
        void getPhotoViewerImage(photo.id)
            .then((path) => {
                if (!cancelled) viewerImageUrl = thumbnailSrc(path);
            })
            .catch((error: unknown) => {
                if (!cancelled) {
                    imageError = true;
                    notifyError(error);
                }
            })
            .finally(() => {
                if (!cancelled) imageLoading = false;
            });

        return () => {
            cancelled = true;
        };
    });

    async function beginRename() {
        if (!currentPhoto) return;
        draftName = currentPhoto.file_name;
        editingName = true;
        await tick();
        nameInput?.focus();
        nameInput?.select();
    }

    async function saveRename() {
        if (!currentPhoto || actionBusy) return;
        const photoId = currentPhoto.id;
        const newName = draftName.trim();
        if (!newName || newName === currentPhoto.file_name) {
            editingName = false;
            return;
        }

        actionBusy = true;
        try {
            await renamePhotoItem(photoId, newName);
            const updated = get(photos).find((photo) => photo.id === photoId);
            if (updated) updatePhotoViewerPhoto(updated);
            editingName = false;
        } catch (error) {
            notifyError(error);
            nameInput?.focus();
        } finally {
            actionBusy = false;
        }
    }

    async function moveCurrentPhoto() {
        if (!currentPhoto || !destinationFolderId || actionBusy) return;
        const targetId = Number(destinationFolderId);
        if (!Number.isInteger(targetId) || !destinationFolderIds.has(targetId)) return;
        const photoId = currentPhoto.id;

        actionBusy = true;
        try {
            const sources = await getFolderSources(targetId);
            if (sources.length === 0) {
                throw new Error('The selected folder has no filesystem destination.');
            }
            await movePhoto(photoId, targetId);
            const updated = get(photos).find((photo) => photo.id === photoId);
            if (updated) updatePhotoViewerPhoto(updated);
            destinationFolderId = '';
        } catch (error) {
            notifyError(error);
        } finally {
            actionBusy = false;
        }
    }

    function closeModal() {
        if (actionBusy) return;
        if (dialogElement?.open) dialogElement.close();
        closePhotoViewer();
    }

    function handleWindowKeydown(event: KeyboardEvent) {
        if (!$photoViewer) return;
        const target = event.target;
        const isEditingControl =
            target instanceof HTMLElement &&
            (target.isContentEditable ||
                target instanceof HTMLInputElement ||
                target instanceof HTMLSelectElement ||
                target instanceof HTMLTextAreaElement);

        if (!isEditingControl && event.key === 'ArrowLeft') {
            if (actionBusy) return;
            event.preventDefault();
            navigatePhotoViewer(-1);
            editingName = false;
            destinationFolderId = '';
        } else if (!isEditingControl && event.key === 'ArrowRight') {
            if (actionBusy) return;
            event.preventDefault();
            navigatePhotoViewer(1);
            editingName = false;
            destinationFolderId = '';
        }
    }

    function showPrevious() {
        navigatePhotoViewer(-1);
        editingName = false;
        destinationFolderId = '';
    }

    function showNext() {
        navigatePhotoViewer(1);
        editingName = false;
        destinationFolderId = '';
    }

    function cancelRename() {
        editingName = false;
    }

    function handleImageError() {
        if (imageError) return;
        imageError = true;
        notifyError(new Error('Unable to display this photo.'));
    }

    function handleCancel(event: Event) {
        event.preventDefault();
        if (actionBusy) return;
        if (editingName) {
            editingName = false;
        } else {
            closeModal();
        }
    }
</script>

<svelte:window onkeydown={handleWindowKeydown} />

{#if $photoViewer && currentPhoto}
    <dialog
        bind:this={dialogElement}
        class="photo-viewer"
        aria-label="Photo viewer"
        oncancel={handleCancel}
    >
        <div class="viewer-toolbar">
            <div class="photo-position">
                {$photoViewer.currentIndex + 1} / {$photoViewer.photos.length}
            </div>
            <div class="viewer-actions">
                <select
                    bind:value={destinationFolderId}
                    aria-label="Move photo to a folder"
                    disabled={destinationsLoading || destinationsFailed || actionBusy || editingName}
                    use:tooltip={'Choose a destination folder'}
                >
                    <option value="">
                        {destinationsLoading ? 'Loading folders…' : 'Move to…'}
                    </option>
                    {#each $folders as folder (folder.id)}
                        {#if folder.id !== currentPhoto.folder_id && destinationFolderIds.has(folder.id)}
                            <option value={String(folder.id)}>{folder.name}</option>
                        {/if}
                    {/each}
                </select>
                {#if !destinationsLoading && !destinationsFailed && destinationFolderIds.size === 0}
                    <span class="action-hint">No folders with disk locations are available.</span>
                {/if}
                <button
                    class="button button-secondary"
                    type="button"
                    disabled={!destinationFolderId || actionBusy || editingName}
                    use:tooltip
                    onclick={moveCurrentPhoto}
                >Move</button>
                {#if editingName}
                    <button
                        class="button button-primary"
                        type="button"
                        disabled={actionBusy}
                        use:tooltip
                        onclick={saveRename}
                    >{actionBusy ? 'Saving…' : 'Save'}</button>
                    <button
                        class="button button-secondary"
                        type="button"
                        disabled={actionBusy}
                        use:tooltip
                        onclick={cancelRename}
                    >Cancel</button>
                {:else}
                    <button
                        class="button button-secondary"
                        type="button"
                        disabled={actionBusy}
                        use:tooltip
                        onclick={beginRename}
                    >Rename</button>
                {/if}
                <button
                    class="button-icon close-button"
                    type="button"
                    disabled={actionBusy}
                    aria-label="Close photo viewer"
                    title="Close (Esc)"
                    use:tooltip
                    onclick={closeModal}
                >
                    <Icon name={IconName.Close} size="md" />
                </button>
            </div>
        </div>

        <div class="viewer-image-wrap">
            {#if imageError}
                <Icon name={IconName.Unavailable} size="xl" label="Photo unavailable" />
            {:else if imageLoading}
                <p class="image-error" role="status">Loading photo…</p>
            {:else}
                <img
                    class="viewer-image"
                    src={viewerImageUrl}
                    alt={currentPhoto.file_name}
                    onerror={handleImageError}
                    decoding="async"
                    fetchpriority="high"
                />
            {/if}
        </div>

        {#if $photoViewer.photos.length > 1}
            <button
                class="button-icon navigation previous"
                type="button"
                disabled={actionBusy}
                aria-label="Previous photo"
                title="Previous (←)"
                use:tooltip
                onclick={showPrevious}
            >
                <Icon name={IconName.ChevronLeft} size="lg" />
            </button>
            <button
                class="button-icon navigation next"
                type="button"
                disabled={actionBusy}
                aria-label="Next photo"
                title="Next (→)"
                use:tooltip
                onclick={showNext}
            >
                <Icon name={IconName.ChevronRight} size="lg" />
            </button>
        {/if}

        <footer class="viewer-footer">
            {#if editingName}
                <input
                    bind:this={nameInput}
                    bind:value={draftName}
                    aria-label="Photo name"
                    disabled={actionBusy}
                    onkeydown={(event) => {
                        if (event.key === 'Enter') {
                            event.preventDefault();
                            void saveRename();
                        }
                    }}
                />
            {:else}
                <h2>{currentPhoto.file_name}</h2>
            {/if}
        </footer>
    </dialog>
{/if}

<style>
    .photo-viewer {
        position: fixed;
        inset: 0;
        z-index: 1000;
        width: 100vw;
        height: 100vh;
        max-width: none;
        max-height: none;
        margin: 0;
        padding: var(--space-4);
        overflow: hidden;
        border: 0;
        background: var(--color-neutral-950);
        color: var(--color-neutral-0);
    }

    .photo-viewer::backdrop {
        background: var(--color-overlay);
        backdrop-filter: blur(2px);
    }

    .viewer-toolbar {
        position: absolute;
        z-index: 2;
        top: var(--space-4);
        left: var(--space-4);
        right: var(--space-4);
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: var(--space-4);
    }

    .photo-position {
        color: var(--color-neutral-100);
        font-size: var(--font-size-sm);
    }

    .action-hint {
        max-width: 240px;
        color: var(--color-neutral-200);
        font-size: var(--font-size-xs);
    }

    .viewer-actions {
        display: flex;
        align-items: center;
        justify-content: flex-end;
        gap: var(--space-2);
    }

    .viewer-actions select {
        max-width: min(240px, 30vw);
        padding: var(--space-2-5) var(--space-3);
        border: 2px solid var(--color-neutral-600);
        border-radius: var(--radius-md);
        background: var(--color-neutral-900);
        color: var(--color-neutral-0);
        font: inherit;
        font-size: var(--font-size-sm);
    }

    .viewer-actions .button-secondary {
        background: var(--color-neutral-800);
        color: var(--color-neutral-0);
    }

    .viewer-actions .button-secondary:hover:not(:disabled) {
        background: var(--color-neutral-700);
    }

    .close-button {
        width: 40px;
        height: 40px;
        background: var(--color-neutral-800);
        color: var(--color-neutral-0);
        font-size: var(--font-size-2xl);
    }

    .close-button:disabled,
    .navigation:disabled {
        cursor: not-allowed;
        opacity: 0.55;
    }

    .close-button:hover {
        background: var(--color-neutral-700);
        color: var(--color-neutral-0);
    }

    .viewer-image-wrap {
        position: absolute;
        inset: 72px var(--space-16) 88px;
        display: flex;
        height: 80%;
        align-items: center;
        justify-content: center;
    }

    .viewer-image {
        display: block;
        max-width: 100%;
        max-height: 100%;
        object-fit: contain;
    }

    .navigation {
        position: absolute;
        z-index: 2;
        top: 50%;
        width: 48px;
        height: 48px;
        transform: translateY(-50%);
        background: var(--color-neutral-800);
        color: var(--color-neutral-0);
        font-size: var(--font-size-3xl);
    }

    .navigation:hover {
        background: var(--color-neutral-700);
        color: var(--color-neutral-0);
    }

    .previous {
        left: var(--space-4);
    }

    .next {
        right: var(--space-4);
    }

    .viewer-footer {
        position: absolute;
        right: var(--space-6);
        bottom: var(--space-5);
        left: var(--space-6);
        display: flex;
        flex-direction: column;
        align-items: center;
        gap: var(--space-2);
        text-align: center;
    }

    .viewer-footer h2 {
        max-width: 100%;
        margin: 0;
        color: var(--color-neutral-0);
        font-size: var(--font-size-lg);
        font-weight: var(--font-weight-medium);
        overflow-wrap: anywhere;
    }

    .viewer-footer input {
        width: min(640px, 80vw);
        padding: var(--space-2-5) var(--space-3);
        border: 2px solid var(--color-accent);
        border-radius: var(--radius-md);
        background: var(--color-neutral-900);
        color: var(--color-neutral-0);
        font: inherit;
        font-size: var(--font-size-lg);
        text-align: center;
    }

    @media (max-width: 640px) {
        .photo-viewer {
            padding: var(--space-2);
        }

        .viewer-toolbar {
            top: var(--space-2);
            left: var(--space-2);
            right: var(--space-2);
            align-items: flex-start;
        }

        .viewer-actions {
            flex-wrap: wrap;
        }

        .viewer-actions select {
            max-width: 42vw;
        }

        .viewer-actions .button {
            padding: var(--space-2) var(--space-2-5);
            font-size: var(--font-size-xs);
        }

        .viewer-image-wrap {
            inset: 116px var(--space-2) 84px;
        }

        .navigation {
            width: 40px;
            height: 40px;
        }

        .previous {
            left: var(--space-2);
        }

        .next {
            right: var(--space-2);
        }
    }
</style>
