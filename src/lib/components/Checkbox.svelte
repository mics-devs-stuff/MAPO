<script lang="ts">
    export let checked = false;
    export let label: string;
    export let onChange: () => void;

    function handleClick(event: MouseEvent) {
        event.stopPropagation();
        onChange();
    }
</script>

<button
    class="ds-checkbox"
    type="button"
    role="checkbox"
    aria-checked={checked}
    aria-label={label}
    title={label}
    onclick={handleClick}
>
    <span class="ds-checkbox-mark">{checked ? '✓' : ''}</span>
</button>

<style>
    .ds-checkbox {
        display: grid;
        width: 22px;
        height: 22px;
        padding: 0;
        place-items: center;
        border: 1px solid var(--color-border-strong);
        background: var(--color-surface);
        color: var(--color-accent-foreground);
        cursor: pointer;
        box-shadow: 0 1px 4px var(--color-shadow);
    }

    .ds-checkbox[aria-checked='true'] {
        border-color: var(--color-accent);
        background: var(--color-accent);
    }

    .ds-checkbox:focus-visible {
        outline: 2px solid var(--color-accent);
        outline-offset: 2px;
    }

    .ds-checkbox-mark {
        font-size: var(--font-size-xs);
        font-weight: var(--font-weight-bold);
        line-height: 1;
    }
</style>
