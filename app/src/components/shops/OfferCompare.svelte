<script lang="ts">
  /**
   * An open row of the Items table: every shop for that item, where to buy it (cheapest first)
   * and where to sell it (best price first), with bars to compare, what the cheapest buy saves,
   * and the ways on: everything the row's shop sells, copy the name, and (Developer mode) the
   * item's record in the Explorer.
   */
  import Store from '@lucide/svelte/icons/store';
  import Copy from '@lucide/svelte/icons/copy';
  import Check from '@lucide/svelte/icons/check';
  import ExternalLink from '@lucide/svelte/icons/external-link';
  import { Button } from '@/components/ui/button';
  import LabItemButton from '@/components/common/LabItemButton.svelte';
  import { CATEGORY_LABEL, compareItem, type OfferRow } from '@/lib/shops';
  import { int } from '@/lib/format';
  import { cn } from '@/lib/utils';

  let {
    row,
    rows,
    system,
    devOn,
    onshop,
    onrecord,
  }: {
    row: OfferRow;
    /** The rows the system filter keeps (the search does not narrow the comparison). */
    rows: readonly OfferRow[];
    system: string;
    devOn: boolean;
    onshop: (terminal: number, item: string) => void;
    onrecord: (guid: string) => void;
  } = $props();

  const cmp = $derived(compareItem(rows, row.key));
  const maxBuy = $derived(Math.max(1, ...cmp.buy.map((r) => r.price_buy ?? 0)));
  const maxSell = $derived(Math.max(1, ...cmp.sell.map((r) => r.price_sell ?? 0)));
  const where = $derived(system ? ` in ${system}` : '');

  let copied = $state(false);
  async function copy() {
    try {
      await navigator.clipboard.writeText(row.name);
      copied = true;
      setTimeout(() => (copied = false), 1500);
    } catch {
      copied = false;
    }
  }
</script>

{#snippet line(r: OfferRow, price: number, max: number, best: boolean, sell: boolean)}
  <li class={cn('grid grid-cols-[minmax(0,1fr)_minmax(3rem,7.5rem)_6.5rem] items-center gap-2.5 rounded-md px-1.5 py-1 ', r.id === row.id && 'bg-primary/10')}>
    <span class="min-w-0 truncate">
      <button
        type="button"
        class="text-primary focus-visible:ring-ring/60 rounded-sm underline-offset-2 outline-none hover:underline focus-visible:ring-2"
        title="Show everything {r.shop} sells"
        onclick={() => onshop(r.terminal, row.name)}>{r.shop}</button
      >
      <span class="text-muted-foreground ml-1.5 text-[11.5px]"
        >{r.location}{r.system ? ` · ${r.system}` : ''}{#if r.stale}<span class="text-warning" title="Not confirmed by a player for over 30 days">{' · '}old price</span>{/if}{#if r.not_on_live}<span class="text-warning">{' · '}not on LIVE</span>{/if}</span
      >
    </span>
    <span class="bg-muted h-1.5 overflow-hidden rounded-full" aria-hidden="true"
      ><i class={cn('block h-full rounded-full', sell ? 'bg-success' : 'bg-primary')} style="width: {Math.max(6, (price / max) * 100)}%"></i></span
    >
    <span class={cn('mono text-right text-[12px] tabular-nums', best && 'text-success font-semibold')}>{int(Math.round(price))} aUEC</span>
  </li>
{/snippet}

<div class="@container">
<div class="grid gap-x-7 gap-y-3 @3xl:grid-cols-2">
  <section aria-label="Where to buy {row.name}">
    <h4 class="text-muted-foreground mt-1.5 mb-1.5 flex items-center gap-2 text-[10.5px] font-semibold tracking-[0.12em] uppercase">
      Where to buy <span class="text-foreground/80 tracking-normal normal-case">{cmp.buy.length} shop{cmp.buy.length === 1 ? '' : 's'}</span><span class="bg-border h-px flex-1"></span>
    </h4>
    {#if cmp.buy.length}
      <ul class="m-0 list-none p-0 text-[12.5px]">
        {#each cmp.buy as r, i (r.id)}{@render line(r, r.price_buy ?? 0, maxBuy, i === 0 && cmp.buy.length > 1, false)}{/each}
      </ul>
      {#if cmp.saving}
        <p class="text-muted-foreground px-1.5 pt-1.5 text-[12px]">
          Buying at <b class="text-success font-semibold">{cmp.buy[0].shop}</b> saves up to <b class="text-success font-semibold">{int(Math.round(cmp.saving))} aUEC</b>
        </p>
      {/if}
    {:else}
      <p class="text-muted-foreground px-1.5 py-1 text-[12px]">No shop sells it{where}.</p>
    {/if}
  </section>
  <section aria-label="Where to sell {row.name}">
    <h4 class="text-muted-foreground mt-1.5 mb-1.5 flex items-center gap-2 text-[10.5px] font-semibold tracking-[0.12em] uppercase">
      Where to sell <span class="text-foreground/80 tracking-normal normal-case">{cmp.sell.length} shop{cmp.sell.length === 1 ? '' : 's'}</span><span class="bg-border h-px flex-1"></span>
    </h4>
    {#if cmp.sell.length}
      <ul class="m-0 list-none p-0 text-[12.5px]">
        {#each cmp.sell as r, i (r.id)}{@render line(r, r.price_sell ?? 0, maxSell, i === 0 && cmp.sell.length > 1, true)}{/each}
      </ul>
    {:else}
      <p class="text-muted-foreground px-1.5 py-1 text-[12px]">No shop in the UEX data pays for it{where}.</p>
    {/if}
  </section>
</div>
</div>
<div class="mt-3 flex flex-wrap items-center gap-1.5">
  <Button size="sm" variant="outline" class="h-7" onclick={() => onshop(row.terminal, row.name)}><Store aria-hidden="true" /> Everything {row.shop} sells</Button>
  <Button size="sm" variant="ghost" class="h-7" onclick={copy}>
    {#if copied}<Check aria-hidden="true" /> Copied{:else}<Copy aria-hidden="true" /> Copy name{/if}
  </Button>
  {#if row.record}<LabItemButton record={row.record.class_name} variant="ghost" class="h-7" />{/if}
  {#if devOn && row.record}
    {@const rec = row.record}
    <Button size="sm" variant="ghost" class="h-7" title="Open {rec.class_name} in the Explorer" onclick={() => onrecord(rec.guid)}><ExternalLink aria-hidden="true" /> Open record in Explorer</Button>
  {/if}
  <span class="text-muted-foreground ml-1 text-[11.5px]"
    >{CATEGORY_LABEL[row.category]}{#if row.uex_name}{' · '}UEX calls it {row.uex_name}{/if}{#if devOn && !row.record}{' · '}not linked to a game record{/if}</span
  >
</div>
