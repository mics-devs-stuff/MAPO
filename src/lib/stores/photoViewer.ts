import { writable } from 'svelte/store';
import type { PhotoMeta } from '../types';

export interface PhotoViewerState {
    photos: PhotoMeta[];
    currentIndex: number;
}

export const photoViewer = writable<PhotoViewerState | null>(null);

export function openPhotoViewer(photos: PhotoMeta[], photoId: number): void {
    const currentIndex = photos.findIndex((photo) => photo.id === photoId);
    if (currentIndex < 0) return;
    photoViewer.set({ photos, currentIndex });
}

export function closePhotoViewer(): void {
    photoViewer.set(null);
}

export function navigatePhotoViewer(offset: number): void {
    photoViewer.update((state) => {
        if (!state || state.photos.length < 2) return state;
        const currentIndex =
            (state.currentIndex + offset + state.photos.length) % state.photos.length;
        return { ...state, currentIndex };
    });
}

export function updatePhotoViewerPhoto(photo: PhotoMeta): void {
    photoViewer.update((state) => {
        if (!state) return state;
        const photos = state.photos.map((entry) =>
            entry.id === photo.id ? photo : entry
        );
        return { ...state, photos };
    });
}
