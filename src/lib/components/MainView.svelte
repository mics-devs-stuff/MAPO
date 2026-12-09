<script lang="ts">
    import { viewMode } from '../stores/app';
    import MosaicCanvas from './MosaicCanvas.svelte';
    import FolderTreeView from './FolderTreeView.svelte';
</script>

<div class="main-view">
    {#if $viewMode === 'folders'}
        <FolderTreeView />
    {:else}
        <MosaicCanvas />
    {/if}
</div>

<style>
    .main-view {
        flex: 1;
        height: 100vh;
        overflow: hidden;
        background: var(--color-background);
    }
</style>