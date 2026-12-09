import { writable } from 'svelte/store';
import type { PhotoMeta } from '../types';

export const activeFolderId = writable<number | null>(null);
export const activeFolderPhotos = writable<PhotoMeta[]>([]);

export function onSelectFolder(id: number) {
    activeFolderId.set(id);
}
