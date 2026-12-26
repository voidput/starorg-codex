<script lang="ts">
  /**
   * One resource in full (`commodity_detail`), most useful first: a row of fact tiles (each
   * jumps to its section, or opens the refined or raw form), the kiosk prices (sell and buy
   * side by side) with the trade calculator, then quality and where it is mined, then the
   * small facts (forms, volatility, cargo). A section the data does not cover is hidden and
   * named once in a quiet note at the end. Which sections show is `lib/commodityDetail.ts`.
   */
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import Download from '@lucide/svelte/icons/download';
  import EyeOff from '@lucide/svelte/icons/eye-off';
  import Gem from '@lucide/svelte/icons/gem';
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import Settings from '@lucide/svelte/icons/settings';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import { Badge } from '@/components/ui/badge';
  import { Button } from '@/components/ui/button';
  import type { CommodityDetail, KioskPrice } from '@/lib/contract/types';
  import { beltBars, beltPlace, pctText, qualityText, slotsText, spotPlace } from '@/lib/sources';
  import { explosionText, numText, scuText } from '@/lib/commodities';
  import { detailPlan, factTiles, isMineable, kioskPlace, priceAge, tierText, type SectionId } from '@/lib/commodityDetail';
  import { kindLabel } from '@/lib/mining';
  import { fmtShortDate } from '@/lib/format';
  import { app } from '@/lib/stores/app.svelte';
  import { cn } from '@/lib/utils';
  import CommodityCalculator from './CommodityCalculator.svelte';

  interface Props {
    c: CommodityDetail;
    uexOn: boolean;
    fetching: boolean;
    onpick: (id: string) => void;
    onfetch: () => void;
    onnetwork: () => void;
    /** The same resource on the Mining page (places, quality by place, difficulty). */
    onmining?: (id: string) => void;
  }
  let { c, uexOn, fetching, onpick, onfetch, onnetwork, onmining }: Props = $props();

  /** Raw ids and class names show only with Developer mode on. */
  // Settings > Look > "Show internal names" (ids, class names, paths, raw codes).
  const internal = $derived(app.internalNames);
  const tiles = $derived(factTiles(c));
  const plan = $derived(detailPlan(c));
  const age = $derived(priceAge(c.market.fetched));
  const topShare = $derived(Math.max(0, ...(c.quality?.steps ?? []).map((s) => s.share ?? 0)));
  const mineable = $derived(isMineable(c));
  const tier = $derived(tierText(c.quality?.tier));
  const isRaw = $derived(c.refined !== null);

  /** Jump to a section: scroll it in and move focus to its heading (no smooth scroll on reduced motion). */
  function jump(id: SectionId) {
    const el = document.getElementById(`cd-${id}`);
    if (!el) return;
    const reduce = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;
    el.scrollIntoView({ block: 'start', behavior: reduce ? 'auto' : 'smooth' });
    el.focus({ preventScroll: true });
  }

  const EYEBROW = 'eyebrow text-muted-foreground flex items-center gap-2 outline-none scroll-mt-3 focus-visible:ring-2 focus-visible:ring-ring/60 rounded-sm';
  const TH = 'text-muted-foreground border-b py-1 text-left text-[11px] font-normal';
  const REF = 'text-primary focus-visible:ring-ring/60 rounded-sm underline-offset-2 outline-none hover:underline focus-visible:ring-2';
</script>

{#snippet ref(id: string, name: string)}
  <button type="button" class={REF} title="Show {name}" onclick={() => onpick(id)}>{name}</button>
{/snippet}

{#snippet kiosks(rows: KioskPrice[], total: number, label: string, priceHead: string, sell: boolean)}
  {#if rows.length}
    <table class="w-full table-fixed border-collapse text-[12.5px]" aria-label={label}>
      <colgroup><col /><col class="w-28" /><col class="w-16" /></colgroup>
      <thead>
        <tr>
          <th scope="col" class={TH}>Kiosk</th>
          <th scope="col" class={cn(TH, 'text-right')}>{priceHead}</th>
          <th scope="col" class={cn(TH, 'text-right')} title="Day UEX last confirmed the price">Updated</th>
        </tr>
      </thead>
      <tbody>
        {#each rows as o, i (i)}
          {@const p = kioskPlace(o)}
          <tr class="hover:bg-muted/40 border-b last:border-b-0">
            <td class="min-w-0 py-1.5 align-top">
              <div class="flex min-w-0 items-center gap-1.5">
                <span class="truncate font-medium" title={o.terminal}>{o.terminal}</span>
                {#if i === 0 && rows.length > 1}<Badge variant={sell ? 'success' : 'muted'} class="h-4 px-1.5 text-[10px]">{sell ? 'Best' : 'Cheapest'}</Badge>{/if}
              </div>
              <div class="text-muted-foreground truncate text-[11.5px]" title={o.location}>{p.place}{#if p.system}{' · '}{p.system}{/if}</div>
            </td>
            <td class="py-1.5 text-right align-top whitespace-nowrap tabular-nums" title={o.scu_stock !== null ? `Holds ${o.scu_stock} SCU` : undefined}>
              <span class="font-semibold">{Math.round(o.price).toLocaleString('en-US')}</span>{' '}<span class="text-muted-foreground text-[11px]">aUEC</span>
            </td>
            <td class="text-muted-foreground py-1.5 text-right align-top whitespace-nowrap tabular-nums">
              {o.updated ? fmtShortDate(o.updated) : '–'}
              {#if o.stale}<div class="text-warning inline-flex items-center gap-0.5 text-[11px]" title="Not confirmed for over 30 days"><TriangleAlert class="size-3" aria-hidden="true" />old</div>{/if}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
    {#if total > rows.length}<p class="text-muted-foreground m-0 mt-1 text-[11.5px]">{total - rows.length} more not shown.</p>{/if}
  {:else}
    <p class="text-muted-foreground m-0 py-1.5 text-[12px]">{sell ? 'No kiosk buys it in the UEX data.' : 'No kiosk sells it in the UEX data.'}</p>
  {/if}
{/snippet}

<article class="@container/cd grid gap-5" aria-labelledby="commodity-title">
  <header class="flex items-start gap-3">
    <div class="grid min-w-0 flex-1 gap-1">
      <h2 id="commodity-title" class="text-[18px] leading-tight font-semibold">{c.name}</h2>
      <div class="text-muted-foreground flex flex-wrap items-center gap-x-1.5 gap-y-1 text-[12.5px]">
        <span>{c.group}{#if c.subgroup}{' › '}{c.subgroup}{/if}{#if c.density !== null}{' · '}density {numText(c.density, 2)} g/cm³{/if}</span>
        {#if isRaw}<Badge variant="muted" class="h-4.5 px-1.5 text-[10.5px]" title="Raw: refine it to get {c.refined?.name}">Raw</Badge>{/if}
        {#if c.volatility}<Badge variant="warning" class="h-4.5 px-1.5 text-[10.5px]">Volatile</Badge>{/if}
        {#if tier}<Badge variant="info" class="h-4.5 px-1.5 text-[10.5px]">{tier}</Badge>{/if}
        {#if internal}<span class="mono text-[11px] select-all">{c.id}</span>{/if}
      </div>
      {#if c.description}<p class="m-0 text-[12.5px] leading-relaxed">{c.description}</p>{/if}
    </div>
    {#if onmining && mineable}
      <Button variant="outline" size="sm" class="shrink-0" onclick={() => onmining(c.id)}><Gem aria-hidden="true" /> Open in Mining</Button>
    {/if}
  </header>

  {#if tiles.length}
    <ul class="bg-border m-0 grid list-none grid-cols-[repeat(auto-fit,minmax(9.5rem,1fr))] gap-px overflow-hidden rounded-lg border p-0" aria-label="Key facts">
      {#each tiles as t (t.key)}
        <li class="flex min-w-0">
          <button
            type="button"
            class="bg-card hover:bg-muted/60 focus-visible:ring-ring/60 flex min-w-0 flex-1 flex-col gap-0.5 px-3 py-2 text-left outline-none focus-visible:ring-2 focus-visible:ring-inset"
            title={t.pick ? `Show ${t.value}` : `Jump to ${t.label.toLowerCase()}`}
            onclick={() => (t.pick ? onpick(t.pick) : jump(t.target))}
          >
            <span class="eyebrow text-muted-foreground truncate">{t.label}</span>
            <span
              class={cn(
                'truncate tabular-nums',
                t.tone === 'none' ? 'text-muted-foreground text-[13.5px] font-medium' : 'text-[15.5px] font-bold',
                t.tone === 'good' && 'text-success',
                t.tone === 'warn' && 'text-warning',
                t.tone === 'link' && 'text-primary',
              )}>{t.value}{#if t.unit}{' '}<span class="text-muted-foreground text-[11.5px] font-normal">{t.unit}</span>{/if}</span
            >
            <span class="text-muted-foreground truncate text-[11.5px]" title={t.sub}>{t.sub}</span>
          </button>
        </li>
      {/each}
    </ul>
  {/if}

  {#if plan.nothing}
    <div class="text-muted-foreground rounded-lg border border-dashed p-4 text-[12.5px]">
      <p class="text-foreground m-0 mb-1 text-[13.5px] font-medium">Nothing more is known about {c.name}</p>
      No kiosk lists it in the UEX prices, and this build's game data has no quality, volatility, cargo item or mining place for it. It may still be traded or looted in game.
    </div>
  {:else}
    {#if plan.prices === 'missing'}
      <section class="grid gap-2" aria-labelledby="cd-prices">
        <h3 id="cd-prices" tabindex="-1" class={EYEBROW}>Prices<span class="bg-border h-px flex-1" aria-hidden="true"></span></h3>
        <div class="text-muted-foreground flex flex-wrap items-center gap-3 rounded-lg border border-dashed px-3 py-2.5 text-[12.5px]">
          <span class="min-w-0 flex-1">
            <span class="text-foreground block font-medium">{uexOn ? 'Kiosk prices are not downloaded yet' : 'Kiosk prices are turned off'}</span>
            Prices come from UEX, a player-run price list. They are in no game file.
          </span>
          {#if uexOn}
            <Button size="sm" variant="outline" onclick={onfetch} disabled={fetching}>
              {#if fetching}<LoaderCircle class="animate-spin motion-reduce:animate-none" aria-hidden="true" />{:else}<Download aria-hidden="true" />{/if}
              {fetching ? 'Downloading…' : 'Download prices'}
            </Button>
          {:else}
            <Button size="sm" variant="outline" onclick={onnetwork}><Settings aria-hidden="true" /> Online settings</Button>
          {/if}
        </div>
      </section>
    {:else if plan.prices === 'table'}
      <section class="grid gap-2" aria-labelledby="cd-prices">
        <h3 id="cd-prices" tabindex="-1" class={EYEBROW}>
          Prices
          <span class={cn('font-sans text-[11.5px] font-normal tracking-normal normal-case', age?.stale && 'text-warning')}
            >UEX, player-reported{#if age}{' · '}{age.days === 0 ? 'today' : age.date}{#if age.stale}{' '}({age.days} days old){/if}{/if}</span
          >
          <span class="bg-border h-px flex-1" aria-hidden="true"></span>
        </h3>
        <div class="grid gap-3 @2xl/cd:grid-cols-2">
          <div class="border-success/30 bg-success/[0.04] min-w-0 rounded-lg border px-3 pt-2 pb-2.5">
            <h4 class="m-0 mb-1 flex flex-wrap items-baseline gap-x-1.5 text-[13px] font-semibold">Sell here <span class="text-muted-foreground text-[11.5px] font-normal">kiosks that pay for it, best first</span></h4>
            {@render kiosks(c.market.sell, c.market.sell_total, `Kiosks that buy ${c.name}, best price first`, 'Shop pays', true)}
          </div>
          <div class="min-w-0 rounded-lg border px-3 pt-2 pb-2.5">
            <h4 class="m-0 mb-1 flex flex-wrap items-baseline gap-x-1.5 text-[13px] font-semibold">Buy here <span class="text-muted-foreground text-[11.5px] font-normal">kiosks that sell it, cheapest first</span></h4>
            {@render kiosks(c.market.buy, c.market.buy_total, `Kiosks that sell ${c.name}, cheapest first`, 'You pay', false)}
          </div>
        </div>
        <CommodityCalculator {c} />
      </section>
    {/if}

    {#if plan.quality && c.quality}
      {@const q = c.quality}
      <section class="grid gap-2" aria-labelledby="cd-quality">
        <h3 id="cd-quality" tabindex="-1" class={EYEBROW}>Quality<span class="bg-border h-px flex-1" aria-hidden="true"></span></h3>
        <p class="m-0 flex flex-wrap items-center gap-x-1.5 gap-y-1 text-[12.5px]">
          {#if tier}<Badge variant="info" class="h-4.5 px-1.5 text-[10.5px]">{tier}</Badge>{/if}
          <span>Rolls {qualityText(q.range)}</span>
          {#each q.overrides as o (o.location)}<span class="text-muted-foreground">{' · '}{o.location}: {qualityText(o.range)}</span>{/each}
        </p>
        {#if q.steps.length}
          <table class="w-full table-fixed border-collapse text-[12.5px]" aria-label="Quality values the game shows for {c.name}">
            <colgroup><col class="w-16" /><col class="w-24" /><col /><col class="w-14" /></colgroup>
            <thead>
              <tr>
                <th scope="col" class={TH}>Shows</th>
                <th scope="col" class={TH}>Rolled</th>
                <th scope="col" class={TH} title="Estimated from the curve, assuming a normal curve cut to its range">Share (est.)</th>
                <th scope="col" class={cn(TH, 'text-right')}><span class="sr-only">Share in percent</span>%</th>
              </tr>
            </thead>
            <tbody>
              {#each q.steps as st (st.start)}
                <tr>
                  <td class="py-1 font-semibold tabular-nums">{st.shown}</td>
                  <td class="text-muted-foreground py-1 tabular-nums">{st.start}–{st.end}</td>
                  <td class="py-1 pr-3">
                    <span class="bg-muted block h-1.5 overflow-hidden rounded-full" aria-hidden="true">
                      <span class="bg-primary/70 block h-full rounded-full" style:width="{topShare > 0 ? Math.round(((st.share ?? 0) / topShare) * 100) : 0}%"></span>
                    </span>
                  </td>
                  <td class="py-1 text-right tabular-nums">{pctText(st.share)}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        {/if}
      </section>
    {/if}

    {#if plan.mined === 'table' && Array.isArray(c.mined)}
      <section class="grid gap-2" aria-labelledby="cd-mined">
        <h3 id="cd-mined" tabindex="-1" class={EYEBROW}>
          Where it is mined<span class="bg-border h-px flex-1" aria-hidden="true"></span>
        </h3>
        {#if onmining}
          <button type="button" class={cn(REF, 'inline-flex items-center gap-1 justify-self-start text-[12px] font-medium')} onclick={() => onmining(c.id)}
            >Quality by place and difficulty on Mining <ArrowRight class="size-3.5" aria-hidden="true" /></button
          >
        {/if}
        {#each c.mined as m (m.ore)}
          {@const bars = beltBars(m.belts)}
          <div class="grid min-w-0 gap-1.5">
            {#if c.mined.length > 1 || internal}
              <p class="m-0 text-[12.5px] font-medium">
                {#if c.mined.length > 1}{m.name}{/if}{#if internal}{c.mined.length > 1 ? ' ' : ''}<span class="text-muted-foreground mono text-[11px] font-normal">{m.ore}</span>{/if}
              </p>
            {/if}
            {#if m.belts.length}
              <div class="overflow-x-auto">
                <table class="w-full min-w-[26rem] table-fixed border-collapse text-[12.5px]" aria-label="Bodies and belts that spawn {m.name}">
                  <colgroup><col /><col class="w-18" /><col class="w-24" />{#if internal}<col class="w-56" />{/if}<col class="w-[22%]" /></colgroup>
                  <thead>
                    <tr>
                      <th scope="col" class={TH}>Body or belt</th>
                      <th scope="col" class={TH}>Mining</th>
                      <th scope="col" class={TH}>Tier</th>
                      {#if internal}<th scope="col" class={TH}>Rock</th>{/if}
                      <th scope="col" class={TH} title="Spawn weight against the heaviest place of the same mining kind">How common</th>
                    </tr>
                  </thead>
                  <tbody>
                    {#each m.belts as b, i (i)}
                      <tr>
                        <td class="truncate py-1 pr-2" title={b.location}>{beltPlace(b)}</td>
                        <td class="text-muted-foreground py-1">{kindLabel(b.kind)}</td>
                        <td class="truncate py-1 pr-2">{tierText(b.tier) ?? '–'}</td>
                        {#if internal}<td class="mono text-muted-foreground truncate py-1 pr-2 text-[11px]" title={b.rock}>{b.rock}</td>{/if}
                        <td class="py-1" title={b.spawn_share === null ? 'No weight' : `Weight ${b.spawn_share}`}>
                          <span class="bg-muted block h-1.5 overflow-hidden rounded-full" aria-hidden="true">
                            <span class="bg-primary/70 block h-full rounded-full" style:width="{Math.round((bars[i] ?? 0) * 100)}%"></span>
                          </span>
                          <span class="sr-only">{Math.round((bars[i] ?? 0) * 100)}% of the most common place</span>
                        </td>
                      </tr>
                    {/each}
                  </tbody>
                </table>
              </div>
            {:else if m.spots.length}
              <p class="text-muted-foreground m-0 text-[12px]">No body or belt spawns it: only the spots below place it.</p>
            {/if}
            {#if m.spots.length}
              <div class="overflow-x-auto">
                <table class="w-full min-w-[26rem] table-fixed border-collapse text-[12.5px]" aria-label="Spots that place {m.name}">
                  <colgroup><col /><col class="w-[30%]" /><col class="w-18" /><col class="w-18" /></colgroup>
                  <thead>
                    <tr>
                      <th scope="col" class={TH}>Spot</th>
                      <th scope="col" class={TH}>Kind</th>
                      <th scope="col" class={cn(TH, 'text-right')} title="How many of the spawn point's slots place this rock, of all its slots. Each time the point spawns, it picks one slot">Slots</th>
                      <th scope="col" class={cn(TH, 'text-right')} title="Chance that the spawn point picks this rock">Chance</th>
                    </tr>
                  </thead>
                  <tbody>
                    {#each m.spots as s, i (i)}
                      <tr>
                        <td class="truncate py-1 pr-2" title={s.area}>{spotPlace(s)}{#if s.place}<span class="text-muted-foreground">{' · '}{s.area}</span>{/if}</td>
                        <td class="text-muted-foreground truncate py-1 pr-2" title={s.configs.join(', ')}>{s.configs.join(', ')}</td>
                        <td class="py-1 text-right tabular-nums">{slotsText(s)}</td>
                        <td class="py-1 text-right tabular-nums">{pctText(s.slot_share)}</td>
                      </tr>
                    {/each}
                  </tbody>
                </table>
              </div>
            {/if}
          </div>
        {/each}
      </section>
    {/if}

    {#if plan.forms || plan.volatility || plan.cargo}
      <div class="grid grid-cols-[repeat(auto-fit,minmax(14rem,1fr))] gap-3">
        {#if plan.forms}
          <section class="min-w-0 rounded-lg border px-3 pt-2 pb-2.5 text-[12.5px]" aria-labelledby="cd-forms">
            <h3 id="cd-forms" tabindex="-1" class={cn(EYEBROW, 'mb-1.5')}>Forms</h3>
            {#if c.refined}<p class="m-0">Refines into {@render ref(c.refined.id, c.refined.name)}</p>{/if}
            {#if c.raw_sources.length}
              <p class="m-0">Refined from {#each c.raw_sources as r, i (r.id)}{@render ref(r.id, r.name)}{i < c.raw_sources.length - 1 ? ', ' : ''}{/each}</p>
            {/if}
            {#if plan.refinedOnly}
              <p class="text-muted-foreground m-0 mt-0.5">
                Not mined itself: see where {#each c.raw_sources as r, i (r.id)}{@render ref(r.id, r.name)}{i < c.raw_sources.length - 1 ? ' or ' : ''}{/each} is mined.
              </p>
            {/if}
          </section>
        {/if}
        {#if plan.volatility && c.volatility}
          <section class="min-w-0 rounded-lg border px-3 pt-2 pb-2.5 text-[12.5px]" aria-labelledby="cd-volatility">
            <h3 id="cd-volatility" tabindex="-1" class={cn(EYEBROW, 'mb-1.5')}>Volatility and damage</h3>
            <p class="m-0">
              <span class={cn((c.volatility.volatility ?? 0) > 0 && 'text-warning font-medium')}>Volatile cargo</span>{#if c.volatility.volatility !== null}{' · '}factor {numText(c.volatility.volatility)}{/if}{#if c.volatility.decay_per_second !== null}{' · '}loses {numText(c.volatility.decay_per_second)} health per second{/if}
            </p>
            {#each c.damage as d (d.configs.join())}
              {@const boom = explosionText(d)}
              <p class="text-muted-foreground m-0 mt-0.5 text-[12px]" title={internal ? d.configs.join(', ') : undefined}>
                {#if d.minimum_speed !== null}Impacts above {numText(d.minimum_speed, 1)} m/s damage it{d.grace_period !== null ? ` (after ${numText(d.grace_period, 1)} s)` : ''}.{/if}{#if boom}{' '}Explodes: {boom}.{/if}{#if internal}{' '}<span class="mono text-[11px]">{d.configs.join(', ')}</span>{/if}
              </p>
            {/each}
          </section>
        {/if}
        {#if plan.cargo}
          <section class="min-w-0 rounded-lg border px-3 pt-2 pb-2.5 text-[12.5px]" aria-labelledby="cd-cargo">
            <h3 id="cd-cargo" tabindex="-1" class={cn(EYEBROW, 'mb-1.5')}>Cargo items</h3>
            <ul class="m-0 grid list-none gap-0.5 p-0">
              {#each c.cargo as i (i.class_name)}
                <li class="flex flex-wrap items-baseline gap-x-2">
                  <span>{i.name}</span>
                  {#if internal}<span class="mono text-muted-foreground text-[11px]">{i.class_name}</span>{/if}
                  <span class="text-muted-foreground ml-auto tabular-nums">{#if i.kind}{i.kind}{' · '}{/if}{scuText(i.capacity_scu)}</span>
                </li>
              {/each}
            </ul>
          </section>
        {/if}
      </div>
    {/if}

    {#if plan.hidden.length}
      <p class="text-muted-foreground m-0 flex items-start gap-2 border-t pt-2.5 text-[12px]">
        <EyeOff class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" />
        <span>Not in the data for {c.name}, so not shown: {plan.hidden.join(', ')}.</span>
      </p>
    {/if}
  {/if}
</article>
