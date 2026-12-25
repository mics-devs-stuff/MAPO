let nextTooltipId = 0;

interface TooltipOptions {
    label?: string;
    focus?: boolean;
}

function tooltipLabel(
    node: HTMLElement,
    value?: string | TooltipOptions,
    originalTitle?: string | null
): string {
    const label = typeof value === 'string' ? value : value?.label;
    return label || originalTitle || node.getAttribute('aria-label') || node.textContent?.trim() || '';
}

export function tooltip(node: HTMLElement, value?: string | TooltipOptions) {
    const originalTitle = node.getAttribute('title');
    let text = tooltipLabel(node, value, originalTitle);
    let showOnFocus = typeof value === 'object' ? value.focus !== false : true;
    const tooltipElement = document.createElement('span');
    const tooltipId = `mappo-tooltip-${++nextTooltipId}`;
    tooltipElement.id = tooltipId;
    tooltipElement.className = 'mappo-tooltip';
    tooltipElement.setAttribute('role', 'tooltip');
    tooltipElement.textContent = text;
    tooltipElement.hidden = true;
    document.body.append(tooltipElement);
    node.removeAttribute('title');

    const previousDescription = node.getAttribute('aria-describedby');

    function show() {
        if (!showOnFocus && node.matches(':focus')) return;
        if (!text || node.matches(':disabled')) return;
        tooltipElement.textContent = text;
        tooltipElement.hidden = false;
        node.setAttribute(
            'aria-describedby',
            [previousDescription, tooltipId].filter(Boolean).join(' ')
        );

        const bounds = node.getBoundingClientRect();
        const tooltipBounds = tooltipElement.getBoundingClientRect();
        const left = Math.min(
            Math.max(bounds.left + bounds.width / 2 - tooltipBounds.width / 2, 8),
            window.innerWidth - tooltipBounds.width - 8
        );
        const below = bounds.bottom + tooltipBounds.height + 8 <= window.innerHeight;
        tooltipElement.style.left = `${left}px`;
        tooltipElement.style.top = `${
            below ? bounds.bottom + 8 : Math.max(8, bounds.top - tooltipBounds.height - 8)
        }px`;
        tooltipElement.classList.add('visible');
    }

    function hide() {
        tooltipElement.classList.remove('visible');
        tooltipElement.hidden = true;
        if (previousDescription) node.setAttribute('aria-describedby', previousDescription);
        else node.removeAttribute('aria-describedby');
    }

    function handleFocus() {
        if (showOnFocus) show();
        else hide();
    }

    node.addEventListener('pointerenter', show);
    node.addEventListener('pointerleave', hide);
    node.addEventListener('focus', handleFocus);
    node.addEventListener('blur', hide);

    return {
        update(nextValue?: string | TooltipOptions) {
            text = tooltipLabel(node, nextValue, originalTitle);
            showOnFocus = typeof nextValue === 'object' ? nextValue.focus !== false : true;
            tooltipElement.textContent = text;
            if (!showOnFocus && node.matches(':focus')) hide();
        },
        destroy() {
            node.removeEventListener('pointerenter', show);
            node.removeEventListener('pointerleave', hide);
            node.removeEventListener('focus', handleFocus);
            node.removeEventListener('blur', hide);
            if (originalTitle) node.setAttribute('title', originalTitle);
            hide();
            tooltipElement.remove();
        },
    };
}

export function tooltipAttachment(value?: string | TooltipOptions) {
    return (node: HTMLElement) => {
        const action = tooltip(node, value);
        return () => action.destroy();
    };
}
