<script lang="ts">
  /**
   * The Items table: one row per shop offer, sortable by every column, windowed (only the rows
   * in view are in the DOM; `offerWindow` keeps the one open row's detail in the spacer maths).
   * Sorted by item, an item's further offers are dimmed and its category left out, and a line
   * separates one item from the next. A row opens the comparison of every shop for its item
   * (`detail`). Keyboard: one row is in the tab order; arrows, Home and End move; Enter or
   * Space opens or closes; Escape closes; arrow up on the first row goes back to the search.
   * Below about 860px of table width the Location column folds under the shop.
   */
  import type { Snippet } from 'svelte';
  import { tick } from 'svelte';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import HighlightText from './HighlightText.svelte';
  import { CATEGORY_LABEL, ariaSort, offerWindow, type OfferDeal, type OfferRow, type OfferSort } from '@/lib/shops';
  import { fmtShortDate, int } from '@/lib/format';
  import { cn } from '@/lib/utils';

  let {
    rows,
    query,
    deal,
    sort,
    dir,
    openId,
    cheapest,
    paysMost,
    resetKey,
    onsort,
    ontoggle,
    onshop,
    onexit,
    detail,
  }: {
    rows: OfferRow[];
    query: string;
    deal: OfferDeal;
    sort: OfferSort;
    dir: 1 | -1;
    openId: string | null;
    cheapest: Set<string>;
    paysMost: Set<string>;
    /** A primitive: a new value scrolls to the top (a new search or filter). */
    resetKey: string;
    onsort: (s: OfferSort) => void;
    ontoggle: (id: string | null) => void;
    onshop: (r: OfferRow) => void;
    /** Arrow up on the first row. */
    onexit: () => void;
    detail: Snippet<[OfferRow]>;
  } = $props();

  const ROW_H = 46;
  let scroller = $state<HTMLElement | null>(null);
  let top = $state(0);
  let viewH = $state(600);
  let width = $state(1200);
  let extra = $state(0);
  let active = $state(0);

  const narrow = $derived(width < 860);
  // Very narrow: the Cheapest / Pays most tags become a green price, the columns tighten.
  const compact = $derived(width < 720);
  const pad = $derived(narrow ? 'px-2' : 'px-3');
  const showBuy = $derived(deal !== 'sell');
  const showSell = $derived(deal !== 'buy');
  const open = $derived(openId === null ? -1 : rows.findIndex((r) => r.id === openId));
  const win = $derived(offerWindow(top, viewH, ROW_H, rows.length, open, open >= 0 ? extra : 0));
  const shown = $derived(rows.slice(win.first, win.end));
  const cols = $derived(
    [
      narrow ? '1.5rem' : '1.75rem',
      narrow ? 'minmax(0,1.15fr)' : 'minmax(0,1.3fr)',
      'minmax(0,1fr)',
      narrow ? '' : 'minmax(0,1fr)',
      showBuy ? (compact ? '6.75rem' : narrow ? '10rem' : '11.5rem') : '',
      showSell ? (compact ? '6.5rem' : narrow ? '7.5rem' : '10.5rem') : '',
      compact ? '5.25rem' : narrow ? '5.75rem' : '6.75rem',
    ]
      .filter(Boolean)
      .join(' '),
  );
  const ncols = $derived(4 + (narrow ? 0 : 1) + (showBuy ? 1 : 0) + (showSell ? 1 : 0));

  // Keyed on the primitive reset key only: a new search or filter starts at the top.
  $effect(() => {
    void resetKey;
    if (scroller) scroller.scrollTop = 0;
    top = 0;
    active = 0;
  });
  $effect(() => {
    if (active >= rows.length) active = Math.max(0, rows.length - 1);
  });

  const rowTop = (i: number) => i * ROW_H + (open >= 0 && i > open ? extra : 0);

  /** Bring row `i` into view and focus its toggle (it may not be drawn yet). */
  async function focusRow(i: number) {
    if (!scroller || i < 0 || i >= rows.length) return;
    active = i;
    const y = rowTop(i);
    const view = scroller.clientHeight - 34;
    if (y < scroller.scrollTop) scroller.scrollTop = y;
    else if (y + ROW_H > scroller.scrollTop + view) scroller.scrollTop = y + ROW_H - view;
    top = scroller.scrollTop;
    await tick();
    scroller.querySelector<HTMLElement>(`[data-row="${i}"] [data-toggle]`)?.focus({ preventScroll: true });
  }

  /** Focus the row with this id (back from a shop), if it is listed. */
  export function focusId(id: string) {
    const i = rows.findIndex((r) => r.id === id);
    if (i >= 0) void focusRow(i);
  }

  /** Called by the screen (arrow down in the search box). */
  export function focusFirst() {
    if (rows.length) void focusRow(0);
  }

  function onKey(e: KeyboardEvent, i: number) {
    const go = (to: number) => {
      e.preventDefault();
      void focusRow(Math.max(0, Math.min(rows.length - 1, to)));
    };
    if (e.key === 'ArrowDown') go(i + 1);
    else if (e.key === 'ArrowUp') {
      if (i === 0) {
        e.preventDefault();
        onexit();
      } else go(i - 1);
    } else if (e.key === 'Home') go(0);
    else if (e.key === 'End') go(rows.length - 1);
    else if (e.key === 'PageDown') go(i + Math.max(1, Math.floor(viewH / ROW_H) - 1));
    else if (e.key === 'PageUp') go(i - Math.max(1, Math.floor(viewH / ROW_H) - 1));
    else if (e.key === 'Escape' && openId !== null) {
      e.preventDefault();
      ontoggle(null);
      void focusRow(i);
    }
  }

  function toggle(r: OfferRow, i: number) {
    active = i;
    const opening = openId !== r.id;
    ontoggle(opening ? r.id : null);
    void tick().then(() => {
      scroller?.querySelector<HTMLElement>(`[data-row="${i}"] [data-toggle]`)?.focus({ preventScroll: true });
      // Once the comparison is measured, scroll so it shows (a row near the bottom opens below the fold).
      if (opening) requestAnimationFrame(() => revealOpen(i));
    });
  }
  function revealOpen(i: number) {
    if (!scroller || open !== i) return;
    const view = scroller.clientHeight - 34;
    const bottom = rowTop(i) + ROW_H + extra;
    if (bottom <= scroller.scrollTop + view) return;
    scroller.scrollTop = Math.min(rowTop(i), bottom - view);
    top = scroller.scrollTop;
  }
  /** Escape inside the open comparison closes it and goes back to its row. */
  function detailKey(e: KeyboardEvent, i: number) {
    if (e.key !== 'Escape' || e.defaultPrevented) return;
    e.preventDefault();
    ontoggle(null);
    void focusRow(i);
  }

  const SYS_DOT: Record<string, string> = { stanton: 'bg-sky-400', pyro: 'bg-orange-400', nyx: 'bg-violet-400' };
  const dot = (s: string | null) => SYS_DOT[(s ?? '').toLowerCase()] ?? 'bg-muted-foreground';

  const HEADS = $derived(
    (
      [
        ['item', 'Item', false],
        ['shop', 'Shop', false],
        narrow ? null : ['place', 'Location', false],
        showBuy ? ['buy', 'You pay', true] : null,
        showSell ? ['sell', 'Shop pays', true] : null,
        ['updated', 'Updated', true],
      ] as ([OfferSort, string, boolean] | null)[]
    ).filter((h): h is [OfferSort, string, boolean] => h !== null),
  );
  const SORT_HINT: Record<OfferSort, string> = {
    item: 'Sort by item name',
    shop: 'Sort by shop',
    place: 'Sort by system and place',
    buy: 'Sort by what you pay, cheapest first',
    sell: 'Sort by what the shop pays, best first',
    updated: 'Sort by date, newest first',
  };
</script>

<div
  role="table"
  aria-label="Shop offers"
  aria-rowcount={rows.length + 1}
  aria-colcount={ncols}
  bind:clientWidth={width}
  class="bg-card flex min-h-0 flex-1 flex-col overflow-hidden rounded-lg border"
>
  <div role="rowgroup" class="overflow-hidden border-b [scrollbar-gutter:stable]" style="background: color-mix(in srgb, var(--card) 70%, var(--background))">
    <div role="row" aria-rowindex={1} class="grid h-[34px] items-stretch" style="grid-template-columns: {cols}">
      <span role="columnheader" aria-label="Compare"></span>
      {#each HEADS as [id, label, num] (id)}
        {@const on = sort === id}
        <span role="columnheader" aria-sort={ariaSort(id, sort, dir)} class="min-w-0">
          <button
            type="button"
            title={SORT_HINT[id]}
            class={cn(
              'focus-visible:ring-ring/60 flex h-full w-full items-center gap-1 text-[10.5px] font-semibold uppercase outline-none focus-visible:ring-2 focus-visible:ring-inset',
              narrow ? 'px-2 tracking-[0.04em]' : 'px-3 tracking-[0.1em]',
              num && 'justify-end',
              on ? 'text-primary' : 'text-muted-foreground hover:text-foreground',
            )}
            onclick={() => onsort(id)}
            ><span class="truncate">{label}</span>{#if on}<span class="text-[11px]" aria-hidden="true">{dir > 0 ? '↑' : '↓'}</span>{/if}</button
          >
        </span>
      {/each}
    </div>
  </div>
  <div
    bind:this={scroller}
    bind:clientHeight={viewH}
    role="rowgroup"
    class="min-h-0 flex-1 overflow-y-auto [scrollbar-gutter:stable]"
    onscroll={() => (top = scroller?.scrollTop ?? 0)}
  >
    <div style="height: {win.before}px" aria-hidden="true"></div>
    {#each shown as r, k (r.id)}
      {@const i = win.first + k}
      {@const prev = i > 0 ? rows[i - 1] : null}
      {@const rep = sort === 'item' && prev?.key === r.key}
      {@const next = i + 1 < rows.length ? rows[i + 1] : null}
      {@const last = sort === 'item' && next !== null && next.key !== r.key}
      {@const isOpen = r.id === openId}
      <!-- The whole row opens the comparison; the chevron button is its keyboard and screen-reader control. -->
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_interactive_supports_focus -->
      <div
        role="row"
        aria-rowindex={i + 2}
        data-row={i}
        class={cn(
          'group grid cursor-pointer items-center border-b text-[13px]',
          last && 'border-b-input',
          isOpen ? 'bg-primary/[0.09] border-b-transparent shadow-[inset_3px_0_0_var(--primary)]' : 'hover:bg-accent/45',
        )}
        style="grid-template-columns: {cols}; height: {ROW_H}px"
        onclick={(e) => !(e.target as HTMLElement).closest('[data-shop]') && toggle(r, i)}
      >
        <span role="cell" class="grid h-full place-items-center pl-1">
          <button
            type="button"
            data-toggle
            tabindex={i === active ? 0 : -1}
            aria-expanded={isOpen}
            aria-label="Compare every shop for {r.name}"
            class="text-muted-foreground focus-visible:ring-ring/70 grid size-6 place-items-center rounded-sm outline-none focus-visible:ring-2"
            onclick={(e) => (e.stopPropagation(), toggle(r, i))}
            onkeydown={(e) => onKey(e, i)}
            onfocus={() => (active = i)}
            ><ChevronRight class={cn('size-3.5 transition-transform motion-reduce:transition-none', isOpen && 'text-primary rotate-90')} aria-hidden="true" /></button
          >
        </span>
        <span role="cell" class={cn('min-w-0', pad)}>
          <span class={cn('block truncate', rep ? 'text-muted-foreground font-normal' : 'font-semibold')} title={r.uex_name ? `${r.name} (UEX: ${r.uex_name})` : r.name}
            ><HighlightText text={r.name} {query} /></span
          >
          {#if !rep}<span class="text-muted-foreground block truncate text-[11.5px]">{CATEGORY_LABEL[r.category]}</span>{/if}
        </span>
        <span role="cell" class={cn('min-w-0', pad)}>
          <button
            type="button"
            data-shop
            tabindex={i === active ? 0 : -1}
            title="Show everything {r.shop} sells"
            class="text-primary focus-visible:ring-ring/60 block max-w-full truncate rounded-sm text-left font-medium underline-offset-2 outline-none hover:underline focus-visible:ring-2"
            onclick={() => onshop(r)}
            onkeydown={(e) => onKey(e, i)}><HighlightText text={r.shop} {query} /></button
          >
          {#if narrow || r.not_on_live}
            <span class="text-muted-foreground flex min-w-0 items-center gap-1.5 text-[11.5px]">
              {#if r.not_on_live}<span class="border-warning/40 bg-warning/10 text-warning shrink-0 rounded-full border px-1.5 text-[10.5px] leading-4 font-semibold">Not on LIVE</span>{/if}
              {#if narrow}
                <span class={cn('size-[7px] shrink-0 rounded-full', dot(r.system))} aria-hidden="true"></span>
                <span class="truncate"
                  >{#if r.system}<HighlightText text={r.system} {query} />{' · '}{/if}<HighlightText text={r.location} {query} /></span
                >
              {/if}
            </span>
          {/if}
        </span>
        {#if !narrow}
          <span role="cell" class={cn('min-w-0 text-[12px]', pad)}>
            <span class="text-foreground/85 block truncate" title={r.location}><HighlightText text={r.location} {query} /></span>
            {#if r.system}
              <span class="text-muted-foreground flex items-center gap-1.5 text-[11.5px]"
                ><span class={cn('size-[7px] shrink-0 rounded-full', dot(r.system))} aria-hidden="true"></span><HighlightText text={r.system} {query} /></span
              >
            {/if}
          </span>
        {/if}
        {#if showBuy}
          <span role="cell" class={cn('mono flex min-w-0 items-center justify-end gap-1.5 text-[12.5px] tabular-nums', pad)}>
            {#if r.price_buy !== null}
              {#if cheapest.has(r.id) && compact}<span class="sr-only">Cheapest:</span>{:else if cheapest.has(r.id)}<span class="border-success/40 bg-success/10 text-success shrink-0 rounded-full border px-1.5 font-sans text-[10.5px] leading-4 font-semibold">Cheapest</span>{/if}
              <b class={cn('font-semibold', compact && cheapest.has(r.id) ? 'text-success' : 'text-foreground')} title={cheapest.has(r.id) ? 'Cheapest' : undefined}>{int(Math.round(r.price_buy))}</b><span class="text-muted-foreground text-[11px]">aUEC</span>
            {:else}<span class="text-muted-foreground/60" aria-label="No price">–</span>{/if}
          </span>
        {/if}
        {#if showSell}
          <span role="cell" class={cn('mono flex min-w-0 items-center justify-end gap-1.5 text-[12.5px] tabular-nums', pad)}>
            {#if r.price_sell !== null}
              {#if paysMost.has(r.id) && compact}<span class="sr-only">Pays most:</span>{:else if paysMost.has(r.id)}<span class="border-success/40 bg-success/10 text-success shrink-0 rounded-full border px-1.5 font-sans text-[10.5px] leading-4 font-semibold">Pays most</span>{/if}
              <span class={cn(compact && paysMost.has(r.id) && 'text-success font-semibold')} title={paysMost.has(r.id) ? 'Pays most' : undefined}>{int(Math.round(r.price_sell))}</span><span class="text-muted-foreground text-[11px]">aUEC</span>
            {:else}<span class="text-muted-foreground/60" aria-label="No price">–</span>{/if}
          </span>
        {/if}
        <span
          role="cell"
          class={cn('mono flex items-center justify-end gap-1 text-[12px] tabular-nums', pad, r.stale ? 'text-warning' : 'text-muted-foreground')}
          title={r.updated ? `${r.stale ? 'Not confirmed by a player for over 30 days. ' : ''}UEX last confirmed this price on ${fmtShortDate(r.updated)}` : undefined}
        >
          {#if r.stale}<TriangleAlert class="size-3 shrink-0" aria-hidden="true" /><span class="sr-only">Old price:</span>{/if}{r.updated ? fmtShortDate(r.updated) : '–'}
        </span>
      </div>
      {#if isOpen}
        <!-- svelte-ignore a11y_interactive_supports_focus -->
        <div role="row" class="bg-primary/[0.04] border-input border-b shadow-[inset_3px_0_0_var(--primary)]" bind:offsetHeight={extra} onkeydown={(e) => detailKey(e, i)}>
          <div role="cell" aria-colspan={ncols} class="py-1 pr-4 pb-4 pl-11 max-[1100px]:pl-4">
            {@render detail(r)}
          </div>
        </div>
      {/if}
    {/each}
    <div style="height: {win.after}px" aria-hidden="true"></div>
  </div>
</div>
