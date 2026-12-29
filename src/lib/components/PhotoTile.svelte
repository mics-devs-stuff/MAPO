<script lang="ts">
    import { tick } from 'svelte';
    import { getThumbnail, thumbnailSrc } from '../api/tauri';
    import {
        internalDraggedPhotoId,
        internalPhotoDrag,
        photoDropTarget,
        selectedPhotoIds,
        selectPhotosFromOrder,
    } from '../stores/app';
    import type { PhotoMeta } from '../types';
    import { IconName } from '../types/icons';
    import Icon from './Icon.svelte';
    import Checkbox from './Checkbox.svelte';
    import { notifyError } from '../stores/notifications';
    import { tooltip } from '../actions/tooltip';
    import { platform } from '../platform';

    export let photo: PhotoMeta = {
         id: 0,
         current_path: '',
         dominant_color_lab: null,
         height: 0,
         width: 0,
         file_name: '',
         taken_at: null,
         folder_id: null,
         file_size: 0,
         rating: 0
     };
    export let selected: boolean = false;
    export let onSelect: (
        id: number,
        multi: boolean,
        range: boolean,
        context: string
    ) => void = (
        id,
        multi,
        range,
        context,
    ) =>
        selectPhotosFromOrder(
            id,
            selectionOrder.map((item) => item.id),
            multi,
            range,
            context
        );
    export let selectionOrder: PhotoMeta[] = [photo];
    export let selectionContext = 'default';
    export let onOpen: ((photoId: number) => void) | undefined = undefined;
    export let variant: 'mosaic' | 'grid' = 'mosaic';
    export let x = 0;
    export let y = 0;
    export let draggable = false;
    export let onRename:
        | ((photo: PhotoMeta, newName: string) => void | Promise<void>)
        | undefined = undefined;
    export let onDelete: ((photo: PhotoMeta, fromDisk: boolean) => void) | undefined = undefined;

    let thumbnailUrl: string | null = null;
    let loading = true;
    let requestSequence = 0;
    let editingName = false;
    let draftName = '';
    let nameInput: HTMLInputElement | null = null;
    let suppressTileDrag = false;

    $: isSelected = selected || $selectedPhotoIds.has(photo.id);
    $: fallbackColor = photo.dominant_color_lab
        ? `lab(${photo.dominant_color_lab[0]}% ${photo.dominant_color_lab[1]} ${photo.dominant_color_lab[2]})`
        : 'var(--color-skeleton)';

    $: photoKey = `${photo.id}:${photo.current_path}`;
    $: {
        void photoKey;
        void loadThumbnail(photo.id);
    }

    async function loadThumbnail(photoId: number) {
        const sequence = ++requestSequence;
        loading = true;
        thumbnailUrl = null;
        for (let attempt = 0; attempt < 2; attempt += 1) {
            try {
                const path = await getThumbnail(photoId);
                if (sequence === requestSequence) thumbnailUrl = thumbnailSrc(path);
                break;
            } catch {
                if (sequence !== requestSequence) return;
                if (attempt === 0) {
                    await new Promise((resolve) => window.setTimeout(resolve, 200));
                }
            }
        }
        if (sequence === requestSequence) loading = false;
    }

    function handleClick(e: MouseEvent) {
        const primaryPressed =
            platform.primaryModifier === 'meta' ? e.metaKey : e.ctrlKey;
        const range = e.shiftKey;
        if (primaryPressed || e.shiftKey) {
            e.preventDefault();
            onSelect(photo.id, primaryPressed && !range, range, selectionContext);
            return;
        }
        if (variant === 'grid' && onOpen) {
            onOpen(photo.id);
            return;
        }
        onSelect(photo.id, false, false, selectionContext);
    }

    function handleKeydown(e: KeyboardEvent) {
        if (e.key === 'Enter' || e.key === ' ') {
            e.preventDefault();
            const primaryPressed =
                platform.primaryModifier === 'meta' ? e.metaKey : e.ctrlKey;
            const range = e.shiftKey;
            if (e.shiftKey || primaryPressed) {
                onSelect(photo.id, primaryPressed && !range, range, selectionContext);
                return;
            }
            if (variant === 'grid' && onOpen) {
                onOpen(photo.id);
                return;
            }
            onSelect(photo.id, false, false, selectionContext);
        }
    }

    function toggleSelection() {
        onSelect(photo.id, true, false, selectionContext);
    }

    function handleDoubleClick() {
        if (variant === 'mosaic') onOpen?.(photo.id);
    }

    function handleDragStart(e: DragEvent) {
        if (suppressTileDrag || !draggable || !e.dataTransfer) {
            e.preventDefault();
            return;
        }
        internalPhotoDrag.set(true);
        internalDraggedPhotoId.set(photo.id);
        e.dataTransfer.effectAllowed = 'move';
        const draggedIds = $selectedPhotoIds.has(photo.id)
            ? Array.from($selectedPhotoIds)
            : [photo.id];
        e.dataTransfer.setData('application/x-mappo-photo-ids', JSON.stringify(draggedIds));
        e.dataTransfer.setData('application/x-mappo-photo-id', String(photo.id));
        e.dataTransfer.setData('text/plain', String(photo.id));
    }

    function handleDragEnd() {
        suppressTileDrag = false;
        window.setTimeout(() => {
            internalPhotoDrag.set(false);
            internalDraggedPhotoId.set(null);
            photoDropTarget.set(null);
        }, 150);
    }

    async function beginNameEdit() {
        if (!onRename) return;
        draftName = photo.file_name;
        editingName = true;
        await tick();
        nameInput?.focus();
    }

    async function saveName() {
        const newName = draftName.trim();
        if (!newName || newName === photo.file_name) {
            editingName = false;
            return;
        }
        try {
            await onRename?.(photo, newName);
            editingName = false;
        } catch (error) {
            notifyError(error);
            nameInput?.focus();
        }
    }

    function handleNameKeydown(event: KeyboardEvent) {
        if (event.key === 'Enter') {
            event.preventDefault();
            void saveName();
        } else if (event.key === 'Escape') {
            event.preventDefault();
            editingName = false;
        }
    }

    function handlePointerDown(event: MouseEvent) {
        suppressTileDrag =
            (event.target as HTMLElement | null)?.closest('.photo-name') !== null;
    }

    function handlePointerUp() {
        suppressTileDrag = false;
    }

    function selectBaseName() {
        if (!nameInput) return;
        const dotIndex = draftName.lastIndexOf('.');
        const end = dotIndex > 0 ? dotIndex : draftName.length;
        nameInput.setSelectionRange(0, end);
    }

    function handleNameClick(event: MouseEvent) {
        if (!nameInput) return;
        if (event.detail >= 3) {
            nameInput.select();
        } else if (event.detail === 2) {
            selectBaseName();
        }
    }
</script>

<div
    class="tile"
    class:selected={isSelected}
    class:grid={variant === 'grid'}
    style="left: {x}px; top: {y}px; background: {fallbackColor}; --photo-aspect-ratio: {photo.width && photo.height ? photo.width / photo.height : 1};"
    ondblclick={(event) => { event.stopPropagation(); handleDoubleClick(); }}
    onmousedown={handlePointerDown}
    onmouseup={handlePointerUp}
    ondragstart={handleDragStart}
    ondragend={handleDragEnd}
    {draggable}
>
    <div class="tile-selection">
        <Checkbox
            checked={isSelected}
            label={`Select ${photo.file_name}`}
            onChange={toggleSelection}
        />
    </div>
    {#if onRename || onDelete}
        <div class="tile-actions">
            {#if onRename}
                <button
                    class="button-icon button-icon-overlay"
                    type="button"
                    title="Rename photo"
                    aria-label="Rename photo"
                    use:tooltip
                    onclick={(event) => { event.stopPropagation(); beginNameEdit(); }}
                ><Icon name={IconName.EditPencil} size="sm" /></button>
            {/if}
            {#if onDelete}
                <button
                    class="button-icon button-icon-overlay button-icon-warning"
                    type="button"
                    title="Remove only from MAPO"
                    aria-label="Remove only from MAPO"
                    use:tooltip
                    onclick={(event) => { event.stopPropagation(); onDelete?.(photo, false); }}
                ><Icon name={IconName.Close} size="sm" /></button>
                <button
                    class="button-icon button-icon-overlay button-icon-danger"
                    type="button"
                    title="Move to MAPO trash (undoable)"
                    aria-label="Move to MAPO trash (undoable)"
                    use:tooltip
                    onclick={(event) => { event.stopPropagation(); onDelete?.(photo, true); }}
                ><Icon name={IconName.TrashCan} size="sm" /></button>
            {/if}
        </div>
    {/if}
    <button
        class="tile-open-action"
        type="button"
        aria-label={`Open ${photo.file_name}`}
        onclick={handleClick}
        onkeydown={handleKeydown}
    >
        {#if thumbnailUrl}
            <img src={thumbnailUrl} alt={photo.current_path} loading="lazy" draggable="false" />
        {:else if loading}
            <div class="skeleton"></div>
        {/if}

        {#if photo.rating > 0}
            <span class="tile-rating" aria-label={`Rated ${photo.rating} out of 5 stars`}>
                {'★'.repeat(photo.rating)}
            </span>
        {/if}
    </button>
    {#if variant === 'grid'}
        <div class="photo-name">
            {#if editingName}
                <input
                    bind:this={nameInput}
                    bind:value={draftName}
                    aria-label="Name of the photo"
                    onkeydown={(event) => { event.stopPropagation(); handleNameKeydown(event); }}
                    onblur={() => (editingName = false)}
                    onclick={(event) => { event.stopPropagation(); handleNameClick(event); }}
                    ondblclick={(event) => { event.stopPropagation(); selectBaseName(); }}
                    ondragstart={(event) => { event.preventDefault(); event.stopPropagation(); }}
                />
            {:else}
                <button
                    type="button"
                    title="Click to rename"
                    use:tooltip
                    onclick={(event) => { event.stopPropagation(); beginNameEdit(); }}
                >{photo.file_name}</button>
            {/if}
        </div>
    {/if}
</div>

<style>
    .tile {
        container-type: inline-size;
        position: absolute;
        width: 256px;
        height: 256px;
        overflow: hidden;
        cursor: pointer;
        transition: transform 0.1s, box-shadow 0.15s;
        box-shadow: 0 2px 8px var(--color-shadow);
        will-change: transform;
    }

    .tile.grid {
        display: flex;
        position: relative;
        left: auto !important;
        top: auto !important;
        width: 100%;
        height: auto;
        aspect-ratio: var(--photo-aspect-ratio, 1);
        margin-bottom: calc(var(--space-8) + var(--space-0-5));
        overflow: visible;
    }

    .tile:hover {
        transform: scale(1.03);
        box-shadow: 0 8px 24px var(--color-shadow-strong);
        z-index: 10;
    }

    .tile.selected {
        outline: 3px solid var(--color-accent);
        outline-offset: -3px;
        z-index: 20;
    }

    .tile-open-action {
        display: block;
        width: 100%;
        height: 100%;
        padding: 0;
        border: 0;
        background: transparent;
        cursor: pointer;
    }

    .tile-actions {
        position: absolute;
        top: var(--space-1-75);
        right: var(--space-1-75);
        z-index: 30;
        display: flex;
        gap: var(--space-1);
        opacity: 0;
        transition: opacity 0.15s;
    }

    .tile-selection {
        position: absolute;
        top: var(--space-1-75);
        left: var(--space-1-75);
        z-index: 30;
        opacity: 0;
        transition: opacity 0.15s;
    }

    .tile:hover .tile-selection,
    .tile:focus-within .tile-selection,
    .tile.selected .tile-selection {
        opacity: 1;
    }

    .tile:hover .tile-actions,
    .tile:focus-within .tile-actions {
        opacity: 1;
    }

    .tile img {
        width: 100%;
        height: 100%;
        object-fit: cover;
        user-select: none;
        -webkit-user-drag: none;
    }

    .tile.grid img {
        object-fit: contain;
    }

    .tile-rating {
        position: absolute;
        z-index: 25;
        bottom: var(--space-2);
        left: var(--space-2);
        padding: 1px var(--space-1);
        background: rgb(var(--color-surface) / 65%);
        color: #ffd45c;
        font-size: clamp(8px, 5cqi, 14px);
        line-height: 1;
        letter-spacing: -0.08em;
        pointer-events: none;
    }

    .skeleton {
        width: 100%;
        height: 100%;
        background: linear-gradient(90deg, var(--color-skeleton) 0%, var(--color-skeleton-highlight) 50%, var(--color-skeleton) 100%);
        background-size: 200% 100%;
        animation: shimmer 1.5s infinite;
    }

    .photo-name {
        position: absolute;
        top: calc(100% + var(--space-1-75));
        left: 0;
        right: 0;
        height: calc(var(--space-6) + var(--space-0-75));
        display: flex;
        align-items: center;
        user-select: text;
        -webkit-user-select: text;
    }

    .photo-name button,
    .photo-name input {
        width: 100%;
        min-width: 0;
        padding: var(--space-1) var(--space-1-5);
        background: transparent;
        color: var(--color-text-muted);
        font: inherit;
        font-size: var(--font-size-sm);
        text-align: left;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
    }

    .photo-name button {
        border: none;
    }

    .photo-name input {
        border: 1px solid transparent;
    }

    .photo-name button {
        cursor: text;
    }

    .photo-name button:hover {
        color: var(--color-text);
        background: var(--color-surface-hover);
    }

    .photo-name input {
        border-color: var(--color-accent);
        background: var(--color-surface-inset);
        color: var(--color-text);
        outline: none;
    }

    @keyframes shimmer {
        0% { background-position: 200% 0; }
        100% { background-position: -200% 0; }
    }
</style>