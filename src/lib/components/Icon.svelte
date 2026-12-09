<script lang="ts">
    import { type IconName as IconNameType, type IconSize } from '../types/icons';
    import iconAssets from '../styles/icons';

    export let name: IconNameType;
    export let size: IconSize = 'md';
    export let label: string | undefined = undefined;

    $: iconUrl = iconAssets[name];
</script>

<span
    class="icon"
    class:size-xs={size === 'xs'}
    class:size-sm={size === 'sm'}
    class:size-md={size === 'md'}
    class:size-lg={size === 'lg'}
    class:size-xl={size === 'xl'}
    style:--icon-url={iconUrl ? `url("${iconUrl}")` : undefined}
    role={label ? 'img' : undefined}
    aria-label={label}
    aria-hidden={label ? undefined : 'true'}
>
    <span class="icon-mask"></span>
</span>

<style>
    .icon {
        display: inline-flex;
        flex: 0 0 auto;
        align-items: center;
        justify-content: center;
        color: inherit;
        line-height: 1;
    }

    .size-xs {
        width: var(--icon-size-xs);
        height: var(--icon-size-xs);
    }

    .size-sm {
        width: var(--icon-size-sm);
        height: var(--icon-size-sm);
    }

    .size-md {
        width: var(--icon-size-md);
        height: var(--icon-size-md);
    }

    .size-lg {
        width: var(--icon-size-lg);
        height: var(--icon-size-lg);
    }

    .size-xl {
        width: var(--icon-size-xl);
        height: var(--icon-size-xl);
    }

    .icon-mask {
        display: block;
        width: 100%;
        height: 100%;
        background: currentColor;
        -webkit-mask: var(--icon-url) center / contain no-repeat;
        mask: var(--icon-url) center / contain no-repeat;
    }

</style>
