<script lang="ts">
    import { onMount } from 'svelte';
    import { getAppSettings, isDesktopRuntime } from './lib/api/tauri';
    import Sidebar from './lib/components/Sidebar.svelte';
    import MainView from './lib/components/MainView.svelte';
    import SettingsDialog from './lib/components/SettingsDialog.svelte';
    import PhotoViewerModal from './lib/components/PhotoViewerModal.svelte';
    import ToastHost from './lib/components/ToastHost.svelte';
    import { loadAppSettings, settingsOpen } from './lib/stores/theme';
    import { notifyError } from './lib/stores/notifications';
    import './lib/styles/design-system.css';
    import './lib/styles/tooltip.css';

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
        if ((event.metaKey || event.ctrlKey) && event.key === ',') {
            event.preventDefault();
            settingsOpen.set(true);
        }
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