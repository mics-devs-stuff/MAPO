<script lang="ts">
    import {
        viewMode,
        stats,
        scanProgress,
        isScanning,
        internalDraggedPhotoId,
        internalPhotoDrag,
        photoDropTarget,
        selectedPhotoIds,
        type PhotoDropTarget,
    } from '../stores/app';
    import { expandedFolders } from '../stores/folders';
    import { activeFolderId } from '../stores/folderView';
    import {
        DESKTOP_RUNTIME_ERROR,
        clearGeneratedCache,
        getGeneratedCacheReclaimableBytes,
        inspectDroppedPaths,
        isDesktopRuntime,
        pickFolders,
    } from '../api/tauri';
    import {
        importExternalPhotoPaths,
        importFolderPaths,
        movePhotos,
        refreshLibrary,
        regenerateMissingThumbnails,
        removeFolder,
        rescanAllFolders,
        rescanFolder,
    } from '../stores/library';
    import { onMount, onDestroy } from 'svelte';
    import { get } from 'svelte/store';
    import { listen, type UnlistenFn } from '@tauri-apps/api/event';
    import { getCurrentWebview } from '@tauri-apps/api/webview';
    import { getCurrentWindow } from '@tauri-apps/api/window';
    import { confirm } from '@tauri-apps/plugin-dialog';
    import type { ScanProgress } from '../types';
    import FolderTreePanel from './FolderTreePanel.svelte';
    import { setTheme, settingsOpen, theme } from '../stores/theme';
    import Icon from './Icon.svelte';
    import { IconName } from '../types/icons';
    import { notify, notifyError } from '../stores/notifications';
    import { tooltipAttachment } from '../actions/tooltip';
    import { platform } from '../platform';

    const desktopRuntime = isDesktopRuntime();
    let unlistenProgress: UnlistenFn | null = null;
    let unlistenDrop: UnlistenFn | null = null;
    let unlistenScale: UnlistenFn | null = null;
    const webviewReportsLogicalDragPositions = platform.webviewReportsLogicalDragPositions;
    let nativeScaleFactor = webviewReportsLogicalDragPositions
        ? 1
        : window.devicePixelRatio || 1;
    let isDragOver = $state(false);
    let reclaimableCacheBytes = $state<number | null>(null);
    let clearingCache = $state(false);
    let cacheSizeRefreshTimer: number | undefined;
    const staticTooltip = tooltipAttachment();
    let themeTooltip = $derived(
        tooltipAttachment($theme === 'light' ? 'Switch to dark mode' : 'Switch to light mode')
    );
    let importTooltip = $derived(
        tooltipAttachment($isScanning ? 'Scanning folders' : 'Import folder')
    );
    let cacheTooltip = $derived(
        tooltipAttachment(
            reclaimableCacheBytes === null
                ? 'Clear generated cache; checking reclaimable space'
                : `Clear generated cache; ${formatCacheSize(reclaimableCacheBytes)} can be reclaimed`
        )
    );

    function toggleTheme() {
        void setTheme($theme === 'light' ? 'dark' : 'light').catch(notifyError);
    }

    onMount(async () => {
        if (!desktopRuntime) {
            notifyError(DESKTOP_RUNTIME_ERROR);
            return;
        }

        void refreshCacheSize();
        cacheSizeRefreshTimer = window.setInterval(() => {
            void refreshCacheSize();
        }, 60_000);

        try {
            unlistenProgress = await listen<ScanProgress>('scan:progress', (event) => {
                scanProgress.set(event.payload);
            });
            const currentWindow = getCurrentWindow();
            nativeScaleFactor = webviewReportsLogicalDragPositions
                ? 1
                : await currentWindow.scaleFactor();
            unlistenScale = await currentWindow.onScaleChanged(({ payload }) => {
                nativeScaleFactor = webviewReportsLogicalDragPositions
                    ? 1
                    : payload.scaleFactor;
            });
            unlistenDrop = await getCurrentWebview().onDragDropEvent((event) => {
                if (get(internalPhotoDrag)) {
                    isDragOver = false;
                    if (event.payload.type === 'enter' || event.payload.type === 'over') {
                        const { x, y } = event.payload.position;
                        photoDropTarget.set(folderIdAtPosition(x, y));
                    } else if (event.payload.type === 'drop') {
                        const photoId = get(internalDraggedPhotoId);
                        const { x, y } = event.payload.position;
                        photoDropTarget.set(null);
                        if (photoId !== null) void handleInternalNativeDrop(photoId, x, y);
                    } else {
                        photoDropTarget.set(null);
                    }
                    return;
                }
                if (event.payload.type === 'enter' || event.payload.type === 'over') {
                    isDragOver = true;
                    const { x, y } = event.payload.position;
                    photoDropTarget.set(folderIdAtPosition(x, y));
                } else if (event.payload.type === 'leave') {
                    isDragOver = false;
                    photoDropTarget.set(null);
                } else if (event.payload.type === 'drop') {
                    isDragOver = false;
                    const { x, y } = event.payload.position;
                    photoDropTarget.set(null);
                    void handleNativeDrop(event.payload.paths, x, y);
                }
            });
            await refreshLibrary(true);
            const repairedCount = await regenerateMissingThumbnails();
            if (repairedCount > 0) {
                notify(
                    `Automatically restored ${repairedCount} missing thumbnail(s).`,
                    'success'
                );
            }
        } catch (error) {
            notifyError(error);
        }
    });

    onDestroy(() => {
        unlistenProgress?.();
        unlistenDrop?.();
        unlistenScale?.();
        if (cacheSizeRefreshTimer !== undefined) {
            window.clearInterval(cacheSizeRefreshTimer);
        }
    });

    async function handleAddFolders() {
        try {
            const paths = await pickFolders();
            if (paths && paths.length > 0) await handleImportPaths(paths);
        } catch (error) {
            notifyError(error);
        }
    }

    async function handleImportPaths(paths: string[]) {
        if ($isScanning || paths.length === 0) return;
        isScanning.set(true);
        scanProgress.set({ current: 0, total: 0, current_file: '' });
        try {
            await importFolderPaths(paths);
        } catch (error) {
            notifyError(error);
        } finally {
            isScanning.set(false);
            scanProgress.set(null);
        }
    }

    function folderIdAtPosition(
        nativeX: number,
        nativeY: number
    ): PhotoDropTarget | null {
        // WKWebView reports native drag positions in points; other platforms use physical pixels.
        const x = nativeX / nativeScaleFactor;
        const y = nativeY / nativeScaleFactor;
        const element = document.elementFromPoint(x, y);
        const folderElement = element?.closest<HTMLElement>(
            '.folder-row[data-folder-id], .folder-section[data-folder-id]'
        );
        if (!folderElement) return null;

        const bounds = folderElement.getBoundingClientRect();
        if (x < bounds.left || x >= bounds.right || y < bounds.top || y >= bounds.bottom) {
            return null;
        }

        const folderId = Number(folderElement.dataset.folderId);
        if (!Number.isInteger(folderId) || folderId <= 0) return null;
        return {
            folderId,
            surface: folderElement.classList.contains('folder-row')
                ? 'sidebar' as const
                : 'accordion' as const,
        };
    }

    async function handleNativeDrop(paths: string[], x: number, y: number) {
        if ($isScanning || paths.length === 0) return;
        const target = folderIdAtPosition(x, y);

        try {
            const dropped = await inspectDroppedPaths(paths);
            const directories = dropped
                .filter((entry) => entry.kind === 'directory')
                .map((entry) => entry.path);
            const photoPaths = dropped
                .filter((entry) => entry.kind === 'photo')
                .map((entry) => entry.path);
            const unsupportedCount = dropped.filter(
                (entry) => entry.kind === 'unsupported'
            ).length;

            if (directories.length > 0) await handleImportPaths(directories);
            if (photoPaths.length > 0) {
                if (!target) {
                    throw new Error(
                        'Drop photos over a folder or select a destination folder first.'
                    );
                }
                await handleExternalPhotoImport(target.folderId, photoPaths);
            }
            if (unsupportedCount > 0) {
                notify(
                    `${unsupportedCount} file ignored because the format is not supported.`,
                    'error'
                );
            }
        } catch (error) {
            notifyError(error);
        }
    }

    async function handleInternalNativeDrop(photoId: number, x: number, y: number) {
        const target = folderIdAtPosition(x, y);
        if (!target) {
            notifyError(new Error('Drop the photo over a destination folder.'));
            return;
        }
        try {
            const photoIds = get(selectedPhotoIds).has(photoId)
                ? Array.from(get(selectedPhotoIds))
                : [photoId];
            await movePhotos(photoIds, target.folderId);
            expandedFolders.update((ids) => new Set(ids).add(target.folderId));
            activeFolderId.set(target.folderId);
        } catch (error) {
            notifyError(error);
        }
    }

    async function handleExternalPhotoImport(folderId: number, paths: string[]) {
        isScanning.set(true);
        try {
            await importExternalPhotoPaths(folderId, paths);
        } finally {
            isScanning.set(false);
            scanProgress.set(null);
        }
    }

    async function handleDeleteFolder(id: number) {
        try {
            const confirmed = await confirm(
                'Rimuovere questa cartella solo da MAPO? I file resteranno sul disco.'
            );
            if (!confirmed) return;
            await removeFolder(id, false);
        } catch (error) {
            notifyError(error);
        }
    }

    async function handleRefreshFolders() {
        if ($isScanning) return;
        isScanning.set(true);
        scanProgress.set({ current: 0, total: 0, current_file: '' });
        try {
            await rescanAllFolders();
        } catch (error) {
            notifyError(error);
        } finally {
            isScanning.set(false);
            scanProgress.set(null);
        }
    }

    async function handleScanFolder(id: number) {
        isScanning.set(true);
        try {
            await rescanFolder(id);
        } catch (error) {
            notifyError(error);
        } finally {
            isScanning.set(false);
            scanProgress.set(null);
        }
    }

    async function handleRegenerateThumbnails() {
        if ($isScanning) return;
        isScanning.set(true);
        try {
            const count = await regenerateMissingThumbnails();
            notify(
                count > 0
                    ? `Restored ${count} missing thumbnail(s).`
                    : 'All thumbnails are present.',
                'success'
            );
        } catch (error) {
            notifyError(error);
        } finally {
            isScanning.set(false);
            scanProgress.set(null);
        }
    }

    async function refreshCacheSize() {
        if (!desktopRuntime) return;
        try {
            reclaimableCacheBytes = await getGeneratedCacheReclaimableBytes();
        } catch (error) {
            reclaimableCacheBytes = null;
            notifyError(error);
        }
    }

    function formatCacheSize(bytes: number): string {
        if (bytes >= 1024 * 1024 * 1024) {
            return `${(bytes / (1024 * 1024 * 1024)).toFixed(1)} GB`;
        }
        if (bytes >= 1024 * 1024) {
            return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
        }
        if (bytes >= 1024) {
            return `${Math.round(bytes / 1024)} KB`;
        }
        return `${bytes} B`;
    }

    async function handleClearGeneratedCache() {
        if (clearingCache) return;
        clearingCache = true;
        try {
            const reclaimedBytes = await clearGeneratedCache();
            notify(
                reclaimedBytes > 0
                    ? `Cleared ${formatCacheSize(reclaimedBytes)} of generated cache.`
                    : 'No generated cache files are currently eligible for clearing.',
                'success'
            );
            await refreshCacheSize();
        } catch (error) {
            notifyError(error);
        } finally {
            clearingCache = false;
        }
    }
</script>

<header class="topbar">
    <div class="sidebar-header">
        <div class="sidebar-heading">
            <h1>MAPO</h1>
            <button
                class="theme-toggle"
                type="button"
                aria-label={$theme === 'light' ? 'Switch to dark mode' : 'Switch to light mode'}
                aria-pressed={$theme === 'dark'}
                title={$theme === 'light' ? 'Switch to dark mode' : 'Switch to light mode'}
                onclick={toggleTheme}
                {@attach themeTooltip}
            >
                <Icon name={$theme === 'light' ? IconName.Sun : IconName.Moon} size="sm" />
                <span class="theme-label">{$theme === 'light' ? 'Light' : 'Dark'}</span>
                <span class="theme-track" aria-hidden="true">
                    <span class="theme-thumb"></span>
                </span>
            </button>
        </div>
        <p class="subtitle">Photo Organizer</p>
    </div>

    <div class="actions">
        <button
            class="button button-primary"
            onclick={handleAddFolders}
            disabled={$isScanning || !desktopRuntime}
            aria-label={$isScanning ? 'Scanning folders' : 'Import folder'}
            {@attach importTooltip}
        >
            <Icon name={IconName.Plus} size="sm" />
            <span class="import-label">{$isScanning ? 'Scanning...' : 'Import folder'}</span>
        </button>
        <div class="action-buttons">
            <button
                class="button-icon"
                onclick={handleRefreshFolders}
                disabled={$isScanning || !desktopRuntime}
                title="Refresh folder list"
                aria-label="Refresh folder list"
                {@attach staticTooltip}
            >
                <Icon name={IconName.Refresh} size="sm" />
            </button>
            <button
                class="button-icon"
                onclick={handleRegenerateThumbnails}
                disabled={$isScanning || !desktopRuntime}
                title="Regenerate missing thumbnails"
                aria-label="Check missing thumbnails"
                {@attach staticTooltip}
            >
                <Icon name={IconName.About} size="sm" />
            </button>
            <button
                class="button-icon"
                onclick={handleClearGeneratedCache}
                disabled={!desktopRuntime || clearingCache}
                title="Clear generated cache"
                aria-label="Clear generated cache"
                {@attach cacheTooltip}
            >
                <Icon name={IconName.Box} size="sm" />
            </button>
            <button
                class="button-icon"
                onclick={() => settingsOpen.set(true)}
                title={`Appearance settings (${platform.primaryModifierLabel}+,)`}
                aria-label="Open appearance settings"
                {@attach staticTooltip}
            >
                <Icon name={IconName.Settings} size="sm" />
            </button>
        </div>
    </div>

    {#if $scanProgress && $isScanning}
        <div class="progress-box">
            <div class="progress-label">{$scanProgress.current} / {$scanProgress.total}</div>
            <div class="progress-bar">
                <div
                    class="progress-fill"
                    style="width: {$scanProgress.total > 0
                        ? ($scanProgress.current / $scanProgress.total) * 100
                        : 0}%"
                ></div>
            </div>
        </div>
    {/if}
    <div class="mode-switcher">
        <button
            class={{ button: true, 'mode-btn': true, active: $viewMode === 'folders' }}
            aria-label="Folder view"
            aria-pressed={$viewMode === 'folders'}
            onclick={() => viewMode.set('folders')}
            {@attach staticTooltip}
        >
            <Icon name={IconName.Folder} size="sm" />
        </button>
        <button
            class={{ button: true, 'mode-btn': true, active: $viewMode === 'color' }}
            aria-label="Color view"
            aria-pressed={$viewMode === 'color'}
            disabled={true}
            onclick={() => viewMode.set('color')}
            {@attach staticTooltip}
        >
            <Icon name={IconName.Picture} size="sm" />
        </button>
    </div>
</header>

<aside class="sidebar">
    {#if isDragOver}
        <div class="drop-overlay">
            <div>
                <strong>Drop photos or folders</strong>
                <span>Photos will be copied to the destination folder</span>
            </div>
        </div>
    {/if}

    <FolderTreePanel onDelete={handleDeleteFolder} onScan={handleScanFolder} />

    <div class="stats">
        <div class="stat-row">
            <span>Total</span>
            <strong>{$stats.total}</strong>
        </div>
        <div class="stat-row">
            <span>Memory</span>
            <strong>{$stats.totalSizeMB} MB</strong>
        </div>
    </div>
</aside>

<style>
    .topbar {
        min-width: 0;
        display: flex;
        align-items: center;
        gap: var(--space-5);
        padding: 0 var(--space-5);
        border-bottom: 1px solid var(--color-border);
        background: var(--color-background);
        color: var(--color-text);
    }

    .sidebar {
        width: 280px;
        min-height: 0;
        height: 100%;
        background: var(--color-surface-raised);
        color: var(--color-text);
        display: flex;
        flex-direction: column;
        border-right: 1px solid var(--color-border);
        overflow: hidden;
    }

    .sidebar-header {
        flex: 0 0 auto;
        padding: 0;
    }

    .sidebar-heading {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: var(--space-2);
    }

    .sidebar-header h1 {
        margin: 0;
        font-size: var(--font-size-heading-sm);
        font-weight: var(--font-weight-bold);
    }

    .theme-toggle {
        display: inline-flex;
        align-items: center;
        gap: var(--space-1);
        padding: var(--space-0-5) var(--space-1);
        border: 1px solid var(--color-border);
        background: var(--color-surface);
        color: var(--color-text-secondary);
        cursor: pointer;
        font: inherit;
        font-size: var(--font-size-xs);
    }

    .theme-toggle:hover {
        background: var(--color-surface-hover);
    }

    .theme-toggle:focus-visible {
        outline: 2px solid var(--color-accent);
        outline-offset: 2px;
    }

    .theme-label {
        min-width: 28px;
    }

    .theme-track {
        display: flex;
        align-items: center;
        width: 28px;
        height: 16px;
        padding: 2px;
        background: var(--color-neutral-500);
        transition: background 0.15s;
    }

    .theme-thumb {
        width: 12px;
        height: 12px;
        background: var(--palette-white);
        transition: transform 0.15s;
    }

    .theme-toggle[aria-pressed='true'] .theme-track {
        background: var(--color-accent);
    }

    .theme-toggle[aria-pressed='true'] .theme-thumb {
        transform: translateX(12px);
    }

    .subtitle {
        margin: 0;
        font-size: var(--font-size-xs);
        color: var(--color-text-muted);
    }

    .actions {
        min-width: 0;
        margin-left: auto;
        display: flex;
        flex-direction: row;
        align-items: center;
        gap: var(--space-2);
        .action-buttons {
            display: flex;
            align-items: center;
            gap: var(--space-2);
        }
    }

    .drop-overlay {
        position: fixed;
        inset: var(--space-4);
        z-index: 1000;
        display: grid;
        place-items: center;
        border: 1px dashed var(--color-accent);
        background: var(--color-drop-overlay);
        pointer-events: none;
    }

    .drop-overlay div {
        display: flex;
        flex-direction: column;
        gap: var(--space-2);
        align-items: center;
        color: var(--color-overlay-foreground);
    }

    .drop-overlay span {
        color: var(--color-overlay-muted);
        font-size: var(--font-size-md);
    }

    .progress-box {
        width: min(180px, 16vw);
        margin: 0;
        padding: var(--space-2);
        background: var(--color-surface-inset);
        font-size: var(--font-size-xs);
    }

    .progress-label {
        color: var(--color-text-secondary);
        margin-bottom: var(--space-1-5);
    }

    .progress-bar {
        height: var(--space-0-75);
        background: var(--color-surface-active);
        overflow: hidden;
    }

    .progress-fill {
        height: 100%;
        background: var(--color-accent);
        transition: width 0.2s;
    }

    .mode-switcher {
        flex: 0 0 auto;
        display: flex;
        gap: var(--space-1);
        margin: 0;
        padding: var(--space-1);
    }

    .mode-btn {
        flex: 1;
        min-height: 36px;
        background: transparent;
        color: var(--color-text-muted);
        padding: var(--space-2);
    }

    .mode-btn.active {
        background: var(--color-surface-selected);
        color: var(--color-selection-text);
    }

    .stats {
        padding: var(--space-3) var(--space-4);
        border-top: 1px solid var(--color-border);
        font-size: var(--font-size-sm);
    }

    .stat-row {
        display: flex;
        justify-content: space-between;
        padding: var(--space-1) 0;
        color: var(--color-text-muted);
    }

    .stat-row strong {
        color: var(--color-text);
    }

    @media (max-width: 760px) {
        .topbar {
            background: var(--color-background);
            gap: var(--space-2);
            padding: 0 var(--space-2);
        }

        .sidebar-header .subtitle,
        .theme-label,
        .theme-track {
            display: none;
        }

        .actions > .button-primary {
            padding: var(--space-2);
        }

        .actions {
            gap: var(--space-1);
        }

        .sidebar {
            width: 220px;
        }
    }
</style>