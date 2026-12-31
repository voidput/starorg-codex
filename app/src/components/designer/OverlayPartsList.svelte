<script lang="ts" generics="T extends Listed">
  /**
   * The editors' column of panels to add: the overlay editor's Parts (docs/plans/specs/overlay-designer.md,
   * "Parts list") and the cockpit editor's Panels (telemetry-designer.md, "Screens"), a search, grouping
   * and order (PartListControls.svelte) over groups that fold (lib/designer/partList.ts). The heading and
   * the controls stay in view while the list scrolls. What is folded and picked is remembered on this
   * computer for each of the two; while a search runs every group with a hit shows open, without
   * changing what is folded. Parts that cannot work now are not in `list`
   * (lib/designer/partConditions.ts); `foot` says when they come. With `used` the list belongs to a
   * page: filters, a line that counts, and a mark on what the page has already.
   */
  import { tick, untrack } from 'svelte';
  import Bell from '@lucide/svelte/icons/bell';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import { Button } from '@/components/ui/button';
  import PartListControls from './PartListControls.svelte';
  import { sourceWords, usedOf, viewParts, type Listed, type PartRow, type ViewPlace } from '@/lib/designer/partList';
  import { PartViewState } from '@/lib/designer/partView.svelte';

  let {
    list,
    foot = [],
    headingId,
    title = 'Parts',
    hint,
    noun = ['part', 'parts'],
    place,
    used = undefined,
    ongrab,
    onpick,
  }: {
    list: readonly T[];
    /** One line per kind of part left out for now, and when it comes back. */
    foot?: readonly string[];
    /** The id of the heading, for the column's label. */
    headingId: string;
    title?: string;
    hint: string;
    noun?: readonly [string, string];
    /** Whose view and folded groups these are. */
    place: ViewPlace;
    /** How often the page shown has each panel. */
    used?: Readonly<Record<string, number>>;
    /** A press on a row: it may become a drag onto the canvas. */
    ongrab: (e: PointerEvent, it: T) => void;
    /** A click on a row. */
    onpick: (it: T) => void;
  } = $props();

  const uid = $props.id();
  const view = new PartViewState(untrack(() => place));
  let query = $state('');
  let controls = $state<PartListControls | null>(null);
  let rows = $state<HTMLElement | null>(null);

  const found = $derived(viewParts(list, view.now, query, used));
  const open = (id: string) => found.searching || !view.folded(id);
  /** Under the name: whose it is and its size where the list is for a page, else what the heading leaves out. */
  const under = (r: PartRow<T>) => (used && r.it.cells ? `${sourceWords(r.it)} · ${r.it.cells[0]}x${r.it.cells[1]}` : r.note);
  const times = (n: number) => (n === 1 ? 'once' : n === 2 ? 'twice' : `${n} times`);

  /** Adds it. Where "Not on this page" then takes the row away, the keys go to the row in its place. */
  async function pick(e: MouseEvent & { currentTarget: HTMLElement }, it: T) {
    const el = e.currentTarget;
    const all = () => [...(rows?.querySelectorAll<HTMLElement>('ul:not([hidden]) [data-part-offer]') ?? [])];
    const at = document.activeElement === el ? all().indexOf(el) : -1;
    onpick(it);
    await tick();
    if (at < 0 || el.isConnected) return;
    const left = all();
    if (left.length) left[Math.min(at, left.length - 1)]!.focus();
    else controls?.focus();
  }
</script>

<div class="op-head bg-card sticky top-0 z-[1] grid grid-cols-[minmax(0,1fr)] gap-1.5 p-2 pb-1.5">
  <h3 id={headingId} class="text-[13px] font-semibold">{title}</h3>
  <p class="text-muted-foreground text-[11.5px]">{hint}</p>
  <PartListControls bind:this={controls} bind:query {list} shown={found} {view} {noun} filters={!!used} page={!!used} />
</div>

<div bind:this={rows} class="grid grid-cols-[minmax(0,1fr)] gap-1 px-2 pb-2" data-parts-list>
  {#each found.groups as g, gi (g.id)}
    <section class="op-group" data-group={g.id}>
      {#if g.name}
        <h4 class="m-0">
          <button
            type="button"
            class="op-fold hover:bg-accent/50 focus-visible:ring-ring/60 flex w-full cursor-pointer items-center gap-1.5 rounded-md px-1.5 py-1 text-left text-[12px] font-semibold outline-none focus-visible:ring-2 aria-disabled:cursor-default aria-disabled:hover:bg-transparent"
            aria-expanded={open(g.id)}
            aria-controls="{uid}-g{gi}"
            aria-disabled={found.searching || undefined}
            title={found.searching ? 'Open while searching' : undefined}
            onclick={() => !found.searching && view.fold(g.id)}
          >
            <ChevronRight class="op-chev text-muted-foreground size-3.5 shrink-0" aria-hidden="true" />
            <span class="min-w-0 flex-1 truncate">{g.name}</span>
            <span class="text-muted-foreground text-[11px] font-medium tabular-nums">{g.rows.length}</span>
          </button>
        </h4>
      {/if}
      <ul id="{uid}-g{gi}" class="grid grid-cols-[minmax(0,1fr)]" aria-label={g.name ? undefined : title} hidden={!!g.name && !open(g.id)}>
        {#each g.rows as r (r.key)}
          {@const n = usedOf(used, r.it.ref)}
          <li>
            <button
              type="button"
              class="op-row hover:bg-accent/50 focus-visible:ring-ring/60 w-full cursor-pointer touch-pan-y rounded-md py-1 pr-1.5 text-left outline-none select-none focus-visible:ring-2 {g.name ? 'pl-6' : 'pl-1.5'}"
              data-part-offer={r.it.ref ?? 'alerts'}
              onpointerdown={(e) => ongrab(e, r.it)}
              onclick={(e) => void pick(e, r.it)}
            >
              <span class="flex items-center gap-1.5 text-[12.5px] font-medium">{#if r.it.ref === null}<Bell class="size-3.5 shrink-0" aria-hidden="true" />{/if}<span class="min-w-0 truncate">{r.it.name}</span>{#if n}<span class="border-primary/50 bg-primary/10 ml-auto shrink-0 rounded-full border px-1.5 text-[10px] leading-4 tabular-nums" title="On this page {times(n)}" data-part-used={n}><span aria-hidden="true">{n}×</span><span class="sr-only">, on this page {times(n)}</span></span>{/if}</span>
              {#if under(r)}<span class="text-muted-foreground block truncate text-[10.5px]">{under(r)}</span>{/if}
            </button>
          </li>
        {/each}
      </ul>
    </section>
  {:else}
    <div class="grid justify-items-start gap-1.5 px-1 py-2 text-[12px]" data-parts-none>
      <p class="text-muted-foreground">{found.searching ? `No ${noun[0]} matches “${query.trim()}”${found.filtering ? ' with these filters' : ''}.` : `The filters leave no ${noun[0]}.`}</p>
      <Button size="sm" variant="outline" onclick={() => controls?.clear()}>{found.filtering ? `Show all ${noun[1]}` : 'Clear search'}</Button>
    </div>
  {/each}
  {#if foot.length}
    <div class="op-foot grid gap-0.5 px-1.5 pt-1.5" data-parts-foot>
      {#each foot as line (line)}<p class="text-muted-foreground text-[11.5px]">{line}</p>{/each}
    </div>
  {/if}
</div>

<style>
  .op-fold,
  .op-row {
    transition: background-color 120ms ease, color 120ms ease;
  }
  .op-fold :global(.op-chev) {
    transition: transform 120ms ease;
  }
  .op-fold[aria-expanded='true'] :global(.op-chev) {
    transform: rotate(90deg);
  }
  /* Rows within a group: a hairline between groups, none around the rows. */
  .op-group + .op-group {
    border-top: 1px solid var(--border);
    padding-top: 4px;
  }
  .op-foot {
    border-top: 1px solid var(--border);
    margin-top: 4px;
  }
  @media (prefers-reduced-motion: reduce) {
    .op-fold,
    .op-row,
    .op-fold :global(.op-chev) {
      transition: none;
    }
  }
</style>
