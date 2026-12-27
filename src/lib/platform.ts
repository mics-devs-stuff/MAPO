export type OperatingSystem = 'macos' | 'windows' | 'linux' | 'unknown';

function detectOperatingSystem(): OperatingSystem {
    if (typeof navigator === 'undefined') return 'unknown';
    const platform = `${navigator.platform} ${navigator.userAgent}`.toLowerCase();
    if (/mac|iphone|ipad|ipod/.test(platform)) return 'macos';
    if (/win/.test(platform)) return 'windows';
    if (/linux|x11/.test(platform)) return 'linux';
    return 'unknown';
}

export const operatingSystem = detectOperatingSystem();

export const platform = {
    os: operatingSystem,
    primaryModifier: operatingSystem === 'macos' ? 'meta' as const : 'ctrl' as const,
    primaryModifierLabel: operatingSystem === 'macos' ? 'Cmd' : 'Ctrl',
    webviewReportsLogicalDragPositions: operatingSystem === 'macos',
};

export function matchesPrimaryShortcut(
    event: KeyboardEvent,
    key: string,
    options: { alt?: boolean; shift?: boolean } = {},
): boolean {
    const primaryPressed = platform.primaryModifier === 'meta'
        ? event.metaKey
        : event.ctrlKey;
    return primaryPressed
        && event.key.toLowerCase() === key.toLowerCase()
        && event.altKey === (options.alt ?? false)
        && event.shiftKey === (options.shift ?? false);
}
