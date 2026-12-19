<script lang="ts">
  /**
   * Wikelo's trades as a panel: search, "N of M trades", and the trades grouped by what they give,
   * windowed (only the rows in view are drawn). Arrow keys in the search box or the list pick the
   * next or previous trade; Esc clears the search. The same panel sits beside the trade on wide
   * pages and inside the trade picker on narrow ones.
   */
  import { tick } from 'svelte';
  import Search from '@lucide/svelte/icons/search';
  import X from '@lucide/svelte/icons/x';
  import Hammer from '@lucide/svelte/icons/hammer';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import Empty from '@/components/common/Empty.svelte';
  import type { WikeloSummary } from '@/lib/contract/types';
  import { groupTrades, listLayout, listWindow, markParts, revealItem, tradeName } from '@/lib/wikelo';
  import { cn } from '@/lib/utils';

  let {
    total,
    shown,
    picked,
    search = $bindable(''),
    build,
    onpick,
    onescape,
    searchEl = $bindable(null),
    idPrefix,
    class: className,
  }: {
    total: number;
    shown: WikeloSummary[];
    picked: string | null;
    search?: string;
    build: string | null;
    /** `key`: the arrow keys moved to it; `click`: clicked or Enter. */
    onpick: (id: string, via: 'key' | 'click') => void;
    /** Esc with an empty search (the picker closes). */
    onescape?: () => void;
    searchEl?: HTMLInputElement | null;
    idPrefix: string;
    class?: string;
  } = $props();

  const HEAD_H = 30;
  const ROW_H = 54;
  const layout = $derived(listLayout(groupTrades(shown), HEAD_H, ROW_H));
  const order = $derived(layout.items.flatMap((it) => (it.kind === 'trade' ? [it.key] : [])));

  /** Roving focus: the picked trade's row, else the first, is the one Tab reaches. */
  const tabId = $derived(picked && order.includes(picked) ? picked : order[0]);

  let scroller = $state<HTMLElement | null>(null);
  let top = $state(0);
  let viewH = $state(400);
  const range = $derived(listWindow(layout.items, top, viewH));
  const drawn = $derived(layout.items.slice(range.first, range.end));

  // New search: back to the top.
  $effect(() => {
    void search;
    if (scroller) scroller.scrollTop = 0;
    top = 0;
  });

  // Keep the picked trade in view (primitives only: its id and the list size).
  $effect(() => {
    const id = picked;
    void layout.items.length;
    if (!scroller || !id) return;
    const at = layout.items.findIndex((it) => it.key === id);
    if (at < 0) return;
    const prev = layout.items[at - 1];
    const t = revealItem(layout.items[at], scroller.scrollTop, scroller.clientHeight, prev?.kind === 'head' ? HEAD_H : 0);
    if (t === null) return;
    scroller.scrollTop = t;
    top = t;
  });

  function onkey(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      if (search) {
        e.preventDefault();
        e.stopPropagation();
        search = '';
      } else onescape?.();
      return;
    }
    const by = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0;
    if (!by || !order.length) return;
    e.preventDefault();
    const from = picked ? order.indexOf(picked) : -1;
    const next = order[Math.min(order.length - 1, Math.max(0, from < 0 ? 0 : from + by))];
    const inRows = !!(e.target as HTMLElement | null)?.closest?.('[data-trade-id]');
    onpick(next, 'key');
    if (inRows)
      void tick().then(() => {
        scroller?.querySelector<HTMLButtonElement>(`[data-trade-id="${CSS.escape(next)}"]`)?.focus();
      });
  }
</script>

<!-- Arrow keys and Esc are handled once for the search box and the rows inside. -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<section class={cn('bg-card flex min-h-0 flex-col overflow-hidden rounded-lg border', className)} aria-labelledby="{idPrefix}-title" onkeydown={onkey}>
  <h2 id="{idPrefix}-title" class="sr-only">Wikelo's trades</h2>
  <div class="grid gap-2 border-b p-2.5">
    <div class="relative">
      <Search class="text-muted-foreground pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2" aria-hidden="true" />
      <Input
        bind:ref={searchEl}
        type="search"
        class="h-8 pr-8 pl-8 md:text-[13px] [&::-webkit-search-cancel-button]:hidden"
        placeholder="Search trades, materials"
        aria-label="Search Wikelo's trades"
        autocomplete="off"
        bind:value={search}
      />
      {#if search}
        <button
          type="button"
          class="text-muted-foreground hover:text-foreground focus-visible:ring-ring/60 absolute top-1/2 right-1.5 grid size-6 -translate-y-1/2 place-items-center rounded outline-none focus-visible:ring-2"
          aria-label="Clear search"
          onclick={() => {
            search = '';
            searchEl?.focus();
          }}><X class="size-3.5" aria-hidden="true" /></button
        >
      {/if}
    </div>
    <p class="text-muted-foreground m-0 flex justify-between gap-2 text-[12px]">
      <span><span class="text-foreground font-semibold">{shown.length}</span> of {total} trades</span>
      {#if build}<span class="truncate">Game data: {build}</span>{/if}
    </p>
  </div>

  {#if !shown.length}
    <Empty class="px-3 text-[12.5px]">
      <span class="text-foreground block font-medium">No trade matches “{search}”</span>
      Search looks at rewards, trade names and what you hand in.
      {#snippet action()}<Button variant="outline" size="sm" onclick={() => (search = '')}>Clear search</Button>{/snippet}
    </Empty>
  {:else}
    <div bind:this={scroller} bind:clientHeight={viewH} class="relative min-h-0 flex-1 overflow-y-auto" onscroll={() => (top = scroller?.scrollTop ?? 0)}>
      <ul class="relative m-0 list-none p-0" style="height: {layout.total}px" aria-label="Trades by what they give">
        {#each drawn as it (it.key)}
          <li class="absolute right-0 left-0" style="top: {it.top}px; height: {it.height}px">
            {#if it.kind === 'head'}
              <div class="eyebrow text-muted-foreground bg-muted/40 flex h-full items-center justify-between border-b px-3">
                <span>{it.label}</span><span class="mono">{it.count}</span>
              </div>
            {:else}
              {@const t = it.trade}
              {@const on = picked === t.id}
              <button
                type="button"
                data-trade-id={t.id}
                tabindex={t.id === tabId ? 0 : -1}
                class={cn(
                  'focus-visible:ring-ring/60 grid h-full w-full grid-cols-[minmax(0,1fr)_auto] content-center items-center gap-x-2.5 gap-y-0.5 border-b px-3 text-left outline-none focus-visible:ring-2 focus-visible:ring-inset',
                  on ? 'bg-primary/10 shadow-[inset_3px_0_0_var(--primary)]' : 'hover:bg-muted/60',
                )}
                aria-current={on ? 'true' : undefined}
                onclick={() => onpick(t.id, 'click')}
              >
                <span class="truncate text-[13px] font-semibold">{#each markParts(tradeName(t), search) as p, i (i)}{#if p.hit}<mark class="bg-primary/30 text-foreground rounded-[2px]">{p.text}</mark>{:else}{p.text}{/if}{/each}</span>
                <span class="row-span-2 flex flex-col items-end gap-1">
                  {#if t.crafted}
                    <span class="border-info/40 bg-info/10 text-info inline-flex h-5 items-center gap-1 rounded-full border px-1.5 text-[11px] font-semibold" title="What you hand in is crafted from blueprints">
                      <Hammer class="size-3" aria-hidden="true" />Crafted
                    </span>
                  {/if}
                  {#if t.max_per_player}
                    <span class="text-muted-foreground inline-flex h-5 items-center rounded-full border px-1.5 text-[11px]">{t.max_per_player === 1 ? 'Once' : `${t.max_per_player} times`}</span>
                  {/if}
                </span>
                <span class="text-muted-foreground truncate text-[11.5px]">{#each markParts(t.hand_ins.join(', '), search) as p, i (i)}{#if p.hit}<mark class="bg-primary/30 text-foreground rounded-[2px]">{p.text}</mark>{:else}{p.text}{/if}{/each}</span>
              </button>
            {/if}
          </li>
        {/each}
      </ul>
    </div>
  {/if}
  <p class="text-muted-foreground m-0 flex gap-3 border-t px-3 py-2 text-[11px]">
    <span><kbd class="kbd">↑</kbd><kbd class="kbd">↓</kbd> move</span><span><kbd class="kbd">Esc</kbd> clear search</span>
  </p>
</section>

<style>
  .kbd {
    font: 10.5px var(--font-mono, ui-monospace, monospace);
    border: 1px solid var(--input);
    border-radius: 4px;
    padding: 0 4px;
    margin-right: 2px;
    background: var(--secondary);
  }
</style>
