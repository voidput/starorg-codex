<script lang="ts">
  /**
   * Blueprint finder (addendum §7.19), list + detail. Two modes at the top: **All blueprints**
   * (the channel's build, or all channels side by side) and **Owned** (what the picked
   * characters own, "maybe owned" ones included and marked). One search over the name, record,
   * type, maker and the titles of the missions that award it. The list (windowed, optionally
   * grouped) picks a blueprint; the detail says who owns it and every mission that awards it,
   * surest first, with what else each mission awards (click to jump). Facet filters, sort, group
   * and scope stay behind a compact toolbar; all of it is remembered per channel (localStorage,
   * validated on read). Ownership stays per channel and per character.
   */
  import { characterLabel } from '@/lib/characters';
  import Search from '@lucide/svelte/icons/search';
  import Star from '@lucide/svelte/icons/star';
  import ArrowUp from '@lucide/svelte/icons/arrow-up';
  import ArrowDown from '@lucide/svelte/icons/arrow-down';
  import X from '@lucide/svelte/icons/x';
  import Info from '@lucide/svelte/icons/info';
  import ListFilter from '@lucide/svelte/icons/list-filter';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import ChevronsDownUp from '@lucide/svelte/icons/chevrons-down-up';
  import ChevronsUpDown from '@lucide/svelte/icons/chevrons-up-down';
  import ExternalLink from '@lucide/svelte/icons/external-link';
  import CircleCheck from '@lucide/svelte/icons/circle-check';
  import CircleHelp from '@lucide/svelte/icons/circle-help';
  import FileInput from '@lucide/svelte/icons/file-input';
  import { tick, untrack } from 'svelte';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import { Skeleton } from '@/components/ui/skeleton';
  import { Checkbox } from '@/components/ui/checkbox';
  import { Label } from '@/components/ui/label';
  import Segmented from '@/components/common/Segmented.svelte';
  import SelectField from '@/components/common/SelectField.svelte';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import ChannelBadge from '@/components/common/ChannelBadge.svelte';
  import ErrorState from '@/components/common/ErrorState.svelte';
  import VirtualList from '@/components/common/VirtualList.svelte';
  import { api, toContractError, type ContractError } from '@/lib/contract/client';
  import type { BlueprintFinder, BlueprintOwner, BlueprintRow, ChannelRef } from '@/lib/contract/types';
  import { FACETS, GROUPS, KINDS, PREFS_KEY, SORTS, acquired, earnFor, earnId, hiddenMatches, missionTitle, parsePrefs, query, sourceText, toggle, UNATTRIBUTED, type FacetId, type FinderPrefs } from '@/lib/bpfinder';
  import {
    AWARD_TEXT,
    categoryValue,
    clearFacets,
    earnSections,
    earnSummary,
    filterCount,
    groupsOf,
    lineIndex,
    missionFacts,
    missionHit,
    missionIndex,
    modeOf,
    oddsText,
    ownedIn,
    rowMeta,
    shownKey,
    siblings,
    treeLines,
    unfiltered,
    withCategory,
    withMode,
    withNotOwned,
    type FinderMode,
    type Line,
  } from '@/lib/bpdetail';
  import { keyAction } from '@/lib/grouptree';
  import { GROUPS_KEY, readCollapsed, withCollapsed, writeCollapsed } from '@/lib/collapse';
  import { fmtDate } from '@/lib/format';
  import { cn } from '@/lib/utils';
  import { app } from '@/lib/stores/app.svelte';
  import { dev } from '@/lib/stores/dev.svelte';

  let {
    target,
    channels,
    rev,
    picked = $bindable(null),
    onimport,
    onsources,
  }: {
    target: ChannelRef;
    /** Channel names of the install, in its order. */
    channels: string[];
    /** Changes after an import, pull or rescan (not on every app refresh): the finder reloads. */
    rev: string;
    /** The first picked character (the import dialog starts there). */
    picked?: string | null;
    /** Opens the Smart Citizen import (the empty Owned list offers it). */
    onimport?: () => void;
    /** Shows the ownership sources (character for [Owned] tags, re-scan, StarOrg Tools). */
    onsources?: () => void;
  } = $props();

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

  // Raw: the payload is replaced whole on every load, never changed in place (no deep proxy).
  let data = $state.raw<BlueprintFinder | null>(null);
  let failed = $state<ContractError | null>(null);
  let retry = $state(0);
  const scopeAll = $derived(prefs.scope === 'all' && channels.length > 1);
  const fetchKey = $derived(prefsFor === tkey ? `${tkey}/${scopeAll ? '*' : target.channel}/${rev}/${retry}` : '');
  $effect(() => {
    if (!fetchKey) return;
    // Keyed on `fetchKey` only: `target` is a new object after every app refresh.
    const req = untrack(() => ({ install: target.install, channels: scopeAll ? [] : [target.channel] }));
    let stale = false;
    failed = null;
    api
      .blueprintFinder(req)
      .then((d) => !stale && (data = d))
      .catch((e) => !stale && (failed = toContractError(e)));
    return () => (stale = true);
  });

  const inView = $derived(scopeAll ? channels : [target.channel]);
  // Two characters with one name (a reset the logs cannot tie together) show newest / last seen.
  const charName = (id: string) => {
    const c = data?.characters.find((x) => x.id === id);
    return c ? characterLabel(c, data?.characters ?? []) : '—';
  };
  const v = $derived(data ? query(data, prefs, { channels: inView, characterName: charName, maybeOwned: true }) : null);
  const mode = $derived<FinderMode>(modeOf(prefs));
  const notRead = $derived((data?.channels ?? []).filter((c) => c.catalog === null && inView.includes(c.channel)).map((c) => c.channel));
  const catalogSize = $derived((data?.channels ?? []).find((c) => c.channel === target.channel)?.catalog ?? null);
  const nFilters = $derived(filterCount(prefs, scopeAll));
  // Only a character of this channel can take an import (not a PTU-only one, not "unattributed").
  $effect(() => {
    picked = prefs.character.find((c) => data?.characters.some((x) => x.id === c && x.id !== UNATTRIBUTED && x.channels.includes(target.channel))) ?? null;
  });
  const skipped = $derived((data?.channels ?? []).filter((c) => inView.includes(c.channel)).reduce((n, c) => n + c.skipped, 0));
  const byKey = $derived(new Map((Array.isArray(data?.rows) ? data.rows : []).map((r) => [r.key, r])));
  const candText = (k: string) => {
    const c = byKey.get(k);
    return c ? [c.name, c.type_label, c.class ?? (c.size !== null ? `S${c.size}` : null), c.record].filter(Boolean).join(' · ') : k;
  };

  let showFacets = $state(false);
  let more = $state<Record<string, boolean>>({});
  let searchEl = $state<HTMLInputElement | null>(null);

  const set = (patch: Partial<FinderPrefs>) => (prefs = { ...prefs, ...patch });
  const flip = (f: FacetId, id: string) => (prefs = toggle(prefs, f, id));

  const FACET_LABEL: Record<FacetId, string> = {
    kind: 'Category',
    type: 'Type',
    manufacturer: 'Manufacturer',
    size: 'Size',
    source: 'Source',
    character: 'Character',
    missing: 'Missing for',
    channel: 'Channel',
    earn: 'Missions',
    faction: 'Reputation',
  };
  const FACET_MAX = 8;
  /** Values worth a chip: with matches, or picked. */
  const chips = (f: FacetId) => (v?.facets[f] ?? []).filter((x) => x.count > 0 || x.on);
  const facetShown = (f: FacetId) =>
    f === 'channel' && !scopeAll
      ? false
      : // A stored pick always shows (it filters), else only with two characters to compare.
        f === 'missing'
        ? prefs.missing.length > 0 || ((data?.characters.length ?? 0) > 1 && chips(f).length > 0)
        : f === 'type'
          ? chips('type').length > 1
          : chips(f).length > 0;

  const devOn = $derived(!!app.settings?.advanced.developer_mode);
  // Missions of the channels in view (or picked), like the owners.
  const earnChans = $derived(new Set(prefs.channel.filter((c) => inView.includes(c)).length ? prefs.channel.filter((c) => inView.includes(c)) : inView));
  /** Catalogue rows in view whose build's contracts have not been read: their missions are not known. */
  const missionsUnread = $derived(v ? v.rows.filter((r) => r.record !== null && earnFor(r, earnChans) === null).length : 0);
  const ownerChans = $derived(new Set(prefs.channel.filter((c) => inView.includes(c)).length ? prefs.channel.filter((c) => inView.includes(c)) : inView));

  /** Owners in view (or "maybe" owners), per character, with whether they are picked. */
  function owners(r: BlueprintRow, list: BlueprintOwner[] = r.owners) {
    const m = new Map<string, BlueprintOwner[]>();
    for (const o of list) if (ownerChans.has(o.channel)) m.set(o.character, [...(m.get(o.character) ?? []), o]);
    return [...m].map(([id, list]) => ({
      id,
      name: charName(id),
      channels: [...new Set(list.map((o) => o.channel))],
      sources: [...new Set(list.flatMap((o) => o.sources))],
      acquired: acquired(list),
      favorite: list.some((o) => o.favorite),
      picked: !prefs.character.length || prefs.character.includes(id),
    }));
  }
  /** "Missing for" characters who maybe own it (an owned name of theirs could be this one). */
  const maybeLacking = (r: BlueprintRow) => (prefs.missing.length ? owners(r, r.maybe).filter((o) => prefs.missing.includes(o.id)) : []);
  /** The active sort's value for a row's second line (since, source, owners), when it is owned. */
  function sortNote(r: BlueprintRow, mine: ReturnType<typeof owners>): string | null {
    if (!mine.length) return null;
    if (prefs.sort === 'acquired') {
      const at = acquired(r.owners.filter((o) => ownerChans.has(o.channel) && (!prefs.character.length || prefs.character.includes(o.character))));
      return at ? `since ${fmtDate(at)}` : null;
    }
    if (prefs.sort === 'source') return [...new Set(mine.flatMap((o) => o.sources).map(sourceText))].join(', ') || null;
    if (prefs.sort === 'owners') return mine.map((o) => o.name).join(', ');
    return null;
  }
  /** Picked characters own it (sure), or only maybe. */
  const owns = (r: BlueprintRow) => ownedIn(r, ownerChans, prefs.character);
  const maybeOwns = (r: BlueprintRow) => !owns(r) && r.maybe.some((o) => ownerChans.has(o.channel) && (!prefs.character.length || prefs.character.includes(o.character)));
  const readChannels = $derived((data?.channels ?? []).filter((c) => c.catalog !== null && inView.includes(c.channel)).map((c) => c.channel));
  /** In the All view: the builds a blueprint is in, when that is not all of them. */
  const onlyIn = (r: BlueprintRow) => (scopeAll && r.channels.length && r.channels.length < readChannels.length ? r.channels : []);
  /** Whose ownership counts, in words. */
  const whose = $derived(prefs.character.length ? prefs.character.map(charName).join(', ') : 'any of your characters');

  // `/` (outside a text field) focuses the search, as before.
  function onKey(e: KeyboardEvent) {
    const t = e.target as HTMLElement | null;
    if (e.key === '/' && !e.ctrlKey && !e.metaKey && !e.altKey && !(t && (t.tagName === 'INPUT' || t.tagName === 'TEXTAREA' || t.isContentEditable))) {
      e.preventDefault();
      searchEl?.focus();
      searchEl?.select();
    }
  }

  const modeOpts = $derived<{ id: FinderMode; label: string }[]>([
    { id: 'all', label: `All blueprints${v ? ` ${v.owned.all}` : ''}` },
    { id: 'owned', label: `Owned${v ? ` ${v.owned.owned}` : ''}` },
  ]);
  const categoryOpts = $derived([
    { id: 'any', label: 'All categories' },
    ...KINDS.map((k) => ({ id: k.id as string, label: `${k.label} ${v?.facets.kind.find((x) => x.id === k.id)?.count ?? 0}` })),
    ...(prefs.kind.length > 1 ? [{ id: '*', label: `${prefs.kind.length} categories` }] : []),
  ]);

  // Collapsed groups, remembered per channel, scope and group-by (a group id is a category,
  // maker, character or mission id).
  const groupKey = $derived(prefs.group === 'none' ? '' : GROUPS_KEY(target.install, target.channel, scopeAll ? 'all' : 'channel', prefs.group));
  // Read while deriving (not in an effect), so the first render already has the stored state.
  let changed = $state<{ key: string; list: string[] } | null>(null);
  const collapsed = $derived(changed && changed.key === groupKey ? changed.list : groupKey ? readCollapsed(groupKey) : []);
  const shut = $derived(new Set(collapsed));
  function setCollapsed(list: string[]) {
    changed = { key: groupKey, list };
    if (groupKey) writeCollapsed(groupKey, list);
  }
  const toggleGroup = (id: string, open: boolean) => setCollapsed(withCollapsed(collapsed, id, !open));
  const allIds = $derived(v?.groups?.map((g) => g.id) ?? []);
  // Collapse all merges: groups collapsed outside the current filter stay collapsed.
  const collapseAll = () => setCollapsed([...collapsed.filter((id) => !allIds.includes(id)), ...allIds]);
  const expandAll = () => setCollapsed(collapsed.filter((id) => !allIds.includes(id)));
  const hidden = $derived(v ? hiddenMatches(v, shut) : { count: 0, groups: [] });
  const narrowed = $derived(!unfiltered(prefs, scopeAll));
  const allShut = $derived(allIds.length > 0 && allIds.every((id) => shut.has(id)));
  const nShut = $derived(allIds.filter((id) => shut.has(id)).length);

  // The list -------------------------------------------------------------------------------
  const lines = $derived(v ? treeLines(v, shut) : []);
  /**
   * Which blueprints the list holds (a primitive: mode, search, filters and channels, not the
   * sort or group): a pick made under another list gives way, a re-sort keeps it.
   */
  const listKey = $derived(`${tkey}|${scopeAll ? '*' : ''}|${JSON.stringify({ ...prefs, sort: null, desc: null, group: null })}`);
  /** How the list is ordered (a primitive): a change scrolls to the shown blueprint. */
  const orderKey = $derived(`${prefs.sort}|${prefs.desc}|${prefs.group}`);
  let chosen = $state<{ key: string; at: string } | null>(null);
  const shown = $derived(v ? shownKey(v, chosen, listKey, (k) => byKey.has(k)) : null);
  const cur = $derived(shown ? (byKey.get(shown) ?? null) : null);
  // The tree item with the keyboard focus, and a counter that asks the list to scroll to a line.
  let focusId = $state<string | null>(null);
  let revealSeq = $state(0);
  let revealAt = $state(-1);
  let treeEl = $state<HTMLElement | null>(null);
  let typed = '';
  let typedAt = 0;
  // The lines the windowed list draws: the tree's one tab stop must be one of them, or Tab
  // would skip the tree once the focused or shown line has scrolled out of the window.
  let drawn = $state({ first: 0, end: 0 });
  const drawnHas = (i: number) => i >= drawn.first && i < drawn.end;
  const tabId = $derived.by(() => {
    const f = focusId === null ? -1 : lines.findIndex((l) => l.id === focusId);
    if (f >= 0 && drawnHas(f)) return focusId!;
    const s = lineIndex(lines, shown);
    if (s >= 0 && drawnHas(s)) return lines[s]!.id;
    return lines[drawn.end > drawn.first ? Math.min(drawn.first, lines.length - 1) : 0]?.id ?? '';
  });
  // A new sort or group keeps the pick (see `listKey`): bring its line into view.
  let lastOrder = '';
  $effect(() => {
    const k = orderKey;
    if (k === lastOrder) return;
    const first = lastOrder === '';
    lastOrder = k;
    if (first) return;
    untrack(() => {
      const i = lineIndex(lines, shown);
      if (i < 0) return;
      revealAt = i;
      revealSeq++;
    });
  });

  function choose(key: string) {
    chosen = { key, at: listKey };
  }
  async function focusLine(id: string) {
    focusId = id;
    const i = lines.findIndex((l) => l.id === id);
    if (i < 0) return;
    revealAt = i;
    revealSeq++;
    // The windowed list draws the line once it has scrolled to it: wait a frame or two for it.
    await tick();
    for (let k = 0; k < 4; k++) {
      if (focusId !== id) return;
      const el = treeEl?.querySelector<HTMLElement>(`[data-line="${CSS.escape(id)}"]`);
      if (el) return el.focus();
      await new Promise((r) => requestAnimationFrame(() => r(null)));
    }
  }
  function activate(l: Line) {
    if (l.kind === 'group') toggleGroup(l.group ?? '', !l.expanded);
    else if (l.row) choose(l.row.key);
  }
  /** Lines a page holds (PageUp / PageDown). */
  const pageLines = () => Math.max(1, Math.floor((treeEl?.querySelector<HTMLElement>('[role="tree"]')?.parentElement?.clientHeight ?? LROW * 10) / LROW) - 1);
  function onTreeKey(e: KeyboardEvent) {
    if (e.altKey || e.metaKey) return;
    if (!lines.length) return;
    if (e.key === 'PageDown' || e.key === 'PageUp') {
      // Moved here, not scrolled natively: a native scroll would unmount the focused line.
      const i = Math.max(0, lines.findIndex((l) => l.id === tabId));
      const l = lines[Math.min(lines.length - 1, Math.max(0, i + (e.key === 'PageDown' ? 1 : -1) * pageLines()))]!;
      e.preventDefault();
      if (l.row) choose(l.row.key);
      void focusLine(l.id);
      return;
    }
    let buf = '';
    if (e.key.length === 1 && e.key !== ' ' && !e.ctrlKey) {
      const now = Date.now();
      typed = now - typedAt > 700 ? e.key : typed + e.key;
      typedAt = now;
      buf = typed;
    }
    const a = keyAction(lines, tabId, e.key, e.ctrlKey, buf);
    switch (a.kind) {
      case 'focus': {
        // Selection follows the focus: the detail shows the blueprint the keyboard is on.
        const l = lines.find((x) => x.id === a.id);
        if (l?.row) choose(l.row.key);
        void focusLine(a.id);
        break;
      }
      case 'expand':
      case 'collapse': {
        const l = lines.find((x) => x.id === a.id);
        if (l) toggleGroup(l.group ?? '', a.kind === 'expand');
        break;
      }
      case 'select-only':
      case 'toggle': {
        const l = lines.find((x) => x.id === a.id);
        if (l) activate(l);
        break;
      }
      default:
        return;
    }
    e.preventDefault();
  }

  /** Expand the collapsed groups that hold a blueprint; whether any was. */
  function expandFor(key: string): boolean {
    if (!v) return false;
    const gs = groupsOf(v, key).filter((g) => shut.has(g));
    if (gs.length) setCollapsed(collapsed.filter((id) => !gs.includes(id)));
    return gs.length > 0;
  }
  /** A mission's other blueprint: show it (the list scrolls to it when it is listed, expanding its group). */
  async function jump(key: string) {
    choose(key);
    detailEl?.scrollIntoView({ block: 'nearest' });
    if (expandFor(key)) await tick();
    const i = lineIndex(lines, key);
    if (i >= 0) {
      revealAt = i;
      revealSeq++;
      focusId = lines[i]!.id;
    }
  }
  /** The shown blueprint is not in the list: expand its group, or (mode, search or a filter hides it) show every blueprint. */
  async function revealInList() {
    const key = shown;
    if (!key) return;
    if (!listed.has(key)) {
      prefs = { ...clearFacets(withMode(prefs, 'all')), search: '' };
      await tick();
      chosen = { key, at: listKey };
    }
    if (expandFor(key)) await tick();
    const i = lineIndex(lines, key);
    if (i >= 0) void focusLine(lines[i]!.id);
  }
  /** Keys of the blueprints the view holds (in a collapsed group or not). */
  const listed = $derived(new Set(v?.rows.map((r) => r.key) ?? []));
  const inList = $derived(!!shown && lineIndex(lines, shown) >= 0);
  /** Not drawn only because its group is collapsed. */
  const inShutGroup = $derived(!!shown && !inList && listed.has(shown));
  // Below `lg` the detail sits under the list: a click there scrolls it into view.
  const stacked = () => typeof window !== 'undefined' && !window.matchMedia('(min-width: 64rem)').matches;

  // The detail -------------------------------------------------------------------------------
  let detailEl = $state<HTMLElement | null>(null);
  const missionsBy = $derived(data ? missionIndex(data) : new Map<number, string[]>());
  const sections = $derived(data && cur ? earnSections(data, cur, earnChans) : null);
  let moreSibs = $state<Record<string, boolean>>({});
  const SIB_MAX = 10;
  function findMission(generator: string) {
    dev.findRecord(generator, () => app.go('explorer'));
  }
  const EARN_SHORT: Record<string, { label: string; cls: string }> = {
    guaranteed: { label: 'Guaranteed', cls: 'text-success' },
    pool: { label: 'From a pool', cls: 'text-info' },
    chance: { label: 'Chance', cls: 'text-warning' },
    none: { label: 'No mission', cls: 'text-muted-foreground' },
    unknown: { label: 'Not known', cls: 'text-muted-foreground' },
  };
  const LROW = 46;
</script>

<svelte:window onkeydown={onKey} />

<div class="grid gap-3">
  <div class="grid gap-2" role="search" aria-label="Find blueprints">
    <div class="flex flex-wrap items-center gap-2">
      <Segmented ariaLabel="Blueprints to list" options={modeOpts} value={mode} onchange={(m) => set(withMode(prefs, m))} />
      {#if channels.length > 1}
        <Segmented
          ariaLabel="Channels in view"
          size="sm"
          options={[
            { id: 'channel', label: target.channel },
            { id: 'all', label: 'All channels' },
          ]}
          value={scopeAll ? 'all' : 'channel'}
          onchange={(s) => set({ scope: s as FinderPrefs['scope'] })}
        />
      {/if}
      <div class="relative min-w-52 flex-1">
        <Search class="text-muted-foreground pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2" aria-hidden="true" />
        <Input
          bind:ref={searchEl}
          type="search"
          aria-label="Search blueprints or the missions that award them"
          aria-keyshortcuts="/"
          placeholder="Search blueprints or missions  ( / )"
          class="h-8 pl-8"
          value={prefs.search}
          oninput={(e) => set({ search: (e.currentTarget as HTMLInputElement).value })}
          onkeydown={(e) => {
            if (e.key === 'Escape' && prefs.search) {
              e.preventDefault();
              set({ search: '' });
            } else if (e.key === 'ArrowDown' && lines.length) {
              // Down from the search goes to the list.
              e.preventDefault();
              void focusLine(tabId);
            }
          }}
        />
      </div>
    </div>
    <div class="flex flex-wrap items-center gap-x-3 gap-y-2 text-[12px]">
      <SelectField ariaLabel="Category" options={categoryOpts} value={categoryValue(prefs)} onchange={(c) => set(withCategory(prefs, c))} class="w-44" />
      {#if mode === 'all'}
        <div class="flex items-center gap-1.5">
          <Checkbox id="bp-not-owned" checked={prefs.owned === 'missing'} onCheckedChange={(c) => set(withNotOwned(prefs, c === true))} />
          <Label for="bp-not-owned" class="text-[12px] font-normal">Not owned only{v ? ` ${v.owned.missing}` : ''}</Label>
        </div>
      {/if}
      <div class="flex items-center gap-1.5">
        <span class="text-muted-foreground" aria-hidden="true">Sort</span>
        <SelectField ariaLabel="Sort by" options={SORTS} value={prefs.sort} onchange={(s) => set({ sort: s })} class="w-32" />
        <Button variant="outline" size="icon-sm" aria-label={prefs.desc ? 'Descending, switch to ascending' : 'Ascending, switch to descending'} title={prefs.desc ? 'Descending' : 'Ascending'} onclick={() => set({ desc: !prefs.desc })}>
          {#if prefs.desc}<ArrowDown aria-hidden="true" />{:else}<ArrowUp aria-hidden="true" />{/if}
        </Button>
      </div>
      <div class="flex items-center gap-1.5">
        <span class="text-muted-foreground" aria-hidden="true">Group</span>
        <SelectField ariaLabel="Group by" options={GROUPS} value={prefs.group} onchange={(g) => set({ group: g })} class="w-32" />
      </div>
      <div class="ml-auto flex items-center gap-1">
        <Button variant="ghost" size="sm" aria-expanded={showFacets} aria-controls="bp-facets" onclick={() => (showFacets = !showFacets)}>
          <ListFilter aria-hidden="true" /> More filters{nFilters ? ` (${nFilters})` : ''}
        </Button>
        {#if nFilters}
          <Button variant="ghost" size="sm" onclick={() => set(clearFacets(prefs))}><X aria-hidden="true" /> Clear filters</Button>
        {/if}
      </div>
    </div>

    {#if showFacets && v}
      <div id="bp-facets" class="bg-muted/30 grid gap-2 rounded-md border p-2.5">
        <p class="text-muted-foreground text-[11.5px]">Owned counts the picked characters (all of them when none is picked){scopeAll ? ', on every channel; each channel keeps its own sets' : ` on ${target.channel}`}. A character's number is how many blueprints it owns; other numbers show what a filter would give. Missing for keeps only what none of its characters owns (any source): pick Owned, a character (an alt, or a guild list pulled into one) and yourself under Missing for to see what they have and you lack. Missions and Reputation come from the builds' contracts.</p>
        {#each FACETS.filter(facetShown) as f (f)}
          {@const list = chips(f)}
          {@const open = more[f] || list.length <= FACET_MAX + 1}
          <div class="grid grid-cols-[5.5rem_minmax(0,1fr)] items-start gap-2" role="group" aria-labelledby={`bp-f-${f}`}>
            <span id={`bp-f-${f}`} class="text-muted-foreground pt-1 text-[11.5px] font-medium">{FACET_LABEL[f]}</span>
            <div class="flex flex-wrap items-center gap-1.5">
              {#each open ? list : list.slice(0, FACET_MAX) as x (x.id)}
                <button
                  type="button"
                  aria-pressed={x.on}
                  class={cn(
                    'focus-visible:ring-ring/60 inline-flex h-6 items-center gap-1.5 rounded-full border px-2 text-[12px] outline-none focus-visible:ring-2',
                    x.on ? 'border-primary bg-primary/15 text-foreground' : 'border-border hover:bg-muted text-muted-foreground hover:text-foreground',
                    !x.count && !x.on && 'opacity-60',
                  )}
                  onclick={() => flip(f, x.id)}
                >
                  {#if f === 'channel'}<ChannelBadge channel={x.id} variant="swatch" />{/if}
                  <span class={cn(x.on && 'font-medium')}>{x.label}</span>
                  {#if f === 'character' && scopeAll}
                    {#each data?.characters.find((c) => c.id === x.id)?.channels ?? [] as c (c)}<ChannelBadge channel={c} variant="dot" title={`Known on ${c}`} />{/each}
                  {/if}
                  <span class="mono text-muted-foreground text-[11px]">{x.count}</span>
                </button>
              {/each}
              {#if !open}
                <button type="button" class="text-primary text-[12px] underline-offset-2 hover:underline" onclick={() => (more = { ...more, [f]: true })}>+{list.length - FACET_MAX} more</button>
              {/if}
            </div>
          </div>
        {/each}
      </div>
    {/if}
  </div>

  {#if skipped}
    <p class="text-muted-foreground flex items-start gap-1.5 text-[12px]" role="note">
      <Info class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" />
      <span>{skipped} blueprint file{skipped === 1 ? '' : 's'} could not be read and {skipped === 1 ? 'is' : 'are'} not shown; see Activity.</span>
    </p>
  {/if}
  {#if missionsUnread && !notRead.length}
    <p class="text-muted-foreground flex items-start gap-1.5 text-[12px]" role="note">
      <Info class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" />
      <span>The missions of {missionsUnread} blueprint{missionsUnread === 1 ? '' : 's'} are not known: that build's contracts have not been read (only a local read of the game data has them). Apply (or a dry run) reads them.</span>
    </p>
  {/if}
  {#if notRead.length}
    <p class="text-muted-foreground flex items-start gap-1.5 text-[12px]" role="note">
      <Info class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" />
      <span>The game data of {notRead.join(', ')} has not been read for this build yet, so only blueprints owned there are listed. Apply (or a dry run) reads it.</span>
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
  {:else}
    <div class="grid items-start gap-3 lg:grid-cols-[minmax(18rem,26rem)_minmax(0,1fr)] xl:grid-cols-[minmax(20rem,30rem)_minmax(0,1fr)]">
      <!-- The list -->
      <section class="bg-card flex min-h-0 min-w-0 flex-col rounded-lg border" aria-labelledby="bp-list-title">
        <div class="flex flex-wrap items-center gap-x-2 gap-y-1 border-b px-2.5 py-1.5 text-[12px]" aria-live="polite">
          <h2 id="bp-list-title" class="sr-only">{mode === 'owned' ? 'Blueprints you own' : 'All blueprints'}</h2>
          {#if v}
            {#if prefs.owned === 'missing' && v.maybe}<span class="text-muted-foreground order-last basis-full">{v.maybe} maybe owned (an owned name several blueprints have)</span>{/if}
            <span><span class="text-foreground font-medium">{v.rows.length}</span> <span class="text-muted-foreground">{mode === 'owned' ? `owned by ${whose}` : `of ${v.total}`}{catalogSize !== null && !scopeAll && mode === 'all' && !narrowed ? ` · ${target.channel}'s build has ${catalogSize}` : ''}</span></span>
            {#if v.groups && v.groups.length}
              <span class="ml-auto flex items-center">
                <Button variant="ghost" size="icon-sm" aria-label="Collapse all groups" title="Collapse all groups" disabled={allShut} onclick={collapseAll}><ChevronsDownUp aria-hidden="true" /></Button>
                <Button variant="ghost" size="icon-sm" aria-label="Expand all groups" title="Expand all groups" disabled={nShut === 0} onclick={expandAll}><ChevronsUpDown aria-hidden="true" /></Button>
              </span>
            {/if}
          {:else}
            <span class="text-muted-foreground">Loading blueprints…</span>
          {/if}
        </div>
        {#if v && narrowed && hidden.count}
          <p class="text-muted-foreground flex flex-wrap items-center gap-x-2 border-b px-2.5 py-1.5 text-[12px]" role="status">
            <span>{hidden.count} match{hidden.count === 1 ? '' : 'es'} in collapsed groups.</span>
            <button type="button" class="text-primary underline-offset-2 hover:underline" onclick={() => setCollapsed(collapsed.filter((id) => !hidden.groups.includes(id)))}>Expand {hidden.groups.length === 1 ? 'it' : 'them'}</button>
          </p>
        {/if}
        {#if !v}
          <div class="grid gap-1.5 p-2.5" aria-busy="true" aria-label="Loading">
            {#each Array.from({ length: 10 }, (_, i) => i) as i (i)}<Skeleton class="h-9 w-full" />{/each}
          </div>
        {:else if !lines.length}
          <div class="text-muted-foreground grid justify-items-center gap-2 px-4 py-8 text-center text-[12.5px]">
            {#if v.total === 0}
              <p>No blueprints known for {scopeAll ? 'any channel' : target.channel} yet.</p>
              <p class="text-[12px]">Play, then the post-exit hook or a re-scan picks them up from Game.log, or import them from Smart Citizen.</p>
            {:else if prefs.search.trim()}
              <p>No blueprint or mission matches “{prefs.search.trim()}”{mode === 'owned' ? ' among the ones you own' : ''}{nFilters ? ' with these filters' : ''}.</p>
              <div class="flex flex-wrap justify-center gap-2">
                <Button variant="outline" size="sm" onclick={() => set({ search: '' })}>Clear search</Button>
                {#if mode === 'owned'}<Button variant="outline" size="sm" onclick={() => set(withMode(prefs, 'all'))}>Search all blueprints</Button>{/if}
                {#if nFilters}<Button variant="outline" size="sm" onclick={() => set(clearFacets(prefs))}>Clear filters</Button>{/if}
              </div>
            {:else if mode === 'owned' && !nFilters}
              <p class="text-foreground font-medium">No owned blueprints known{prefs.character.length ? ` for ${whose}` : ''} on {scopeAll ? 'any channel' : target.channel} yet.</p>
              <p class="max-w-sm text-[12px]">Ownership comes from the game's <span class="mono">Received Blueprint</span> lines in Game.log (read when you open this page, by the post-exit hook, or a re-scan), from a Smart Citizen export, or from a StarOrg Tools pull.</p>
              <div class="flex flex-wrap justify-center gap-2">
                {#if onimport}<Button variant="outline" size="sm" onclick={onimport}><FileInput aria-hidden="true" /> Import from Smart Citizen</Button>{/if}
                {#if onsources}<Button variant="outline" size="sm" onclick={onsources}>Ownership sources</Button>{/if}
                <Button variant="ghost" size="sm" onclick={() => set(withMode(prefs, 'all'))}>Show all blueprints</Button>
              </div>
            {:else}
              <p>No blueprint matches these filters.</p>
              {#if nFilters}<Button variant="outline" size="sm" onclick={() => set(clearFacets(prefs))}>Clear filters</Button>{/if}
            {/if}
          </div>
        {:else}
          <div bind:this={treeEl} class="contents">
            <VirtualList
              items={lines}
              rowHeight={LROW}
              role="tree"
              label={mode === 'owned' ? 'Blueprints you own' : 'All blueprints'}
              resetKey={listKey}
              reveal={revealAt}
              revealKey={revealSeq}
              onrange={(first, end) => {
                if (first !== drawn.first || end !== drawn.end) drawn = { first, end };
              }}
              key={(l) => l.id}
              onkeydown={onTreeKey}
              class="h-[min(calc(100vh-17rem),26rem)] min-h-72 lg:h-[calc(100vh-17rem)]"
            >
              {#snippet row(l)}
                {#if l.kind === 'group'}
                  <!-- Keys are handled once on the tree (onTreeKey). -->
                  <!-- svelte-ignore a11y_click_events_have_key_events -->
                  <div
                    role="treeitem"
                    data-line={l.id}
                    aria-level={1}
                    aria-setsize={l.size}
                    aria-posinset={l.pos}
                    aria-expanded={l.expanded}
                    aria-selected={l.row ? false : undefined}
                    aria-label={`${l.label}, ${l.count} blueprint${l.count === 1 ? '' : 's'}${l.have !== undefined ? `, ${l.have} owned, ${l.need ?? 0} needed` : ''}`}
                    tabindex={l.id === tabId ? 0 : -1}
                    class="bg-muted/40 hover:bg-muted focus-visible:ring-ring/60 flex h-full cursor-pointer items-center gap-1.5 border-b px-2 text-[12px] font-semibold outline-none select-none focus-visible:ring-2 focus-visible:ring-inset"
                    onclick={() => {
                      focusId = l.id;
                      activate(l);
                    }}
                    onfocus={() => (focusId = l.id)}
                  >
                    <ChevronRight class={cn('text-muted-foreground size-3.5 shrink-0 transition-transform motion-reduce:transition-none', l.expanded && 'rotate-90')} aria-hidden="true" />
                    <span class="min-w-0 flex-1 truncate" title={l.label}>{l.label}</span>
                    {#if l.have !== undefined}<span class="text-muted-foreground shrink-0 font-normal">{l.have} owned · {l.need ?? 0} needed</span>{/if}
                    <span class="mono text-muted-foreground shrink-0 font-normal">{l.count}</span>
                  </div>
                {:else if l.row}
                  {@const r = l.row}
                  {@const on = r.key === shown}
                  {@const sure = owns(r)}
                  {@const maybe = !sure && maybeOwns(r)}
                  {@const hit = missionHit(data!, r, prefs.search, earnChans)}
                  {@const mine = sure ? owners(r).filter((o) => o.picked) : []}
                  {@const note = sortNote(r, mine)}
                  {@const lacking = maybeLacking(r)}
                  {@const how = EARN_SHORT[earnId(earnFor(r, earnChans))]!}
                  <!-- svelte-ignore a11y_click_events_have_key_events -->
                  <div
                    role="treeitem"
                    data-line={l.id}
                    aria-level={l.level}
                    aria-setsize={l.size}
                    aria-posinset={l.pos}
                    aria-selected={on}
                    tabindex={l.id === tabId ? 0 : -1}
                    class={cn(
                      'border-border/50 focus-visible:ring-ring/60 grid h-full cursor-pointer grid-cols-[minmax(0,1fr)_auto] content-center gap-x-2 border-b pr-2.5 outline-none select-none focus-visible:ring-2 focus-visible:ring-inset',
                      l.level === 2 ? 'pl-7' : 'pl-2.5',
                      on ? 'bg-primary/15 text-foreground' : 'hover:bg-muted',
                    )}
                    onclick={() => {
                      focusId = l.id;
                      choose(r.key);
                      if (stacked()) detailEl?.scrollIntoView({ block: 'start', behavior: 'smooth' });
                    }}
                    onfocus={() => (focusId = l.id)}
                  >
                    <span class={cn('min-w-0 truncate text-[13px]', on && 'font-medium')} title={r.name}>{r.name}</span>
                    <span class="flex shrink-0 items-center justify-end gap-1 text-[11px]">
                      {#if lacking.length}
                        <span class="text-info inline-flex" title={`Maybe owned by ${lacking.map((o) => o.name).join(', ')}: an owned name of theirs could be this blueprint or another one`}
                          ><CircleHelp class="size-3.5" aria-hidden="true" /><span class="sr-only">Maybe owned by {lacking.map((o) => o.name).join(', ')}</span></span
                        >
                      {/if}
                      {#if sure}
                        {#if scopeAll}{#each [...new Set(mine.flatMap((o) => o.channels))] as c (c)}<ChannelBadge channel={c} variant="dot" title={`Owned on ${c}`} />{/each}{/if}
                        <CircleCheck class="text-success size-3.5" aria-hidden="true" /><span class="sr-only">Owned{scopeAll ? ` on ${[...new Set(mine.flatMap((o) => o.channels))].join(', ')}` : ''}</span>
                      {:else if maybe}
                        <CircleHelp class="text-info size-3.5" aria-hidden="true" /><span class="text-info">Maybe</span>
                      {/if}
                    </span>
                    <span class="text-muted-foreground min-w-0 truncate text-[11px]" title={hit ? `Awarded by ${hit}` : [note, rowMeta(r)].filter(Boolean).join(' · ')}>
                      {#if hit}<span class="text-foreground/80">via {hit}</span>{:else}{#if note}<span class="text-foreground/80">{note}</span> · {/if}{rowMeta(r)}{/if}
                    </span>
                    <span class={cn('shrink-0 text-right text-[11px]', how.cls)}>{how.label}</span>
                  </div>
                {/if}
              {/snippet}
            </VirtualList>
          </div>
        {/if}
      </section>

      <!-- The detail -->
      <!-- Not aria-live: selection follows the keyboard, and each treeitem already says its name. -->
      <section bind:this={detailEl} class="bg-card grid min-w-0 scroll-mt-2 content-start gap-4 rounded-lg border p-3.5" aria-labelledby="bp-detail-title" aria-busy={!v}>
        {#if !v}
          <div class="grid gap-2" aria-label="Loading"><Skeleton class="h-6 w-1/2" /><Skeleton class="h-4 w-2/3" /><Skeleton class="h-24 w-full" /></div>
        {:else if !cur}
          <p class="text-muted-foreground py-8 text-center text-[12.5px]">{lines.length ? 'Pick a blueprint to see who owns it and the missions that award it.' : 'Nothing to show: no blueprint is listed.'}</p>
        {:else}
          {@const r = cur}
          {@const own = owners(r)}
          {@const mine = own.filter((o) => o.picked)}
          {@const maybe = owners(r, r.maybe).filter((o) => o.picked && !own.some((x) => x.id === o.id))}
          {@const lacking = maybeLacking(r)}
          <header class="grid gap-1">
            <div class="flex flex-wrap items-center gap-2">
              {#if own.some((o) => o.favorite)}<Star class="text-accent-2 size-4" aria-label="Favourite" />{/if}
              <h2 id="bp-detail-title" class="text-[16px] font-semibold">{r.name}</h2>
              {#if mine.length}<ToneBadge tone="success" label="Owned" />{:else if maybe.length}<ToneBadge tone="info" label="Maybe owned" hint="An owned name could be this blueprint or another one" />{:else}<ToneBadge tone="muted" label="Not owned" />{/if}
              {#each lacking as o (o.id)}<ToneBadge tone="info" label={`Maybe owned by ${o.name}`} hint={`Missing for ${o.name}, but an owned name of theirs could be this blueprint or another one`} />{/each}
              {#if r.record === null && r.candidates.length}<ToneBadge tone="warning" label="Ambiguous" hint={`This name could be ${r.candidates.length} blueprints; none is marked owned`} />{/if}
              {#if r.record === null && !r.candidates.length}<ToneBadge tone="muted" label="Not in build" hint="No blueprint of the read builds has this name" />{/if}
              {#each onlyIn(r) as c (c)}<ChannelBadge channel={c} variant="badge" title={`Only in ${c}'s build`} />{/each}
            </div>
            <p class="text-muted-foreground text-[12px]">{rowMeta(r)}</p>
            {#if r.record}<p class="mono text-muted-foreground truncate text-[10.5px]" title={r.record}>{r.record}</p>{/if}
            {#if inShutGroup}
              <p class="text-muted-foreground flex flex-wrap items-center gap-x-2 text-[12px]" role="note">
                <span>Its group is collapsed in the list.</span>
                <button type="button" class="text-primary underline-offset-2 hover:underline" onclick={revealInList}>Expand it</button>
              </p>
            {:else if !inList}
              <p class="text-muted-foreground flex flex-wrap items-center gap-x-2 text-[12px]" role="note">
                <span>Not in the list right now ({mode === 'owned' ? 'Owned, ' : ''}the search or a filter hides it).</span>
                <button type="button" class="text-primary underline-offset-2 hover:underline" onclick={revealInList}>Show it in All blueprints</button>
              </p>
            {/if}
          </header>

          {#if r.record === null && r.candidates.length}
            <div class="grid gap-1 text-[12px]">
              <h3 class="text-muted-foreground text-[11.5px] font-medium tracking-wide uppercase">Could be</h3>
              <ul class="grid gap-0.5">
                {#each r.candidates as k (k)}
                  <li>
                    {#if byKey.has(k)}<button type="button" class="text-primary focus-visible:ring-ring/60 rounded-sm text-left underline-offset-2 outline-none hover:underline focus-visible:ring-2" onclick={() => jump(k)}>{candText(k)}</button>{:else}{candText(k)}{/if}
                  </li>
                {/each}
              </ul>
            </div>
          {/if}

          <div class="grid gap-1.5 text-[12.5px]">
            <h3 class="text-muted-foreground text-[11.5px] font-medium tracking-wide uppercase">Owned by</h3>
            {#if own.length || maybe.length}
              <ul class="grid gap-1">
                {#each own as o (o.id)}
                  <li class={cn('flex flex-wrap items-center gap-x-2 gap-y-0.5', !o.picked && 'text-muted-foreground')}>
                    <span class="font-medium">{o.name}</span>
                    {#if scopeAll}{#each o.channels as c (c)}<ChannelBadge channel={c} />{/each}{/if}
                    <span class="text-muted-foreground text-[12px]">{[o.sources.map(sourceText).join(', '), o.acquired ? `since ${fmtDate(o.acquired)}` : null].filter(Boolean).join(' · ')}</span>
                  </li>
                {/each}
                {#each maybe as o (o.id)}
                  <li class="text-muted-foreground flex flex-wrap items-center gap-x-2">
                    <span>Maybe {o.name}</span>
                    {#if scopeAll}{#each o.channels as c (c)}<ChannelBadge channel={c} />{/each}{/if}
                    <span class="text-[12px]">an owned name of theirs could be this blueprint or another one</span>
                  </li>
                {/each}
              </ul>
            {:else}
              <p class="text-muted-foreground">{prefs.character.length ? `Not owned by ${whose}` : 'None of your characters owns it'}{scopeAll ? '' : ` on ${target.channel}`}.</p>
            {/if}
          </div>

          <div class="grid gap-2">
            <div class="flex flex-wrap items-baseline gap-x-2">
              <h3 class="text-muted-foreground text-[11.5px] font-medium tracking-wide uppercase">Missions that award it</h3>
              {#if sections && sections.length}<span class="text-muted-foreground text-[12px]">{earnSummary(sections)}</span>{/if}
            </div>
            {#if sections === null}
              <p class="text-muted-foreground text-[12.5px]">{r.record === null ? 'Not known: this name is not one blueprint of the build.' : 'Not known yet: the contracts of this build have not been read (only a local read of the game data has them). Apply, or a dry run, reads them.'}</p>
            {:else if !sections.length}
              <p class="text-muted-foreground text-[12.5px]">No mission awards this blueprint{scopeAll ? '' : ` on ${target.channel}`}. It comes from somewhere else (a shop, a starter set or an event, for example).</p>
            {:else}
              {#each sections as s (s.award)}
                {@const t = AWARD_TEXT[s.award]}
                <section class="grid gap-1.5" aria-label={`${t.title}: ${s.entries.length} mission${s.entries.length === 1 ? '' : 's'}`}>
                  <div class="flex flex-wrap items-center gap-2">
                    <ToneBadge tone={t.tone} label={t.title} />
                    <span class="text-muted-foreground text-[12px]">{t.text}</span>
                  </div>
                  <ul class="grid gap-2">
                    {#each s.entries as x, k (`${x.earn.mission}/${k}`)}
                      {@const m = x.mission}
                      <li class="bg-muted/20 grid gap-1 rounded-md border px-3 py-2 text-[12.5px]">
                        {#if m}
                          {@const sibs = siblings(missionsBy, x.earn.mission, r.key, earnChans, (key) => byKey.get(key))}
                          {@const sk = `${r.key}/${x.earn.mission}`}
                          <div class="flex flex-wrap items-center gap-x-2 gap-y-0.5">
                            <span class={cn('font-medium', m.title === null && 'mono text-[12px]')} title={m.title ? m.record : 'No readable title in this build'}>{missionTitle(m)}</span>
                            {#if s.award === 'guaranteed-pool'}<span class="text-muted-foreground text-[12px]">1 of {x.earn.pool}</span>{/if}
                            {#if scopeAll && x.earn.channels.length < readChannels.length}{#each x.earn.channels as c (c)}<ChannelBadge channel={c} variant="badge" title={`In ${c}'s build`} />{/each}{/if}
                            {#if devOn}
                              <button
                                type="button"
                                class="text-primary focus-visible:ring-ring/60 ml-auto inline-flex items-center gap-1 rounded-sm text-[11.5px] underline-offset-2 outline-none hover:underline focus-visible:ring-2"
                                title="Search the Explorer for {m.generator}"
                                onclick={() => findMission(m.generator)}>Find in Explorer<ExternalLink class="size-3 shrink-0" aria-hidden="true" /></button
                              >
                            {/if}
                          </div>
                          <dl class="text-muted-foreground flex flex-wrap gap-x-3 gap-y-0.5 text-[12px]">
                            {#each missionFacts(m) as f (f.label)}<div class="flex gap-1"><dt>{f.label}:</dt><dd class="text-foreground/90 m-0">{f.value}</dd></div>{/each}
                          </dl>
                          <p class="text-muted-foreground text-[12px]">{oddsText(x.earn, m.contracts)}</p>
                          {#if sibs.length}
                            {@const open = moreSibs[sk] || sibs.length <= SIB_MAX + 1}
                            <div class="flex flex-wrap items-center gap-1.5 pt-0.5 text-[12px]">
                              <span class="text-muted-foreground">Also awards</span>
                              {#each open ? sibs : sibs.slice(0, SIB_MAX) as b (b.key)}
                                {@const have = byKey.get(b.key) ? owns(byKey.get(b.key)!) : false}
                                <button
                                  type="button"
                                  class="border-border hover:bg-muted focus-visible:ring-ring/60 inline-flex h-6 items-center gap-1 rounded-full border px-2 outline-none focus-visible:ring-2"
                                  title={`${b.name}: ${AWARD_TEXT[b.award].short}${have ? ', owned' : ''}`}
                                  onclick={() => jump(b.key)}
                                >
                                  {#if have}<CircleCheck class="text-success size-3" aria-hidden="true" /><span class="sr-only">Owned:</span>{/if}
                                  <span>{b.name}</span>
                                </button>
                              {/each}
                              {#if !open}
                                <button type="button" class="text-primary underline-offset-2 hover:underline" onclick={() => (moreSibs = { ...moreSibs, [sk]: true })}>+{sibs.length - SIB_MAX} more</button>
                              {/if}
                            </div>
                          {/if}
                        {:else}
                          <span class="text-muted-foreground">A mission this list does not have (reload the page).</span>
                        {/if}
                      </li>
                    {/each}
                  </ul>
                </section>
              {/each}
            {/if}
          </div>
        {/if}
      </section>
    </div>
  {/if}
</div>
