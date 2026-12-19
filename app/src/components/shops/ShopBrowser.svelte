<script lang="ts">
  /**
   * Shops, Shops mode: every UEX item terminal by system and place (search and the system
   * filter in the top bar, arrow keys in the list), and the picked shop's items by category
   * with a chip row, a text filter, buy and sell prices, and (Developer mode) a link to the
   * item's Explorer record. Opened from an Items row, it picks that shop, filters to the item
   * and offers "Back to item results".
   */
  import type { Snippet } from 'svelte';
  import { tick as flushDom, untrack } from 'svelte';
  import Search from '@lucide/svelte/icons/search';
  import ExternalLink from '@lucide/svelte/icons/external-link';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import { Skeleton } from '@/components/ui/skeleton';
  import SelectField from '@/components/common/SelectField.svelte';
  import ErrorState from '@/components/common/ErrorState.svelte';
  import FilterChip from '@/components/common/FilterChip.svelte';
  import Empty from '@/components/common/Empty.svelte';
  import { api, toContractError, type ContractError } from '@/lib/contract/client';
  import type { ShopCategory, ShopDirectory, ShopItems } from '@/lib/contract/types';
  import { priceText } from '@/lib/sources';
  import { fmtShortDate } from '@/lib/format';
  import { CATEGORY_LABEL, categoryChips, filterShops, firstShop, groupItems, hasShop, textFiltered, topCategories } from '@/lib/shops';
  import { app } from '@/lib/stores/app.svelte';
  import { cn } from '@/lib/utils';

  let {
    dir,
    reload,
    system,
    systems,
    devOn,
    modeSwitch,
    focus,
    onsystem,
    onback,
    onrecord,
    onretry,
  }: {
    dir: ShopDirectory;
    /** A primitive: bump to read the shop again. */
    reload: number;
    system: string;
    systems: { id: string; label: string }[];
    devOn: boolean;
    modeSwitch: Snippet;
    /** A shop to pick with an item filter (from an Items row); `n` repeats the same one. */
    focus: { terminal: number; item: string; n: number } | null;
    onsystem: (s: string) => void;
    /** Set when opened from the Items table. */
    onback: (() => void) | null;
    onrecord: (guid: string) => void;
    onretry: () => void;
  } = $props();

  let query = $state('');
  let selected = $state<number | null>(null);
  let items = $state<ShopItems | null>(null);
  let itemsError = $state<ContractError | null>(null);
  let itemsLoading = $state(false);
  let category = $state<ShopCategory | null>(null);
  let itemQuery = $state('');
  let shopList = $state<HTMLElement | null>(null);

  const groups = $derived(filterShops(dir, query, system));
  const shown = $derived(groups.reduce((n, g) => n + g.count, 0));
  // The picked shop, else the first one listed.
  const current = $derived(hasShop(groups, selected) ? selected : (firstShop(groups)?.id ?? null));

  // A hand-off from the Items table: keyed on its primitive counter.
  $effect(() => {
    const n = focus?.n;
    if (n === undefined) return;
    untrack(() => {
      if (!focus) return;
      query = '';
      category = null;
      selected = focus.terminal;
      itemQuery = focus.item;
      const t = focus.terminal;
      // Focus follows the hand-off, so the keyboard carries on from the shop picked.
      void flushDom().then(() => {
        const b = shopList?.querySelector<HTMLElement>(`[data-shop-id="${t}"]`);
        b?.scrollIntoView({ block: 'nearest' });
        b?.focus({ preventScroll: true });
      });
    });
  });

  $effect(() => {
    void app.rev;
    void reload;
    const id = current;
    const key = app.targetKey;
    if (id === null) {
      items = null;
      return;
    }
    let stale = false;
    const target = untrack(() => (app.target ? $state.snapshot(app.target) : null));
    itemsLoading = true;
    api
      .shopItems(key ? target : null, id)
      .then((r) => {
        if (stale) return;
        items = r;
        itemsError = null;
      })
      .catch((e) => !stale && (itemsError = toContractError(e)))
      .finally(() => !stale && (itemsLoading = false));
    return () => (stale = true);
  });

  const textRows = $derived(textFiltered(items?.items, itemQuery));
  const chips = $derived(categoryChips(textRows));
  // A category the shop does not sell (another shop picked) shows everything.
  const activeCategory = $derived(category && chips.some((c) => c.category === category) ? category : null);
  const itemGroups = $derived(groupItems(textRows, activeCategory));
  const shownItems = $derived(itemGroups.reduce((n, g) => n + g.items.length, 0));

  function pick(id: number) {
    selected = id;
    itemQuery = '';
  }
  /** Arrow keys in the shop list: the next or previous shop, picked and focused. */
  function onShopKey(e: KeyboardEvent) {
    const by = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0;
    if (!by || !shopList) return;
    const buttons = [...shopList.querySelectorAll<HTMLButtonElement>('[data-shop-id]')];
    if (!buttons.length) return;
    const at = buttons.indexOf(document.activeElement as HTMLButtonElement);
    const from = at >= 0 ? at : buttons.findIndex((b) => Number(b.dataset.shopId) === current);
    const next = buttons[Math.min(buttons.length - 1, Math.max(0, from + by))];
    if (!next) return;
    e.preventDefault();
    next.focus();
    next.scrollIntoView({ block: 'nearest' });
    pick(Number(next.dataset.shopId));
  }

  // Narrow window: the Updated column is left out, so the item name keeps room.
  const ROW = 'grid grid-cols-[minmax(0,1fr)_7.5rem_7.5rem_6rem] items-baseline gap-3 @max-2xl:grid-cols-[minmax(0,1fr)_6.5rem_5.5rem] @max-2xl:[&>:nth-child(4)]:hidden';
</script>

<div class="flex flex-wrap items-center gap-2">
  {@render modeSwitch()}
  <label
    class="border-input bg-card focus-within:border-ring focus-within:ring-ring/30 relative flex h-9 min-w-0 flex-1 basis-64 items-center gap-2 rounded-lg border px-3 focus-within:ring-3"
  >
    <Search class="text-muted-foreground size-4 shrink-0" aria-hidden="true" />
    <Input
      type="search"
      aria-label="Search shops"
      placeholder="Search shops or places"
      autocomplete="off"
      class="h-8 border-0 bg-transparent px-0 text-[13.5px] shadow-none focus-visible:ring-0 dark:bg-transparent"
      value={query}
      oninput={(e) => (query = (e.currentTarget as HTMLInputElement).value)}
      onkeydown={(e) => e.key === 'Escape' && query && (e.preventDefault(), (query = ''))}
    />
    <span class="text-muted-foreground shrink-0 text-[12px]" aria-live="polite">{shown} of {dir.shop_count}</span>
  </label>
  <SelectField ariaLabel="System" options={systems} value={system} onchange={onsystem} class="h-9 min-w-36" size="default" />
</div>

<div class="grid min-h-0 flex-1 gap-3 md:grid-cols-[minmax(13rem,16rem)_minmax(0,1fr)] xl:grid-cols-[minmax(15rem,20rem)_minmax(0,1fr)]">
  <section class="bg-card flex min-h-0 flex-col rounded-lg border max-md:max-h-[40vh]" aria-label="Shops">
    {#if !groups.length}
      <Empty>
        No shop matches.
        {#snippet action()}<Button size="sm" variant="outline" onclick={() => ((query = ''), onsystem(''))}>Clear search</Button>{/snippet}
      </Empty>
    {:else}
      <!-- Arrow keys move between the shop buttons inside (handled once here). -->
      <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
      <nav bind:this={shopList} class="min-h-0 flex-1 overflow-y-auto py-1" aria-label="Shops by system and place" onkeydown={onShopKey}>
        {#each groups as g (g.system)}
          <h3 class="eyebrow text-muted-foreground px-3 pt-2.5 pb-1">{g.system} <span class="mono font-normal">{g.count}</span></h3>
          {#each g.places as p (p.name)}
            <p class="text-muted-foreground truncate px-3 pt-1.5 text-[11px]" title={p.name}>{p.name}</p>
            <ul class="m-0 list-none p-0">
              {#each p.shops as s (s.id)}
                <li>
                  <button
                    type="button"
                    data-shop-id={s.id}
                    aria-current={s.id === current ? 'true' : undefined}
                    class={cn(
                      'focus-visible:ring-ring/60 grid w-full grid-cols-[minmax(0,1fr)_auto] gap-x-2 px-3 py-1 text-left outline-none focus-visible:ring-2 focus-visible:ring-inset',
                      s.id === current ? 'bg-primary/15 text-foreground shadow-[inset_3px_0_0_var(--primary)]' : 'hover:bg-muted',
                    )}
                    onclick={() => pick(s.id)}
                  >
                    <span class={cn('truncate text-[13px]', s.id === current && 'font-medium')} title={s.name}>{s.name}</span>
                    <span class="mono text-muted-foreground text-[11px]">{s.items}</span>
                    <span class="text-muted-foreground col-span-2 truncate text-[11px]"
                      >{topCategories(s)}{#if s.not_on_live}<span class="text-warning">{' · '}not on LIVE</span>{/if}</span
                    >
                  </button>
                </li>
              {/each}
            </ul>
          {/each}
        {/each}
      </nav>
    {/if}
  </section>

  <section class="bg-card flex min-h-0 min-w-0 flex-col gap-3 overflow-y-auto rounded-lg border p-3 md:p-4" aria-labelledby="shop-title" aria-busy={itemsLoading}>
    {#if onback}
      <Button variant="link" size="sm" class="h-auto justify-self-start self-start p-0 text-[12px]" onclick={onback}><ArrowLeft aria-hidden="true" /> Back to item results</Button>
    {/if}
    {#if itemsError}
      <ErrorState title="Could not read this shop" error={itemsError} onretry={onretry} />
    {:else if !items?.shop}
      {#if itemsLoading}<Skeleton class="h-64 w-full" />{:else}<Empty>Pick a shop.</Empty>{/if}
    {:else}
      {@const s = items.shop}
      <header class="grid gap-0.5">
        <h2 id="shop-title" class="text-[17px] font-semibold">{s.name}</h2>
        <p class="text-muted-foreground text-[12px]">
          {s.location}{#if s.system}{' · '}{s.system}{/if}{' · '}{s.items} item{s.items === 1 ? '' : 's'}{#if s.updated}{' · '}last confirmed {fmtShortDate(s.updated)}{/if}{#if s.not_on_live}<span class="text-warning">{' · '}UEX marks it not on LIVE</span>{/if}
        </p>
      </header>
      <div class="flex flex-wrap items-center gap-1.5" role="group" aria-label="Category">
        <FilterChip pressed={activeCategory === null} label="All" count={textRows.length} onclick={() => (category = null)} />
        {#each chips as c (c.category)}
          {@const on = activeCategory === c.category}
          <FilterChip pressed={on} label={c.label} count={c.count} onclick={() => (category = on ? null : c.category)} />
        {/each}
        <div class="relative ml-auto min-w-44 flex-1 basis-44 sm:max-w-64">
          <Search class="text-muted-foreground pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2" aria-hidden="true" />
          <Input
            type="search"
            aria-label="Filter items"
            placeholder="Filter items"
            class="h-7 pl-8 text-[12.5px]"
            value={itemQuery}
            oninput={(e) => (itemQuery = (e.currentTarget as HTMLInputElement).value)}
            onkeydown={(e) => e.key === 'Escape' && itemQuery && (e.preventDefault(), (itemQuery = ''))}
          />
        </div>
      </div>
      {#if !shownItems}
        <Empty>
          No item matches{itemQuery ? ` “${itemQuery}”` : ''}.
          {#snippet action()}{#if itemQuery}<Button size="sm" variant="outline" onclick={() => (itemQuery = '')}>Clear filter</Button>{/if}{/snippet}
        </Empty>
      {:else}
        {#each itemGroups as g (g.category)}
          <div role="table" aria-label="{g.label} at {s.name}" class="text-[12.5px]">
            <div role="rowgroup">
              <div role="row" class={cn(ROW, 'text-muted-foreground border-input border-b py-1 text-[11px]')}>
                <span role="columnheader" class="eyebrow text-foreground truncate" title={g.label}>{g.label} <span class="mono text-muted-foreground font-normal">{g.items.length}</span></span>
                <span role="columnheader" class="text-right">You pay</span>
                <span role="columnheader" class="text-right">Shop pays</span>
                <span role="columnheader" class="text-right" title="Day UEX last confirmed the row">Updated</span>
              </div>
            </div>
            <div role="rowgroup" class="divide-border/50 divide-y">
              {#each g.items as i, k (`${i.record?.guid ?? i.name}/${k}`)}
                <div role="row" class={cn(ROW, 'hover:bg-accent/35 py-1')}>
                  <span role="cell" class="min-w-0">
                    {#if i.record && devOn}
                      {@const rec = i.record}
                      <button
                        type="button"
                        class="text-primary focus-visible:ring-ring/60 inline-flex max-w-full items-center gap-1 rounded-sm text-left underline-offset-2 outline-none hover:underline focus-visible:ring-2"
                        title="Open {rec.class_name} in the Explorer"
                        onclick={() => onrecord(rec.guid)}
                      >
                        <span class="truncate">{i.name}</span><ExternalLink class="size-3 shrink-0" aria-hidden="true" />
                      </button>
                    {:else}
                      <span class="block truncate" title={devOn ? 'Not linked to a game record' : i.name}>{i.name}</span>
                    {/if}
                    {#if i.uex_name}<span class="text-muted-foreground block truncate text-[11px]">UEX: {i.uex_name}</span>{/if}
                    <!-- Narrow: the Updated column is folded away, so its old-price warning shows here. -->
                    {#if i.stale}<span class="text-warning hidden items-center gap-1 text-[11px] @max-2xl:flex" title="Not confirmed by a player for over 30 days"><TriangleAlert class="size-3 shrink-0" aria-hidden="true" />Old price{i.updated ? `, ${fmtShortDate(i.updated)}` : ''}</span>{/if}
                  </span>
                  <span role="cell" class="text-right font-medium tabular-nums">{i.price_buy !== null ? priceText(i.price_buy) : '–'}</span>
                  <span role="cell" class="text-muted-foreground text-right tabular-nums">{i.price_sell !== null ? priceText(i.price_sell) : '–'}</span>
                  <span
                    role="cell"
                    class={cn('inline-flex items-center justify-end gap-1 tabular-nums', i.stale ? 'text-warning' : 'text-muted-foreground')}
                    title={i.stale ? 'Not confirmed by a player for over 30 days' : undefined}
                    >{#if i.stale}<TriangleAlert class="size-3 shrink-0" aria-hidden="true" /><span class="sr-only">Old price:</span>{/if}{i.updated ? fmtShortDate(i.updated) : '–'}</span
                  >
                </div>
              {/each}
            </div>
          </div>
        {/each}
        {#if shownItems < (items.items?.length ?? 0)}
          <p class="text-muted-foreground text-[11.5px]">{shownItems} of {items.items.length} items shown{activeCategory ? ` (${CATEGORY_LABEL[activeCategory]})` : ''}.</p>
        {/if}
      {/if}
    {/if}
  </section>
</div>
