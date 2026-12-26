<script lang="ts">
  /**
   * Blueprint finder (addendum §7.19): one page, three views over one list. The top bar (All ·
   * Owned · Not owned, the search, whose ownership counts, the "…" ownership tools, the view
   * picker) and the filter row (category and "where from" chips, sort, More filters) are the same
   * in every view, and so are the mode, search, filters, sort and the one selected blueprint:
   * Table (a sortable table whose selected row expands), Collection (progress by category, tiles,
   * a slide-over) and Plan (a list of blueprints or of missions, and "How to get it"). Maybe owned
   * counts as not owned. The filters are remembered per channel (localStorage, validated on
   * read), the view per viewer. When a control that has the focus goes (a detail closes, another
   * view opens) the focus moves to the selected row, never to the page.
   */
  import { characterLabel } from '@/lib/characters';
  import Info from '@lucide/svelte/icons/info';
  import FileInput from '@lucide/svelte/icons/file-input';
  import { tick, untrack } from 'svelte';
  import { Button } from '@/components/ui/button';
  import { Skeleton } from '@/components/ui/skeleton';
  import ErrorState from '@/components/common/ErrorState.svelte';
  import AwardBadge from './AwardBadge.svelte';
  import BlueprintCollection from './BlueprintCollection.svelte';
  import BlueprintPlan from './BlueprintPlan.svelte';
  import BlueprintTable from './BlueprintTable.svelte';
  import FinderFilters from './FinderFilters.svelte';
  import FinderTopBar from './FinderTopBar.svelte';
  import OwnMark from './OwnMark.svelte';
  import { api, toContractError, type ContractError } from '@/lib/contract/client';
  import type { BlueprintFinder, BlueprintKind, ChannelRef } from '@/lib/contract/types';
  import { DEFAULT_PREFS, PREFS_KEY, missionGroupId, earnFor, parsePrefs, query, revealPrefs, rowsInView, toggle, UNATTRIBUTED, type FacetId, type FinderPrefs, type OwnedFilter, type ViewCtx } from '@/lib/bpfinder';
  import { ADDED_RETRY, askAgainForAdded } from '@/lib/addedin';
  import { clearFacets, filterCount, missionIndex } from '@/lib/bpdetail';
  import { missionKeys, missionList } from '@/lib/bpmissions';
  import { keepSelection, loadView, ownState, progress, saveView, type BpView, type FinderCtx } from '@/lib/bpviews';
  import { GROUPS_KEY } from '@/lib/collapse';
  import { app } from '@/lib/stores/app.svelte';
  import { toast } from '@/lib/stores/toast.svelte';

  let {
    target,
    channels,
    rev,
    picked = $bindable(null),
    tagsUse = null,
    onimport,
    onsources,
    oncharacters,
    onowned,
  }: {
    target: ChannelRef;
    /** Channel names of the install, in its order. */
    channels: string[];
    /** Changes after an import, pull or rescan (not on every app refresh): the finder reloads. */
    rev: string;
    /** The first picked character (the import dialog starts there). */
    picked?: string | null;
    /** Whose blueprints the [Owned] tags use, in words (the "…" menu says it). */
    tagsUse?: string | null;
    /** Opens the Smart Citizen import (the "…" menu and the empty Owned list offer it). */
    onimport?: () => void;
    /** Shows the ownership sources (re-scan, re-import, StarOrg Tools, markers). */
    onsources?: () => void;
    /** Shows the character for the [Owned] tags. */
    oncharacters?: () => void;
    /** A blueprint was marked by hand (or unmarked): what shows ownership loads again. */
    onowned?: () => void;
  } = $props();

  // Prefs (per channel) ---------------------------------------------------------------------------
  const tkey = $derived(PREFS_KEY(target.install, target.channel));
  let prefs = $state<FinderPrefs>(parsePrefs(null));
  let prefsFor = $state('');
  $effect(() => {
    const k = tkey;
    if (k === prefsFor) return;
    untrack(() => {
      try {
        prefs = parsePrefs(localStorage.getItem(k));
      } catch {
        prefs = parsePrefs(null);
      }
      prefsFor = k;
    });
  });
  $effect(() => {
    const v = JSON.stringify(prefs);
    if (!prefsFor) return;
    try {
      localStorage.setItem(prefsFor, v);
    } catch {
      /* storage blocked: prefs last for this session only */
    }
  });
  const set = (patch: Partial<FinderPrefs>) => (prefs = { ...prefs, ...patch });
  // An open link's search (starorg-codex://open/blueprints?q=), once this channel's prefs are
  // read (they hold the search): the search box with that text; the filters stay as they are.
  $effect(() => {
    if (!prefsFor) return;
    const q = app.takeOpenSearch('blueprints');
    if (q) untrack(() => set({ search: q }));
  });
  const flip = (f: FacetId, id: string) => (prefs = toggle(prefs, f, id));

  // The view (per viewer) ---------------------------------------------------------------------------
  const store = typeof localStorage === 'undefined' ? null : localStorage;
  let savedView = $state<BpView>(loadView(store));
  let view = $state<BpView>(untrack(() => savedView));
  /** The view picker: show it and make it the default (the focus stays on the picker). */
  function pickView(v: BpView) {
    view = v;
    savedView = v;
    saveView(store, v);
  }
  const remember = () => pickView(view);
  /** A link to another view ("Open in Plan", "Show in Table"): its button goes, so the focus moves to the selected item there. */
  async function goView(v: BpView) {
    view = v;
    await tick();
    await new Promise((r) => requestAnimationFrame(() => r(null)));
    viewRef()?.focusFirst();
  }

  // Data ------------------------------------------------------------------------------------------
  // Raw: the payload is replaced whole on every load, never changed in place (no deep proxy).
  let loaded = $state.raw<BlueprintFinder | null>(null);
  let failed = $state<ContractError | null>(null);
  let retry = $state(0);
  const scopeAll = $derived(prefs.scope === 'all' && channels.length > 1);
  /** Which install, channel and scope a payload is for (a reload after an import keeps it). */
  const dataKey = $derived(prefsFor === tkey ? `${tkey}/${scopeAll ? '*' : target.channel}` : '');
  // "Added in": a re-ask while the first-seen index downloads in the background (spec first-seen-version).
  let addedRev = $state(0);
  const fetchKey = $derived(dataKey ? `${dataKey}/${rev}/${retry}/${addedRev}` : '');
  let loadedFor = $state('');
  // Another channel's payload is never shown while this one loads (the skeleton shows).
  const data = $derived(loadedFor === dataKey ? loaded : null);
  $effect(() => {
    if (!fetchKey) return;
    // Keyed on `fetchKey` only: `target` is a new object after every app refresh.
    const req = untrack(() => ({ install: target.install, channels: scopeAll ? [] : [target.channel] }));
    const key = untrack(() => dataKey);
    let stale = false;
    failed = null;
    api
      .blueprintFinder(req)
      .then((d) => {
        if (stale) return;
        loaded = d;
        loadedFor = key;
      })
      .catch((e) => !stale && (failed = toContractError(e)));
    return () => (stale = true);
  });

  // The answer says the index is still downloading: ask again shortly (the shown data stays until the
  // new answer replaces it), a few times per channel and scope at most.
  let addedTries = { at: '', n: 0 };
  $effect(() => {
    const d = data;
    const key = untrack(() => dataKey);
    if (addedTries.at !== key) addedTries = { at: key, n: 0 };
    if (!askAgainForAdded(d, addedTries.n)) return;
    const t = setTimeout(() => {
      addedTries.n++;
      addedRev++;
    }, ADDED_RETRY.ms);
    return () => clearTimeout(t);
  });

  const inView = $derived(scopeAll ? channels : [target.channel]);
  // Two characters with one name (a reset the logs cannot tie together) show newest / last seen.
  const charName = (id: string) => {
    const c = data?.characters.find((x) => x.id === id);
    return c ? characterLabel(c, data?.characters ?? []) : '—';
  };
  // Collection groups by category; the others are flat. Maybe owned counts as Not owned.
  /** Marked or unmarked while open: it stays in the list until it is closed (see `setOwned`). */
  let keep = $state<string | null>(null);
  const qctx = $derived<ViewCtx>({ channels: inView, characterName: charName, keep });
  const v = $derived(data ? query(data, prefs, { ...qctx, byKind: view === 'collection' }) : null);
  const rows = $derived(v?.rows ?? []);
  const notRead = $derived((data?.channels ?? []).filter((c) => c.catalog === null && inView.includes(c.channel)).map((c) => c.channel));
  const nFilters = $derived(filterCount(prefs, scopeAll));
  // Only a character of this channel can take an import (not a PTU-only one, not "unattributed").
  $effect(() => {
    picked = prefs.character.find((c) => data?.characters.some((x) => x.id === c && x.id !== UNATTRIBUTED && x.channels.includes(target.channel))) ?? null;
  });
  const skipped = $derived((data?.channels ?? []).filter((c) => inView.includes(c.channel)).reduce((n, c) => n + c.skipped, 0));
  const byKey = $derived(new Map((Array.isArray(data?.rows) ? data.rows : []).map((r) => [r.key, r])));
  const missionsBy = $derived(data ? missionIndex(data) : new Map<number, string[]>());
  const picks = $derived(prefs.channel.filter((c) => inView.includes(c)));
  // Missions and owners of the channels in view (or picked).
  const earnChans = $derived(new Set(picks.length ? picks : inView));
  const readChannels = $derived((data?.channels ?? []).filter((c) => c.catalog !== null && inView.includes(c.channel)).map((c) => c.channel));
  const missionsUnread = $derived(v ? v.rows.filter((r) => r.record !== null && earnFor(r, earnChans) === null).length : 0);
  const whose = $derived(prefs.character.length ? prefs.character.map(charName).join(', ') : 'any of your characters');
  const inViewRows = $derived(data ? rowsInView(data, new Set(inView)) : []);

  const ctx = $derived<FinderCtx | null>(
    data
      ? {
          data,
          search: prefs.search,
          mode: prefs.owned,
          ownerChans: earnChans,
          chars: prefs.character,
          earnChans,
          scopeAll,
          readChannels,
          channel: target.channel,
          devOn: !!app.settings?.advanced.developer_mode,
          missing: prefs.missing,
          charName,
          rowOf: (k: string) => byKey.get(k),
          missionsBy,
          keep,
          setOwned,
        }
      : null,
  );
  const prog = $derived(ctx ? progress(inViewRows, ctx) : null);

  // The Plan's Missions list: every filter but the mode and the search picks the blueprints; the
  // list applies those two per mission.
  const byMission = $derived(view === 'plan' && prefs.plan === 'missions');
  const missions = $derived(
    data && ctx && byMission ? missionList(data, query(data, { ...prefs, owned: 'all', search: '' }, qctx).rows, ctx, earnChans, prefs.search, prefs.owned, prefs.mission_added) : [],
  );
  const characters = $derived((data?.characters ?? []).filter((c) => c.channels.some((x) => inView.includes(x))).map((c) => ({ id: c.id, label: characterLabel(c, data?.characters ?? []) })));

  // The one selection ------------------------------------------------------------------------------
  let selected = $state<string | null>(null);
  /** The Missions list's pick (a mission id); a blueprint picked in it is `selected` on top. */
  let selMission = $state<string | null>(null);
  /** What can be selected: the listed blueprints, and with the Missions list every blueprint of the listed missions. */
  const pool = $derived(byMission ? new Set([...missionKeys(missions), ...rows.map((r) => r.key)]) : new Set(rows.map((r) => r.key)));
  // A selection the list no longer holds (a filter, the search, the mode) is cleared, not kept hidden.
  $effect(() => {
    if (!v) return;
    const s = untrack(() => selected);
    if (keepSelection(pool, s) !== s) selected = null;
    const m = untrack(() => selMission);
    if (m !== null && byMission && !missions.some((x) => x.id === m)) selMission = null;
  });
  // Closed, or another one opened: the filters decide about it again.
  $effect(() => {
    if (keep !== null && selected !== keep) keep = null;
  });
  // A blueprint or mission picked in Ctrl+K, once the rows are read: selected in the list, only
  // what hides it cleared. A mission opens in the Plan's Missions list.
  $effect(() => {
    if (!data || !ctx || !prefsFor) return;
    const p = app.takePick('blueprints');
    if (!p) return;
    untrack(() => {
      if (p.to === 'blueprint') jump(p.key);
      else if (p.to === 'blueprint-mission') {
        const id = missionGroupId(p);
        const listed = () => missions.some((m) => m.id === id);
        view = 'plan';
        set({ plan: 'missions' });
        if (!listed()) {
          const { scope, sort, desc } = prefs;
          prefs = { ...DEFAULT_PREFS, scope, sort, desc, owned: 'all', plan: 'missions' };
        }
        // Named otherwise here (another channel's build): the search finds it by title.
        if (listed()) selMission = id;
        else set({ search: p.title });
        selected = null;
      }
    });
  });
  const selectedName = $derived(selected ? (byKey.get(selected)?.name ?? null) : null);
  /** Another blueprint (Also awards, Could be, the rest of a type): show it; only what hides it is cleared. */
  function jump(key: string) {
    if (data && !pool.has(key)) {
      const q = revealPrefs(data, prefs, qctx, key);
      if (q !== prefs) prefs = q;
    }
    selected = key;
  }

  // "I own this" ------------------------------------------------------------------------------------
  /** One at a time, in the order asked: an Undo or a second mark while one is saved waits, it is not lost. */
  let saving: Promise<void> = Promise.resolve();
  /** What the user did since (see the window listeners): a reload does not take the focus from someone who moved on. */
  let pointed = 0;
  let typed = 0;
  /** After the reload: the control that replaces the pressed one, when it was pressed there (`had`) or the focus went with it. */
  let focusNext: { key: string; sel: string; had: boolean; pointed: number; typed: number } | null = null;
  /** `undo`: from the toast, so the focus goes back to where the button was. */
  function setOwned(key: string, character: string, owned: boolean, channel: string, undo = false, install = target.install): void {
    const row = byKey.get(key);
    // Marked from "Who owns it" (another character has it already) or from the head.
    const below = !!row && !!ctx && ownState(row, ctx) === 'owned';
    const next = {
      key,
      sel: owned ? (below || undo ? `[data-own-remove="${CSS.escape(character)}"]` : '[data-head-actions] button') : undo ? '[data-own-mark]' : '[data-own-heading]',
      had: !!document.activeElement?.matches('[data-own-remove],[data-own-mark]:not([aria-haspopup])'),
      pointed,
      typed,
    };
    // A blueprint this channel's build no longer has cannot be marked again: no Undo.
    const undoable = owned || (!!row && row.record !== null && row.channels.includes(channel));
    saving = saving.then(async () => {
      try {
        const r = await api.setBlueprintOwned({ target: { install, channel }, character, blueprint: key, owned });
        if (selected === key) keep = key;
        focusNext = next;
        if (!onowned) retry++;
        onowned?.();
        if (!r.changed) return;
        const apply = 'Re-apply to update the [Owned] tags in game.';
        const action = undoable ? { label: 'Undo', run: () => setOwned(key, character, !owned, channel, true, install) } : undefined;
        if (owned) toast('success', 'Marked as owned', apply, action);
        else toast('success', 'No longer marked by hand', r.owned ? `${r.character_name} still owns it: another source says so.` : apply, action);
      } catch (e) {
        toast('error', owned ? 'Not marked as owned' : 'Not removed', toContractError(e).message);
      }
    });
  }
  $effect(() => {
    if (!loaded || !focusNext) return;
    const next = focusNext;
    focusNext = null;
    untrack(() => {
      void tick().then(() => {
        const a = document.activeElement;
        const lost = !a || a === document.body || !a.isConnected;
        // Pressed something else since: the focus is theirs. A dialog moves a lost focus by itself.
        if (next.pointed !== pointed || (!lost && !(next.had && next.typed === typed))) return;
        const el = selected === next.key ? document.querySelector<HTMLElement>(next.sel) : null;
        if (el) el.focus();
        else viewRef()?.focusItem(next.key);
      });
    });
  });

  /** Which blueprints the list holds (a primitive: mode, search, filters, channels, Plan list; not the sort). */
  const listKey = $derived(`${tkey}|${scopeAll ? '*' : ''}|${JSON.stringify({ ...prefs, sort: null, desc: null })}`);
  const foldKey = $derived(GROUPS_KEY(target.install, target.channel, scopeAll ? 'all' : 'channel', 'kind'));

  // Keyboard: `/` focuses the search; Escape clears the selection.
  let searchEl = $state<HTMLInputElement | null>(null);
  let tableRef = $state<{ focusFirst: () => void; focusItem: (key: string) => void } | null>(null);
  let collectionRef = $state<{ focusFirst: () => void; focusItem: (key: string) => void } | null>(null);
  let planRef = $state<{ focusFirst: () => void; focusItem: (key: string) => void; focusMission: (id: string) => void } | null>(null);
  const viewRef = () => (view === 'table' ? tableRef : view === 'collection' ? collectionRef : planRef);
  /** After a close: when the focus went with the closed control, to that item's row. */
  async function refocus(to: () => void) {
    await tick();
    const a = document.activeElement;
    if (!a || a === document.body || !a.isConnected) to();
  }
  function onKey(e: KeyboardEvent) {
    const t = e.target as HTMLElement | null;
    const typing = !!t && (t.tagName === 'INPUT' || t.tagName === 'TEXTAREA' || t.tagName === 'SELECT' || t.isContentEditable);
    if (e.key === '/' && !e.ctrlKey && !e.metaKey && !e.altKey && !typing) {
      e.preventDefault();
      searchEl?.focus();
      searchEl?.select();
    } else if (e.key === 'Escape' && (selected || (byMission && selMission)) && !typing && !e.defaultPrevented && !document.querySelector('[role="dialog"],[role="menu"]')) {
      // A blueprint first (in the Missions list: back to its mission), then the mission.
      const k = selected;
      const m = selMission;
      if (k) selected = null;
      else selMission = null;
      void refocus(() => (byMission && m ? planRef?.focusMission(m) : k ? viewRef()?.focusItem(k) : undefined));
    }
  }
  const toList = () => viewRef()?.focusFirst();
  const onkind = (k: BlueprintKind) => (prefs = { ...prefs, kind: prefs.kind.length === 1 && prefs.kind[0] === k ? [] : [k] });
  const STAGE = 'h-[max(24rem,calc(100vh-18.75rem))]';
</script>

<svelte:window onkeydown={onKey} onkeydowncapture={() => typed++} onpointerdowncapture={() => pointed++} />

<div class="grid gap-2.5">
  <FinderTopBar
    mode={prefs.owned}
    counts={v ? v.owned : null}
    onmode={(m: OwnedFilter) => set({ owned: m })}
    search={prefs.search}
    onsearch={(s) => set({ search: s })}
    bind:searchEl
    ondown={rows.length ? toList : undefined}
    {characters}
    picked={prefs.character}
    onpicked={(ids) => set({ character: ids })}
    {channels}
    channel={target.channel}
    {scopeAll}
    onscope={(all) => set({ scope: all ? 'all' : 'channel' })}
    {tagsUse}
    {onimport}
    {onsources}
    {oncharacters}
    {view}
    {savedView}
    onview={pickView}
    onremember={remember}
  />
  <FinderFilters {v} {prefs} {set} {flip} {scopeAll} characters={data?.characters ?? []} {nFilters} onclear={() => set(clearFacets(prefs))} sortNote={byMission ? 'Missions: most still to get first' : null} />

  {#if v && v.total > 0}
    <p class="text-muted-foreground flex items-start gap-1.5 text-[12px]" role="note">
      <Info class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" />
      <span>Some blueprints you own may be missing here. The app finds them in Game.log and the older logs the game keeps, so any whose log was deleted cannot be found.{' '}To add one yourself, open it and press “I own this”.{#if onsources}{' '}<button type="button" class="text-primary underline-offset-2 hover:underline" onclick={onsources}>Ownership sources</button> has other ways.{/if}</span>
    </p>
  {/if}
  {#if skipped}
    <p class="text-muted-foreground flex items-start gap-1.5 text-[12px]" role="note">
      <Info class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" />
      <span>{skipped} blueprint file{skipped === 1 ? '' : 's'} could not be read and {skipped === 1 ? 'is' : 'are'} not shown; see Activity.</span>
    </p>
  {/if}
  {#if missionsUnread && !notRead.length}
    <p class="text-muted-foreground flex items-start gap-1.5 text-[12px]" role="note">
      <Info class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" />
      <span>The missions of {missionsUnread} blueprint{missionsUnread === 1 ? '' : 's'} are not known: that build's contracts have not been read (only a local read of the game data has them). Apply (or Preview changes) reads them.</span>
    </p>
  {/if}
  {#if notRead.length}
    <p class="text-muted-foreground flex items-start gap-1.5 text-[12px]" role="note">
      <Info class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" />
      <span>The game data of {notRead.join(', ')} has not been read for this build yet, so only blueprints owned there are listed. Apply (or Preview changes) reads it.</span>
    </p>
  {/if}
  {#if failed && data}
    <p class="text-muted-foreground flex items-start gap-1.5 text-[12px]" role="status">
      <Info class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" />
      <span>Could not reload the blueprints ({failed.message}); showing the last list read.</span>
      <button type="button" class="text-primary underline-offset-2 hover:underline" onclick={() => retry++}>Try again</button>
    </p>
  {/if}

  {#if failed && !data}
    <ErrorState title="Could not read the blueprints" error={failed} onretry={() => retry++} />
  {:else if !v || !ctx || !prog}
    <div class="grid gap-1.5 {STAGE} content-start" aria-busy="true" aria-label="Loading blueprints">
      {#each Array.from({ length: 10 }, (_, i) => i) as i (i)}<Skeleton class="h-10 w-full" />{/each}
    </div>
  {:else if !rows.length}
    <div class="bg-card text-muted-foreground grid {STAGE} content-center justify-items-center gap-2 rounded-lg border px-4 text-center text-[12.5px]">
      {#if v.total === 0}
        <p class="text-foreground font-medium">No blueprints known for {scopeAll ? 'any channel' : target.channel} yet.</p>
        <p class="text-[12px]">Play, then the post-exit hook or a re-scan picks them up from Game.log, or import them from Smart Citizen.</p>
      {:else if prefs.search.trim()}
        <p>No blueprint, mission, faction or system matches “{prefs.search.trim()}”{prefs.owned === 'owned' ? ' among the ones you own' : prefs.owned === 'missing' ? ' among the ones you do not own' : ''}{nFilters ? ' with these filters' : ''}.</p>
        <div class="flex flex-wrap justify-center gap-2">
          <Button variant="outline" size="sm" onclick={() => set({ search: '' })}>Clear search</Button>
          {#if prefs.owned !== 'all'}<Button variant="outline" size="sm" onclick={() => set({ owned: 'all' })}>Search all blueprints</Button>{/if}
          {#if nFilters}<Button variant="outline" size="sm" onclick={() => set(clearFacets(prefs))}>Clear filters</Button>{/if}
        </div>
      {:else if prefs.owned === 'owned' && !nFilters}
        <p class="text-foreground font-medium">No owned blueprints known{prefs.character.length ? ` for ${whose}` : ''} on {scopeAll ? 'any channel' : target.channel} yet.</p>
        <p class="max-w-sm text-[12px]">Ownership comes from the game's <span class="font-mono">Received Blueprint</span> lines in Game.log (read when you open this page, by the post-exit hook, or a re-scan), from a Smart Citizen export, or from a StarOrg Tools pull. You can also open a blueprint and press “I own this”.</p>
        <div class="flex flex-wrap justify-center gap-2">
          {#if onimport}<Button variant="outline" size="sm" onclick={onimport}><FileInput aria-hidden="true" /> Import from Smart Citizen</Button>{/if}
          {#if onsources}<Button variant="outline" size="sm" onclick={onsources}>Ownership sources</Button>{/if}
          <Button variant="ghost" size="sm" onclick={() => set({ owned: 'all' })}>Show all blueprints</Button>
        </div>
      {:else}
        <p>No blueprint matches {prefs.owned === 'owned' ? 'Owned' : prefs.owned === 'missing' ? 'Not owned' : 'these filters'}{nFilters && prefs.owned !== 'all' ? ' with these filters' : ''}.</p>
        <div class="flex flex-wrap justify-center gap-2">
          {#if prefs.owned !== 'all'}<Button variant="outline" size="sm" onclick={() => set({ owned: 'all' })}>Show All</Button>{/if}
          {#if nFilters}<Button variant="outline" size="sm" onclick={() => set(clearFacets(prefs))}>Clear filters</Button>{/if}
        </div>
      {/if}
    </div>
  {:else if view === 'table'}
    <BlueprintTable bind:this={tableRef} {ctx} {rows} {prefs} {set} {selected} onselect={(k) => (selected = k)} onjump={jump} onplan={() => goView('plan')} {listKey} class={STAGE} />
  {:else if view === 'collection'}
    <BlueprintCollection bind:this={collectionRef} {ctx} groups={v.groups ?? []} {prog} {prefs} {onkind} {selected} onselect={(k) => (selected = k)} onjump={jump} onview={goView} storeKey={foldKey} {listKey} class={STAGE} />
  {:else}
    <BlueprintPlan
      bind:this={planRef}
      {target}
      {ctx}
      {rows}
      inView={inViewRows}
      list={prefs.plan}
      onlist={(l) => set({ plan: l })}
      {missions}
      {selMission}
      onmission={(id) => {
        selMission = id;
        selected = null;
      }}
      {selected}
      onselect={(k) => (selected = k)}
      onjump={jump}
      onview={goView}
      {listKey}
      class={STAGE}
    />
  {/if}

  {#if v}
    <div class="text-muted-foreground flex flex-wrap items-center justify-between gap-x-4 gap-y-1 text-[11.5px]">
      <p role="status" aria-live="polite" class="min-w-0">
        {#if byMission}<b class="text-foreground">{missions.length}</b> mission{missions.length === 1 ? '' : 's'}{' · '}{/if}<b class="text-foreground">{rows.length}</b> of {v.total} blueprints{prefs.search.trim() ? ` matching “${prefs.search.trim()}”` : ''} · ownership counted for <b class="text-foreground font-medium">{whose}</b><span class="sr-only">{selectedName ? ` · ${selectedName} selected` : ''}</span>
      </p>
      <div class="hidden items-center gap-1.5 lg:flex" aria-label="Legend">
        <AwardBadge tone="guaranteed" label="Guaranteed" hint="Every completion awards it" />
        <AwardBadge tone="pool" label="Pool · 1 of N" hint="Every completion awards one blueprint of a pool it is in" />
        <AwardBadge tone="chance" label="Chance · N%" hint="Only some completions award it" />
        <OwnMark state="maybe" />
        <span title="An owned name could be this blueprint or another one">counts as not owned</span>
      </div>
      <p class="hidden gap-3 whitespace-nowrap xl:flex" aria-hidden="true">
        <span><kbd class="border-input rounded border px-1 font-mono">/</kbd> search</span>
        <span><kbd class="border-input rounded border px-1 font-mono">↑</kbd><kbd class="border-input rounded border px-1 font-mono">↓</kbd> move</span>
        <span><kbd class="border-input rounded border px-1 font-mono">Esc</kbd> close</span>
      </p>
    </div>
  {/if}
</div>
