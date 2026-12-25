<script lang="ts" generics="T extends string">
  /**
   * A tab list for the designer (the Live telemetry tabs' pattern): roving focus, Left / Right /
   * Home / End move and select, the selected tab is the one Tab stop. Panels are `${idBase}-panel`.
   */
  import type { Component } from 'svelte';
  import { cn } from '@/lib/utils';

  let {
    tabs,
    value,
    onselect,
    label,
    idBase,
    size = 'md',
  }: {
    tabs: { id: T; label: string; icon?: Component<{ class?: string; 'aria-hidden'?: 'true' | boolean }>; note?: string }[];
    value: T;
    onselect: (t: T) => void;
    label: string;
    idBase: string;
    size?: 'sm' | 'md';
  } = $props();

  let list = $state<HTMLDivElement | null>(null);

  function go(t: T) {
    onselect(t);
    list?.querySelector<HTMLButtonElement>(`#${CSS.escape(`${idBase}-tab-${t}`)}`)?.focus();
  }

  function keydown(e: KeyboardEvent) {
    const i = tabs.findIndex((t) => t.id === value);
    let n = -1;
    if (e.key === 'ArrowRight') n = Math.min(tabs.length - 1, i + 1);
    else if (e.key === 'ArrowLeft') n = Math.max(0, i - 1);
    else if (e.key === 'Home') n = 0;
    else if (e.key === 'End') n = tabs.length - 1;
    if (n < 0) return;
    e.preventDefault();
    go(tabs[n]!.id);
  }
</script>

<!-- svelte-ignore a11y_interactive_supports_focus -->
<div bind:this={list} role="tablist" aria-label={label} tabindex="-1" class="flex min-w-0 gap-0.5 overflow-x-auto overflow-y-hidden border-b" onkeydown={keydown}>
  {#each tabs as t (t.id)}
    <button
      type="button"
      role="tab"
      id="{idBase}-tab-{t.id}"
      aria-selected={value === t.id}
      aria-controls="{idBase}-panel"
      tabindex={value === t.id ? 0 : -1}
      class={cn(
        'relative flex shrink-0 items-center gap-1.5 rounded-t-md font-semibold whitespace-nowrap outline-none',
        'focus-visible:ring-ring/60 focus-visible:ring-2 focus-visible:ring-inset',
        size === 'sm' ? 'px-2.5 pt-1.5 pb-2 text-[12.5px]' : 'px-3 pt-2 pb-2.5 text-[13px]',
        value === t.id ? 'text-foreground after:bg-primary after:absolute after:inset-x-2 after:-bottom-px after:h-0.5 after:rounded-full' : 'text-muted-foreground hover:text-foreground hover:bg-accent/40',
      )}
      onclick={() => go(t.id)}
    >
      {#if t.icon}<t.icon class={cn('size-4', value === t.id && 'text-primary')} aria-hidden="true" />{/if}
      {t.label}
      {#if t.note}<span class="text-muted-foreground text-[11px] font-normal">{t.note}</span>{/if}
    </button>
  {/each}
</div>
