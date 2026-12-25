import { writable, derived } from 'svelte/store';
import type { ViewMode, PhotoMeta, ScanProgress } from '../types';

export const viewMode = writable<ViewMode>('folders');
export const photos = writable<PhotoMeta[]>([]);
export const scanProgress = writable<ScanProgress | null>(null);
export const isScanning = writable<boolean>(false);
export const selectedPhotoIds = writable<Set<number>>(new Set());
export const libraryVersion = writable<number>(0);
export const internalPhotoDrag = writable<boolean>(false);
export const internalDraggedPhotoId = writable<number | null>(null);
export type PhotoDropTarget = {
    folderId: number;
    surface: 'sidebar' | 'accordion';
};
export const photoDropTarget = writable<PhotoDropTarget | null>(null);

export const stats = derived(photos, ($photos) => ({
    total: $photos.length,
    withColor: $photos.filter((p) => p.dominant_color_lab !== null).length,
    totalSizeMB: Math.round(
        $photos.reduce((sum, p) => sum + p.file_size, 0) / 1024 / 1024
    ),
}));