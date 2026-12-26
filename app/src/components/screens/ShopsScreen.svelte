<script lang="ts">
  /**
   * Shops: where to buy or sell an item, and what each shop stocks, from UEX market data.
   * Two modes (`shopsState.mode`, for the session). Items (search first): one search over item,
   * shop, place and system, filters, and one sortable, windowed table with a row per shop offer
   * (`shops/ItemsMode`). Shops: every shop by system and place, and the picked shop's items
   * (`shops/ShopBrowser`). A shop name in Items opens it in Shops with the item filtered. Shop
   * stock is in no game file: every row is UEX data (Settings -> Online and privacy -> Download UEX market
   * data, Fetch now). Items mode reads every shop once per channel and data change.
   */
  import { untrack } from 'svelte';
  import Store from '@lucide/svelte/icons/store';
  import Settings from '@lucide/svelte/icons/settings';
  import Download from '@lucide/svelte/icons/download';
  import DatabaseZap from '@lucide/svelte/icons/database-zap';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import X from '@lucide/svelte/icons/x';
  import { Button } from '@/components/ui/button';
  import { Skeleton } from '@/components/ui/skeleton';
  import Segmented from '@/components/common/Segmented.svelte';
  import ErrorState from '@/components/common/ErrorState.svelte';
  import FullEmpty from '@/components/common/FullEmpty.svelte';
  import ItemsMode from '@/components/shops/ItemsMode.svelte';
  import ShopBrowser from '@/components/shops/ShopBrowser.svelte';
  import { api, toContractError, type ContractError } from '@/lib/contract/client';
  import type { ShopDirectory } from '@/lib/contract/types';
  import { int } from '@/lib/format';
  import { mapLimit, offerRows, priceAgeText, shopIds, uexAgeDays, type OfferRow, type ShopsMode } from '@/lib/shops';
  import { shopsState } from '@/lib/stores/shops.svelte';
  import { fetchUexNow } from '@/lib/uex';
  import { toast } from '@/lib/stores/toast.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import { dev } from '@/lib/stores/dev.svelte';
  import { cn } from '@/lib/utils';
  import { OUTDATED_BODY, gameDataTitle } from '@/lib/dataState';

  let dir = $state<ShopDirectory | null>(null);
  let error = $state<ContractError | null>(null);
  let tick = $state(0);
  let system = $state('');
  let fetching = $state(false);
  let noteHidden = $state(false);

  /** Developer tools is on: the Explorer links of the shop lists. */
  const devOn = $derived(!!app.settings?.advanced.developer_mode);
  /** Settings > Look > "Show internal names": the UEX folder. */
  const internal = $derived(app.internalNames);
  const uexOn = $derived(!!app.settings?.network.uex);

  // An open link's search (starorg-codex://open/shops?q=): the Items search with that text, as
  // the palette's "Where to buy …".
  $effect(() => {
    const q = app.takeOpenSearch('shops');
    if (!q) return;
    untrack(() => {
      shopsState.mode = 'items';
      shopsState.itemQuery = q;
    });
  });

  // An item picked in Ctrl+K: ItemsMode searches for it and opens its comparison.
  $effect(() => {
    const p = app.takePick('shops');
    if (p?.to !== 'shop-item') return;
    untrack(() => {
      shopsState.mode = 'items';
      shopsState.itemKey = p.key;
    });
  });

  // Keyed on primitives only: the refresh counter, the channel key and Reload.
  $effect(() => {
    void app.rev;
    void tick;
    const key = app.targetKey;
    let stale = false;
    const target = untrack(() => (app.target ? $state.snapshot(app.target) : null));
    api
      .shopInventory(key ? target : null)
      .then((d) => {
        if (stale) return;
        dir = d;
        error = null;
      })
      .catch((e) => !stale && (error = toContractError(e)));
    return () => (stale = true);
  });

  const ready = $derived(dir?.state === 'ready');
  const systems = $derived([{ id: '', label: 'All systems' }, ...(Array.isArray(dir?.systems) ? dir.systems : []).map((s) => ({ id: s.name, label: s.name }))]);
  const age = $derived(priceAgeText(dir?.fetched));
  const ageDays = $derived(uexAgeDays(dir?.fetched));
  const old = $derived(ageDays !== null && ageDays > 14);

  // Items mode: every shop's rows, read once per channel, data change and Reload. Keyed on
  // primitives only (the shop ids as one string, the channel key, the counters).
  const ids = $derived(ready ? shopIds(dir) : []);
  const idsKey = $derived(ids.join(','));
  let offers = $state<OfferRow[] | null>(null);
  let offersError = $state<ContractError | null>(null);
  let progress = $state({ done: 0, total: 0 });
  let offersKey = '';
  $effect(() => {
    const key = `${app.targetKey}|${app.rev}|${tick}|${idsKey}`;
    if (shopsState.mode !== 'items' || !idsKey || key === offersKey) return;
    offersKey = key;
    let stale = false;
    const list = untrack(() => [...ids]);
    const target = untrack(() => (app.target && app.targetKey ? $state.snapshot(app.target) : null));
    offers = null;
    offersError = null;
    progress = { done: 0, total: list.length };
    let done = 0;
    mapLimit(list, 6, async (id) => {
      const r = await api.shopItems(target, id);
      if (!stale) progress = { done: ++done, total: list.length };
      return r;
    })
      .then((all) => {
        if (!stale) offers = offerRows(all);
      })
      .catch((e) => {
        if (stale) return;
        offersError = toContractError(e);
        offersKey = '';
      });
    return () => {
      stale = true;
      if (offers === null) offersKey = '';
    };
  });

  const MODES: { id: ShopsMode; label: string; hint: string }[] = [
    { id: 'items', label: 'Items', hint: 'Search every shop offer by item, shop or place' },
    { id: 'shops', label: 'Shops', hint: 'Every shop by system and place' },
  ];

  // Items -> Shops hand-off: the shop picked, the item filtered, and a way back.
  let focus = $state<{ terminal: number; item: string; n: number } | null>(null);
  let fromItems = $state(false);
  function openShop(terminal: number, item: string) {
    focus = { terminal, item, n: (focus?.n ?? 0) + 1 };
    fromItems = true;
    shopsState.mode = 'shops';
  }
  function setMode(m: ShopsMode, keepBack = false) {
    if (!keepBack) shopsState.back = null;
    shopsState.mode = m;
    fromItems = false;
    focus = null;
  }
  function openRecord(guid: string) {
    dev.openRecord(guid, () => app.go('explorer'));
  }
  function networkSettings() {
    app.settingsSection = 'network';
    app.go('settings');
  }
  async function fetchNow() {
    fetching = true;
    const s = await fetchUexNow();
    fetching = false;
    if (s) tick++;
  }

  // "Read game data" (a JobKind::Extract job): GameData, the Where to get datasets and the
  // ship item data the links need, under the memory limit; then the lists reload.
  let reading = $state(false);
  async function readGameData() {
    if (!app.target) return;
    reading = true;
    try {
      await api.readGameData($state.snapshot(app.target));
      await app.refresh();
    } catch (e) {
      toast('error', 'Could not read the game data', toContractError(e).message);
    } finally {
      reading = false;
    }
  }
</script>

{#snippet modeSwitch()}
  <Segmented ariaLabel="Browse by" options={MODES} value={shopsState.mode} onchange={setMode} class="h-9 shrink-0" />
{/snippet}

{#if error}
  <ErrorState title="Could not read the shop data" {error} onretry={() => tick++} />
{:else if !dir}
  <Skeleton class="h-96 w-full" />
{:else if dir.state === 'missing'}
  <FullEmpty icon={Store} title="No shop data yet">
    Shop stock is not in the game files. This page shows the prices players report to UEX. Turn on "Download UEX market prices" in
    Online settings, then press Fetch now.
    {#if dir.folder && internal}<span class="mt-2 block text-[12px]">Or put <span class="mono">uex-item-prices.json</span> and <span class="mono">uex-terminals.json</span> in <span class="mono select-all break-all">{dir.folder}</span>.</span>{/if}
    {#snippet actions()}
      {#if uexOn}
        <Button onclick={fetchNow} disabled={fetching}>
          {#if fetching}<LoaderCircle class="animate-spin motion-reduce:animate-none" aria-hidden="true" />{:else}<Download aria-hidden="true" />{/if}
          Fetch now
        </Button>
      {/if}
      <Button variant={uexOn ? 'outline' : 'default'} onclick={networkSettings}><Settings aria-hidden="true" /> Online settings</Button>
    {/snippet}
  </FullEmpty>
{:else}
  <div class="@container flex h-full min-h-[560px] flex-col gap-2.5">
    <div class="text-muted-foreground flex flex-wrap items-center gap-x-3.5 gap-y-1 text-[12px]" role="note">
      {#if age}
        <span class={cn('inline-flex items-center gap-1.5 whitespace-nowrap', old && 'text-warning')} title={dir.fetched ?? undefined}
          >{#if old}<TriangleAlert class="size-3.5 shrink-0" aria-hidden="true" />{/if}{age}{#if ageDays !== null && old}, {ageDays} days old{/if}</span
        >
      {/if}
      <span class="whitespace-nowrap">{#if age}<span class="text-muted-foreground/50" aria-hidden="true">·{' '}</span>{/if}{int(dir.shop_count)} shops, {int(dir.item_count)} prices</span>
      <span class="whitespace-nowrap"><span class="text-muted-foreground/50" aria-hidden="true">·{' '}</span>Prices are reported by players</span>
      <span class="ml-auto flex items-center gap-1.5">
        {#if uexOn}
          <Button variant="outline" size="sm" class="h-7" onclick={fetchNow} disabled={fetching}>
            {#if fetching}<LoaderCircle class="animate-spin motion-reduce:animate-none" aria-hidden="true" />{:else}<Download aria-hidden="true" />{/if}
            Fetch now
          </Button>
        {:else if old}
          <Button variant="outline" size="sm" class="h-7" title="Downloads are off. Turn on UEX market prices to refresh prices" onclick={networkSettings}><Settings aria-hidden="true" /> Online settings</Button>
        {/if}
      </span>
    </div>
    {#if !dir.ship_items && app.target && !noteHidden}
      <div class="bg-muted/30 flex items-center gap-x-3 gap-y-2 rounded-lg border py-1.5 pr-2 pl-3 text-[12.5px] max-sm:flex-wrap" role="note">
        <DatabaseZap class="text-muted-foreground size-4 shrink-0" aria-hidden="true" />
        <span class="min-w-0 flex-1">
          {#if dir.linked}
            Ship weapons and components show UEX's names until the game data of {app.target.channel} is read.
          {:else}
            <span class="font-medium">{gameDataTitle(app.target.channel, dir.items_outdated)}.</span>
            {#if dir.items_outdated}{OUTDATED_BODY}{' '}{/if}Until then item names come from UEX.
          {/if}
          {#if !app.channel?.set_up}No game channel yet. Set one up on Home first.{:else}Reading takes a minute or two and changes nothing in the game.{/if}
        </span>
        <Button size="sm" variant="outline" class="h-7" disabled={reading || !app.channel?.set_up} onclick={readGameData}>
          <DatabaseZap class={cn(reading && 'animate-pulse motion-reduce:animate-none')} aria-hidden="true" />
          {reading ? 'Reading game data…' : 'Read game data'}
        </Button>
        <Button size="icon" variant="ghost" class="size-7" aria-label="Hide this note" title="Hide" onclick={() => (noteHidden = true)}><X aria-hidden="true" /></Button>
      </div>
    {/if}

    {#if shopsState.mode === 'items'}
      <ItemsMode
        rows={offers}
        {progress}
        error={offersError}
        {system}
        {systems}
        {devOn}
        {modeSwitch}
        onsystem={(s) => (system = s)}
        onopenshop={openShop}
        onrecord={openRecord}
        onretry={() => tick++}
      />
    {:else}
      <ShopBrowser
        {dir}
        reload={tick}
        {system}
        {systems}
        {devOn}
        {modeSwitch}
        {focus}
        onsystem={(s) => (system = s)}
        onback={fromItems ? () => setMode('items', true) : null}
        onrecord={openRecord}
        onretry={() => tick++}
      />
    {/if}
  </div>
{/if}
