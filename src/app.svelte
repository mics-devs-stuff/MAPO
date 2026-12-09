<script lang="ts">
    import './lib/styles/design-system.css';
    import Sidebar from './lib/components/Sidebar.svelte';
    import MainView from './lib/components/MainView.svelte';
    import PhotoViewerModal from './lib/components/PhotoViewerModal.svelte';
    import ToastHost from './lib/components/ToastHost.svelte';
    import './lib/styles/tooltip.css';
</script>

<main>
    <Sidebar />
    <MainView />
</main>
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