import { writable } from 'svelte/store';
import { notifyError } from './notifications';

export type Theme = 'light' | 'dark';

const THEME_STORAGE_KEY = 'mappo-theme';

function readThemePreference(): Theme {
    if (typeof window === 'undefined') return 'light';

    try {
        return window.localStorage.getItem(THEME_STORAGE_KEY) === 'dark' ? 'dark' : 'light';
    } catch (error) {
        notifyError(new Error(`Unable to read theme preference: ${String(error)}`));
        return 'light';
    }
}

export const theme = writable<Theme>(readThemePreference());

theme.subscribe((value) => {
    if (typeof document !== 'undefined') {
        document.documentElement.dataset.theme = value;
    }

    if (typeof window !== 'undefined') {
        try {
            window.localStorage.setItem(THEME_STORAGE_KEY, value);
        } catch (error) {
            notifyError(new Error(`Unable to save theme preference: ${String(error)}`));
        }
    }
});
