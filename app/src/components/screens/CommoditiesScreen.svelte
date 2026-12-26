<script lang="ts">
  /**
   * Commodities and Mining: one screen for two sidebar entries (`tab` is the screen id, so
   * `?screen=mining` deep-links the second); there is no switch inside the list. They share the
   * search, and each detail links to the other (Open in Mining, the commodity from a mineral).
   *
   * Commodities: every tradable resource of the channel's build. Left, the list by group
   * (`Metal > Unrefined Ores`) with a search and group chips, windowed (only the rows in view
   * render); right, the picked resource in full from a second call (`commodity_detail`):
   * forms, quality, volatility, cargo, where it is mined and UEX kiosk prices.
   *
   * Mining: every mineable resource (`mining_list`), filtered by mining kind and sorted by
   * name or best quality, windowed the same way; right, one mineral (`mining_detail`): raw to
   * refined, quality per place, rock physics and difficulty. Its list
   * loads the first time the tab opens, then stays for the build like the commodity list.
   *
   * Over the Mining list, the signature lookup (MiningSignature.svelte): a scanned number in, the
   * rocks it can be out. Under the list and detail, the Refinery orders card (the player's own orders with a
   * countdown, marked READY by Game.log refinery notices while Live telemetry runs). It needs no
   * game data, so it shows in every state of the screen, as one instance below them all.
   *
   * Lazy: nothing loads until this screen opens; the list call returns summaries only, and a
   * detail loads per pick (a slower one never blocks the list; an answer for a row no longer
   * picked is dropped). The backend builds both from the build's cached game data once per
   * build, so switching screens does not rebuild.
   */
  import { untrack } from 'svelte';
  import Boxes from '@lucide/svelte/icons/boxes';
  import Gem from '@lucide/svelte/icons/gem';
  import Settings from '@lucide/svelte/icons/settings';
  import Search from '@lucide/svelte/icons/search';
  import Info from '@lucide/svelte/icons/info';
  import Download from '@lucide/svelte/icons/download';
  import DatabaseZap from '@lucide/svelte/icons/database-zap';
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import { Skeleton } from '@/components/ui/skeleton';
  import ReadProgress from '@/components/common/ReadProgress.svelte';
  import ErrorState from '@/components/common/ErrorState.svelte';
  import FullEmpty from '@/components/common/FullEmpty.svelte';
  import Empty from '@/components/common/Empty.svelte';
  import FilterChip from '@/components/common/FilterChip.svelte';
  import CommodityDetailView from '@/components/commodities/CommodityDetailView.svelte';
  import MiningDetailView from '@/components/commodities/MiningDetailView.svelte';
  import MiningPlaceView from '@/components/commodities/MiningPlaceView.svelte';
  import MiningSignature from '@/components/commodities/MiningSignature.svelte';
  import MiningTargets from '@/components/commodities/MiningTargets.svelte';
  import Crosshair from '@lucide/svelte/icons/crosshair';
  import { targetFor } from '@/lib/miningTargets';
  import { miningTargets } from '@/lib/stores/miningTargets.svelte';
  import RefineryOrdersCard from '@/components/commodities/RefineryOrdersCard.svelte';
  import Segmented from '@/components/common/Segmented.svelte';
  import { api, toContractError, type ContractError } from '@/lib/contract/client';
  import type { CommodityDirectory, CommodityInfo, MineralSummary, MiningDirectory, MiningInfo } from '@/lib/contract/types';
  import { currentId, filterCommodities, flatRows, groupChips, stepId, visibleRange } from '@/lib/commodities';
  import { filterMinerals, filterPlaces, GRADE_LABEL, gradeTone, KINDS, kindLabel, sortMinerals, type MineralSort, type MiningKind } from '@/lib/mining';
  import { pctText } from '@/lib/sources';
  import type { CommoditiesTab } from '@/lib/nav';
  import { uexAgeDays } from '@/lib/shops';
  import { priceAgeText, STALE_DAYS } from '@/lib/commodityDetail';
  import { fetchUexNow } from '@/lib/uex';
  import { int } from '@/lib/format';
  import { toast } from '@/lib/stores/toast.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import { cn } from '@/lib/utils';
  import { OUTDATED_BODY, gameDataTitle } from '@/lib/dataState';

  let { tab = 'commodities' }: { tab?: CommoditiesTab } = $props();

  /** Fixed row height (px) of the windowed list: headers and rows alike. */
  const ROW = 30;
  const SORTS: { id: MineralSort; label: string; hint: string }[] = [
    { id: 'name', label: 'Name', hint: 'By name' },
    { id: 'quality', label: 'Best quality', hint: 'Highest chance of a roll at 700 or more (best place) first' },
  ];

  let dir = $state<CommodityDirectory | null>(null);
  let error = $state<ContractError | null>(null);
  let tick = $state(0);
  let query = $state('');
  let group = $state('');
  let picked = $state<string | null>(null);
  let info = $state<CommodityInfo | null>(null);
  let infoError = $state<ContractError | null>(null);
  let infoLoading = $state(false);
  let fetching = $state(false);
  let scroller = $state<HTMLDivElement | null>(null);
  let scrollTop = $state(0);
  let viewH = $state(480);

  // The Mining tab: its own list, pick and detail; the search box is shared.
  let mdir = $state<MiningDirectory | null>(null);
  let mError = $state<ContractError | null>(null);
  let mKind = $state<MiningKind>('');
  let mSort = $state<MineralSort>('name');
  /** Mining: one resource's places, or one place's resources ("By place"). */
  let mView = $state<'resource' | 'place'>('resource');
  let mPlace = $state<string | null>(null);
  const VIEWS: { id: 'resource' | 'place'; label: string; hint: string }[] = [
    { id: 'resource', label: 'By resource', hint: 'Pick a resource: where it spawns' },
    { id: 'place', label: 'By place', hint: 'Pick a planet, moon or belt: what spawns there' },
  ];
  let mPicked = $state<string | null>(null);
  let mInfo = $state<MiningInfo | null>(null);
  let mInfoError = $state<ContractError | null>(null);
  let mInfoLoading = $state(false);
  /** The Mining tab was opened once: its list loads from then on (per build, like the commodities). */
  let miningOpened = $state(false);
  let mScroller = $state<HTMLDivElement | null>(null);
  let mScrollTop = $state(0);
  let mViewH = $state(480);

  const uexOn = $derived(!!app.settings?.network.uex);
  // Settings > Look > "Show internal names" (ids, class names, paths, raw codes).
  const internal = $derived(app.internalNames);
  /** `Metal › Unrefined Ores`: the group path as the list headers show it. */
  const pathText = (label: string) => label.replaceAll(' > ', ' › ');
  $effect(() => {
    if (tab === 'mining') miningOpened = true;
  });

  // Keyed on primitives only: the refresh counter, the channel key and Reload.
  $effect(() => {
    void app.rev;
    void tick;
    const key = app.targetKey;
    // Installs not listed yet (the app is starting): keep the placeholder, not "No game
    // channel". The refresh counter runs this again once they are.
    if (!untrack(() => app.overview)) return;
    let stale = false;
    const target = untrack(() => (app.target ? $state.snapshot(app.target) : null));
    api
      .commodityList(key ? target : null)
      .then((d) => {
        if (stale) return;
        dir = d;
        error = null;
      })
      .catch((e) => !stale && (error = toContractError(e)));
    return () => (stale = true);
  });

  // The Mining list, once its tab was opened; keyed on primitives like the commodity list.
  $effect(() => {
    void app.rev;
    void tick;
    const key = app.targetKey;
    if (!miningOpened || !untrack(() => app.overview)) return;
    let stale = false;
    const target = untrack(() => (app.target ? $state.snapshot(app.target) : null));
    api
      .miningList(key ? target : null)
      .then((d) => {
        if (stale) return;
        mdir = d;
        mError = null;
      })
      .catch((e) => !stale && (mError = toContractError(e)));
    return () => (stale = true);
  });

  const ready = $derived(dir?.state === 'ready');
  const chips = $derived(groupChips(dir?.commodities));
  // A group the build does not have (another channel) shows everything.
  const activeGroup = $derived(group && chips.some((c) => c.group === group) ? group : '');
  const shown = $derived(filterCommodities(dir?.commodities, query, activeGroup));
  const rows = $derived(flatRows(shown));
  const win = $derived(visibleRange(scrollTop, viewH, ROW, rows.length));
  const current = $derived(currentId(shown, picked));

  /** The channel's ore targets; "Targets only" narrows the list to them. */
  const mTargets = $derived(miningTargets.of(app.targetKey));
  let mTargetsOnly = $state(false);
  const isTarget = (r: MineralSummary) => targetFor(mTargets, r.name, r.refined) !== null;
  const minerals = $derived(sortMinerals(filterMinerals(mdir?.minerals, query, mKind).filter((r) => !mTargetsOnly || !mTargets.length || isTarget(r)), mSort));
  const mWin = $derived(visibleRange(mScrollTop, mViewH, ROW, minerals.length));
  const places = $derived(filterPlaces(mdir?.places, query, mKind));
  const placeShown = $derived(places.find((p) => p.key === mPlace) ?? places[0] ?? null);
  /** The place list in system groups. */
  const placeGroups = $derived(
    [...new Set(places.map((p) => p.system ?? 'Other'))].map((system) => ({ system, places: places.filter((p) => (p.system ?? 'Other') === system) })),
  );
  function openMineral(id: string) {
    mView = 'resource';
    pickMineral(id);
    queueMicrotask(() => mReveal(id));
  }
  /** A mineral the Commodities tab asked for, until the Mining list is there. */
  let mPending = $state<string | null>(null);
  /** An id the Commodities tab asked for that the Mining list does not have. */
  let mMissing = $state<string | null>(null);
  const mCurrent = $derived(mMissing !== null || mPending !== null ? null : currentId(minerals, mPicked));
  const mReady = $derived(mdir?.state === 'ready');

  // An open link's search (starorg-codex://open/commodities|mining?q=): the shared search box,
  // with the group or kind that could hide the match cleared. On Mining, once its list is
  // there: "By place" when the search names a place and no resource, else "By resource".
  let mViewFromLink = $state(false);
  $effect(() => {
    const t = tab;
    const q = app.takeOpenSearch(t);
    if (!q) return;
    untrack(() => {
      query = q;
      if (t === 'mining') {
        mKind = '';
        mViewFromLink = true;
      } else group = '';
    });
  });
  $effect(() => {
    if (!mViewFromLink || !mReady) return;
    untrack(() => {
      mViewFromLink = false;
      mView = minerals.length === 0 && places.length > 0 ? 'place' : 'resource';
    });
  });
  /** The Mining datasets this build has not read yet, for the top line. */
  const notRead = $derived(
    mdir?.state === 'ready'
      ? [!mdir.spawns_read && 'mining spawns', !mdir.spots_read && 'hand-placed spots', !mdir.physics && 'rock physics'].filter((x): x is string => !!x)
      : [],
  );

  // A new search or group starts the list at the top.
  $effect(() => {
    void query;
    void activeGroup;
    void mKind;
    void mSort;
    untrack(() => {
      if (scroller) scroller.scrollTop = 0;
      scrollTop = 0;
      if (mScroller) mScroller.scrollTop = 0;
      mScrollTop = 0;
    });
  });

  // The mineral detail, as the commodity detail: an answer for a row no longer current is dropped.
  $effect(() => {
    void app.rev;
    void tick;
    const id = mCurrent;
    const key = app.targetKey;
    if (id === null || !mReady || tab !== 'mining') {
      if (id === null || !mReady) mInfo = null;
      mInfoLoading = false;
      return;
    }
    let stale = false;
    const target = untrack(() => (app.target ? $state.snapshot(app.target) : null));
    mInfoLoading = true;
    api
      .miningDetail(key ? target : null, id)
      .then((r) => {
        if (stale) return;
        mInfo = r;
        mInfoError = null;
      })
      .catch((e) => !stale && (mInfoError = toContractError(e)))
      .finally(() => !stale && (mInfoLoading = false));
    return () => (stale = true);
  });
  const mineral = $derived(mInfo?.mineral && mInfo.mineral.id === mCurrent ? mInfo.mineral : null);

  // The detail of the current row; an answer for a row no longer current is dropped.
  $effect(() => {
    void app.rev;
    void tick;
    const id = current;
    const key = app.targetKey;
    if (id === null || !ready || tab !== 'commodities') {
      if (id === null || !ready) info = null;
      infoLoading = false;
      return;
    }
    let stale = false;
    const target = untrack(() => (app.target ? $state.snapshot(app.target) : null));
    infoLoading = true;
    api
      .commodityDetail(key ? target : null, id)
      .then((r) => {
        if (stale) return;
        info = r;
        infoError = null;
      })
      .catch((e) => !stale && (infoError = toContractError(e)))
      .finally(() => !stale && (infoLoading = false));
    return () => (stale = true);
  });

  const detail = $derived(info?.commodity && info.commodity.id === current ? info.commodity : null);
  const age = $derived(priceAgeText(dir?.market.fetched));
  const ageDays = $derived(uexAgeDays(dir?.market.fetched));

  /** Keep row `id` in view. */
  function reveal(id: string) {
    const i = rows.findIndex((r) => r.kind === 'item' && r.item.id === id);
    if (i < 0 || !scroller) return;
    const top = i * ROW;
    if (top < scroller.scrollTop) scroller.scrollTop = top;
    else if (top + ROW > scroller.scrollTop + scroller.clientHeight) scroller.scrollTop = top + ROW - scroller.clientHeight;
    scrollTop = scroller.scrollTop;
  }

  /** A form named in the detail: clear a search or group that hides it, then show it. */
  function pickRef(id: string) {
    if (!shown.some((r) => r.id === id)) {
      query = '';
      group = '';
    }
    picked = id;
    queueMicrotask(() => reveal(id));
  }

  /** Switch tabs; the sidebar follows (its Commodities and Mining entries are this screen). */
  function setTab(t: CommoditiesTab) {
    app.retab(t);
  }

  /** From the Mining tab: the resource on the Commodities tab. */
  function showCommodity(id: string) {
    setTab('commodities');
    pickRef(id);
  }

  /** Keep mineral `id` in view. */
  function mReveal(id: string) {
    const i = minerals.findIndex((r) => r.id === id);
    if (i < 0 || !mScroller) return;
    const top = i * ROW;
    if (top < mScroller.scrollTop) mScroller.scrollTop = top;
    else if (top + ROW > mScroller.scrollTop + mScroller.clientHeight) mScroller.scrollTop = top + ROW - mScroller.clientHeight;
    mScrollTop = mScroller.scrollTop;
  }

  /**
   * From the Commodities tab: the same resource on the Mining tab. Waits for the Mining list
   * (it loads when the tab first opens); a search or kind that hides it is cleared, and an id
   * the list does not have says so instead of showing another mineral.
   */
  function showMining(id: string) {
    mPending = id;
    mMissing = null;
    setTab('mining');
  }
  $effect(() => {
    const id = mPending;
    if (id === null || !mdir || mdir.state !== 'ready') return;
    untrack(() => {
      mPending = null;
      const low = id.toLowerCase();
      const hit = mdir!.minerals.find((r) => r.id.toLowerCase() === low);
      if (!hit) {
        mMissing = id;
        return;
      }
      if (!minerals.some((r) => r.id === hit.id)) {
        query = '';
        mKind = '';
      }
      mPicked = hit.id;
      queueMicrotask(() => mReveal(hit.id));
    });
  });

  function pickMineral(id: string) {
    mMissing = null;
    mPicked = id;
  }

  function onMiningKey(e: KeyboardEvent) {
    const by = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0;
    if (!by) return;
    e.preventDefault();
    const next = stepId(minerals, mCurrent, by);
    if (next) {
      pickMineral(next);
      mReveal(next);
    }
  }

  function onListKey(e: KeyboardEvent) {
    const by = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0;
    if (!by) return;
    e.preventDefault();
    const next = stepId(shown, current, by);
    if (next) {
      picked = next;
      reveal(next);
    }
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

  // "Read game data" (a JobKind::Extract job): the commodities, mining and loot datasets come
  // with the Where to get data, under the memory limit; then the list reloads.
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

  /** Inset focus ring of the lists and their rows (the list panel clips an outer ring). */
  const LIST_FOCUS = 'outline-none focus-visible:ring-2 focus-visible:ring-ring/60 focus-visible:ring-inset';
  /** A small tag beside a list row's name. */
  const TAG = 'shrink-0 rounded-full border px-1.5 text-[10.5px] leading-4 font-medium';
  const stale = $derived(ageDays !== null && ageDays > STALE_DAYS);
  /** The info line's price-source button: downloads off -> Online settings, else download or update. */
  const priceAction = $derived<'network' | 'fetch' | null>(!uexOn ? (stale || !dir?.market.loaded ? 'network' : null) : 'fetch');
</script>

{#if error}
  <ErrorState title="Could not read the commodities" {error} onretry={() => tick++} />
{:else if !dir}
  <div class="grid gap-3 lg:grid-cols-[minmax(15rem,21rem)_minmax(0,1fr)]" aria-busy="true">
    <div class="grid gap-1.5">
      {#each Array(10) as _, i (i)}<Skeleton class="h-6 w-full" />{/each}
    </div>
    <Skeleton class="h-80 w-full" />
  </div>
{:else if dir.state === 'no-channel'}
  <FullEmpty icon={tab === 'mining' ? Gem : Boxes} title="No game channel yet">Set one up on Home first.</FullEmpty>
{:else if dir.state === 'not-read' || dir.state === 'outdated'}
  <FullEmpty
    icon={tab === 'mining' ? Gem : Boxes}
    title={gameDataTitle(app.target?.channel ?? 'this channel', dir.state === 'outdated')}
  >
    {#if dir.state === 'outdated'}{OUTDATED_BODY}{' '}{/if}Reading takes a minute or two and changes nothing in the game.{#if !app.channel?.set_up}{' '}Set up {app.target?.channel ?? 'the channel'} on Home first.{/if}
    {#snippet actions()}
      <Button disabled={reading || !app.channel?.set_up} onclick={readGameData}>
        <DatabaseZap class={cn(reading && 'animate-pulse motion-reduce:animate-none')} aria-hidden="true" />
        {reading ? 'Reading game data…' : 'Read game data'}
      </Button>
      {#if reading}<ReadProgress class="basis-full" />{/if}
    {/snippet}
  </FullEmpty>
{:else}
  <div class="grid gap-3">
    {#if tab === 'commodities'}
      <div class="text-muted-foreground flex flex-wrap items-center gap-x-3 gap-y-1.5 text-[12px]" role="note">
        <span class="inline-flex items-center gap-2 whitespace-nowrap">
          <Info class="size-3.5 shrink-0" aria-hidden="true" />
          <span>{int(dir.commodities.length)} commodities{#if dir.build}{' · '}{dir.build}{/if}</span>
        </span>
        {#if dir.market.loaded}
          <span class={cn('whitespace-nowrap', stale && 'text-warning')} title={dir.market.fetched ?? undefined}>{age ? `UEX prices from ${age}` : 'UEX prices'}</span>
        {:else}
          <span class="whitespace-nowrap">{uexOn ? 'Kiosk prices not downloaded yet' : 'Kiosk prices are off'}</span>
        {/if}
        {#if priceAction === 'network'}
          <Button variant="outline" size="sm" class="h-7" onclick={networkSettings}><Settings aria-hidden="true" /> Online settings</Button>
        {:else if priceAction === 'fetch'}
          <Button variant="outline" size="sm" class="h-7" onclick={fetchNow} disabled={fetching}>
            {#if fetching}<LoaderCircle class="animate-spin motion-reduce:animate-none" aria-hidden="true" />{:else}<Download aria-hidden="true" />{/if}
            {fetching ? 'Updating…' : dir.market.loaded ? 'Update prices' : 'Download prices'}
          </Button>
        {/if}
        {#if dir.market.loaded}<span class="whitespace-nowrap">Prices are player-reported</span>{/if}
      </div>
    {:else}
      <p class="text-muted-foreground flex flex-wrap items-center gap-x-2 gap-y-1 text-[12px]" role="note">
        {#if mdir?.state === 'ready'}
          <span class="inline-flex items-center gap-2">
            <Info class="size-3.5 shrink-0" aria-hidden="true" />
            <span>{int(mdir.minerals.length)} mineable resources{mdir.build ? ` · ${mdir.build}` : ''}</span>
          </span>
          <span><span aria-hidden="true">·{' '}</span>Quality shares and difficulty are estimates</span>
          {#if notRead.length}
            <span class="text-warning"
              ><span class="text-muted-foreground" aria-hidden="true">·{' '}</span>{mdir?.partial_outdated ? 'Needs reading again for this version' : 'Not read yet'}: {notRead.join(', ')}</span
            >
            <Button variant="ghost" size="sm" class="ml-auto h-6" disabled={reading || !app.channel?.set_up} onclick={readGameData}>
              <DatabaseZap class={cn(reading && 'animate-pulse motion-reduce:animate-none')} aria-hidden="true" />
              {reading ? 'Reading game data…' : 'Read game data'}
            </Button>
          {/if}
        {:else}
          <span class="inline-flex items-center gap-2"><Info class="size-3.5 shrink-0" aria-hidden="true" /> Mining data</span>
        {/if}
      </p>
      <div class="@container"><MiningSignature /></div>
      {#if mdir}<MiningTargets scope={app.targetKey} minerals={mdir.minerals} onmineral={openMineral} />{/if}
    {/if}

    <!-- List beside the detail from 40rem of content width (a container query, not the window's);
         narrower they stack and the list is capped so the detail stays near. -->
    <div class="@container">
    <div class="grid items-start gap-3 @min-[40rem]:grid-cols-[minmax(13rem,15rem)_minmax(0,1fr)] @min-[64rem]:grid-cols-[minmax(15rem,21rem)_minmax(0,1fr)]">
      <section class="bg-card flex min-h-0 min-w-0 flex-col rounded-lg border @min-[40rem]:sticky @min-[40rem]:top-0" aria-labelledby="commodities-list-title">
        <h2 id="commodities-list-title" class="sr-only">{tab === 'mining' ? 'Mineable resources' : 'Commodities'}</h2>
        <div class="grid gap-2 border-b p-2.5">
          <div class="relative">
            <Search class="text-muted-foreground pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2" aria-hidden="true" />
            <Input
              type="search"
              aria-label={tab === 'mining' ? 'Search minerals' : 'Search commodities'}
              placeholder={tab === 'mining' ? 'Search minerals or refined forms' : 'Search name or group'}
              class="h-8 pl-8"
              value={query}
              oninput={(e) => (query = (e.currentTarget as HTMLInputElement).value)}
              onkeydown={(e) => e.key === 'Escape' && query && (e.preventDefault(), (query = ''))}
            />
          </div>
          {#if tab === 'commodities'}
            <div class="flex flex-wrap items-center gap-1.5" role="group" aria-label="Group">
              <FilterChip pressed={activeGroup === ''} label="All" onclick={() => (group = '')} />
              {#each chips as c (c.group)}
                {@const on = activeGroup === c.group}
                <FilterChip pressed={on} label={c.group} count={c.count} onclick={() => (group = on ? '' : c.group)} />
              {/each}
              <span class="text-muted-foreground ml-auto text-[11.5px]" aria-live="polite">{shown.length} of {dir.commodities.length}</span>
            </div>
          {:else}
            <div class="flex flex-wrap items-center gap-1.5" role="group" aria-label="Mining kind">
              {#each KINDS as k (k.id)}
                <FilterChip pressed={mKind === k.id} label={k.label} onclick={() => (mKind = k.id)} />
              {/each}
              {#if mTargets.length}<FilterChip pressed={mTargetsOnly} label="Targets only" count={mTargets.length} onclick={() => (mTargetsOnly = !mTargetsOnly)} />{/if}
              <span class="text-muted-foreground ml-auto text-[11.5px]" aria-live="polite">{minerals.length} of {mdir?.minerals.length ?? 0}</span>
            </div>
            <Segmented size="sm" ariaLabel="Mining view" class="justify-self-start" options={VIEWS} bind:value={mView} />
            {#if mView === 'resource'}<Segmented size="sm" ariaLabel="Sort minerals" class="justify-self-start" options={SORTS} bind:value={mSort} />{/if}
          {/if}
        </div>
        {#if tab === 'commodities'}
          {#if !shown.length}
            <Empty class="px-3 text-[12px]">
              No commodity matches.
              <Button variant="link" size="sm" class="h-auto p-0 text-[12px]" onclick={() => ((query = ''), (group = ''))}>{query && activeGroup ? 'Clear filters' : query ? 'Clear search' : 'Show all groups'}</Button>
            </Empty>
          {:else}
            <!-- Windowed: only the rows in view (plus a few) are in the DOM. -->
            <div
              bind:this={scroller}
              bind:clientHeight={viewH}
              class={cn('relative max-h-[40vh] @min-[40rem]:max-h-[calc(100vh-17rem)] min-h-48 overflow-y-auto', LIST_FOCUS)}
              role="listbox"
              tabindex="0"
              aria-label="Commodities by group"
              aria-activedescendant={current ? `commodity-${current}` : undefined}
              onscroll={() => (scrollTop = scroller?.scrollTop ?? 0)}
              onkeydown={onListKey}
            >
              <div class="relative" style:height="{rows.length * ROW}px">
                {#each rows.slice(win.first, win.last + 1) as r, k (r.key)}
                  {@const top = (win.first + k) * ROW}
                  {#if r.kind === 'header'}
                    <div class="eyebrow text-muted-foreground absolute inset-x-0 flex items-end px-3 pb-1" style:top="{top}px" style:height="{ROW}px" role="presentation">
                      <span class="truncate">{pathText(r.label)}</span><span class="mono ml-1.5 font-normal">{r.count}</span>
                    </div>
                  {:else}
                    {@const on = r.item.id === current}
                    <div
                      id="commodity-{r.item.id}"
                      role="option"
                      aria-selected={on}
                      tabindex="-1"
                      class={cn('absolute inset-x-0 flex cursor-pointer items-center gap-2 px-3 text-left', on ? 'bg-primary/15 text-foreground' : 'hover:bg-muted')}
                      style:top="{top}px"
                      style:height="{ROW}px"
                      onclick={() => (picked = r.item.id)}
                      onkeydown={(e) => (e.key === 'Enter' || e.key === ' ') && (e.preventDefault(), (picked = r.item.id))}
                    >
                      <span class={cn('min-w-0 flex-1 truncate text-[13px]', on && 'font-medium')} title={r.item.name}>{r.item.name}</span>
                      {#if r.item.volatile}<span class={cn(TAG, 'border-warning/40 bg-warning/10 text-warning')} title="Volatile cargo: it can lose value or explode">Volatile</span>{/if}
                      {#if r.item.raw}<span class={cn(TAG, 'text-muted-foreground')} title="Raw: refine it to get the refined form">Raw</span>{/if}
                    </div>
                  {/if}
                {/each}
              </div>
            </div>
          {/if}
        {:else if mError}
          <div class="p-3"><ErrorState title="Could not read the mining data" error={mError} onretry={() => tick++} /></div>
        {:else if !mdir}
          <div class="grid gap-1.5 p-3" aria-busy="true">
            {#each Array(8) as _, i (i)}<Skeleton class="h-6 w-full" />{/each}
          </div>
        {:else if mView === 'place'}
          {#if !places.length}
            {#if mdir.spawns_read && (query || mKind)}
              <Empty class="px-3 text-[12px]">
                No place matches.
                <Button variant="link" size="sm" class="h-auto p-0 text-[12px]" onclick={() => ((query = ''), (mKind = ''))}>{query ? 'Clear search' : 'Show all kinds'}</Button>
              </Empty>
            {:else}
              <Empty class="px-3 text-[12px]">{mdir.spawns_read ? 'No place in the mining data.' : 'Not known yet: read the game data to see the places.'}</Empty>
            {/if}
          {:else}
            <div class="max-h-[40vh] @min-[40rem]:max-h-[calc(100vh-19rem)] min-h-48 overflow-y-auto py-1" role="listbox" aria-label="Places">
              {#each placeGroups as g (g.system)}
                <div class="eyebrow text-muted-foreground px-3 pt-2 pb-1" role="presentation">{g.system} <span class="mono font-normal">{g.places.length}</span></div>
                {#each g.places as pl (pl.key)}
                  {@const on = placeShown?.key === pl.key}
                  <button
                    type="button"
                    role="option"
                    aria-selected={on}
                    class={cn('flex w-full items-center gap-2 px-3 py-1 text-left', LIST_FOCUS, on ? 'bg-primary/15 text-foreground' : 'hover:bg-muted')}
                    onclick={() => (mPlace = pl.key)}
                  >
                    <span class={cn('min-w-0 flex-1 truncate text-[13px]', on && 'font-medium')}>{pl.place}</span>
                    <span class="text-muted-foreground shrink-0 text-[10.5px]">{pl.ores.length}</span>
                  </button>
                {/each}
              {/each}
            </div>
          {/if}
        {:else if !minerals.length}
          {#if mdir.minerals.length}
            <Empty class="px-3 text-[12px]">
              No mineral matches.
              <Button variant="link" size="sm" class="h-auto p-0 text-[12px]" onclick={() => ((query = ''), (mKind = ''))}>{query && mKind ? 'Clear filters' : query ? 'Clear search' : 'Show all kinds'}</Button>
            </Empty>
          {:else}
            <Empty class="px-3 text-[12px]">No mineable resource in this build.</Empty>
          {/if}
        {:else}
          <!-- Windowed: only the rows in view (plus a few) are in the DOM. -->
          <div
            bind:this={mScroller}
            bind:clientHeight={mViewH}
            class={cn('relative max-h-[40vh] @min-[40rem]:max-h-[calc(100vh-19rem)] min-h-48 overflow-y-auto', LIST_FOCUS)}
            role="listbox"
            tabindex="0"
            aria-label="Mineable resources"
            aria-activedescendant={mCurrent ? `mineral-${mCurrent}` : undefined}
            onscroll={() => (mScrollTop = mScroller?.scrollTop ?? 0)}
            onkeydown={onMiningKey}
          >
            <div class="relative" style:height="{minerals.length * ROW}px">
              {#each minerals.slice(mWin.first, mWin.last + 1) as r, k (r.id)}
                {@const top = (mWin.first + k) * ROW}
                {@const on = r.id === mCurrent}
                <div
                  id="mineral-{r.id}"
                  role="option"
                  aria-selected={on}
                  tabindex="-1"
                  class={cn('absolute inset-x-0 flex cursor-pointer items-center gap-2 px-3 text-left', on ? 'bg-primary/15 text-foreground' : 'hover:bg-muted')}
                  style:top="{top}px"
                  style:height="{ROW}px"
                  onclick={() => pickMineral(r.id)}
                  onkeydown={(e) => (e.key === 'Enter' || e.key === ' ') && (e.preventDefault(), pickMineral(r.id))}
                >
                  <span class={cn('min-w-0 flex-1 truncate text-[13px]', on && 'font-medium')} title={r.name}>{r.name}</span>
                  {#if isTarget(r)}<Crosshair class="text-primary size-3 shrink-0" aria-label="Target" />{/if}
                  {#if r.difficulty}<span class={cn('shrink-0 text-[10.5px]', gradeTone(r.difficulty))} title="Difficulty at the hardest place (estimate)">{GRADE_LABEL[r.difficulty]}</span>{/if}
                  <span class="text-muted-foreground shrink-0 text-[10.5px]" title="Mining kinds">{r.kinds.map(kindLabel).join(' ') || '–'}</span>
                  {#if mSort === 'quality'}<span class={cn('shrink-0 text-[10.5px] tabular-nums', r.best_high_uncertain && 'text-muted-foreground')} title={r.best_high_uncertain ? 'Best place: estimated share of rolls at 700 or more; only from places with a quality scale below 1 or an unknown curve, so it may be lower' : 'Best place: estimated share of rolls at 700 or more'}>{pctText(r.best_high)}{r.best_high_uncertain ? '*' : ''}</span>{/if}
                </div>
              {/each}
            </div>
          </div>
        {/if}
      </section>

      <section class={cn('bg-card grid min-w-0 gap-3 rounded-lg border', tab === 'commodities' ? 'px-5 pt-4 pb-5' : 'p-3')} aria-busy={tab === 'mining' ? mInfoLoading : infoLoading} aria-label={tab === 'mining' ? 'Mineral details' : 'Commodity details'}>
        {#if tab === 'commodities'}
          {#if infoError}
            <ErrorState title="Could not read this commodity" error={infoError} onretry={() => tick++} />
          {:else if detail}
            <div class={cn('transition-opacity', infoLoading && 'opacity-60')}>
              <CommodityDetailView c={detail} {uexOn} {fetching} onpick={pickRef} onfetch={fetchNow} onnetwork={networkSettings} onmining={showMining} />
            </div>
          {:else if infoLoading || (current && !info)}
            <div class="grid gap-3" aria-label="Loading">
              <Skeleton class="h-6 w-1/2" />
              <Skeleton class="h-4 w-1/3" />
              {#each Array(5) as _, i (i)}<Skeleton class="h-14 w-full" />{/each}
            </div>
          {:else if current}
            <p class="text-muted-foreground py-6 text-center text-[12px]">Not known: this build has no such commodity.</p>
          {:else}
            <p class="text-muted-foreground py-6 text-center">Pick a commodity.</p>
          {/if}
        {:else if mView === 'place'}
          {#if placeShown}
            <MiningPlaceView p={placeShown} onmineral={openMineral} />
          {:else if !mdir}
            <Skeleton class="h-60 w-full" />
          {:else}
            <p class="text-muted-foreground py-6 text-center">Pick a place.</p>
          {/if}
        {:else if mMissing !== null}
          <p class="text-muted-foreground py-6 text-center text-[12px]">This resource is not mined in this build{#if internal}{' '}(<span class="mono">{mMissing}</span>){/if}. Pick one from the list.</p>
        {:else if mInfoError}
          <ErrorState title="Could not read this mineral" error={mInfoError} onretry={() => tick++} />
        {:else if mineral && mdir}
          <div class={cn('transition-opacity', mInfoLoading && 'opacity-60')}>
            <MiningDetailView m={mineral} physics={mdir.physics} spawnsRead={mdir.spawns_read} spotsRead={mdir.spots_read} oncommodity={showCommodity} />
          </div>
        {:else if mInfoLoading || (mCurrent && !mInfo) || !mdir}
          <div class="grid gap-3" aria-label="Loading">
            <Skeleton class="h-6 w-1/2" />
            <Skeleton class="h-4 w-1/3" />
            {#each Array(5) as _, i (i)}<Skeleton class="h-14 w-full" />{/each}
          </div>
        {:else if mCurrent}
          <p class="text-muted-foreground py-6 text-center text-[12px]">Not known: this build has no such mineral.</p>
        {:else}
          <p class="text-muted-foreground py-6 text-center">Pick a mineral.</p>
        {/if}
      </section>
    </div>
    </div>
  </div>
{/if}
<!-- Refinery orders need no game data: one instance below every state (loading, error, not read,
     ready), so reading the game data or a failed list call never hides it or resets its form. -->
{#if tab === 'mining'}<div class="mt-3"><RefineryOrdersCard /></div>{/if}
