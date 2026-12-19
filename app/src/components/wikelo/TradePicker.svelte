<script lang="ts">
  /**
   * Narrow pages: the trade list folds into a button naming the picked trade. It opens the same
   * list panel below it with the search focused; picking a trade, Esc or a click outside closes
   * it and focus goes back to the button.
   */
  import { tick } from 'svelte';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import type { WikeloSummary } from '@/lib/contract/types';
  import TradeList from './TradeList.svelte';
  import { cn } from '@/lib/utils';

  let {
    name,
    total,
    shown,
    picked,
    search = $bindable(''),
    build,
    onpick,
  }: {
    name: string;
    total: number;
    shown: WikeloSummary[];
    picked: string | null;
    search?: string;
    build: string | null;
    onpick: (id: string) => void;
  } = $props();

  let open = $state(false);
  let root = $state<HTMLElement | null>(null);
  let button = $state<HTMLButtonElement | null>(null);
  let searchEl = $state<HTMLInputElement | null>(null);

  async function show() {
    open = true;
    await tick();
    searchEl?.focus();
  }
  function close(refocus = true) {
    open = false;
    if (refocus) button?.focus();
  }

  // A click outside closes it (focus stays where the click put it).
  $effect(() => {
    if (!open) return;
    const away = (e: PointerEvent) => {
      if (root && !root.contains(e.target as Node)) close(false);
    };
    document.addEventListener('pointerdown', away);
    return () => document.removeEventListener('pointerdown', away);
  });
</script>

<div bind:this={root} class="relative">
  <button
    bind:this={button}
    type="button"
    class={cn(
      'bg-card hover:border-primary focus-visible:ring-ring/60 flex h-9 w-full items-center gap-2.5 rounded-lg border px-3 text-left outline-none focus-visible:ring-2',
      open && 'border-primary',
    )}
    aria-expanded={open}
    aria-controls="wikelo-picker"
    onclick={() => (open ? close() : void show())}
  >
    <span class="eyebrow text-muted-foreground">Trade</span>
    <span class="min-w-0 flex-1 truncate text-[13.5px] font-semibold">{name}</span>
    <span class="text-muted-foreground text-[12px] whitespace-nowrap">{shown.length} of {total}</span>
    <ChevronDown class={cn('text-muted-foreground size-4 transition-transform motion-reduce:transition-none', open && 'rotate-180')} aria-hidden="true" />
  </button>
  {#if open}
    <div id="wikelo-picker" role="dialog" aria-label="Pick a trade" class="absolute inset-x-0 top-[calc(100%+6px)] z-40 flex max-h-[min(26rem,60vh)] shadow-2xl">
      <TradeList
        class="flex-1"
        idPrefix="wikelo-pick"
        {total}
        {shown}
        {picked}
        bind:search
        bind:searchEl
        {build}
        onpick={(id, via) => {
          onpick(id);
          if (via === 'click') close();
        }}
        onescape={() => close()}
      />
    </div>
  {/if}
</div>
