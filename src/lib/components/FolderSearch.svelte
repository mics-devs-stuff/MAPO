<script lang="ts">
    import { folderFilters, updateFolderNameFilter } from '../stores/folders';
    import { IconName } from '../types/icons';
    import Icon from './Icon.svelte';
    import { tooltip } from '../actions/tooltip';

    function updateName(event: Event) {
        const name = (event.currentTarget as HTMLInputElement).value;
        updateFolderNameFilter(name);
    }

    function clearName() {
        updateFolderNameFilter('');
    }
</script>

<div class="folder-search ds-border" role="search" aria-label="Search folders and photos">
    <Icon name={IconName.Binoculars} size="sm" />
    <input
        type="search"
        value={$folderFilters.name}
        placeholder="Search folders and photos by name"
        aria-label="Search folders and photos by name"
        oninput={updateName}
    />
    {#if $folderFilters.name}
        <button
            class="search-clear"
            type="button"
            aria-label="Clear folder search"
            title="Clear search"
            use:tooltip
            onclick={clearName}
        >
            <Icon name={IconName.Close} size="sm" />
        </button>
    {/if}
</div>

<style>
    .folder-search {
        display: flex;
        align-items: center;
        gap: var(--space-2);
        min-width: 0;
        padding: var(--space-1-5) var(--space-2-5);
        border-radius: var(--radius-md);
        background: var(--color-surface-inset);
        color: var(--color-text-muted);
    }

    .folder-search:focus-within {
        outline: 2px solid var(--color-accent);
        outline-offset: 2px;
    }

    input {
        min-width: 0;
        flex: 1;
        padding: 0;
        outline: 0;
        background: transparent;
        color: var(--color-text);
        font: inherit;
        font-size: var(--font-size-sm);
    }

    input::placeholder {
        color: var(--color-text-muted);
        opacity: 1;
    }

    input::-webkit-search-cancel-button {
        appearance: none;
    }

    .search-clear {
        display: inline-flex;
        align-items: center;
        justify-content: center;
        width: var(--icon-size-md);
        height: var(--icon-size-md);
        padding: 0;
        border-radius: var(--radius-sm);
        background: transparent;
        color: inherit;
        cursor: pointer;
    }

    .search-clear:hover {
        background: var(--color-surface-hover);
        color: var(--color-text);
    }
</style>
