<script lang="ts">
  /**
   * Buy/sell calculator under a commodity's kiosk prices: an amount in SCU (typed, or filled
   * from one of your ships' cargo grids), a buy and a sell kiosk (cheapest and best by
   * default), and the cost, revenue, profit, profit per SCU and margin. The math lives in
   * `lib/tradecalc.ts`.
   *
   * Lazy: the fleet (`fleet_view`, what the Ships tab lists) loads the first time the
   * calculator gets focus, once per channel; an answer for another channel is dropped.
   */
  import { onDestroy } from 'svelte';
  import { Input } from '@/components/ui/input';
  import SelectField from '@/components/common/SelectField.svelte';
  import { api, toContractError, type ContractError } from '@/lib/contract/client';
  import type { CommodityDetail } from '@/lib/contract/types';
  import { latest, type Load } from '@/lib/loadstate';
  import { priceText } from '@/lib/sources';
  import { kioskOption } from '@/lib/commodityDetail';
  import { app } from '@/lib/stores/app.svelte';
  import {
    fleetShips,
    kioskKey,
    loadCalcPrefs,
    marginText,
    parseScu,
    pickKiosk,
    saveCalcPrefs,
    shipLabel,
    signedAuec,
    tradeCalc,
    type FleetShip,
  } from '@/lib/tradecalc';
  import { cn } from '@/lib/utils';

  interface Props {
    c: CommodityDetail;
  }
  // The price source (UEX, fetched when) is said once, above in the Prices heading.
  let { c }: Props = $props();

  const prefs = loadCalcPrefs();
  let amount = $state(prefs.amount);
  let hull = $state<string | null>(prefs.hull);

  // Kiosk picks belong to one commodity; another commodity starts on the defaults.
  let picks = $state<{ id: string; buy: string | null; sell: string | null }>({ id: '', buy: null, sell: null });
  const buyRow = $derived(pickKiosk(c.market.buy, picks.id === c.id ? picks.buy : null));
  const sellRow = $derived(pickKiosk(c.market.sell, picks.id === c.id ? picks.sell : null));
  const pick = (side: 'buy' | 'sell', key: string) => {
    const base = picks.id === c.id ? picks : { id: c.id, buy: null, sell: null };
    picks = { ...base, [side]: key };
  };

  const scu = $derived(parseScu(amount));
  // UEX's files carry no stock to buy or demand to sell (the sell side's `scu_stock` is
  // what the kiosk already holds), so the amount is never capped here.
  const r = $derived(tradeCalc({ scu, buy: buyRow?.price ?? null, sell: sellRow?.price ?? null }));

  // --- Fleet, loaded on first focus ----------------------------------------------------------
  let fleet = $state<Load<FleetShip[], ContractError>>({ state: 'idle' });
  let fleetFor = $state('');
  const loader = latest<FleetShip[], ContractError>((l) => (fleet = l), toContractError);
  onDestroy(() => loader.stop());

  function loadFleet() {
    const key = app.targetKey;
    const target = app.target ? $state.snapshot(app.target) : null;
    if (!key || !target || (fleetFor === key && fleet.state !== 'error')) return;
    fleetFor = key;
    void loader.run(async () => fleetShips(await api.fleetView({ target, read_game_data: false })));
  }

  const ships = $derived(fleet.state === 'ok' && fleetFor === app.targetKey ? fleet.value : []);
  const shipOptions = $derived(ships.map((s) => ({ id: s.hull, label: shipLabel(s) })));
  const shipPlaceholder = $derived(fleet.state === 'loading' ? 'Loading your ships…' : fleet.state === 'ok' && !ships.length ? 'No ships in your fleet' : 'Fill from a ship');

  function remember() {
    saveCalcPrefs({ amount, hull });
  }
  function pickShip(h: string) {
    hull = h;
    const s = ships.find((x) => x.hull === h);
    // A ship whose cargo is not known leaves the amount alone.
    if (s?.scu != null) amount = String(s.scu);
    remember();
  }
  function typeAmount(text: string) {
    amount = text;
    const s = ships.find((x) => x.hull === hull);
    if (s && s.scu !== parseScu(text)) hull = null;
    remember();
  }

  const buyOptions = $derived(c.market.buy.map((k) => ({ id: kioskKey(k), label: kioskOption(k) })));
  const sellOptions = $derived(c.market.sell.map((k) => ({ id: kioskKey(k), label: kioskOption(k) })));
  const scuText = (v: number) => `${v.toLocaleString('en-US', { maximumFractionDigits: 3 })} SCU`;
</script>

<section class="bg-muted/20 @container/calc grid gap-2.5 rounded-lg border px-3 pt-2.5 pb-3" aria-labelledby="cd-calc" onfocusin={loadFleet}>
  <h4 id="cd-calc" tabindex="-1" class="focus-visible:ring-ring/60 m-0 flex scroll-mt-3 flex-wrap items-baseline gap-x-2 rounded-sm text-[13px] font-semibold outline-none focus-visible:ring-2">
    Trade calculator <span class="text-muted-foreground text-[11.5px] font-normal">uses the prices above</span>
  </h4>
  <div class="grid gap-2 text-[12.5px] @2xl/calc:grid-cols-[minmax(0,1.15fr)_minmax(0,1fr)_minmax(0,1fr)] @2xl/calc:items-end">
    <div class="grid min-w-0 gap-1">
      <label class="text-muted-foreground text-[11px]" for="calc-amount">Amount (SCU)</label>
      <div class="flex min-w-0 items-center gap-1.5">
        <Input
          id="calc-amount"
          type="text"
          inputmode="decimal"
          autocomplete="off"
          class="h-8 w-24 shrink-0 tabular-nums"
          placeholder="e.g. 96"
          aria-invalid={amount.trim() !== '' && scu === null}
          value={amount}
          oninput={(e) => typeAmount((e.currentTarget as HTMLInputElement).value)}
        />
        <SelectField
          options={shipOptions}
          value={ships.some((s) => s.hull === hull) ? hull : null}
          onchange={pickShip}
          ariaLabel="Fill the amount from one of your ships' cargo"
          placeholder={shipPlaceholder}
          disabled={fleet.state === 'loading'}
          size="default" class="w-full min-w-0 flex-1"
        />
      </div>
    </div>
    <div class="grid min-w-0 gap-1">
      <span class="text-muted-foreground text-[11px]">Buy at</span>
      {#if buyRow}
        <SelectField options={buyOptions} value={kioskKey(buyRow)} onchange={(k) => pick('buy', k)} ariaLabel="Kiosk to buy {c.name} at" size="default" class="w-full min-w-0" />
      {:else}
        <span class="text-muted-foreground flex h-8 items-center truncate rounded-md border border-dashed px-2 text-[12px]">No kiosk sells it</span>
      {/if}
    </div>
    <div class="grid min-w-0 gap-1">
      <span class="text-muted-foreground text-[11px]">Sell at</span>
      {#if sellRow}
        <SelectField options={sellOptions} value={kioskKey(sellRow)} onchange={(k) => pick('sell', k)} ariaLabel="Kiosk to sell {c.name} at" size="default" class="w-full min-w-0" />
      {:else}
        <span class="text-muted-foreground flex h-8 items-center truncate rounded-md border border-dashed px-2 text-[12px]">No kiosk buys it</span>
      {/if}
    </div>
  </div>
  {#if fleet.state === 'error'}<p class="text-muted-foreground m-0 text-[11.5px]">Could not read your fleet: {fleet.error.message}</p>{/if}

  {#if r.scu > 0}
    <dl class="m-0 grid grid-cols-2 gap-2 text-[12.5px] @md/calc:grid-cols-3 @2xl/calc:grid-cols-5" aria-live="polite">
      <div class="grid gap-0.5">
        <dt class="text-muted-foreground text-[11px]">Cost</dt>
        <dd class="m-0 font-semibold whitespace-nowrap tabular-nums">{r.cost !== null ? priceText(r.cost) : '–'}</dd>
      </div>
      <div class="grid gap-0.5">
        <dt class="text-muted-foreground text-[11px]">Revenue</dt>
        <dd class="m-0 font-semibold whitespace-nowrap tabular-nums">{r.revenue !== null ? priceText(r.revenue) : '–'}</dd>
      </div>
      <div class="grid gap-0.5">
        <dt class="text-muted-foreground text-[11px]">Profit</dt>
        <dd class={cn('m-0 font-semibold whitespace-nowrap tabular-nums', r.profit !== null && (r.profit < 0 ? 'text-destructive' : 'text-success'))}>{signedAuec(r.profit)}</dd>
      </div>
      <div class="grid gap-0.5">
        <dt class="text-muted-foreground text-[11px]">Profit per SCU</dt>
        <dd class="m-0 font-semibold whitespace-nowrap tabular-nums">{r.perScu !== null ? `${signedAuec(r.perScu, 2)}/SCU` : '–'}</dd>
      </div>
      <div class="grid gap-0.5">
        <dt class="text-muted-foreground text-[11px]" title="Profit as a share of the cost">Margin</dt>
        <dd class="m-0 font-semibold whitespace-nowrap tabular-nums">{marginText(r.margin)}</dd>
      </div>
    </dl>
    <p class="text-muted-foreground m-0 text-[11px]">
      For {scuText(r.scu)}.{#if !buyRow || !sellRow}{' '}Profit needs both a buy and a sell kiosk.{/if}{' '}Not capped: the UEX data has no stock to buy or demand to sell. Prices change; check the kiosk.
    </p>
  {:else}
    <p class="text-muted-foreground m-0 text-[12px]">{amount.trim() && scu === null ? 'Type an amount above 0 SCU, like 96 or 0.5.' : 'Type an amount or pick a ship to see cost and profit.'}</p>
  {/if}
</section>
