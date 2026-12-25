<script lang="ts">
  /**
   * Table view: one dense, sortable table (blueprint and maker; type, size and grade; who owns it;
   * the best way to get it; how many missions). The selected blueprint's row expands in place
   * with the shared detail; a second click, Escape or Close collapses it (clearing the
   * selection). Windowed: only the rows in view are drawn, the expanded row's height is measured.
   * The column headers sort, under the same names as the Sort control, with aria-sort.
   */
  import { tick, untrack } from 'svelte';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import ArrowUp from '@lucide/svelte/icons/arrow-up';
  import ArrowDown from '@lucide/svelte/icons/arrow-down';
  import Columns2 from '@lucide/svelte/icons/columns-2';
  import X from '@lucide/svelte/icons/x';
  import { Button } from '@/components/ui/button';
  import AwardBadge from './AwardBadge.svelte';
  import BlueprintDetail from './BlueprintDetail.svelte';
  import BlueprintHead from './BlueprintHead.svelte';
  import OwnThis from './OwnThis.svelte';
  import Hl from './Hl.svelte';
  import AddedChip from './AddedChip.svelte';
  import OwnerChips from './OwnerChips.svelte';
  import { makerLabel, type FinderPrefs } from '@/lib/bpfinder';
  import { COLUMNS, ariaSort, awardTag, gapReveal, gapTop, gapWindow, missionsOf, ownersOf, shownRoute, sortBy, sortLabel, type FinderCtx } from '@/lib/bpviews';
  import type { BlueprintRow } from '@/lib/contract/types';
  import { kindLabel } from '@/lib/bpfinder';
  import { cn } from '@/lib/utils';

  let {
    ctx,
    rows,
    prefs,
    set,
    selected,
    onselect,
    onjump,
    onplan,
    listKey,
    class: className = '',
  }: {
    ctx: FinderCtx;
    rows: BlueprintRow[];
    prefs: FinderPrefs;
    set: (patch: Partial<FinderPrefs>) => void;
    selected: string | null;
    onselect: (key: string | null) => void;
    onjump: (key: string) => void;
    /** Show the selected blueprint in the Plan view. */
    onplan: () => void;
    /** Which blueprints the list holds (a primitive): a change scrolls back to the top. */
    listKey: string;
    class?: string;
  } = $props();

  const ROW = 44;
  let scroller = $state<HTMLElement | null>(null);
  let top = $state(0);
  let viewH = $state(600);
  let headH = $state(34);
  let expH = $state(0);

  const selIdx = $derived(selected === null ? -1 : rows.findIndex((r) => r.key === selected));
  const range = $derived(gapWindow(Math.max(0, top - headH), viewH, ROW, rows.length, selIdx, expH));
  const shown = $derived(rows.slice(range.first, range.end));
  const total = $derived(rows.length * ROW + (selIdx >= 0 ? expH : 0));
  const padTop = $derived(gapTop(range.first, ROW, selIdx, expH));
  const padBottom = $derived(Math.max(0, total - gapTop(range.end, ROW, selIdx, expH)));

  // A new list (mode, search, filter) starts at the top; keyed on the primitive only.
  let lastList = '';
  $effect(() => {
    const k = listKey;
    if (k === lastList) return;
    const first = lastList === '';
    lastList = k;
    if (first || !scroller) return;
    untrack(() => scrollTo(0));
  });

  function scrollTo(y: number) {
    if (!scroller) return;
    scroller.scrollTop = y;
    top = scroller.scrollTop;
  }
  /** Bring row `i` into view: to the top (opening it), or only as far as needed. */
  function reveal(i: number, how: 'start' | 'nearest') {
    if (!scroller || i < 0) return;
    const y = gapReveal(i, ROW, selIdx, expH, Math.max(0, scroller.scrollTop), scroller.clientHeight, headH, how);
    if (y !== null) scrollTo(y);
  }

  // The selection changed (a click, a jump, another view): show its row. On the first draw it
  // goes to the top; later only when it is out of view or its detail would open below the fold.
  let lastSel: string | null | undefined = undefined;
  $effect(() => {
    const s = selected;
    const i = selIdx;
    if (s === lastSel) return;
    const first = lastSel === undefined;
    lastSel = s;
    if (i < 0 || !scroller) return;
    untrack(() => {
      const y = gapTop(i, ROW, -1, 0);
      const visible = scroller!.clientHeight - headH;
      const low = y - scroller!.scrollTop > visible * 0.55;
      reveal(i, first || low ? 'start' : 'nearest');
    });
  });

  function toggle(key: string) {
    onselect(selected === key ? null : key);
  }

  async function focusRow(i: number) {
    if (i < 0 || i >= rows.length) return;
    reveal(i, 'nearest');
    await tick();
    for (let k = 0; k < 3; k++) {
      const el = scroller?.querySelector<HTMLElement>(`[data-row="${i}"] button[data-name]`);
      if (el) return el.focus();
      await new Promise((r) => requestAnimationFrame(() => r(null)));
    }
  }
  function onRowKey(e: KeyboardEvent, i: number) {
    const to = e.key === 'ArrowDown' ? i + 1 : e.key === 'ArrowUp' ? i - 1 : e.key === 'Home' && e.ctrlKey ? 0 : e.key === 'End' && e.ctrlKey ? rows.length - 1 : e.key === 'PageDown' ? i + 10 : e.key === 'PageUp' ? i - 10 : null;
    if (to === null) return;
    e.preventDefault();
    void focusRow(Math.max(0, Math.min(rows.length - 1, to)));
  }
  /** The selected row's name button, else the first (Down from the search, or after another view's link). */
  export function focusFirst() {
    void focusRow(selIdx >= 0 ? selIdx : 0);
  }
  /** One blueprint's row (after its detail closes). */
  export function focusItem(key: string) {
    void focusRow(rows.findIndex((r) => r.key === key));
  }
  /** Collapse: the X goes with the detail, so the focus moves to the row. */
  function collapse(key: string) {
    onselect(null);
    focusItem(key);
  }

  const sizeBits = (r: BlueprintRow) => [r.size !== null ? `S${r.size}` : r.class, r.grade].filter((x): x is string => !!x);
  const wideCol = 'hidden @min-[60rem]:table-cell';
</script>

<div bind:this={scroller} bind:clientHeight={viewH} class={cn('bg-card relative min-h-0 overflow-auto rounded-lg border @container', className)} onscroll={() => (top = scroller?.scrollTop ?? 0)}>
  <table class="w-full table-fixed border-separate border-spacing-0 text-[12.5px]" aria-label="Blueprints" aria-rowcount={rows.length + 1}>
    <colgroup>
      <col class="w-[30%] @min-[60rem]:w-[24%]" />
      <col class="hidden w-[16%] @min-[60rem]:table-column" />
      <col class="w-[22%] @min-[60rem]:w-[16%]" />
      <col />
      <col class="hidden w-[90px] @min-[60rem]:table-column" />
    </colgroup>
    <thead bind:offsetHeight={headH}>
      <tr aria-rowindex={1}>
        {#each COLUMNS as c (c.id)}
          {@const s = ariaSort(prefs, c.sort)}
          <th scope="col" aria-sort={s} class={cn('bg-card sticky top-0 z-[2] h-[34px] border-b p-0 text-left', c.wide && wideCol)}>
            <button
              type="button"
              class={cn(
                'focus-visible:ring-ring/60 flex h-[34px] w-full items-center gap-1 px-2.5 font-mono text-[10.5px] font-semibold tracking-[0.1em] uppercase outline-none focus-visible:ring-2 focus-visible:ring-inset',
                c.num && 'justify-end',
                s === 'none' ? 'text-muted-foreground hover:text-foreground' : 'text-primary',
                c.id === 'name' && 'pl-8',
              )}
              title={s === 'none' ? `Sort by ${sortLabel(c.sort)}` : 'Reverse the order'}
              onclick={() => set(sortBy(prefs, c.sort))}
            >
              {sortLabel(c.sort)}
              {#if s === 'ascending'}<ArrowDown class="size-3" aria-hidden="true" />{:else if s === 'descending'}<ArrowUp class="size-3" aria-hidden="true" />{/if}
            </button>
          </th>
        {/each}
      </tr>
    </thead>
    <tbody>
      {#if padTop > 0}<tr aria-hidden="true"><td colspan="5" class="p-0" style="height: {padTop}px"></td></tr>{/if}
      {#each shown as r, k (r.key)}
        {@const i = range.first + k}
        {@const open = r.key === selected}
        {@const way = shownRoute(ctx.data, r, ctx.search, ctx.earnChans)}
        {@const tag = awardTag(way.route, way.known)}
        {@const n = missionsOf(r, ctx.earnChans)}
        {@const sys = way.route?.mission?.systems[0]}
        <!-- Keys are handled on the row's name button (a disclosure); a click anywhere on the row toggles it too. -->
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <tr
          data-row={i}
          aria-rowindex={i + 2}
          class={cn('group cursor-pointer [&>td]:h-[44px] [&>td]:border-b [&>td]:px-2.5 [&>td]:align-middle', open ? '[&>td]:bg-primary/9 [&>td]:border-b-transparent' : 'hover:[&>td]:bg-accent/45')}
          onclick={(e) => {
            if ((e.target as HTMLElement).closest('a,button:not([data-name])')) return;
            toggle(r.key);
          }}
        >
          <td class={cn('overflow-hidden', open && 'shadow-[inset_3px_0_0_var(--primary)]')}>
            <button
              type="button"
              data-name
              aria-expanded={open}
              aria-controls={open ? 'bp-row-detail' : undefined}
              class="focus-visible:ring-ring/60 flex w-full min-w-0 items-center gap-2 rounded-sm text-left outline-none focus-visible:ring-2"
              onclick={(e) => {
                e.stopPropagation();
                toggle(r.key);
              }}
              onkeydown={(e) => onRowKey(e, i)}
            >
              <ChevronRight class={cn('text-muted-foreground size-3.5 shrink-0 transition-transform motion-reduce:transition-none', open && 'text-primary rotate-90')} aria-hidden="true" />
              <span class="grid min-w-0">
                <span class="truncate font-semibold" title={r.name}><Hl text={r.name} q={ctx.search} /></span>
                <span class="text-muted-foreground flex min-w-0 items-center gap-1.5 text-[11.5px]"
                  ><span class="truncate">{#if r.manufacturer}<Hl text={makerLabel(r)} q={ctx.search} />{:else}{kindLabel(r.kind)}{/if}</span><AddedChip added={r.added} compact class="h-4 px-1.5 text-[10.5px]" /></span
                >
              </span>
            </button>
          </td>
          <td class={cn('overflow-hidden', wideCol)}>
            <div class="flex min-w-0 items-center gap-1 truncate">
              {#each sizeBits(r) as b (b)}<span class="border-input bg-secondary text-foreground/90 rounded-[4px] border px-1 font-mono text-[10.5px] font-semibold">{b}</span>{/each}
              <span class="truncate"><Hl text={r.type_label ?? kindLabel(r.kind)} q={ctx.search} /></span>
            </div>
            <div class="text-muted-foreground truncate text-[11.5px]">{kindLabel(r.kind)}</div>
          </td>
          <td class="overflow-hidden"><OwnerChips owners={ownersOf(r, ctx)} scopeAll={ctx.scopeAll} max={2} /></td>
          <td class="overflow-hidden">
            <div class="flex min-w-0 items-center gap-2">
              <AwardBadge tone={tag.tone} label={tag.label} hint={tag.hint} />
              {#if way.route?.mission}
                <span class="text-foreground/90 min-w-0 truncate" title={way.via ? `Found by this mission` : undefined}><Hl text={way.route.mission.title ?? way.route.mission.record} q={ctx.search} /></span>
                {#if sys}<span class="text-muted-foreground shrink-0 text-[11.5px]"><Hl text={sys} q={ctx.search} /></span>{/if}
              {/if}
            </div>
          </td>
          <td class={cn('text-foreground/80 text-right font-mono text-[12px]', wideCol)}>{n ?? '—'}</td>
        </tr>
        {#if open}
          <tr id="bp-row-detail" bind:offsetHeight={expH} class="cursor-default">
            <td colspan="5" class="bg-primary/4 border-input border-b px-4 pt-1 pb-4 pl-8 align-top whitespace-normal shadow-[inset_3px_0_0_var(--primary)]">
              <div class="grid gap-3">
                <BlueprintHead {ctx} row={r} inline>
                  {#snippet actions()}
                    <OwnThis {ctx} row={r} />
                    <Button variant="outline" size="sm" onclick={onplan}><Columns2 aria-hidden="true" /> Open in Plan</Button>
                    <Button variant="ghost" size="icon-sm" aria-label="Collapse" title="Collapse (Esc)" onclick={() => collapse(r.key)}><X aria-hidden="true" /></Button>
                  {/snippet}
                </BlueprintHead>
                <BlueprintDetail {ctx} row={r} wide {onjump} />
              </div>
            </td>
          </tr>
        {/if}
      {/each}
      {#if padBottom > 0}<tr aria-hidden="true"><td colspan="5" class="p-0" style="height: {padBottom}px"></td></tr>{/if}
    </tbody>
  </table>
</div>
