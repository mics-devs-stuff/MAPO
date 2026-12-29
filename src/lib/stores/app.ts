import { writable, derived } from 'svelte/store';
import type { ViewMode, PhotoMeta, ScanProgress } from '../types';
import { notify } from './notifications';

export const viewMode = writable<ViewMode>('folders');
export const photos = writable<PhotoMeta[]>([]);
export const scanProgress = writable<ScanProgress | null>(null);
export const isScanning = writable<boolean>(false);
export const selectedPhotoIds = writable<Set<number>>(new Set());
let selectionAnchorId: number | null = null;
let rangeSelectionActive = false;
let rangeSelectionContext: string | null = null;
let rangeSelectionOrder: string | null = null;
let rangeSelectionHintShown = false;
export const libraryVersion = writable<number>(0);
export const internalPhotoDrag = writable<boolean>(false);
export const internalDraggedPhotoId = writable<number | null>(null);
export type PhotoDropTarget = {
    folderId: number;
    surface: 'sidebar' | 'accordion';
};
export const photoDropTarget = writable<PhotoDropTarget | null>(null);

export function selectPhotosFromOrder(
    photoId: number,
    orderedPhotoIds: number[],
    multi: boolean,
    range: boolean,
    context: string
): void {
    const orderSignature = orderedPhotoIds.join(',');
    if (
        context !== rangeSelectionContext ||
        orderSignature !== rangeSelectionOrder
    ) {
        selectionAnchorId = null;
        rangeSelectionActive = false;
        rangeSelectionContext = context;
        rangeSelectionOrder = orderSignature;
    }

    if (range) {
        if (!rangeSelectionActive || selectionAnchorId === null) {
            selectionAnchorId = photoId;
            rangeSelectionActive = true;
            selectedPhotoIds.set(new Set([photoId]));
        }
        const anchorId = selectionAnchorId;
        const anchorIndex = orderedPhotoIds.indexOf(anchorId);
        const targetIndex = orderedPhotoIds.indexOf(photoId);
        if (anchorIndex >= 0 && targetIndex >= 0) {
            const [start, end] = [anchorIndex, targetIndex].sort((a, b) => a - b);
            selectedPhotoIds.set(new Set(orderedPhotoIds.slice(start, end + 1)));
        } else {
            selectedPhotoIds.set(new Set([photoId]));
        }
        if (!rangeSelectionHintShown) {
            notify('Press Esc to clear the photo selection.', 'info');
            rangeSelectionHintShown = true;
        }
        return;
    }

    selectionAnchorId = photoId;
    rangeSelectionActive = false;
    selectedPhotoIds.update((ids) => {
        if (!multi) return new Set([photoId]);
        const next = new Set(ids);
        if (next.has(photoId)) next.delete(photoId);
        else next.add(photoId);
        return next;
    });
}

export function selectAllPhotos(photoIds: number[]): void {
    selectedPhotoIds.set(new Set(photoIds));
    selectionAnchorId = photoIds[0] ?? null;
    rangeSelectionActive = false;
    rangeSelectionContext = null;
    rangeSelectionOrder = null;
}

export function clearPhotoSelection(): void {
    selectedPhotoIds.set(new Set());
    selectionAnchorId = null;
    rangeSelectionActive = false;
    rangeSelectionContext = null;
    rangeSelectionOrder = null;
}

export const stats = derived(photos, ($photos) => ({
    total: $photos.length,
    withColor: $photos.filter((p) => p.dominant_color_lab !== null).length,
    totalSizeMB: Math.round(
        $photos.reduce((sum, p) => sum + p.file_size, 0) / 1024 / 1024
    ),
}));