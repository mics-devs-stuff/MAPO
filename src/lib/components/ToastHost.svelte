<script lang="ts">
    import { dismissNotification, notifications } from '../stores/notifications';
    import { tooltip } from '../actions/tooltip';
    import Icon from './Icon.svelte';
    import { IconName } from '../types/icons';
</script>

<div class="toast-region" aria-label="Notifications">
    {#each $notifications as notification (notification.id)}
        <div
            class="toast"
            class:error={notification.type === 'error'}
            class:success={notification.type === 'success'}
            role={notification.type === 'error' ? 'alert' : 'status'}
            aria-live={notification.type === 'error' ? 'assertive' : 'polite'}
        >
            <span class="toast-icon" aria-hidden="true">
                <Icon
                    name={notification.type === 'error' ? IconName.Close : IconName.CheckMark}
                    size="sm"
                />
            </span>
            <p>{notification.message}</p>
            <button
                type="button"
                class="toast-dismiss"
                aria-label="Dismiss notification"
                use:tooltip
                onclick={() => dismissNotification(notification.id)}
            >
                <Icon name={IconName.Close} size="sm" />
            </button>
        </div>
    {/each}
</div>

<style>
    .toast-region {
        position: fixed;
        z-index: 2200;
        top: var(--space-4);
        right: var(--space-4);
        display: flex;
        width: min(420px, calc(100vw - var(--space-8)));
        flex-direction: column;
        gap: var(--space-2);
        pointer-events: none;
    }

    .toast {
        display: flex;
        align-items: flex-start;
        gap: var(--space-2-5);
        padding: var(--space-3);
        border: 2px solid var(--color-border-strong);
        border-radius: var(--radius-md);
        background: var(--color-surface-raised);
        color: var(--color-text);
        box-shadow: 0 6px 24px var(--color-shadow-strong);
        pointer-events: auto;
        animation: toast-enter 160ms ease-out;
    }

    .toast.error {
        background: var(--color-danger-container);
        color: var(--color-danger-foreground);
    }

    .toast.success {
        background: var(--color-success-container);
        color: var(--color-text);
    }

    .toast-icon {
        display: inline-flex;
        flex: 0 0 auto;
        margin-top: 1px;
    }

    .toast p {
        flex: 1;
        min-width: 0;
        margin: 0;
        font-size: var(--font-size-sm);
        line-height: var(--line-height-normal);
        overflow-wrap: anywhere;
    }

    .toast-dismiss {
        display: inline-grid;
        flex: 0 0 auto;
        width: 24px;
        height: 24px;
        place-items: center;
        padding: 0;
        border: 0;
        border-radius: var(--radius-sm);
        background: transparent;
        color: inherit;
        cursor: pointer;
    }

    .toast-dismiss:hover {
        background: color-mix(in srgb, currentColor 12%, transparent);
    }

    @keyframes toast-enter {
        from {
            opacity: 0;
            transform: translateY(-6px);
        }
        to {
            opacity: 1;
            transform: translateY(0);
        }
    }
</style>
