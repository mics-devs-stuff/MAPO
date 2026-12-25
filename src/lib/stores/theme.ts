import { writable } from 'svelte/store';
import { saveAppSettings } from '../api/tauri';
import { notifyError } from './notifications';
import type { AppSettings, SourcePalette, ThemeMode } from '../types';

export type Theme = ThemeMode;

export const DEFAULT_SOURCE_PALETTE: SourcePalette = {
    brand: '#628b48',
    white: '#ffffff',
    neutral_light: '#e6e8e6',
    neutral: '#ced0ce',
    black: '#191919',
    success: '#4c693a',
    error: '#191919',
    danger: '#b0413e',
    warning: '#a85d00',
};

export const DEFAULT_SETTINGS: AppSettings = {
    version: 2,
    theme: 'light',
    font_scale: 1,
    font_family: 'geist',
    palette: {
        light: { ...DEFAULT_SOURCE_PALETTE },
        dark: { ...DEFAULT_SOURCE_PALETTE },
    },
};

export const theme = writable<Theme>(DEFAULT_SETTINGS.theme);
export const appSettings = writable<AppSettings>(DEFAULT_SETTINGS);
export const settingsOpen = writable(false);

function applyPalette(root: HTMLElement, palette: SourcePalette): void {
    for (const [role, color] of Object.entries(palette)) {
        root.style.setProperty(`--palette-${role.replace('_', '-')}`, color);
    }
}

function applySettings(settings: AppSettings): void {
    if (typeof document === 'undefined') return;

    const root = document.documentElement;
    root.dataset.theme = settings.theme;
    applyPalette(root, settings.palette[settings.theme]);
    root.style.setProperty('--font-scale', String(settings.font_scale));
    const fonts = {
        geist: "'Geist Pixel', -apple-system, BlinkMacSystemFont, 'Segoe UI', system-ui, sans-serif",
        sans: "Arial, Helvetica, sans-serif",
        serif: "Georgia, 'Times New Roman', serif",
        monospace: "'SFMono-Regular', Consolas, 'Liberation Mono', monospace",
    } as const;
    root.style.setProperty('--font-family-sans', fonts[settings.font_family]);
}

appSettings.subscribe((settings) => {
    applySettings(settings);
    theme.set(settings.theme);
});

export async function loadAppSettings(settings: AppSettings): Promise<void> {
    const needsMigration = settings.version < DEFAULT_SETTINGS.version;
    const loadedSettings = { ...settings, version: DEFAULT_SETTINGS.version };

    if (needsMigration && typeof window !== 'undefined') {
        try {
            const legacyTheme = window.localStorage.getItem('mappo-theme');
            if (legacyTheme === 'light' || legacyTheme === 'dark') {
                loadedSettings.theme = legacyTheme;
            }
        } catch (error) {
            notifyError(new Error(`Unable to migrate the previous theme preference: ${String(error)}`));
        }
    }

    appSettings.set(loadedSettings);
    if (!needsMigration) return;

    try {
        await updateAppSettings((current) => current);
        if (typeof window !== 'undefined') window.localStorage.removeItem('mappo-theme');
    } catch (error) {
        notifyError(error);
    }
}

let saveQueue = Promise.resolve();

export async function updateAppSettings(
    update: (current: AppSettings) => AppSettings
): Promise<void> {
    let nextSettings = DEFAULT_SETTINGS;
    appSettings.update((current) => {
        nextSettings = update(current);
        return nextSettings;
    });

    const snapshot = structuredClone(nextSettings);
    const nextSave = saveQueue.catch(() => undefined).then(() => saveAppSettings(snapshot));
    saveQueue = nextSave;
    await nextSave;
}

export async function setTheme(mode: ThemeMode): Promise<void> {
    await updateAppSettings((current) => ({ ...current, theme: mode }));
}
