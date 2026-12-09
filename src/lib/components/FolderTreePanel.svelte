<script lang="ts">
    import { folders, folderFilterResults } from '../stores/folders';
    import type { Folder } from '../types';
    import FolderSearch from './FolderSearch.svelte';
    import FolderNode from './FolderNode.svelte';

    export let onDelete: (id: number) => void;
    export let onScan: ((id: number) => Promise<void>) | undefined = undefined;
</script>

<div class="folder-tree-section ds-border">
    <div class="section-heading">
        <div class="section-title">Folders</div>
        <span class="result-count">
            {$folderFilterResults.hasQuery
                ? `${$folderFilterResults.folderMatchCount} folders · ${$folderFilterResults.photoMatchCount} photos`
                : $folderFilterResults.totalFolderCount}
        </span>
    </div>
    <div class="search-wrap">
        <FolderSearch />
    </div>
    <div class="folder-tree">
        {#each $folderFilterResults.tree.get(null) ?? [] as folder (folder.id)}
            <FolderNode
                {folder}
                depth={0}
                children={$folderFilterResults.tree}
                searchExpanded={$folderFilterResults.expandedFolderIds}
                {onDelete}
                {onScan}
            />
        {/each}
        {#if $folderFilterResults.folderMatchCount === 0 &&
            $folderFilterResults.photoMatchCount === 0}
            <p class="empty-hint">
                {$folders.length === 0
                    ? 'No folders yet. Import or create one.'
                    : 'No folders match your search.'}
            </p>
        {/if}
    </div>
</div>

<style>
    .folder-tree-section {
        flex: 1;
        min-height: 0;
        overflow-y: auto;
        margin: 0 var(--space-2);
        padding: var(--space-2) var(--space-2) var(--space-4);
        border-radius: var(--radius-md);
    }

    .section-heading {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: var(--space-2);
        margin: var(--space-1) var(--space-1) var(--space-2);
    }

    .section-title {
        font-size: var(--font-size-xs);
        text-transform: uppercase;
        color: var(--color-text-muted);
        letter-spacing: var(--letter-spacing-wide);
    }

    .result-count {
        color: var(--color-text-muted);
        font-size: var(--font-size-xs);
    }

    .search-wrap {
        margin: 0 var(--space-1) var(--space-2);
    }

    .folder-tree {
        display: flex;
        flex-direction: column;
        gap: var(--space-2);
    }

    .empty-hint {
        color: var(--color-text-muted);
        font-size: var(--font-size-sm);
        padding: var(--space-3) var(--space-2);
        text-align: center;
    }
</style>
