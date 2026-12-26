<script lang="ts">
  /**
   * Shops, Items mode: search first. One box searches item, shop, place and system words; the
   * system, buy-or-sell and category filters narrow it; one sortable, windowed table lists one
   * row per shop offer. A row opens the comparison of every shop for that item; a shop name
   * opens the shop in Shops mode with that item filtered. The search text lasts for the session
   * (`shopsState.itemQuery`, which the palette's "Where to buy …" sets).
   */
  import { onMount, tick, untrack, type Snippet } from 'svelte';
  import Search from '@lucide/svelte/icons/search';
  import X from '@lucide/svelte/icons/x';
  import { Input } from '@/components/ui/input';
  import { Button } from '@/components/ui/button';
  import { Skeleton } from '@/components/ui/skeleton';
  import SelectField from '@/components/common/SelectField.svelte';
  import Segmented from '@/components/common/Segmented.svelte';
  import FilterChip from '@/components/common/FilterChip.svelte';
  import Empty from '@/components/common/Empty.svelte';
  import ErrorState from '@/components/common/ErrorState.svelte';
  import OffersTable from './OffersTable.svelte';
  import OfferCompare from './OfferCompare.svelte';
  import type { ContractError } from '@/lib/contract/client';
  import {
    CATEGORY_LABEL,
    bestMarks,
    categoryChips,
    dealCounts,
    dealOk,
    itemCount,
    searchOffers,
    sortOffers,
    type OfferDeal,
    type OfferRow,
    type OfferSort,
  } from '@/lib/shops';
  import { shopsState } from '@/lib/stores/shops.svelte';
  import { int } from '@/lib/format';
  import type { ShopCategory } from '@/lib/contract/types';

  let {
    rows,
    progress,
    error,
    system,
    systems,
    devOn,
    modeSwitch,
    onsystem,
    onopenshop,
    onrecord,
    onretry,
  }: {
    /** Every shop's offers; null while they load. */
    rows: OfferRow[] | null;
    progress: { done: number; total: number };
    error: ContractError | null;
    system: string;
    systems: { id: string; label: string }[];
    devOn: boolean;
    modeSwitch: Snippet;
    onsystem: (s: string) => void;
    onopenshop: (terminal: number, item: string) => void;
    onrecord: (guid: string) => void;
    onretry: () => void;
  } = $props();

  let deal = $state<OfferDeal>('all');
  let category = $state<ShopCategory | null>(null);
  let sort = $state<OfferSort>('item');
  let dir = $state<1 | -1>(1);
  // Back from a shop: the comparison that was open stays open.
  let openId = $state<string | null>(shopsState.back?.open ?? null);
  let input = $state<HTMLInputElement | null>(null);
  let table = $state<OffersTable | null>(null);

  // The typed text applies after a short pause, so a long list is not re-sorted per key.
  let applied = $state(shopsState.itemQuery);
  $effect(() => {
    const q = shopsState.itemQuery;
    const t = setTimeout(() => (applied = q), 90);
    return () => clearTimeout(t);
  });

  const all = $derived(rows ?? []);
  const inSystem = $derived(searchOffers(all, '', system));
  const marks = $derived(bestMarks(inSystem));
  const base = $derived(searchOffers(all, applied, system));
  const counts = $derived(dealCounts(base));
  const dealRows = $derived(deal === 'all' ? base : base.filter((r) => dealOk(r, deal)));
  const chips = $derived(categoryChips(dealRows));
  const activeCategory = $derived(category && chips.some((c) => c.category === category) ? category : null);
  const filtered = $derived(activeCategory ? dealRows.filter((r) => r.category === activeCategory) : dealRows);
  const sorted = $derived(sortOffers(filtered, sort, dir, deal));
  const items = $derived(itemCount(filtered));
  const anyFilter = $derived(!!applied.trim() || !!system || deal !== 'all' || activeCategory !== null);
  const resetKey = $derived(`${applied}|${system}|${deal}|${activeCategory ?? ''}|${sort}|${dir}`);

  const deals = $derived<{ id: OfferDeal; label: string; hint: string }[]>([
    { id: 'all', label: rows ? `All · ${int(counts.all)}` : 'All', hint: 'Every offer' },
    { id: 'buy', label: rows ? `To buy · ${int(counts.buy)}` : 'To buy', hint: 'Shops that sell it to you, cheapest first' },
    { id: 'sell', label: rows ? `To sell · ${int(counts.sell)}` : 'To sell', hint: 'Shops that pay you for it, best price first' },
  ]);

  function setQuery(q: string) {
    shopsState.itemQuery = q;
    openId = null;
  }
  function setDeal(d: OfferDeal) {
    deal = d;
    if (d === 'buy' && sort === 'sell') sort = 'buy';
    if (d === 'sell' && sort === 'buy') sort = 'sell';
    openId = null;
  }
  function setSort(s: OfferSort) {
    if (sort === s) dir = dir === 1 ? -1 : 1;
    else {
      sort = s;
      dir = 1;
    }
  }
  function clearSearch() {
    setQuery('');
    applied = '';
    input?.focus();
  }
  function clearFilters() {
    onsystem('');
    deal = 'all';
    category = null;
    openId = null;
  }
  function clearAll() {
    clearFilters();
    clearSearch();
  }

  // An item picked in Ctrl+K, once the rows are read: the search on its name, no filter in the
  // way, the first shop's row open.
  $effect(() => {
    const key = shopsState.itemKey;
    if (key === null || rows === null) return;
    untrack(() => {
      shopsState.itemKey = null;
      const name = rows.find((r) => r.key === key)?.name;
      if (name === undefined) return;
      clearFilters();
      shopsState.itemQuery = name;
      applied = name;
      void tick().then(() => {
        const r = sorted.find((x) => x.key === key);
        if (!r) return;
        openId = r.id;
        table?.focusId(r.id);
      });
    });
  });

  /** To the shop's own list; "Back to item results" returns to this row. */
  function handOff(terminal: number, item: string, row: string) {
    shopsState.back = { row, open: openId };
    onopenshop(terminal, item);
  }
  onMount(() => {
    const b = shopsState.back;
    shopsState.back = null;
    if (b) void tick().then(() => table?.focusId(b.row));
  });

  function onSearchKey(e: KeyboardEvent) {
    if (e.key === 'Escape' && shopsState.itemQuery) {
      e.preventDefault();
      setQuery('');
    } else if (e.key === 'ArrowDown') {
      e.preventDefault();
      applied = shopsState.itemQuery;
      table?.focusFirst();
    }
  }
  /** "/" anywhere outside a text field focuses the search. */
  function onWindowKey(e: KeyboardEvent) {
    if (e.key !== '/' || e.ctrlKey || e.metaKey || e.altKey) return;
    const t = e.target as HTMLElement | null;
    if (t?.closest('input, textarea, select, [contenteditable="true"], [role="dialog"]')) return;
    e.preventDefault();
    input?.focus();
    input?.select();
  }
  const filterWords = $derived(
    [system, activeCategory && CATEGORY_LABEL[activeCategory], deal === 'buy' ? 'to buy' : deal === 'sell' ? 'to sell' : null].filter(Boolean).join(', '),
  );
</script>

<svelte:window onkeydown={onWindowKey} />

<div class="flex flex-wrap items-center gap-2">
  {@render modeSwitch()}
  <label
    class="border-input bg-card focus-within:border-ring focus-within:ring-ring/30 relative flex h-9 min-w-0 flex-1 basis-80 items-center gap-2 rounded-lg border px-3 focus-within:ring-3 @max-4xl:order-last @max-4xl:basis-full"
  >
    <Search class="text-muted-foreground size-4 shrink-0" aria-hidden="true" />
    <Input
      bind:ref={input}
      type="search"
      aria-label="Search items, shops and places"
      placeholder="Search an item, shop or place, e.g. viper, grim hex, pyro"
      autocomplete="off"
      class="h-8 border-0 bg-transparent px-0 text-[13.5px] shadow-none focus-visible:ring-0 dark:bg-transparent [&::-webkit-search-cancel-button]:hidden"
      value={shopsState.itemQuery}
      oninput={(e) => setQuery((e.currentTarget as HTMLInputElement).value)}
      onkeydown={onSearchKey}
    />
    {#if shopsState.itemQuery}
      <button type="button" class="text-muted-foreground hover:text-foreground focus-visible:ring-ring/60 rounded-sm outline-none focus-visible:ring-2" aria-label="Clear search" onclick={clearSearch}
        ><X class="size-3.5" aria-hidden="true" /></button
      >
    {:else}
      <kbd class="mono text-muted-foreground border-input bg-muted rounded border px-1.5 text-[11px]" aria-hidden="true">/</kbd>
    {/if}
  </label>
  <SelectField ariaLabel="System" options={systems} value={system} onchange={(v) => ((openId = null), onsystem(v))} class="h-9 min-w-36" size="default" />
  <Segmented ariaLabel="Buy or sell" size="sm" options={deals} value={deal} onchange={setDeal} />
</div>

{#if error}
  <ErrorState title="Could not read the shop prices" {error} onretry={onretry} />
{:else if !rows}
  <div class="grid gap-2" aria-busy="true">
    <p class="text-muted-foreground text-[12px]" role="status">Reading prices{progress.total ? ` of ${int(progress.total)} shops (${int(progress.done)} done)` : ''}…</p>
    <Skeleton class="h-8 w-full" /><Skeleton class="h-64 w-full" />
  </div>
{:else}
  <div class="flex flex-wrap items-center gap-1.5" role="group" aria-label="Category">
    <FilterChip pressed={activeCategory === null} label="All categories" count={dealRows.length} onclick={() => ((category = null), (openId = null))} />
    {#each chips as c (c.category)}
      {@const on = activeCategory === c.category}
      <FilterChip pressed={on} label={c.label} count={c.count} onclick={() => ((category = on ? null : c.category), (openId = null))} />
    {/each}
    <div class="text-muted-foreground ml-auto flex items-center gap-2.5 pl-2 text-[12px] whitespace-nowrap">
      <span aria-live="polite"
        ><b class="text-foreground font-semibold">{int(sorted.length)}</b> offer{sorted.length === 1 ? '' : 's'} for <b class="text-foreground font-semibold">{int(items)}</b>
        item{items === 1 ? '' : 's'}</span
      >
      {#if anyFilter}<Button variant="link" size="sm" class="h-auto p-0 text-[12px]" onclick={clearAll}>Clear filters</Button>{/if}
    </div>
  </div>

  {#if !sorted.length}
    <div class="bg-card flex min-h-0 flex-1 flex-col rounded-lg border">
      <Empty class="py-14">
        <b class="text-foreground mb-1 block text-[14px]">{applied.trim() ? `Nothing matches “${applied.trim()}”` : 'No offers with these filters'}</b>
        {filterWords ? `Filters are on: ${filterWords}.` : 'Try part of the name, a shop or a place.'}
        {#snippet action()}
          {#if applied.trim()}<Button size="sm" variant="outline" onclick={clearSearch}>Clear search</Button>{/if}
          {#if filterWords}<Button size="sm" variant="outline" onclick={clearFilters}>Clear filters</Button>{/if}
        {/snippet}
      </Empty>
    </div>
  {:else}
    <OffersTable
      bind:this={table}
      rows={sorted}
      query={applied}
      {deal}
      {sort}
      {dir}
      {openId}
      cheapest={marks.cheapest}
      paysMost={marks.paysMost}
      {resetKey}
      onsort={setSort}
      ontoggle={(id) => (openId = id)}
      onshop={(r) => handOff(r.terminal, r.name, r.id)}
      onexit={() => input?.focus()}
    >
      {#snippet detail(r)}
        <OfferCompare row={r} rows={inSystem} {system} {devOn} onshop={(t, item) => handOff(t, item, r.id)} {onrecord} />
      {/snippet}
    </OffersTable>
  {/if}
  <p class="text-muted-foreground flex flex-wrap justify-between gap-x-3 gap-y-1 text-[11.5px]">
    <span>Click a row to compare every shop for that item. Click a shop name to see all it stocks.</span>
    <span class="flex gap-3 whitespace-nowrap @max-4xl:hidden" aria-hidden="true">
      <span><kbd class="kbd-hint">/</kbd> search</span>
      <span><kbd class="kbd-hint">↑</kbd> <kbd class="kbd-hint">↓</kbd> move</span>
      <span><kbd class="kbd-hint">Enter</kbd> compare</span>
      <span><kbd class="kbd-hint">Esc</kbd> close</span>
    </span>
  </p>
{/if}

<style>
  .kbd-hint {
    font-family: var(--font-mono, ui-monospace, monospace);
    font-size: 11px;
    border: 1px solid var(--input);
    border-radius: 4px;
    padding: 0 5px;
    background: var(--muted);
    color: var(--muted-foreground);
  }
</style>
