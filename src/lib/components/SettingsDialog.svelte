<script lang="ts">
    import { onMount, tick } from 'svelte';
    import { get } from 'svelte/store';
    import { appSettings, DEFAULT_SOURCE_PALETTE, settingsOpen, updateAppSettings } from '../stores/theme';
    import { notifyError } from '../stores/notifications';
    import type { SourcePalette, ThemeMode } from '../types';

    const paletteRoles: { role: keyof SourcePalette; label: string }[] = [
        { role: 'brand', label: 'Brand' },
        { role: 'white', label: 'White' },
        { role: 'neutral_light', label: 'Light neutral' },
        { role: 'neutral', label: 'Neutral' },
        { role: 'black', label: 'Black' },
        { role: 'success', label: 'Success' },
        { role: 'error', label: 'Error' },
        { role: 'danger', label: 'Danger' },
        { role: 'warning', label: 'Warning' },
    ];

    const contrastPairs = [
        { foreground: 'text', background: 'background', label: 'Primary text / background' },
        { foreground: 'text-secondary', background: 'surface', label: 'Secondary text / surface' },
        { foreground: 'text-muted', background: 'surface', label: 'Muted text / surface' },
        { foreground: 'accent', background: 'surface', label: 'Accent / surface' },
        { foreground: 'accent-hover', background: 'surface', label: 'Accent hover / surface' },
        { foreground: 'accent-foreground', background: 'accent', label: 'Text on accent' },
        { foreground: 'accent-foreground', background: 'accent-hover', label: 'Text on accent hover' },
        { foreground: 'selection-text', background: 'surface-selected', label: 'Text on selection' },
        { foreground: 'success', background: 'surface', label: 'Success / surface' },
        { foreground: 'text', background: 'success-container', label: 'Text on success' },
        { foreground: 'error', background: 'surface', label: 'Error / surface' },
        { foreground: 'text', background: 'error-container', label: 'Text on error' },
        { foreground: 'danger', background: 'surface', label: 'Danger / surface' },
        { foreground: 'danger-foreground', background: 'danger-container', label: 'Text on danger' },
        { foreground: 'warning', background: 'surface', label: 'Warning / surface' },
        { foreground: 'warning-foreground', background: 'warning-container', label: 'Text on warning' },
    ] as const;

    let editingMode = $state<ThemeMode>('light');
    let saveError = $state('');
    let dialogElement = $state<HTMLDialogElement>();
    let contrastProbe = $state<HTMLSpanElement>();
    let contrastRatios = $state<number[]>([]);
    let contrastRevision = 0;

    onMount(() => {
        editingMode = get(appSettings).theme;
        const dialog = dialogElement;
        if (!dialog) return;
        const probe = document.createElement('span');
        probe.style.position = 'absolute';
        probe.style.visibility = 'hidden';
        dialog.append(probe);
        contrastProbe = probe;
        dialog.showModal();
        return () => {
            probe.remove();
            if (dialog.open) dialog.close();
        };
    });

    const paletteStyle = $derived(
        Object.entries($appSettings.palette[editingMode])
            .map(([role, color]) => `--palette-${role.replace('_', '-')}:${color}`)
            .join(';')
    );

    $effect(() => {
        const palette = $appSettings.palette[editingMode];
        const paletteKey = Object.values(palette).join(',');
        const dialog = dialogElement;
        const probe = contrastProbe;
        if (!dialog || !probe) return;

        const revision = ++contrastRevision;
        contrastRatios = [];
        void paletteKey;
        void tick().then(() => {
            if (revision !== contrastRevision || dialogElement !== dialog || contrastProbe !== probe) {
                return;
            }
            contrastRatios = contrastPairs.map(pairContrast);
        });
    });

    function close(): void {
        settingsOpen.set(false);
    }

    function currentColor(role: string): string {
        const probe = contrastProbe;
        if (!probe) return '#000000';

        probe.style.color = `var(--color-${role})`;
        const value = getComputedStyle(probe).color;
        const rgb = value.match(/^rgba?\(\s*([\d.]+)\s*,\s*([\d.]+)\s*,\s*([\d.]+)/i);
        const srgb = value.match(/^color\(srgb\s+([\d.]+)\s+([\d.]+)\s+([\d.]+)/i);
        const channels = rgb
            ? rgb.slice(1, 4).map(Number)
            : srgb
              ? srgb.slice(1, 4).map((channel) => Number(channel) * 255)
              : null;
        if (channels) {
            return `#${channels.map((channel) => Math.round(channel).toString(16).padStart(2, '0')).join('')}`;
        }
        return /^#[0-9a-f]{6}$/i.test(value) ? value : '#000000';
    }

    function relativeLuminance(hex: string): number {
        const channels = [1, 3, 5].map((offset) => {
            const value = Number.parseInt(hex.slice(offset, offset + 2), 16) / 255;
            return value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
        });
        return channels[0] * 0.2126 + channels[1] * 0.7152 + channels[2] * 0.0722;
    }

    function pairContrast(pair: (typeof contrastPairs)[number]): number {
        const foreground = relativeLuminance(currentColor(pair.foreground));
        const background = relativeLuminance(currentColor(pair.background));
        return (Math.max(foreground, background) + 0.05) /
            (Math.min(foreground, background) + 0.05);
    }

    async function setColor(role: keyof SourcePalette, color: string): Promise<void> {
        await updateAppSettings((current) => ({
            ...current,
            palette: {
                ...current.palette,
                [editingMode]: { ...current.palette[editingMode], [role]: color },
            },
        }));
    }

    async function resetColor(role: keyof SourcePalette): Promise<void> {
        await setColor(role, DEFAULT_SOURCE_PALETTE[role]);
    }

    async function resetPalette(): Promise<void> {
        await updateAppSettings((current) => ({
            ...current,
            palette: {
                ...current.palette,
                [editingMode]: { ...DEFAULT_SOURCE_PALETTE },
            },
        }));
    }

    async function safelySave(action: () => Promise<void>): Promise<void> {
        try {
            await action();
            saveError = '';
        } catch (error) {
            saveError = error instanceof Error ? error.message : String(error);
            notifyError(error);
        }
    }
</script>

<dialog
    bind:this={dialogElement}
    class="settings-dialog"
    data-theme={editingMode}
    style={paletteStyle}
    aria-labelledby="settings-title"
    oncancel={(event) => {
        event.preventDefault();
        close();
    }}
    onclick={(event) => {
        if (event.target === event.currentTarget) close();
    }}
>
    <header class="dialog-header">
        <div>
            <p class="eyebrow">PREFERENCES</p>
            <h2 id="settings-title">Appearance</h2>
        </div>
        <button class="button-icon" type="button" aria-label="Close settings" onclick={close}
            >×</button
        >
    </header>
    {#if saveError}
        <p class="save-error" role="alert">{saveError}</p>
    {/if}

    <section class="settings-section">
        <h3>Typography</h3>
        <label class="setting-row">
            <span>Typeface</span>
            <select
                value={$appSettings.font_family}
                onchange={(event) => {
                    const font_family = event.currentTarget.value as 'geist' | 'sans' | 'serif' | 'monospace';
                    void safelySave(() =>
                        updateAppSettings((current) => ({ ...current, font_family }))
                    );
                }}
            >
                <option value="geist">Geist Pixel</option>
                <option value="sans">System sans-serif</option>
                <option value="serif">System serif</option>
                <option value="monospace">System monospace</option>
            </select>
        </label>
        <label class="setting-row">
            <span>Font size</span>
            <input
                type="range"
                min="0.8"
                max="1.25"
                step="0.05"
                value={$appSettings.font_scale}
                onchange={(event) => {
                    const font_scale = Number(event.currentTarget.value);
                    void safelySave(() =>
                        updateAppSettings((current) => ({ ...current, font_scale }))
                    );
                }}
                aria-label="Font size scale"
            />
            <output>{Math.round($appSettings.font_scale * 100)}%</output>
        </label>
    </section>

    <section class="settings-section">
        <div class="section-heading">
            <div>
                <h3>Source palette</h3>
                <p>These source colors generate the app's semantic colors for each mode.</p>
            </div>
            <div class="palette-actions">
                <select bind:value={editingMode} aria-label="Palette to customize">
                    <option value="light">Light palette</option>
                    <option value="dark">Dark palette</option>
                </select>
                <button class="reset-button" type="button" onclick={() => safelySave(resetPalette)}
                    >Reset palette</button
                >
            </div>
        </div>
        <div class="color-grid">
            {#each paletteRoles as item (item.role)}
                <label class="color-row">
                    <span>{item.label}</span>
                    <input
                        type="color"
                        value={$appSettings.palette[editingMode][item.role]}
                        aria-label={item.label}
                        onchange={(event) =>
                            safelySave(() => setColor(item.role, event.currentTarget.value))}
                    />
                    <code>{$appSettings.palette[editingMode][item.role].toUpperCase()}</code>
                    <button
                        class="reset-button"
                        type="button"
                        disabled={$appSettings.palette[editingMode][item.role] === DEFAULT_SOURCE_PALETTE[item.role]}
                        onclick={() => safelySave(() => resetColor(item.role))}
                    >Reset</button>
                </label>
            {/each}
        </div>

        {#if dialogElement && contrastProbe}
            <div class="contrast-report" aria-live="polite">
                <h4>Derived text contrast</h4>
                <p class="contrast-note">
                    Ratios are feedback only. Choose the colors that work for you; MAPO will not block a palette.
                </p>
                {#each contrastPairs as pair, index}
                    <p
                        class={contrastRatios[index] !== undefined && contrastRatios[index] < 4.5
                            ? 'low-contrast'
                            : ''}
                    >
                        <span>{pair.label}</span>
                        {#if contrastRatios[index] !== undefined}
                            <strong>{(contrastRatios[index] ?? 0).toFixed(2)}:1</strong>
                            {#if (contrastRatios[index] ?? 0) < 4.5}
                                <em>Below WCAG AA (4.5:1)</em>
                            {/if}
                        {:else}
                            <strong>Updating…</strong>
                        {/if}
                    </p>
                {/each}
                <small>WCAG AA reference for normal-size text: 4.5:1.</small>
            </div>
        {/if}
    </section>
</dialog>

<style>
    .settings-dialog {
        position: fixed;
        inset: 50% auto auto 50%;
        transform: translate(-50%, -50%);
        width: min(760px, calc(100vw - 32px));
        max-height: min(88vh, 900px);
        margin: 0;
        padding: 0;
        overflow: auto;
        border: 1px solid var(--color-border);
        background: var(--color-background);
        color: var(--color-text);
        box-shadow: 0 18px 60px var(--color-shadow-strong);
    }

    .settings-dialog::backdrop {
        background: var(--color-overlay);
        backdrop-filter: blur(2px);
    }

    .dialog-header,
    .section-heading {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: var(--space-4);
    }

    .dialog-header {
        position: sticky;
        z-index: 1;
        top: 0;
        padding: var(--space-5) var(--space-6);
        border-bottom: 1px solid var(--color-border);
        background: var(--color-background);
    }

    h2,
    h3,
    h4,
    p {
        margin: 0;
    }

    h2 {
        margin-top: var(--space-1);
        font-size: var(--font-size-2xl);
    }

    h3 {
        margin-bottom: var(--space-3);
        font-size: var(--font-size-lg);
    }

    h4 {
        margin-bottom: var(--space-2);
    }

    .eyebrow {
        color: var(--color-text-muted);
        font-size: var(--font-size-2xs);
        letter-spacing: var(--letter-spacing-wide);
    }

    .settings-section {
        padding: var(--space-5) var(--space-6);
        border-bottom: 1px solid var(--color-border);
    }

    .save-error {
        margin: var(--space-3) var(--space-6) 0;
        color: var(--color-danger);
        font-size: var(--font-size-sm);
    }

    .setting-row {
        display: grid;
        grid-template-columns: minmax(120px, 1fr) minmax(150px, 1.5fr) auto;
        align-items: center;
        gap: var(--space-3);
        margin-top: var(--space-3);
        color: var(--color-text-secondary);
    }

    select {
        min-width: 150px;
        padding: var(--space-2);
        border: 1px solid var(--color-border);
        border-radius: var(--radius-sm);
        background: var(--color-surface);
        color: var(--color-text);
        font: inherit;
    }

    input[type='range'] {
        width: 100%;
        accent-color: var(--color-accent);
    }

    output {
        min-width: 48px;
        color: var(--color-text);
        text-align: right;
    }

    .section-heading {
        align-items: flex-start;
        margin-bottom: var(--space-4);
    }

    .section-heading h3 {
        margin-bottom: var(--space-1);
    }

    .section-heading p,
    .contrast-report small,
    .contrast-note {
        color: var(--color-text-muted);
        font-size: var(--font-size-sm);
    }

    .palette-actions {
        display: flex;
        align-items: center;
        gap: var(--space-3);
    }

    .color-grid {
        display: grid;
        grid-template-columns: repeat(2, minmax(0, 1fr));
        gap: var(--space-2) var(--space-5);
    }

    .color-row {
        display: grid;
        grid-template-columns: minmax(110px, 1fr) 34px 70px auto;
        align-items: center;
        gap: var(--space-2);
        min-width: 0;
        font-size: var(--font-size-sm);
    }

    .color-row input {
        width: 34px;
        height: 28px;
        padding: 1px;
        border: 1px solid var(--color-border);
        background: var(--color-surface);
        cursor: pointer;
    }

    .color-row code {
        color: var(--color-text-muted);
        font-size: var(--font-size-2xs);
    }

    .reset-button {
        padding: var(--space-1);
        border: 0;
        background: transparent;
        color: var(--color-accent);
        font: inherit;
        font-size: var(--font-size-xs);
        cursor: pointer;
    }

    .reset-button:disabled {
        visibility: hidden;
    }

    .contrast-report {
        margin-top: var(--space-5);
        padding: var(--space-3);
        border: 1px solid var(--color-border);
        background: var(--color-surface);
    }

    .contrast-report h4 {
        margin-bottom: var(--space-1);
    }

    .contrast-note {
        margin-bottom: var(--space-2);
    }

    .contrast-report p:not(.contrast-note) {
        display: grid;
        grid-template-columns: 1fr auto auto;
        gap: var(--space-3);
        padding: var(--space-1) 0;
        color: var(--color-text-secondary);
        font-size: var(--font-size-sm);
    }

    .contrast-report strong {
        color: var(--color-text);
        font-variant-numeric: tabular-nums;
    }

    .contrast-report em {
        color: var(--color-warning);
        font-style: normal;
    }

    .contrast-report p.low-contrast strong,
    .contrast-report p.low-contrast em {
        color: var(--color-danger);
    }

    .contrast-report small {
        display: block;
        margin-top: var(--space-2);
    }

    @media (max-width: 600px) {
        .settings-section,
        .dialog-header {
            padding-right: var(--space-4);
            padding-left: var(--space-4);
        }

        .color-grid {
            grid-template-columns: 1fr;
        }

        .section-heading {
            flex-direction: column;
        }
    }
</style>
