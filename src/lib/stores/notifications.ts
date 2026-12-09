import { writable } from 'svelte/store';

export type NotificationType = 'error' | 'success' | 'info';

export interface Notification {
    id: number;
    type: NotificationType;
    message: string;
}

export const notifications = writable<Notification[]>([]);

let nextNotificationId = 0;
const timers = new Map<number, ReturnType<typeof setTimeout>>();

export function notify(message: string, type: NotificationType = 'info'): number {
    const id = ++nextNotificationId;
    notifications.update((items) => [...items, { id, type, message }]);
    timers.set(
        id,
        setTimeout(() => dismissNotification(id), type === 'error' ? 7000 : 4500)
    );
    return id;
}

export function notifyError(error: unknown): number {
    const message = error instanceof Error ? error.message : String(error);
    return notify(message, 'error');
}

export function dismissNotification(id: number): void {
    const timer = timers.get(id);
    if (timer) clearTimeout(timer);
    timers.delete(id);
    notifications.update((items) => items.filter((item) => item.id !== id));
}
