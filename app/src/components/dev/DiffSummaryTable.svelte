<script lang="ts">
  /**
   * Diff's per-table summary (the "Summary" view of the tree): per dataset a summed row, then one
   * row per table with its added, removed, changed and same counts as aligned numbers (zeros
   * dimmed, changed tables first) and the column records are matched by. Picking a row shows
   * that dataset or table in the tree. Windowed. Used only by DiffScreen.
   */
  import Database from '@lucide/svelte/icons/database';
  import type { DiffTable } from '@/lib/contract/dev';
  import { int } from '@/lib/format';
  import { cn } from '@/lib/utils';
  import { summaryItems } from '@/lib/difftree';
  import { revealTop, windowRange } from '@/lib/virtual';

  let { tables, onpick }: { tables: readonly DiffTable[]; onpick: (dataset: string, table: string | null) => void } = $props();

  const items = $derived(summaryItems(tables));
  const ROW = 28;
  let scroller = $state<HTMLElement | null>(null);
  let top = $state(0);
  let h = $state(400);
  let active = $state(0);
  const range = $derived(windowRange(top, h, ROW, items.length));
  const grid = 'grid grid-cols-[minmax(0,1fr)_repeat(4,minmax(46px,60px))_minmax(64px,0.55fr)] items-center gap-x-3 pr-3';
  const num = (n: number, tone: string) => cn('mono text-right text-[12px] tabular-nums', n ? tone : 'text-muted-foreground/45');

  function pickAt(i: number) {
    const x = items[i];
    if (!x) return;
    active = i;
    if (x.kind === 'ds') onpick(x.dataset, null);
    else onpick(x.table.dataset, x.table.table);
  }
  function onkey(e: KeyboardEvent) {
    const map: Record<string, number> = { ArrowDown: active + 1, ArrowUp: active - 1, Home: 0, End: items.length - 1, PageDown: active + 10, PageUp: active - 10 };
    if (e.key in map) {
      e.preventDefault();
      active = Math.max(0, Math.min(items.length - 1, map[e.key]!));
      if (scroller) {
        const t = revealTop(active, ROW, scroller.scrollTop, scroller.clientHeight);
        if (t !== null) top = scroller.scrollTop = t;
      }
    } else if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      pickAt(active);
    }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<div
  role="grid"
  aria-label="Changes per table; Enter shows it in the tree"
  aria-rowcount={items.length + 1}
  aria-readonly="true"
  tabindex="0"
  aria-activedescendant="dst-{active}"
  class="group/sum focus-visible:ring-ring/60 flex min-h-0 flex-1 flex-col outline-none focus-visible:ring-2 focus-visible:ring-inset"
  onkeydown={onkey}
>
  <div role="rowgroup" class="text-muted-foreground border-b text-[11.5px] font-medium">
    <div role="row" aria-rowindex={1} class={cn(grid, 'h-8 pl-3')}>
      <span role="columnheader">Table</span>
      <span role="columnheader" class="text-right">Added</span><span role="columnheader" class="text-right">Removed</span><span role="columnheader" class="text-right">Changed</span><span role="columnheader" class="text-right">Same</span>
      <span role="columnheader">Matched by</span>
    </div>
  </div>
  <div bind:this={scroller} bind:clientHeight={h} role="rowgroup" class="relative min-h-0 flex-1 overflow-y-auto" onscroll={() => (top = scroller?.scrollTop ?? 0)}>
    <div role="presentation" class="relative" style="height: {items.length * ROW}px">
      {#each items.slice(range.first, range.end) as x, k (x.kind === 'ds' ? '#' + x.dataset : x.table.dataset + '/' + x.table.table)}
        {@const i = range.first + k}
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <div
          id="dst-{i}"
          role="row"
          tabindex="-1"
          aria-rowindex={i + 2}
          aria-selected={i === active}
          class={cn(
            grid,
            'hover:bg-accent/50 absolute right-0 left-0 cursor-pointer text-[12px]',
            x.kind === 'ds' ? 'bg-muted/35 border-y border-border/60 pl-3' : 'border-b border-border/40 pl-3',
            i === active && 'group-focus-visible/sum:bg-accent/60',
          )}
          style="top: {i * ROW}px; height: {ROW}px"
          title={x.kind === 'ds' ? 'Show this dataset in the tree' : x.table.added + x.table.removed + x.table.changed ? 'Show this table in the tree' : 'No record differs. Click to show it in the tree.'}
          onclick={() => pickAt(i)}
        >
          {#if x.kind === 'ds'}
            <span role="rowheader" class="mono flex min-w-0 items-center gap-1.5 font-semibold"><Database class="text-muted-foreground size-3.5 shrink-0" aria-hidden="true" /><span class="truncate">{x.dataset}</span><span class="text-muted-foreground font-sans text-[11px] font-normal whitespace-nowrap">{x.tables} {x.tables === 1 ? 'table' : 'tables'}</span></span>
            <span role="gridcell" class={num(x.counts.added, 'text-success font-semibold')}>{int(x.counts.added)}</span>
            <span role="gridcell" class={num(x.counts.removed, 'text-destructive font-semibold')}>{int(x.counts.removed)}</span>
            <span role="gridcell" class={num(x.counts.changed, 'text-warning font-semibold')}>{int(x.counts.changed)}</span>
            <span role="gridcell" class="mono text-muted-foreground text-right text-[12px] tabular-nums">{int(x.same)}</span>
            <span role="gridcell"></span>
          {:else}
            {@const t = x.table}
            {@const none = !t.added && !t.removed && !t.changed}
            <span role="rowheader" class={cn('mono flex min-w-0 items-baseline gap-1.5 pl-5', none ? 'text-muted-foreground' : 'font-medium')}><span class="truncate">{t.table}</span>{#if t.presence !== 'both'}<span class="text-muted-foreground font-sans text-[11px] font-normal whitespace-nowrap">{t.presence === 'only-a' ? 'only in A' : 'only in B'}</span>{/if}</span>
            <span role="gridcell" class={num(t.added, 'text-success font-semibold')}>{int(t.added)}</span>
            <span role="gridcell" class={num(t.removed, 'text-destructive font-semibold')}>{int(t.removed)}</span>
            <span role="gridcell" class={num(t.changed, 'text-warning font-semibold')}>{int(t.changed)}</span>
            <span role="gridcell" class="mono text-muted-foreground text-right text-[12px] tabular-nums">{int(t.same)}</span>
            <span role="gridcell" class="mono text-muted-foreground truncate text-[11.5px]" title={t.identity ?? 'position'}>{t.identity ?? 'position'}</span>
          {/if}
        </div>
      {/each}
    </div>
  </div>
</div>
