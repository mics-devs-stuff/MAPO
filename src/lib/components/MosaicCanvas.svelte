<script lang="ts">
    import { onMount, onDestroy } from 'svelte';
    import { photos, selectedPhotoIds, selectPhotosFromOrder, viewMode } from '../stores/app';
    import { computeColorLayout } from '../api/tauri';
    import type { PositionedPhoto, PhotoMeta } from '../types';
    import PhotoTile from './PhotoTile.svelte';
    import { openPhotoViewer } from '../stores/photoViewer';
    import { notifyError } from '../stores/notifications';

    let containerEl: HTMLDivElement;
    let positioned = $state<Map<number, PositionedPhoto>>(new Map());
    let zoom = $state(1);
    let panX = $state(0);
    let panY = $state(0);
    let isPanning = $state(false);
    let panStart = { x: 0, y: 0 };
    let lastPan = { x: 0, y: 0 };

    let viewportWidth = $state(0);
    let viewportHeight = $state(0);

    onMount(() => {
        resizeObserver = new ResizeObserver((entries) => {
            for (const entry of entries) {
                viewportWidth = entry.contentRect.width;
                viewportHeight = entry.contentRect.height;
            }
        });
        resizeObserver.observe(containerEl);
    });

    onDestroy(() => {
        resizeObserver?.disconnect();
    });

    let resizeObserver: ResizeObserver;

    $effect(() => {
        // Ricalcola layout quando cambiano foto o modalità
        void $photos;
        void $viewMode;
        rebuildLayout();
    });

    async function rebuildLayout() {
        if ($photos.length === 0) {
            positioned = new Map();
            return;
        }

        if ($viewMode === 'color') {
            try {
                const positions = await computeColorLayout();
                const map = new Map<number, PositionedPhoto>();
                positions.forEach((p) => map.set(p.id, p));
                positioned = map;
            } catch (e) {
                notifyError(new Error(`Unable to calculate the color layout: ${String(e)}`));
                positioned = fallbackGridLayout();
            }
        } else {
            positioned = fallbackGridLayout();
        }
    }

    function fallbackGridLayout(): Map<number, PositionedPhoto> {
        const map = new Map<number, PositionedPhoto>();
        const cols = Math.ceil(Math.sqrt($photos.length));
        $photos.forEach((photo, idx) => {
            const col = idx % cols;
            const row = Math.floor(idx / cols);
            map.set(photo.id, {
                id: photo.id,
                x: col * 264,
                y: row * 264,
            });
        });
        return map;
    }

    function handleWheel(e: WheelEvent) {
        e.preventDefault();
        const delta = -e.deltaY * 0.001;
        const newZoom = Math.max(0.1, Math.min(3, zoom + delta));

        // Zoom verso il cursore
        const rect = containerEl.getBoundingClientRect();
        const mouseX = e.clientX - rect.left;
        const mouseY = e.clientY - rect.top;

        const ratio = newZoom / zoom;
        panX = mouseX - (mouseX - panX) * ratio;
        panY = mouseY - (mouseY - panY) * ratio;
        zoom = newZoom;
    }

    function handlePanStart(e: MouseEvent) {
        if (e.button !== 0) return;
        const target = e.target as HTMLElement;
        if (target.closest('.tile')) return; // Non pan se click su tile

        isPanning = true;
        panStart = { x: e.clientX, y: e.clientY };
        lastPan = { x: panX, y: panY };
    }

    function handlePanMove(e: MouseEvent) {
        if (!isPanning) return;
        panX = lastPan.x + (e.clientX - panStart.x);
        panY = lastPan.y + (e.clientY - panStart.y);
    }

    function handlePanEnd() {
        isPanning = false;
    }

    function handleKeyDown(e: KeyboardEvent) {
        if (e.key === '0') {
            zoom = 1;
            panX = 0;
            panY = 0;
        }
    }

    function selectPhoto(
        id: number,
        multi: boolean,
        range: boolean,
        context: string
    ) {
        selectPhotosFromOrder(
            id,
            $photos.map((photo) => photo.id),
            multi,
            range,
            context
        );
    }

    function openPhoto(photoId: number) {
        openPhotoViewer($photos, photoId);
    }

    // Virtualizzazione: solo tile nel viewport
    let visibleTiles = $derived.by(() => {
        if (viewportWidth === 0) return [];

        const tileWorldSize = 256 * zoom + 16;
        const startX = -panX - 200;
        const endX = -panX + viewportWidth + 200;
        const startY = -panY - 200;
        const endY = -panY + viewportHeight + 200;

        const visible: Array<{ photo: PhotoMeta; pos: PositionedPhoto }> = [];

        for (const photo of $photos) {
            const pos = positioned.get(photo.id);
            if (!pos) continue;

            const scaledX = pos.x * zoom;
            const scaledY = pos.y * zoom;

            if (
                scaledX + tileWorldSize > startX &&
                scaledX < endX &&
                scaledY + tileWorldSize > startY &&
                scaledY < endY
            ) {
                visible.push({ photo, pos });
            }
        }
        return visible;
    });
</script>

<svelte:window onmouseup={handlePanEnd} onmousemove={handlePanMove} />

<div
    class="mosaic"
    bind:this={containerEl}
    class:panning={isPanning}
    role="button"
    tabindex="0"
    aria-label="Photo color mosaic"
    onkeydown={handleKeyDown}
    onwheel={handleWheel}
    onmousedown={handlePanStart}
>
    <div
        class="stage"
        style="transform: translate({panX}px, {panY}px) scale({zoom});"
    >
        {#each visibleTiles as { photo, pos } (photo.id)}
            <PhotoTile
                {photo}
                x={pos.x}
                y={pos.y}
                selected={$selectedPhotoIds.has(photo.id)}
                onSelect={selectPhoto}
                selectionOrder={$photos}
                selectionContext="mosaic"
                onOpen={openPhoto}
                draggable={true}
            />
        {/each}
    </div>

    {#if $photos.length === 0}
        <div class="empty-state">
            <h2>No photos yet!</h2>
            <p>Add a folder from the sidebar to get started</p>
        </div>
    {/if}

    <div class="zoom-indicator">
        {Math.round(zoom * 100)}%
    </div>
</div>

<style>
    .mosaic {
        flex: 1;
        height: 100%;
        overflow: hidden;
        background: var(--color-background);
        position: relative;
        cursor: grab;
        user-select: none;
    }

    .mosaic.panning {
        cursor: grabbing;
    }

    .stage {
        position: absolute;
        top: 0;
        left: 0;
        transform-origin: 0 0;
        will-change: transform;
    }

    .empty-state {
        position: absolute;
        inset: 0;
        display: flex;
        flex-direction: column;
        align-items: center;
        justify-content: center;
        color: var(--color-text-muted);
        pointer-events: none;
    }

    .empty-state h2 {
        margin: 0 0 var(--space-2);
        font-weight: var(--font-weight-medium);
    }

    .empty-state p {
        margin: 0;
        font-size: var(--font-size-base);
    }

    .zoom-indicator {
        position: absolute;
        bottom: var(--space-4);
        right: var(--space-4);
        background: var(--color-overlay);
        backdrop-filter: blur(8px);
        color: var(--color-text-secondary);
        padding: var(--space-1-5) var(--space-3);
        font-size: var(--font-size-sm);
        font-variant-numeric: tabular-nums;
        pointer-events: none;
    }
</style>
