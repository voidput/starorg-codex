<script lang="ts">
  /**
   * Wikelo: every trade Wikelo offers, from the channel's cached data, and for one trade what you
   * get and what to bring. The trade list sits on the left (a picker on narrow pages); the trade
   * shows "You get", then the recipe on the left (each hand-in, how a blueprint crafts it, down to
   * raw materials) and "Everything you need" on the right: the raw materials summed, with a tick
   * per material and the pick for each slot that has a choice. Ticks and picks are kept per trade
   * in local storage (lib/wikelo.ts `loadMarks`), and dropped when the trade's recipe changes.
   * While another trade loads the shown one stays, dimmed. Nothing loads before the screen opens;
   * stale answers are ignored.
   */
  import { untrack } from 'svelte';
  import Gift from '@lucide/svelte/icons/gift';
  import DatabaseZap from '@lucide/svelte/icons/database-zap';
  import { Button } from '@/components/ui/button';
  import { Skeleton } from '@/components/ui/skeleton';
  import ErrorState from '@/components/common/ErrorState.svelte';
  import FullEmpty from '@/components/common/FullEmpty.svelte';
  import Empty from '@/components/common/Empty.svelte';
  import ReadProgress from '@/components/common/ReadProgress.svelte';
  import TradeList from '@/components/wikelo/TradeList.svelte';
  import TradePicker from '@/components/wikelo/TradePicker.svelte';
  import TradeHeader from '@/components/wikelo/TradeHeader.svelte';
  import RecipeColumn from '@/components/wikelo/RecipeColumn.svelte';
  import TotalsCard from '@/components/wikelo/TotalsCard.svelte';
  import { api, toContractError, type ContractError } from '@/lib/contract/client';
  import type { WikeloDetail, WikeloList } from '@/lib/contract/types';
  import { choose, chosenOf, copyText, filterTrades, loadMarks, recipeSig, saveMarks, tradeName, tradePlan, type MarksStore, type TradeMarks } from '@/lib/wikelo';
  import { guard } from '@/lib/loadstate';
  import { toast } from '@/lib/stores/toast.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import { cn } from '@/lib/utils';
  import { OUTDATED_BODY, gameDataTitle } from '@/lib/dataState';

  let list = $state<WikeloList | null>(null);
  let listError = $state<ContractError | null>(null);
  let picked = $state<string | null>(null);
  let detail = $state<WikeloDetail | null>(null);
  /** The trade `detail` answers for: while another loads, the older one stays, dimmed. */
  let detailFor = $state<string | null>(null);
  let detailError = $state<ContractError | null>(null);
  let detailRetry = $state(0);
  let detailLoading = $state(false);
  let search = $state('');
  let reading = $state(false);
  // An open link's search (starorg-codex://open/wikelo?q=) fills the trade search.
  $effect(() => {
    const q = app.takeOpenSearch('wikelo');
    if (q) untrack(() => (search = q));
  });
  const detailGuard = guard();
  const listGuard = guard();

  async function loadList() {
    const target = untrack(() => app.target);
    const current = listGuard.next();
    listError = null;
    try {
      const l = await api.wikeloList(target ? $state.snapshot(target) : null);
      // An answer for a channel left meanwhile is dropped.
      if (!current()) return;
      list = l;
      if (l.trades.length && !l.trades.some((t) => t.id === picked)) picked = l.trades[0].id;
    } catch (e) {
      if (current()) listError = toContractError(e);
    }
  }

  // Again when the channel changes (the key, not the object).
  $effect(() => {
    void app.targetKey;
    list = null;
    detail = null;
    detailFor = null;
    void loadList();
  });

  $effect(() => {
    const id = picked;
    void detailRetry;
    // Again after a channel switch (the channel effect clears the detail).
    void app.targetKey;
    const target = untrack(() => app.target);
    if (!id || !target) return;
    const current = detailGuard.next();
    detailLoading = true;
    detailError = null;
    api
      .wikeloDetail($state.snapshot(target), id)
      .then((d) => {
        if (!current()) return;
        detail = d;
        detailFor = id;
      })
      .catch((e) => {
        if (current()) detailError = toContractError(e);
      })
      .finally(() => {
        if (current()) detailLoading = false;
      });
  });

  async function readGameData() {
    if (!app.target) return;
    reading = true;
    try {
      await api.readGameData($state.snapshot(app.target));
      await app.refresh();
      await loadList();
    } catch (e) {
      toast('error', 'Could not read the game data', toContractError(e).message);
    } finally {
      reading = false;
    }
  }

  const shown = $derived(list ? filterTrades(list.trades, search) : []);
  const pickedSummary = $derived(list?.trades.find((t) => t.id === picked) ?? null);
  /** The trade on screen: the picked one, or the one before it while the pick loads. */
  const trade = $derived(detail?.trade ?? null);
  const stale = $derived(detailFor !== picked);
  // Settings > Look > "Show internal names" (ids, class names, paths, raw codes).
  const internal = $derived(app.internalNames);
  const heading = $derived(trade ? (trade.rewards.length ? trade.rewards.map((r) => r.name).join(', ') : tradeName(trade.summary)) : '');

  // Ticks and picks of the trade on screen (keyed on primitives: its id and recipe fingerprint).
  const storage = (): MarksStore | null => {
    try {
      return typeof localStorage === 'undefined' ? null : localStorage;
    } catch {
      return null;
    }
  };
  const sig = $derived(trade ? recipeSig(trade.hand_ins) : '');
  const marksKey = $derived(trade ? `${trade.summary.id}|${sig}` : '');
  /** Read once per trade and recipe (the key is a primitive); edits since then win. */
  const loaded = $derived.by(() => {
    const key = marksKey;
    const t = untrack(() => trade);
    return key && t ? loadMarks(storage(), t.summary.id, untrack(() => sig), t.hand_ins) : { picks: {}, got: [] };
  });
  let edited = $state<{ key: string; m: TradeMarks } | null>(null);
  const current = $derived(edited && edited.key === marksKey ? edited.m : loaded);
  const got = $derived(new Set(current.got));
  const plan = $derived(trade ? tradePlan(trade.hand_ins, current.picks) : null);
  let hl = $state<string | null>(null);

  function setMarks(m: TradeMarks) {
    if (!trade) return;
    edited = { key: marksKey, m };
    saveMarks(storage(), trade.summary.id, sig, m);
  }
  function pick(slot: string, i: number) {
    const c = plan?.choices.find((x) => x.id === slot);
    if (!c) return;
    const next = choose(chosenOf(current.picks, slot, c.pick, c.options.length), c.pick, i);
    setMarks({ ...current, picks: { ...current.picks, [slot]: next } });
  }
  function tick(row: string, on: boolean) {
    setMarks({ ...current, got: on ? [...new Set([...current.got, row])] : current.got.filter((g) => g !== row) });
  }
  function resetGot() {
    const shownRows = new Set(plan?.rows.map((r) => r.id));
    setMarks({ ...current, got: current.got.filter((g) => !shownRows.has(g)) });
  }
  async function copy(): Promise<boolean> {
    if (!plan) return false;
    try {
      await navigator.clipboard.writeText(copyText(heading, plan.rows));
      return true;
    } catch {
      toast('error', 'Could not copy the list', 'The clipboard is not available.');
      return false;
    }
  }
</script>

{#if !app.target}
  <FullEmpty icon={Gift} title="No game channel yet">Set one up on Home first.</FullEmpty>
{:else if listError}
  <ErrorState title="Could not read Wikelo's trades" error={listError} onretry={loadList} />
{:else if !list}
  <div class="grid gap-4 md:grid-cols-[18rem_1fr]">
    <div class="grid content-start gap-2">{#each Array(10) as _, i (i)}<Skeleton class="h-6 w-full" />{/each}</div>
    <Skeleton class="h-80 w-full" />
  </div>
{:else if list.state === 'missing' || list.state === 'outdated'}
  <FullEmpty icon={Gift} title={gameDataTitle(app.target.channel, list.state === 'outdated')}>
    {#if list.state === 'outdated'}{OUTDATED_BODY}{' '}{/if}Reading takes a minute or two and changes nothing in the game.{#if !app.channel?.set_up}{' '}Set up {app.target.channel} on Home first.{/if}
    {#snippet actions()}
      <Button disabled={reading || !app.channel?.set_up} onclick={readGameData}>
        <DatabaseZap class={cn(reading && 'animate-pulse motion-reduce:animate-none')} aria-hidden="true" />
        {reading ? 'Reading game data…' : 'Read game data'}
      </Button>
      {#if reading}<ReadProgress class="basis-full" />{/if}
    {/snippet}
  </FullEmpty>
{:else if !list.trades.length}
  <FullEmpty icon={Gift} title="No Wikelo trades in this build">The game data of {app.target.channel} lists no trades for Wikelo.</FullEmpty>
{:else}
  <div class="@container h-full min-h-[32rem]">
    <div class="grid h-full grid-rows-[auto_minmax(0,1fr)] gap-3 @min-[1100px]:grid-cols-[18rem_minmax(0,1fr)] @min-[1100px]:grid-rows-1 @min-[1100px]:gap-4">
      <TradeList class="hidden @min-[1100px]:flex" idPrefix="wikelo-list" total={list.trades.length} {shown} {picked} bind:search build={list.build} onpick={(id) => (picked = id)} />
      <div class="@min-[1100px]:hidden">
        <TradePicker name={pickedSummary ? tradeName(pickedSummary) : 'Pick a trade'} total={list.trades.length} {shown} {picked} bind:search build={list.build} onpick={(id) => (picked = id)} />
      </div>

      <section class="bg-card relative min-h-0 overflow-y-auto rounded-lg border" aria-busy={detailLoading} aria-labelledby={trade && !detailError ? 'wikelo-trade-title' : undefined} aria-label={trade && !detailError ? undefined : 'Trade'}>
        {#if detailLoading && trade}
          <div class="bg-primary/70 absolute inset-x-0 top-0 z-10 h-0.5 animate-pulse motion-reduce:animate-none" aria-hidden="true"></div>
        {/if}
        {#if detailError}
          <div class="p-4"><ErrorState title="Could not read this trade" error={detailError} onretry={() => detailRetry++} /></div>
        {:else if !trade || (stale && !detailLoading)}
          {#if detailLoading || stale}
            <div class="grid gap-3 p-5"><Skeleton class="h-16 w-full" /><Skeleton class="h-60 w-full" /></div>
          {:else}
            <div class="grid h-full place-items-center p-6"><Empty>This trade has no details in this build.</Empty></div>
          {/if}
        {:else if plan}
          <div class={cn('@container grid gap-4 px-4 pt-4 pb-5 transition-opacity @min-[700px]:px-[22px] @min-[700px]:pt-[18px]', stale && 'pointer-events-none opacity-45')}>
            <TradeHeader {trade} {plan} name={heading} {internal} />
            <div class="grid items-start gap-5 @min-[700px]:grid-cols-[minmax(0,1fr)_minmax(300px,420px)]">
              <div class="@container order-2 min-w-0 @min-[700px]:order-1">
                <RecipeColumn {trade} picks={current.picks} {got} {hl} {internal} onpick={pick} onhl={(r) => (hl = r)} />
              </div>
              <div class="@container order-1 min-w-0 @min-[700px]:sticky @min-[700px]:top-4 @min-[700px]:order-2">
                <TotalsCard {plan} {got} {hl} handIns={trade.hand_ins.length} ongot={tick} onresetgot={resetGot} onpick={pick} onhl={(r) => (hl = r)} oncopy={copy} />
              </div>
            </div>
          </div>
        {/if}
      </section>
    </div>
  </div>
{/if}
