<script lang="ts">
    import { tick } from 'svelte';
    import { get } from 'svelte/store';
    import {
        getFolderSources,
        getPhotoViewerImage,
        setPhotoRating,
        setViewerCachePhotoActive,
        thumbnailSrc,
    } from '../api/tauri';
    import { photos } from '../stores/app';
    import { folders } from '../stores/folders';
    import { IconName } from '../types/icons';
    import { movePhotos, renamePhotoItem } from '../stores/library';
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
    let destinationSearch = $state('');
    let destinationMenuOpen = $state(false);
    let highlightedDestinationIndex = $state(-1);
    let destinationFolderIds = $state<Set<number>>(new Set());
    let destinationsLoading = $state(true);
    let destinationsReady = $state(false);
    let destinationsFailed = $state(false);
    let actionBusy = $state(false);
    let editingName = $state(false);
    let draftName = $state('');
    let imageError = $state(false);
    let imageLoading = $state(false);
    let viewerImageUrl = $state('');
    let zoomLevel = $state(1);
    let imageOffsetX = $state(0);
    let imageOffsetY = $state(0);
    let dragStart = { x: 0, y: 0 };
    let offsetStart = { x: 0, y: 0 };
    let ratingBusy = $state(false);

    let currentPhoto = $derived(
        $photoViewer ? $photoViewer.photos[$photoViewer.currentIndex] : null
    );
    let currentPhotoId = $derived(currentPhoto?.id ?? null);
    let currentPhotoImageKey = $derived(
        currentPhoto
            ? `${currentPhoto.id}:${currentPhoto.current_path}`
            : ''
    );
    let availableDestinations = $derived(
        $folders.filter(
            (folder) =>
                folder.id !== currentPhoto?.folder_id &&
                destinationFolderIds.has(folder.id) &&
                folder.name.toLowerCase().includes(destinationSearch.trim().toLowerCase())
        )
    );
    $effect(() => {
        if ($photoViewer && dialogElement && !dialogElement.open) {
            dialogElement.showModal();
        }
    });

    $effect(() => {
        const folderList = $folders;
        let cancelled = false;
        destinationsLoading = true;
        destinationsReady = false;
        destinationFolderIds = new Set();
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
                    destinationsReady = true;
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
        const photoId = currentPhotoId;
        if (photoId === null) return;
        void setViewerCachePhotoActive(photoId, true).catch(notifyError);
        return () => {
            void setViewerCachePhotoActive(photoId, false).catch(notifyError);
        };
    });

    $effect(() => {
        currentPhotoId;
        destinationFolderId = '';
        destinationSearch = '';
        destinationMenuOpen = false;
        highlightedDestinationIndex = -1;
    });

    $effect(() => {
        const imageKey = currentPhotoImageKey;
        if (!imageKey) return;
        const separatorIndex = imageKey.indexOf(':');
        const photoId = Number(imageKey.slice(0, separatorIndex));
        if (!Number.isInteger(photoId) || photoId <= 0) return;

        let cancelled = false;
        viewerImageUrl = '';
        imageError = false;
        imageLoading = true;
        zoomLevel = 1;
        imageOffsetX = 0;
        imageOffsetY = 0;
        void getPhotoViewerImage(photoId)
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

    function handleViewerWheel(event: WheelEvent) {
        event.preventDefault();
        const nextZoom = Math.max(1, Math.min(4, zoomLevel - event.deltaY * 0.002));
        if (nextZoom === 1) {
            zoomLevel = 1;
            imageOffsetX = 0;
            imageOffsetY = 0;
            return;
        }
        const bounds = event.currentTarget instanceof HTMLElement
            ? event.currentTarget.getBoundingClientRect()
            : null;
        if (bounds) {
            const x = event.clientX - bounds.left - bounds.width / 2;
            const y = event.clientY - bounds.top - bounds.height / 2;
            const scale = nextZoom / zoomLevel;
            imageOffsetX = x - (x - imageOffsetX) * scale;
            imageOffsetY = y - (y - imageOffsetY) * scale;
        }
        zoomLevel = nextZoom;
    }

    function handleImagePointerDown(event: PointerEvent) {
        if (zoomLevel <= 1 || event.button !== 0) return;
        event.preventDefault();
        dragStart = { x: event.clientX, y: event.clientY };
        offsetStart = { x: imageOffsetX, y: imageOffsetY };
        (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    }

    function handleImagePointerMove(event: PointerEvent) {
        if (!event.currentTarget || !(event.currentTarget as HTMLElement).hasPointerCapture(event.pointerId)) {
            return;
        }
        imageOffsetX = offsetStart.x + event.clientX - dragStart.x;
        imageOffsetY = offsetStart.y + event.clientY - dragStart.y;
    }

    async function rateCurrentPhoto(rating: number) {
        if (!currentPhoto || ratingBusy || actionBusy) return;
        ratingBusy = true;
        try {
            await setPhotoRating(currentPhoto.id, rating);
            const updated = { ...currentPhoto, rating };
            photos.update((items) =>
                items.map((photo) => (photo.id === updated.id ? updated : photo))
            );
            updatePhotoViewerPhoto(updated);
        } catch (error) {
            notifyError(error);
        } finally {
            ratingBusy = false;
        }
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

    function selectDestination(folderId: number) {
        const folder = $folders.find((item) => item.id === folderId);
        if (!folder) return;
        destinationFolderId = String(folder.id);
        destinationSearch = folder.name;
        destinationMenuOpen = false;
    }

    function handleDestinationKeydown(event: KeyboardEvent) {
        if (event.key === 'ArrowDown') {
            event.preventDefault();
            destinationMenuOpen = true;
            if (availableDestinations.length > 0) {
                highlightedDestinationIndex =
                    (highlightedDestinationIndex + 1) % availableDestinations.length;
            }
        } else if (event.key === 'ArrowUp') {
            event.preventDefault();
            destinationMenuOpen = true;
            if (availableDestinations.length > 0) {
                highlightedDestinationIndex =
                    highlightedDestinationIndex < 0
                        ? availableDestinations.length - 1
                        : (highlightedDestinationIndex - 1 + availableDestinations.length) %
                          availableDestinations.length;
            }
        } else if (event.key === 'Enter' && destinationMenuOpen) {
            event.preventDefault();
            const folder =
                availableDestinations[highlightedDestinationIndex] ?? availableDestinations[0];
            if (folder) selectDestination(folder.id);
        } else if (event.key === 'Escape' && destinationMenuOpen) {
            event.preventDefault();
            destinationMenuOpen = false;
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
            await movePhotos([photoId], targetId);
            const updated = get(photos).find((photo) => photo.id === photoId);
            if (updated) updatePhotoViewerPhoto(updated);
            destinationFolderId = '';
            destinationSearch = '';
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

        if (!isEditingControl && /^[1-5]$/.test(event.key)) {
            event.preventDefault();
            void rateCurrentPhoto(Number(event.key));
            return;
        }

        if (!isEditingControl && event.key === 'ArrowLeft') {
            if (actionBusy) return;
            event.preventDefault();
            navigatePhotoViewer(-1);
            editingName = false;
            destinationFolderId = '';
            destinationSearch = '';
            destinationMenuOpen = false;
        } else if (!isEditingControl && event.key === 'ArrowRight') {
            if (actionBusy) return;
            event.preventDefault();
            navigatePhotoViewer(1);
            editingName = false;
            destinationFolderId = '';
            destinationSearch = '';
            destinationMenuOpen = false;
        }
    }

    function showPrevious() {
        navigatePhotoViewer(-1);
        editingName = false;
        destinationFolderId = '';
        destinationSearch = '';
        destinationMenuOpen = false;
    }

    function showNext() {
        navigatePhotoViewer(1);
        editingName = false;
        destinationFolderId = '';
        destinationSearch = '';
        destinationMenuOpen = false;
    }

    function cancelRename() {
        editingName = false;
    }

    function handleImageError() {
        if (imageError) return;
        imageError = true;
        notifyError(new Error('Unable to display this photo.'));
    }

    function resetImageZoom() {
        zoomLevel = 1;
        imageOffsetX = 0;
        imageOffsetY = 0;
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
        autofocus
        tabindex="-1"
        aria-label="Photo viewer"
        oncancel={handleCancel}
    >
        <div class="viewer-toolbar">
            <div class="photo-position">
                {$photoViewer.currentIndex + 1} / {$photoViewer.photos.length}
            </div>
            <div class="viewer-actions">
                <div class="destination-picker">
                    <input
                        class="destination-input"
                        type="text"
                        role="combobox"
                        aria-label="Move photo to a folder"
                        aria-autocomplete="list"
                        aria-expanded={destinationMenuOpen}
                        aria-controls="move-folder-options"
                        aria-activedescendant={destinationMenuOpen &&
                        availableDestinations[highlightedDestinationIndex]
                            ? `move-folder-option-${availableDestinations[highlightedDestinationIndex].id}`
                            : undefined}
                        placeholder={destinationsLoading
                            ? 'Loading folders…'
                            : destinationsFailed
                              ? 'Folders unavailable'
                              : 'Search folders…'}
                        value={destinationSearch}
                        disabled={destinationsLoading ||
                            destinationsFailed ||
                            !destinationsReady ||
                            destinationFolderIds.size === 0 ||
                            actionBusy ||
                            editingName}
                        use:tooltip={'Search for a destination folder'}
                        onfocus={() => (destinationMenuOpen = true)}
                        oninput={(event) => {
                            destinationSearch = event.currentTarget.value;
                            destinationFolderId = '';
                            highlightedDestinationIndex = -1;
                            destinationMenuOpen = true;
                        }}
                        onkeydown={handleDestinationKeydown}
                        onblur={() => {
                            window.setTimeout(() => (destinationMenuOpen = false), 120);
                        }}
                    />
                    {#if destinationMenuOpen &&
                        !destinationsLoading &&
                        !destinationsFailed &&
                        destinationsReady &&
                        !editingName}
                        <div
                            id="move-folder-options"
                            class="destination-options"
                            role="listbox"
                            aria-label="Destination folders"
                        >
                            {#each availableDestinations as folder, index (folder.id)}
                                <button
                                    id={`move-folder-option-${folder.id}`}
                                    class:highlighted={index === highlightedDestinationIndex}
                                    class="destination-option"
                                    type="button"
                                    role="option"
                                    aria-selected={index === highlightedDestinationIndex}
                                    onmousedown={(event) => event.preventDefault()}
                                    onclick={() => selectDestination(folder.id)}
                                >{folder.name}</button>
                            {:else}
                                <span class="destination-empty">
                                    {destinationSearch
                                        ? 'No matching folders.'
                                        : 'No other destination folders.'}
                                </span>
                            {/each}
                        </div>
                    {/if}
                </div>
                {#if !destinationsLoading && !destinationsFailed && destinationFolderIds.size === 0}
                    <span class="action-hint">No folders with disk locations are available.</span>
                {/if}
                <button
                    class="button button-primary"
                    type="button"
                    disabled={!destinationFolderId ||
                        actionBusy ||
                        editingName ||
                        destinationsLoading ||
                        destinationsFailed}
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

        <div
            class="viewer-image-wrap"
            title="Scroll to zoom, drag to pan, and scroll out to reset"
            onwheel={handleViewerWheel}
        >
            {#if imageError}
                <Icon name={IconName.Unavailable} size="xl" label="Photo unavailable" />
            {:else if imageLoading || !viewerImageUrl}
                <p class="image-error" role="status">Loading photo…</p>
            {:else}
                <img
                    class="viewer-image"
                    src={viewerImageUrl}
                    alt={currentPhoto.file_name}
                    onerror={handleImageError}
                    ondblclick={resetImageZoom}
                    onpointerdown={handleImagePointerDown}
                    onpointermove={handleImagePointerMove}
                    decoding="async"
                    fetchpriority="high"
                    style={`transform: translate(${imageOffsetX}px, ${imageOffsetY}px) scale(${zoomLevel}); cursor: ${zoomLevel > 1 ? 'grab' : 'zoom-in'};`}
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
                        } else if (event.key === 'Escape') {
                            event.preventDefault();
                            cancelRename();
                        }
                    }}
                />
            {:else}
                <button
                    class="photo-title"
                    type="button"
                    disabled={actionBusy}
                    title="Click to rename"
                    use:tooltip
                    onclick={beginRename}
                >{currentPhoto.file_name}</button>
            {/if}
        </footer>

        <div
            class="viewer-rating"
            role="group"
            aria-label={`Rate photo ${currentPhoto.file_name}`}
        >
            {#each [1, 2, 3, 4, 5] as rating}
                <button
                    class:active={rating <= currentPhoto.rating}
                    type="button"
                    aria-label={`Rate ${rating} out of 5 stars`}
                    aria-pressed={currentPhoto.rating === rating}
                    title={`Rate ${rating} out of 5 stars (${rating})`}
                    disabled={ratingBusy || actionBusy}
                    onclick={() => void rateCurrentPhoto(rating)}
                >★</button>
            {/each}
        </div>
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

    .destination-picker {
        position: relative;
        width: min(240px, 30vw);
    }

    .destination-input {
        width: 100%;
        padding: var(--space-2-5) var(--space-3);
        border: 1px solid var(--color-neutral-600);
        background: var(--color-neutral-900);
        color: var(--color-neutral-0);
        font: inherit;
        font-size: var(--font-size-sm);
    }

    .destination-input:focus {
        outline: 2px solid var(--color-accent);
        outline-offset: 1px;
    }

    .destination-options {
        position: absolute;
        z-index: 4;
        top: calc(100% + var(--space-1));
        right: 0;
        left: 0;
        max-height: 240px;
        overflow-y: auto;
        border: 1px solid var(--color-neutral-600);
        background: var(--color-neutral-900);
        box-shadow: 0 4px 12px rgb(0 0 0 / 35%);
    }

    .destination-option {
        display: block;
        width: 100%;
        padding: var(--space-2) var(--space-3);
        background: transparent;
        color: var(--color-neutral-0);
        font: inherit;
        font-size: var(--font-size-sm);
        text-align: left;
        cursor: pointer;
    }

    .destination-option:hover,
    .destination-option.highlighted {
        background: var(--color-neutral-700);
    }

    .destination-empty {
        display: block;
        padding: var(--space-2) var(--space-3);
        color: var(--color-neutral-200);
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
        align-items: center;
        justify-content: center;
        overflow: hidden;
        touch-action: none;
    }

    .viewer-image {
        display: block;
        max-width: 100%;
        max-height: 100%;
        object-fit: contain;
        transform-origin: center;
        user-select: none;
        -webkit-user-drag: none;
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

    .viewer-rating {
        position: absolute;
        z-index: 3;
        bottom: var(--space-5);
        left: var(--space-6);
        display: flex;
        gap: var(--space-1);
    }

    .viewer-rating button {
        padding: 0 var(--space-0-5);
        background: transparent;
        color: var(--color-neutral-500);
        font-size: var(--font-size-2xl);
        line-height: 1;
        cursor: pointer;
    }

    .viewer-rating button.active,
    .viewer-rating button:hover:not(:disabled) {
        color: #ffd45c;
    }

    .viewer-rating button:disabled {
        cursor: not-allowed;
        opacity: 0.6;
    }

    .viewer-footer .photo-title {
        max-width: 100%;
        margin: 0;
        padding: var(--space-1) var(--space-2);
        border: 1px solid transparent;
        background: transparent;
        color: var(--color-neutral-0);
        font-size: var(--font-size-lg);
        font-weight: var(--font-weight-medium);
        overflow-wrap: anywhere;
        cursor: text;
    }

    .viewer-footer .photo-title:hover,
    .viewer-footer .photo-title:focus-visible {
        border-color: var(--color-neutral-600);
        background: var(--color-neutral-900);
        outline: none;
    }

    .viewer-footer input {
        width: min(640px, 80vw);
        padding: var(--space-2-5) var(--space-3);
        border: 1px solid var(--color-accent);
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

        .destination-picker {
            width: min(42vw, 240px);
        }

        .viewer-actions .button {
            padding: var(--space-2) var(--space-2-5);
            font-size: var(--font-size-xs);
        }

        .viewer-image-wrap {
            inset: 116px var(--space-2) 84px;
        }

        .viewer-rating {
            bottom: var(--space-3);
            left: var(--space-3);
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
