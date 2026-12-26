import { redoPhotoAction, undoPhotoAction } from '../api/tauri';
import type { PhotoHistoryEntry } from '../types';
import { refreshActiveFolder, refreshLibrary } from './library';

let actionInFlight = false;

async function applyHistoryAction(
    apply: () => Promise<PhotoHistoryEntry>
): Promise<PhotoHistoryEntry | null> {
    if (actionInFlight) return null;
    actionInFlight = true;
    try {
        const entry = await apply();
        await refreshLibrary();
        await refreshActiveFolder();
        return entry;
    } finally {
        actionInFlight = false;
    }
}

export async function undoPhotoHistory(): Promise<PhotoHistoryEntry | null> {
    return await applyHistoryAction(undoPhotoAction);
}

export async function redoPhotoHistory(): Promise<PhotoHistoryEntry | null> {
    return await applyHistoryAction(redoPhotoAction);
}
