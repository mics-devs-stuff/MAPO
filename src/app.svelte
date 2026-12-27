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
        if (!primaryPressed || event.altKey || event.repeat) return;

        const target = event.target;
        if (
            target instanceof HTMLElement &&
            (target.isContentEditable ||
                target.closest('input, textarea, select, [contenteditable="true"]'))
        ) {
            return;
        }

        const key = event.key.toLowerCase();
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
        display: flex;
        height: 100vh;
        width: 100vw;
    }
</style>