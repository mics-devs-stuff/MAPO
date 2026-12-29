<script lang="ts">
    import { onMount } from 'svelte';
    import { getAppSettings, isDesktopRuntime } from './lib/api/tauri';
    import Sidebar from './lib/components/Sidebar.svelte';
    import MainView from './lib/components/MainView.svelte';
    import SettingsDialog from './lib/components/SettingsDialog.svelte';
    import PhotoViewerModal from './lib/components/PhotoViewerModal.svelte';
    import ToastHost from './lib/components/ToastHost.svelte';
    import { loadAppSettings, settingsOpen } from './lib/stores/theme';
    import { notify, notifyError } from './lib/stores/notifications';
    import {
        clearPhotoSelection,
        selectAllPhotos,
        selectedPhotoIds,
        photos,
    } from './lib/stores/app';
    import { activeFolderId } from './lib/stores/folderView';
    import { folderFilterResults } from './lib/stores/folders';
    import { redoPhotoHistory, undoPhotoHistory } from './lib/stores/photoHistory';
    import './lib/styles/design-system.css';
    import './lib/styles/tooltip.css';
    import { matchesPrimaryShortcut, platform } from './lib/platform';

    onMount(async () => {
        if (isDesktopRuntime()) {
            try {
                loadAppSettings(await getAppSettings());
            } catch (error) {
                notifyError(error);
            }
        }
    });

    function handleShortcut(event: KeyboardEvent): void {
        if (matchesPrimaryShortcut(event, ',')) {
            event.preventDefault();
            settingsOpen.set(true);
            return;
        }
        const primaryPressed = platform.primaryModifier === 'meta'
            ? event.metaKey
            : event.ctrlKey;
        if (
            event.key === 'Escape' &&
            !document.querySelector('dialog[open]') &&
            $selectedPhotoIds.size > 0
        ) {
            const target = event.target;
            if (
                !(target instanceof HTMLElement) ||
                (!target.isContentEditable &&
                    !target.closest('input, textarea, select, [contenteditable="true"]'))
            ) {
                clearPhotoSelection();
                return;
            }
        }
        if (event.altKey || event.repeat) return;

        const target = event.target;
        if (
            target instanceof HTMLElement &&
            (target.isContentEditable ||
                target.closest('input, textarea, select, [contenteditable="true"]'))
        ) {
            return;
        }

        const key = event.key.toLowerCase();
        if (
            primaryPressed &&
            key === 'a' &&
            !document.querySelector('dialog[open]')
        ) {
            event.preventDefault();
            const folderId = $activeFolderId;
            const folderPhotos = folderId === null
                ? $photos
                : $folderFilterResults.hasQuery
                  ? $folderFilterResults.matchingPhotosByFolder.get(folderId) ?? []
                  : $photos.filter((photo) => photo.folder_id === folderId);
            selectAllPhotos(folderPhotos.map((photo) => photo.id));
            return;
        }
        if (!primaryPressed) return;
        const undo = key === 'z' && !event.shiftKey;
        const redo = key === 'y' || (key === 'z' && event.shiftKey);
        if (!undo && !redo) return;

        event.preventDefault();
        void (async () => {
            try {
                const entry = await (undo ? undoPhotoHistory() : redoPhotoHistory());
                if (entry) {
                    notify(
                        `${undo ? 'Undid' : 'Redid'} ${entry.action} of "${entry.file_name}".`,
                        'success'
                    );
                }
            } catch (error) {
                notifyError(error);
            }
        })();
    }
</script>

<svelte:window onkeydown={handleShortcut} />
<main>
    <Sidebar />
    <MainView />
</main>
{#if $settingsOpen}
    <SettingsDialog />
{/if}
<PhotoViewerModal />
<ToastHost />

<style>
    :global(html, body) {
        margin: 0;
        padding: 0;
        height: 100%;
        background: var(--color-background);
        color: var(--color-text);
        font-family: var(--font-family-sans);
        overflow: hidden;
    }

    :global(*) {
        box-sizing: border-box;
    }

    main {
        display: grid;
        grid-template-columns: 280px minmax(0, 1fr);
        grid-template-rows: 68px minmax(0, 1fr);
        height: 100vh;
        width: 100vw;
    }

    :global(.topbar) {
        grid-column: 1 / -1;
        grid-row: 1;
    }

    :global(.sidebar) {
        grid-column: 1;
        grid-row: 2;
    }

    :global(.main-view) {
        grid-column: 2;
        grid-row: 2;
    }

    @media (max-width: 760px) {
        main {
            grid-template-columns: 220px minmax(0, 1fr);
        }
    }
</style>