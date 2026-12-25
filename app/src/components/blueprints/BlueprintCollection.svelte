<script lang="ts">
  /**
   * Collection view: a slim progress strip (owned of all, per category; a category filters the
   * list) and one section per category with its progress and the blueprints as tiles (owned
   * tick, empty ring or the Maybe badge, and the best way to get it). Sections fold (remembered
   * per channel) and draw their first tiles only until asked for the rest, so a catalogue of
   * hundreds stays quick. A tile (click, Enter) opens its blueprint in a slide-over: a modal
   * dialog that keeps the focus inside and gives it back to the tile; closing it clears the
   * selection. Coming from another view with a selection only marks its tile (no dialog opens on
   * its own). While searching, a note offers to unfold the folded sections that hold matches.
   */
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import Columns2 from '@lucide/svelte/icons/columns-2';
  import Table from '@lucide/svelte/icons/table';
  import * as Dialog from '@/components/ui/dialog';
  import { Button } from '@/components/ui/button';
  import AwardBadge from './AwardBadge.svelte';
  import BlueprintDetail from './BlueprintDetail.svelte';
  import BlueprintHead from './BlueprintHead.svelte';
  import Hl from './Hl.svelte';
  import OwnMark from './OwnMark.svelte';
  import AddedChip from './AddedChip.svelte';
  import { kindLabel, makerLabel, type FinderPrefs, type Group } from '@/lib/bpfinder';
  import { awardTag, missionsOf, ownState, pct, shownRoute, tallyText, type BpView, type FinderCtx, type Progress } from '@/lib/bpviews';
  import { readCollapsed, withCollapsed, writeCollapsed } from '@/lib/collapse';
  import type { BlueprintKind, BlueprintRow } from '@/lib/contract/types';
  import { cn } from '@/lib/utils';

  let {
    ctx,
    groups,
    prog,
    prefs,
    onkind,
    selected,
    onselect,
    onjump,
    onview,
    storeKey,
    listKey,
    class: className = '',
  }: {
    ctx: FinderCtx;
    /** The listed rows by category, in the list's order. */
    groups: Group[];
    /** Owned of all the blueprints in view (not only the listed ones). */
    prog: Progress;
    prefs: FinderPrefs;
    onkind: (kind: BlueprintKind) => void;
    selected: string | null;
    onselect: (key: string | null) => void;
    onjump: (key: string) => void;
    onview: (v: BpView) => void;
    /** Where the folded sections are kept (per channel and scope). */
    storeKey: string;
    /** Which blueprints the list holds: a change shows the first tiles again. */
    listKey: string;
    class?: string;
  } = $props();

  const CAP = 60;
  let changed = $state<{ key: string; list: string[] } | null>(null);
  const folded = $derived(changed && changed.key === storeKey ? changed.list : readCollapsed(storeKey));
  function fold(id: string, shut: boolean) {
    const list = withCollapsed(folded, id, shut);
    changed = { key: storeKey, list };
    writeCollapsed(storeKey, list);
  }
  let all = $state<{ at: string; ids: Record<string, boolean> }>({ at: '', ids: {} });
  const showAll = (id: string) => all.at === listKey && !!all.ids[id];

  const cur = $derived(selected === null ? null : (groups.flatMap((g) => g.rows).find((r) => r.key === selected) ?? null));
  const whose = $derived(ctx.chars.length ? ctx.chars.map(ctx.charName).join(', ') : 'any of your characters');
  const kindTally = (k: string) => prog.kinds.find((x) => x.kind === k);

  // The tile that opened the slide-over gets the focus back.
  let opener: HTMLElement | null = null;
  let lastKey: string | null = null;
  let root = $state<HTMLElement | null>(null);
  /** The slide-over: opened by a tile only, never by a selection made in another view. */
  let sliding = $state(false);
  function open(r: BlueprintRow, el: HTMLElement) {
    opener = el;
    sliding = true;
    onselect(r.key);
  }
  $effect(() => {
    if (selected) lastKey = selected;
    else sliding = false;
  });
  const tile = (key: string) => root?.querySelector<HTMLElement>(`[data-key="${CSS.escape(key)}"]`) ?? null;
  /** The selected tile, else the first (Down from the search, or after another view's link). */
  export function focusFirst() {
    const el = (selected ? tile(selected) : null) ?? root?.querySelector<HTMLElement>('[data-key]');
    el?.focus();
  }
  /** One blueprint's tile (after a close). */
  export function focusItem(key: string) {
    tile(key)?.focus();
  }
  // Folded sections that hold matches of the search.
  const hidden = $derived(ctx.search.trim() ? groups.filter((g) => folded.includes(g.id) && g.rows.length) : []);
  function unfold() {
    let list = folded;
    for (const g of hidden) list = withCollapsed(list, g.id, false);
    changed = { key: storeKey, list };
    writeCollapsed(storeKey, list);
  }
  const spec = (r: BlueprintRow) => [r.type_label, r.size !== null ? `S${r.size}` : r.class, r.grade, r.manufacturer ? makerLabel(r) : null].filter(Boolean).join(' · ');
</script>

{#snippet bar(t: { owned: number; maybe: number; total: number }, cls = '')}
  <span class={cn('bg-secondary flex h-[5px] overflow-hidden rounded-full', cls)} aria-hidden="true">
    <span class="bg-primary block h-full" style="width: {(t.owned / Math.max(1, t.total)) * 100}%"></span>
    <span class="block h-full bg-[repeating-linear-gradient(135deg,var(--foreground)_0_3px,transparent_3px_5px)] opacity-50" style="width: {(t.maybe / Math.max(1, t.total)) * 100}%"></span>
  </span>
{/snippet}

<div bind:this={root} class={cn('min-h-0 overflow-y-auto pr-1 @container', className)}>
  <div class="bg-card grid grid-cols-1 rounded-lg border bg-[linear-gradient(90deg,color-mix(in_srgb,var(--primary)_6%,var(--card)),var(--card)_40%)] @min-[50rem]:grid-cols-[14rem_minmax(0,1fr)]">
    <div class="grid content-center gap-1.5 border-b px-4 py-2.5 @min-[50rem]:border-r @min-[50rem]:border-b-0">
      <span class="text-muted-foreground truncate font-mono text-[10.5px] font-semibold tracking-[0.12em] uppercase" title="Ownership counted for {whose}">Collection<span class="text-foreground/80 font-sans font-normal tracking-normal normal-case">&nbsp;· {whose}</span></span>
      <span class="flex items-baseline gap-1.5">
        <b class="text-[21px] leading-none font-bold">{prog.owned}</b><span class="text-muted-foreground text-[13px]">/ {prog.total} owned</span>
        <span class="text-primary ml-auto font-mono text-[12px] font-semibold">{pct(prog.owned, prog.total)}%</span>
      </span>
      {@render bar(prog)}
      {#if prog.maybe}<span class="text-muted-foreground text-[11.5px]" title="Maybe owned counts as not owned">{tallyText(prog)}</span>{/if}
    </div>
    <div class="grid grid-cols-[repeat(auto-fill,minmax(9.5rem,1fr))] gap-1 p-1.5" role="group" aria-label="Progress per category (a category filters the list)">
      {#each prog.kinds as k (k.kind)}
        {@const on = prefs.kind.includes(k.kind)}
        <button
          type="button"
          aria-pressed={on}
          title={on ? `Show every category` : `Only ${k.label}`}
          class={cn('focus-visible:ring-ring/60 grid min-w-0 gap-1.5 rounded-md border px-2.5 py-1.5 text-left outline-none focus-visible:ring-2', on ? 'border-primary/55 bg-primary/12' : 'hover:bg-accent/45 border-transparent')}
          onclick={() => onkind(k.kind)}
        >
          <span class="flex items-baseline justify-between gap-1.5 text-[12px] font-semibold">
            <span class={cn('truncate', on ? 'text-primary' : 'text-foreground/90')}>{k.label}</span>
            <span class="text-muted-foreground shrink-0 font-mono text-[11px] font-medium">{k.owned}/{k.total}</span>
          </span>
          {@render bar(k)}
          <span class="sr-only">{tallyText(k)} of {k.total}</span>
        </button>
      {/each}
    </div>
  </div>

  {#if hidden.length}
    {@const n = hidden.reduce((k, g) => k + g.rows.length, 0)}
    <p class="text-muted-foreground mt-3 flex flex-wrap items-center gap-x-2 text-[12px]" role="status">
      {n} match{n === 1 ? '' : 'es'} in folded section{hidden.length === 1 ? '' : 's'} ({hidden.map((g) => g.label).join(', ')}) ·
      <button type="button" class="text-primary focus-visible:ring-ring/60 rounded-sm underline-offset-2 outline-none hover:underline focus-visible:ring-2" onclick={unfold}>Expand</button>
    </p>
  {/if}

  {#each groups as g (g.id)}
    {@const shut = folded.includes(g.id)}
    {@const t = kindTally(g.id)}
    {@const capped = !showAll(g.id) && g.rows.length > CAP + 6}
    <section class="mt-4" aria-labelledby="bp-sec-{g.id}">
      <h3 class="mb-2.5 border-b pb-2">
        <button
          type="button"
          id="bp-sec-{g.id}"
          aria-expanded={!shut}
          aria-controls="bp-sec-{g.id}-tiles"
          class="focus-visible:ring-ring/60 flex w-full min-w-0 items-center gap-2.5 rounded-sm text-left outline-none focus-visible:ring-2"
          onclick={() => fold(g.id, !shut)}
        >
          <ChevronRight class={cn('text-muted-foreground size-4 shrink-0 transition-transform motion-reduce:transition-none', !shut && 'rotate-90')} aria-hidden="true" />
          <span class="text-[14px] font-bold">{g.label}</span>
          <span class="text-muted-foreground font-mono text-[12px]">{t && g.rows.length !== t.total ? `${g.rows.length} of ${t.total} shown` : `${g.rows.length} blueprint${g.rows.length === 1 ? '' : 's'}`}</span>
          {#if t}
            {@render bar(t, 'ml-auto hidden w-40 @min-[40rem]:flex @min-[60rem]:w-56')}
            <span class="text-foreground/80 ml-auto shrink-0 text-right font-mono text-[12px] @min-[40rem]:ml-0">{t.owned} / {t.total} owned{t.maybe ? ` · ${t.maybe} maybe` : ''}</span>
          {/if}
        </button>
      </h3>
      {#if !shut}
        <div id="bp-sec-{g.id}-tiles" class="grid grid-cols-[repeat(auto-fill,minmax(14rem,1fr))] gap-2">
          {#each capped ? g.rows.slice(0, CAP) : g.rows as r (r.key)}
            {@const st = ownState(r, ctx)}
            {@const way = shownRoute(ctx.data, r, ctx.search, ctx.earnChans)}
            {@const tag = awardTag(way.route, way.known)}
            {@const n = missionsOf(r, ctx.earnChans)}
            <button
              type="button"
              data-key={r.key}
              aria-haspopup="dialog"
              class={cn(
                'focus-visible:ring-ring/60 bg-card relative flex min-h-[74px] min-w-0 flex-col gap-0.5 rounded-lg border py-2 pr-2.5 pl-9 text-left outline-none focus-visible:ring-2',
                r.key === selected ? 'border-primary bg-primary/8 shadow-glow-sm' : 'hover:border-primary/45 hover:bg-accent/40',
              )}
              onclick={(e) => open(r, e.currentTarget)}
            >
              <span class="absolute top-2.5 left-2.5"><OwnMark state={st === 'maybe' ? 'none' : st} /></span>
              <span class="truncate text-[13px] font-semibold"><Hl text={r.name} q={ctx.search} /></span>
              <span class="text-muted-foreground flex min-w-0 items-center gap-1.5 text-[11.5px]"
                ><span class="truncate"><Hl text={spec(r) || kindLabel(r.kind)} q={ctx.search} /></span><AddedChip added={r.added} compact class="h-4 px-1.5 text-[10.5px]" /></span
              >
              <span class="mt-1 flex min-w-0 items-center gap-1.5">
                {#if st === 'maybe'}<OwnMark state="maybe" />{/if}
                <AwardBadge tone={tag.tone} label={tag.label} hint={tag.hint} />
                {#if way.via && way.route?.mission}
                  <span class="text-muted-foreground min-w-0 truncate text-[11px]">via <Hl text={way.route.mission.title ?? way.route.mission.record} q={ctx.search} /></span>
                {:else if n !== null && n > 0}
                  <span class="text-muted-foreground shrink-0 font-mono text-[11px]">{n} mission{n === 1 ? '' : 's'}</span>
                {/if}
              </span>
            </button>
          {/each}
        </div>
        {#if capped}
          <div class="mt-2 flex justify-center">
            <Button variant="outline" size="sm" onclick={() => (all = { at: listKey, ids: { ...(all.at === listKey ? all.ids : {}), [g.id]: true } })}>Show all {g.rows.length} {g.label}</Button>
          </div>
        {/if}
      {/if}
    </section>
  {/each}
</div>

<Dialog.Root open={sliding && cur !== null} onOpenChange={(o) => !o && onselect(null)}>
  {#if sliding && cur}
    <Dialog.Content
      class="data-open:slide-in-from-right-8 top-0 right-0 left-auto flex h-full w-[min(540px,calc(100vw-48px))] max-w-none translate-x-0 translate-y-0 flex-col gap-0 rounded-none border-l p-0 sm:max-w-none data-closed:zoom-out-100 data-open:zoom-in-100"
      onInteractOutside={(e: Event) => {
        // Undo in a toast does not close what it is about.
        if ((e.target as Element | null)?.closest?.('[data-toaster]')) e.preventDefault();
      }}
      onCloseAutoFocus={(e: Event) => {
        e.preventDefault();
        const el = opener?.isConnected ? opener : lastKey ? root?.querySelector<HTMLElement>(`[data-key="${CSS.escape(lastKey)}"]`) : null;
        el?.focus();
        opener = null;
      }}
    >
      <Dialog.Title class="sr-only">{cur.name}</Dialog.Title>
      <Dialog.Description class="sr-only">Who owns it and how to get it</Dialog.Description>
      <div class="border-b px-5 pt-4 pb-3 pr-12">
        <BlueprintHead {ctx} row={cur} />
        <div class="mt-2.5 flex flex-wrap gap-1.5">
          <Button variant="outline" size="sm" onclick={() => onview('plan')}><Columns2 aria-hidden="true" /> Open in Plan</Button>
          <Button variant="outline" size="sm" onclick={() => onview('table')}><Table aria-hidden="true" /> Show in Table</Button>
        </div>
      </div>
      <div class="min-h-0 flex-1 overflow-y-auto px-5 pt-4 pb-6">
        <BlueprintDetail {ctx} row={cur} {onjump} />
      </div>
    </Dialog.Content>
  {/if}
</Dialog.Root>
