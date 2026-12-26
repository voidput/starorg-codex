<script lang="ts">
  /**
   * "Recipe · what you hand in": one card per crafted hand-in (folds open and shut), its
   * blueprint slots inside; a hand-in that is not crafted is one line, "hand it in as is".
   */
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import Hammer from '@lucide/svelte/icons/hammer';
  import type { WikeloTrade } from '@/lib/contract/types';
  import { amountShort, durationText, qty, type Picks } from '@/lib/wikelo';
  import { cn } from '@/lib/utils';
  import RecipeParts from './RecipeParts.svelte';

  let {
    trade,
    picks,
    got,
    hl,
    internal,
    onpick,
    onhl,
  }: {
    trade: WikeloTrade;
    picks: Picks;
    got: ReadonlySet<string>;
    hl: string | null;
    internal: boolean;
    onpick: (slot: string, i: number) => void;
    onhl: (row: string | null) => void;
  } = $props();

  /** Folded hand-ins of the shown trade (all open when another trade is shown). */
  let closed = $state<{ trade: string; hands: number[] }>({ trade: '', hands: [] });
  const shut = $derived(closed.trade === trade.summary.id ? closed.hands : []);
  const crafted = $derived(trade.hand_ins.map((h, i) => (h.recipe ? i : -1)).filter((i) => i >= 0));
  const allOpen = $derived(!shut.length);
  const firstCrafts = $derived(trade.hand_ins.find((h) => h.recipe)?.recipe?.crafts ?? 0);
  const sameCrafts = $derived(trade.hand_ins.every((h) => !h.recipe || h.recipe.crafts === firstCrafts));

  function toggle(i: number) {
    closed = { trade: trade.summary.id, hands: shut.includes(i) ? shut.filter((x) => x !== i) : [...shut, i] };
  }
  const rowId = (o: { key: string; unit: string }) => `${o.key}|${o.unit}`;
</script>

<div class="min-w-0">
  <div class="mb-2.5 flex items-baseline justify-between gap-2.5">
    <h3 class="eyebrow text-muted-foreground m-0">Recipe · what you hand in</h3>
    {#if crafted.length > 1}
      <button type="button" class="text-primary focus-visible:ring-ring/60 rounded text-[12px] outline-none hover:underline focus-visible:ring-2" onclick={() => (closed = { trade: trade.summary.id, hands: allOpen ? crafted : [] })}>
        {allOpen ? 'Collapse all' : 'Expand all'}
      </button>
    {/if}
  </div>

  <div class="grid gap-2.5">
    {#each trade.hand_ins as h, i (i)}
      {#if h.recipe}
        {@const open = !shut.includes(i)}
        <div class="bg-background/30 rounded-lg border">
          <button
            type="button"
            class="hover:bg-muted/40 focus-visible:ring-ring/60 flex w-full items-center gap-2.5 rounded-lg px-3 py-2.5 text-left outline-none focus-visible:ring-2 focus-visible:ring-inset"
            aria-expanded={open}
            aria-controls="wk-hand-{i}"
            onclick={() => toggle(i)}
          >
            <ChevronRight class={cn('size-3.5 shrink-0 transition-transform motion-reduce:transition-none', open ? 'text-primary rotate-90' : 'text-muted-foreground')} aria-hidden="true" />
            <span class="mono text-primary min-w-8 text-[13px] font-semibold">{qty(h.amount)}×</span>
            <span class="min-w-0 flex-1 truncate text-[13.5px] font-semibold">{h.name}</span>
            <span class="text-muted-foreground inline-flex items-center gap-1.5 text-[12px] whitespace-nowrap">
              <Hammer class="size-3" aria-hidden="true" />{qty(h.recipe.crafts)} crafts{h.recipe.seconds ? ` · ${durationText(h.recipe.seconds)}` : ''}
            </span>
          </button>
          {#if open}
            <div id="wk-hand-{i}" class="px-3 pb-2.5 pl-3 @min-[460px]:pl-10">
              <div class="border-t">
                <RecipeParts recipe={h.recipe} path="h{i}" {picks} {got} {hl} {onpick} {onhl} />
              </div>
            </div>
          {/if}
        </div>
      {:else}
        {@const id = rowId(h)}
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div
          class={cn('text-muted-foreground flex flex-wrap items-center gap-x-2.5 gap-y-1 rounded-lg border border-dashed px-3 py-2.5 text-[12.5px]', hl === id && 'bg-primary/10')}
          onpointerenter={() => onhl(id)}
          onpointerleave={() => onhl(null)}
        >
          <span class={cn('text-foreground font-semibold', got.has(id) && 'text-muted-foreground line-through')}><span class="mono">{amountShort(h)}</span>{' '}{h.name}</span>
          <span>— hand it in as is, nothing to craft.</span>
        </div>
      {/if}
    {/each}
  </div>

  {#if crafted.length}
    <p class="text-muted-foreground m-0 mt-2 text-[11.5px]">
      Each hand-in is crafted from a blueprint. The slots show what {sameCrafts ? `one batch of ${qty(firstCrafts)} crafts` : 'all its crafts'} needs, in the amounts and qualities the blueprint asks for.
    </p>
  {/if}
  {#if trade.blueprints.length}
    <p class="text-muted-foreground m-0 mt-1.5 text-[11.5px]">* The game files do not say when in the trade you get the blueprint.</p>
  {/if}
  {#if internal}
    <p class="mono m-0 mt-4 border-t border-dashed pt-2.5 text-muted-foreground text-[11px]">
      <b class="text-warning font-semibold">DEV</b>{' '}{trade.summary.source === 'contract' ? "Wikelo's contract list" : 'trade template'}{#if trade.record}{' · '}{trade.record}{/if}{' · '}id {trade.summary.id}
    </p>
  {/if}
</div>
