<script lang="ts">
  /**
   * Diff (addendum 7.6, 7.8): pick A and B among the dataset sources (two builds, a channel's
   * current build and an older one kept in the dataset cache, two downloaded published LIVE
   * builds, two folders, or a folder against this build), then a summary per table (added / removed / changed /
   * same, largest first; tables on one side marked), the records of the picked table (changed
   * first; filter by state and by changed field; identity column override) and the field diff
   * of the picked record (old ► new, numbers with delta and percent). F6 cycles the panes.
   * Records are titled with the item's display name and fields read as names, text and numbers
   * with units on both sides, grouped by item (7.14); "Show IDs" switches back to raw ids, and
   * the record filter matches names and ids. A group tree on the left (addendum 7.15) groups
   * the changed records by dataset, table and the table's default grouping (readable labels),
   * with added / removed / changed counts; picking a node filters the tables and records.
   * The records list is windowed (only the rows in view are drawn), so "Load more" stays smooth.
   */
  import { tick, untrack } from 'svelte';
  import GitCompare from '@lucide/svelte/icons/git-compare';
  import Sheet_ from '@lucide/svelte/icons/sheet';
  import ListTree from '@lucide/svelte/icons/list-tree';
  import PanelLeftClose from '@lucide/svelte/icons/panel-left-close';
  import PanelLeftOpen from '@lucide/svelte/icons/panel-left-open';
  import DataTree from '@/components/dev/DataTree.svelte';
  import { keys, pickDiffBy, readPref, writePref } from '@/lib/datatree';
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import { Button } from '@/components/ui/button';
  import { Skeleton } from '@/components/ui/skeleton';
  import SelectField from '@/components/common/SelectField.svelte';
  import Segmented from '@/components/common/Segmented.svelte';
  import ErrorState from '@/components/common/ErrorState.svelte';
  import FullEmpty from '@/components/common/FullEmpty.svelte';
  import Empty from '@/components/common/Empty.svelte';
  import JobProgress from '@/components/common/JobProgress.svelte';
  import Copy from '@lucide/svelte/icons/copy';
  import Search from '@lucide/svelte/icons/search';
  import { Input } from '@/components/ui/input';
  import ShowIdsToggle from '@/components/dev/ShowIdsToggle.svelte';
  import { changeMatches, changeTexts, groupChanges, linksAt, titled } from '@/lib/readable';
  import { dev } from '@/lib/stores/dev.svelte';
  import { toast } from '@/lib/stores/toast.svelte';
  import { devApi, type DevDiffRecords, type DevDiffSummary, type DevFieldDiff, type DevSource, type DumpRelease, type DiffGroupBy, type DiffGroupPick, type DiffSearchHit, type DiffTable, type GroupPage, type RowLink, type RecordState } from '@/lib/contract/dev';
  import { toContractError, type ContractError } from '@/lib/contract/client';
  import { app } from '@/lib/stores/app.svelte';
  import { int } from '@/lib/format';
  import { cn } from '@/lib/utils';
  import { guard } from '@/lib/loadstate';
  import { revealTop, windowRange } from '@/lib/virtual';
  import { dumpId, fetchCount, fetchTag, keepPair, pickOptions } from '@/lib/diffpick';

  const target = $derived(app.target);
  const tkey = $derived(app.targetKey);
  let sources = $state<DevSource[]>([]);
  let a = $state<string | null>(null);
  let b = $state<string | null>(null);
  let summary = $state<DevDiffSummary | null>(null);
  let error = $state<ContractError | null>(null);
  let running = $state(false);

  // A channel switch (or a download, which lists the sources again) drops the answers still
  // coming for the load before.
  const mount = guard();
  /** Sources, the last comparison and the published LIVE builds of the current channel. */
  async function load() {
    const live = mount.next();
    if (!target) return;
    const t = $state.snapshot(target);
    try {
      const got = (await devApi.sources(t)).filter((s) => s.state === 'ready');
      if (!live()) return;
      sources = got;
      // First visit: the channel's previous cached build → its current one, when kept. A
      // pick no longer listed (an older cached build pruned since) is picked afresh.
      ({ a, b } = keepPair(got, t.channel, { a, b }));
      const sum = await devApi.diffSummary(t).catch(() => null);
      if (!live()) return;
      summary = sum;
      if (summary) ({ a, b } = keepPair(got, t.channel, { a: summary.a, b: summary.b }));
      const rel = await devApi.dumpReleases(t).catch(() => null);
      if (!live()) return;
      releases = Array.isArray(rel?.releases) ? rel.releases : [];
    } catch (e) {
      if (live()) error = toContractError(e);
    }
  }
  $effect(() => {
    void tkey;
    untrack(() => void load());
  });
  // Published LIVE builds (github.com/voidput/sc-gamedata-dumps) not downloaded yet are offered
  // in both pickers while the Network switch is on: picking one downloads it, then selects it.
  const dumpsOn = $derived(!!app.settings?.network.published_dumps);
  let releases = $state<DumpRelease[]>([]);
  let fetching = $state<string | null>(null);
  const options = $derived(pickOptions(sources, releases, dumpsOn));
  const toFetch = $derived(fetchCount(options));
  /** The comparison on screen, dropped when the backend no longer holds it (a download clears it). */
  function dropComparison() {
    summary = null;
    error = null;
    picked = null;
    records = null;
    field = null;
    dnode = null;
    dopen = [];
    recGroup = null;
  }
  async function pick(side: 'a' | 'b', v: string | null) {
    const tag = fetchTag(v);
    if (tag === null) {
      if (side === 'a') a = v;
      else b = v;
      return;
    }
    if (!target || fetching) return;
    fetching = tag;
    const key = app.targetKey;
    // A pick made by hand on this side while the download runs wins over the download.
    const before = side === 'a' ? a : b;
    try {
      await devApi.downloadDump({ target: $state.snapshot(target), tag });
      toast('success', `Downloaded LIVE ${tag}`, 'Checked by checksum; kept on this computer for Diff.');
    } catch (e) {
      toast('error', `Could not download LIVE ${tag}`, toContractError(e).message);
      return;
    } finally {
      fetching = null;
    }
    // The backend dropped its comparison; the build is a source of every channel now. After a
    // channel switch only the list is read again (the new channel's A and B stay as picked).
    dropComparison();
    if (app.targetKey === key && (side === 'a' ? a : b) === before) {
      if (side === 'a') a = dumpId(tag);
      else b = dumpId(tag);
    }
    await load();
  }
  async function compare() {
    if (!target || !a || !b) return;
    running = true;
    picked = null;
    records = null;
    field = null;
    dnode = null;
    dopen = [];
    recGroup = null;
    try {
      summary = await devApi.diff({ target: $state.snapshot(target), a, b });
      error = null;
      const firstChanged = summary.tables.find((t) => t.added + t.removed + t.changed > 0);
      if (firstChanged) void pickTable(firstChanged, null, false, true);
    } catch (e) {
      error = toContractError(e);
    } finally {
      running = false;
    }
  }

  // --- Records of the picked table --------------------------------------------------------
  const tableRev = (t: DiffTable) => JSON.stringify([t.dataset, t.table, t.identity, t.added, t.removed, t.changed, t.same]);
  let picked = $state<DiffTable | null>(null);
  let records = $state<DevDiffRecords | null>(null);
  let stateFilter = $state<'all' | RecordState>('all');
  let fieldFilter = $state<string>('');
  let identity = $state<string | null>(null);
  let recQuery = $state('');
  let recQueryDebounced = $state('');
  $effect(() => {
    const q = recQuery;
    const t = setTimeout(() => (recQueryDebounced = q.trim()), 200);
    return () => clearTimeout(t);
  });
  let recError = $state<ContractError | null>(null);
  let loadingMore = $state(false);
  // Each new query bumps this, so a page that lands after a filter change is dropped.
  let recSeq = 0;
  const PAGE = 500;
  /** Fixed record row height (two lines), so the list can be windowed. */
  const DROW = 46;
  let recScroller = $state<HTMLElement | null>(null);
  let recTop = $state(0);
  let recH = $state(400);
  const recRange = $derived(windowRange(recTop, recH, DROW, records?.records.length ?? 0));
  /** Scroll the records list so row `i` shows (it may not be drawn yet). */
  async function revealRec(i: number) {
    await tick();
    if (!recScroller) return;
    const t = revealTop(i, DROW, recScroller.scrollTop, recScroller.clientHeight);
    if (t !== null) recTop = recScroller.scrollTop = t;
  }
  async function loadRecords(more = false) {
    if (!target || !picked) return;
    const seq = more ? recSeq : ++recSeq;
    const offset = more && records ? records.records.length : 0;
    if (more) loadingMore = true;
    try {
      const page = await devApi.diffRecords({
        target: $state.snapshot(target),
        dataset: picked.dataset,
        table: picked.table,
        state: stateFilter === 'all' ? null : stateFilter,
        field: fieldFilter || null,
        identity,
        query: recQueryDebounced || null,
        offset,
        limit: PAGE,
        group: recGroup ? { ...recGroup } : null,
      });
      if (seq !== recSeq) return;
      records = more && records ? { ...page, records: [...records.records, ...page.records] } : page;
      if (!more) {
        recTop = 0;
        if (recScroller) recScroller.scrollTop = 0;
      }
      recError = null;
      // A 'Match by' change re-diffs this table on the backend: keep its Tables row current.
      if (summary && !more) {
        const i = summary.tables.findIndex((t) => t.dataset === page.summary.dataset && t.table === page.summary.table);
        if (i >= 0 && tableRev(summary.tables[i]!) !== tableRev(page.summary)) summary.tables[i] = page.summary;
      }
    } catch (e) {
      if (seq === recSeq) recError = toContractError(e);
    } finally {
      if (more) loadingMore = false;
    }
  }
  // --- Search across all tables -----------------------------------------------------------
  let allQuery = $state('');
  let allHits = $state<{ q: string; hits: DiffSearchHit[]; total: number } | null>(null);
  let allError = $state<ContractError | null>(null);
  let allBusy = $state(false);
  const SEARCH_LIMIT = 100;
  $effect(() => {
    const q = allQuery.trim();
    const tgt = target;
    void summary;
    if (q.length < 2 || !tgt) {
      allHits = null;
      allError = null;
      return;
    }
    let live = true;
    const t = setTimeout(async () => {
      allBusy = true;
      try {
        const r = await devApi.diffSearch({ target: $state.snapshot(tgt), query: q, state: null, limit: SEARCH_LIMIT });
        if (live) {
          allHits = { q, hits: r.hits, total: r.total };
          allError = null;
        }
      } catch (e) {
        if (live) allError = toContractError(e);
      } finally {
        if (live) allBusy = false;
      }
    }, 250);
    return () => {
      live = false;
      clearTimeout(t);
    };
  });
  /** Open a record of any table: its table, its records filtered by `query`, the record. */
  async function openRecordIn(dataset: string, table: string, id: string, query: string) {
    const t = summary?.tables.find((x) => x.dataset === dataset && x.table === table);
    if (!t || !target) return false;
    await pickTable(t);
    recQuery = query;
    recQueryDebounced = query;
    await loadRecords();
    recActive = Math.max(0, records?.records.findIndex((r) => r.id === id) ?? 0);
    void revealRec(recActive);
    const seq = ++fseq;
    try {
      const got = await devApi.diffRecord({ target: $state.snapshot(target), dataset, table, id, identity });
      if (seq === fseq) field = got;
      return true;
    } catch {
      return false;
    }
  }
  // Hand-offs from Datasets ("Show changes in Diff").
  $effect(() => {
    void dev.seq;
    const p = dev.pendingDiff;
    if (!p || !summary) return;
    untrack(async () => {
      dev.pendingDiff = null;
      allQuery = '';
      if (!(await openRecordIn(p.dataset, p.table, p.id, p.id))) toast('info', 'No changes for this row', `${p.table} · ${p.id} is the same in ${label(summary!.a)} and ${label(summary!.b)}.`);
    });
  });
  /** The picked record's row in Datasets (B's, A's for a removed record). */
  function openInDatasets(id: string) {
    const r = records?.records.find((x) => x.id === id);
    if (!r || !summary || !picked) return;
    const at = r.b !== null ? { source: summary.b, row: r.b } : r.a !== null ? { source: summary.a, row: r.a } : null;
    if (!at) return;
    dev.openRow({ ...at, dataset: picked.dataset, table: picked.table }, () => app.go('datasets'));
  }
  /** A row the record names: its own changes when it changed, else its row in Datasets. */
  async function followLink(k: RowLink) {
    if (!picked) return;
    const ds = picked.dataset;
    if (k.diff_id !== null) {
      await openRecordIn(ds, k.table, k.diff_id, k.diff_id);
      return;
    }
    if (k.source !== null) dev.openRow({ source: k.source, dataset: ds, table: k.table, row: k.row }, () => app.go('datasets'));
  }

  /** Open a hit: its table, its records filtered by the search, the record itself. */
  async function openHit(h: DiffSearchHit) {
    const t = summary?.tables.find((x) => x.dataset === h.dataset && x.table === h.table);
    if (!t) return;
    const q = allHits?.q ?? '';
    await pickTable(t);
    recQuery = q;
    recQueryDebounced = q;
    await loadRecords();
    recActive = Math.max(0, records?.records.findIndex((r) => r.id === h.record.id) ?? 0);
    void revealRec(recActive);
    await pickRecord(h.record.id);
  }

  /** `autoFirst`: show the first record's changes too (a plain pick, not a jump to one record). */
  async function pickTable(t: DiffTable, group: DiffGroupPick | null = null, fromTree = false, autoFirst = false) {
    recGroup = group;
    if (!fromTree) dnode = JSON.stringify([t.dataset, t.table]);
    picked = t;
    tableActive = Math.max(0, shownTables.findIndex((x) => x.dataset === t.dataset && x.table === t.table));
    stateFilter = 'all';
    fieldFilter = '';
    identity = null;
    recQuery = '';
    recQueryDebounced = '';
    field = null;
    await loadRecords();
    if (autoFirst) pickFirstRecord();
  }
  /** Picks the first listed record while none is shown. */
  function pickFirstRecord() {
    const first = records?.records[0];
    if (field || !first) return;
    recActive = 0;
    void pickRecord(first.id);
  }
  $effect(() => {
    void stateFilter;
    void fieldFilter;
    void identity;
    void recQueryDebounced;
    untrack(() => void loadRecords());
  });

  // --- Group tree (addendum 7.15) -------------------------------------------------------
  const DIFF_BY = 'starorg.dev.diff.groupby';
  let diffBy = $state<DiffGroupBy>(pickDiffBy(readPref(DIFF_BY)));
  let dnode = $state<string | null>(null);
  let dopen = $state<string[]>([]);
  let dgroups = $state<GroupPage | null>(null);
  let recGroup = $state<DiffGroupPick | null>(null);
  /** Records pane width beside the field changes (drag or arrow keys on the divider; double-click resets). */
  const REC_W = 'starorg.dev.diff.records.width';
  const REC_MIN = 260;
  const REC_DEFAULT = 420;
  let recW = $state(Math.max(REC_MIN, Number(readPref(REC_W)) || REC_DEFAULT));
  $effect(() => writePref(REC_W, String(Math.round(recW))));
  let pairEl = $state<HTMLElement | null>(null);
  /** Leave the field table at least 320 px. */
  const recMax = () => Math.max(REC_MIN, (pairEl?.clientWidth ?? 1200) - 320);
  const setRecW = (w: number) => (recW = Math.min(recMax(), Math.max(REC_MIN, w)));
  let recDrag: { x: number; w: number } | null = null;
  function recKey(e: KeyboardEvent) {
    const d = e.key === 'ArrowLeft' ? -16 : e.key === 'ArrowRight' ? 16 : 0;
    if (e.key === 'Home') setRecW(REC_MIN);
    else if (e.key === 'End') setRecW(recMax());
    else if (d) setRecW(recW + d);
    else return;
    e.preventDefault();
  }
  let railed = $state(readPref('starorg.dev.difftree.railed') === '1');
  $effect(() => writePref('starorg.dev.difftree.railed', railed ? '1' : '0'));
  const diffByOptions: { id: DiffGroupBy; label: string }[] = [
    { id: 'auto', label: 'Table › type…' },
    { id: 'folders', label: 'Table › path folders' },
    { id: 'tables', label: 'Tables only' },
  ];
  function setDiffBy(v: DiffGroupBy) {
    diffBy = v;
    writePref(DIFF_BY, v);
    dopen = [];
    if (recGroup) void selectDiffNode(null);
  }
  let dseq = 0;
  /** The picked table's diff as the records reply last saw it; a 'Match by' change moves it. */
  const recRev = $derived(records ? tableRev(records.summary) : '');
  $effect(() => {
    const k = JSON.stringify([summary?.ms, summary?.a, summary?.b, summary?.tables.length, diffBy, dopen, recRev]);
    untrack(async () => {
      void k;
      const seq = ++dseq;
      if (!target || !summary) {
        dgroups = null;
        return;
      }
      try {
        const g = await devApi.diffGroups({ target: $state.snapshot(target), by: diffBy, open: [...dopen] });
        if (seq === dseq) dgroups = g;
      } catch {
        if (seq === dseq) dgroups = null;
      }
    });
  });
  /** The dataset the tree narrows the table list to. */
  const treeDataset = $derived.by(() => {
    const k = dnode === null ? null : keys(dnode);
    return k && k.length === 1 ? k[0] : null;
  });
  const shownTables = $derived((summary?.tables ?? []).filter((t) => treeDataset === null || t.dataset === treeDataset));
  async function selectDiffNode(id: string | null) {
    dnode = id;
    const k = id === null ? null : keys(id);
    if (!k || k.length < 2) {
      if (recGroup) {
        recGroup = null;
        await loadRecords();
      }
      return;
    }
    const t = summary?.tables.find((x) => x.dataset === k[0] && x.table === k[1]);
    if (!t) return;
    const group = k.length > 2 ? { by: diffBy, node: id! } : null;
    if (picked?.dataset === t.dataset && picked.table === t.table) {
      recGroup = group;
      field = null;
      await loadRecords();
      pickFirstRecord();
    } else await pickTable(t, group, true, true);
  }

  // --- Field diff --------------------------------------------------------------------------
  let field = $state<DevFieldDiff | null>(null);
  /** Filter on the picked record's field changes; kept while moving between records. */
  let fieldQuery = $state('');
  const shownChanges = $derived(field ? field.changes.filter((c) => changeMatches(c, fieldQuery, dev.showIds)) : []);
  /** Bumped by each record pick, so an earlier answer that lands late is dropped. */
  let fseq = 0;
  async function pickRecord(id: string) {
    if (!target || !picked) return;
    const seq = ++fseq;
    try {
      const got = await devApi.diffRecord({ target: $state.snapshot(target), dataset: picked.dataset, table: picked.table, id, identity });
      if (seq === fseq) field = got;
    } catch (e) {
      if (seq === fseq) recError = toContractError(e);
    }
  }
  const show = (v: unknown) => (v === null || v === undefined ? '—' : typeof v === 'string' ? JSON.stringify(v) : JSON.stringify(v));
  const pct = (p: number | null) => (p === null ? '' : ` (${p > 0 ? '+' : ''}${p.toFixed(1)} %)`);
  const delta = (d: number | null) => (d === null ? '' : `${d > 0 ? '+' : ''}${Number.isInteger(d) ? d : d.toFixed(3)}`);
  /** The comparison on screen is the one A and B name now: Compare steps back to outline. */
  const compared = $derived(!!summary && summary.a === a && summary.b === b && !running);
  const label = (id: string) => sources.find((s) => s.id === id)?.label ?? id;
  const deltaUnit = (d: number | null, unit: string | null) => (d === null ? '' : `${delta(d)}${unit && !dev.showIds ? ` ${unit}` : ''}`);
  async function copyId(text: string) {
    try {
      await navigator.clipboard.writeText(text);
      toast('success', 'Copied the id');
    } catch {
      toast('error', 'The clipboard is not available here');
    }
  }

  // Lists: arrows move, Enter picks.
  let tableActive = $state(0);
  let recActive = $state(0);
  function listKey(e: KeyboardEvent, n: number, cur: number, set: (i: number) => void, enter: (i: number) => void) {
    const map: Record<string, number> = { ArrowDown: cur + 1, ArrowUp: cur - 1, Home: 0, End: n - 1 };
    if (e.key in map) {
      e.preventDefault();
      const i = Math.max(0, Math.min(n - 1, map[e.key]!));
      set(i);
      (e.currentTarget as HTMLElement).querySelector<HTMLElement>(`[data-i="${i}"]`)?.scrollIntoView({ block: 'nearest' });
    } else if (e.key === 'Enter') {
      e.preventDefault();
      enter(cur);
    }
  }
  let rootEl = $state<HTMLElement | null>(null);
  function onF6(e: KeyboardEvent) {
    if (e.key !== 'F6' || !rootEl) return;
    const stops = [...rootEl.querySelectorAll<HTMLElement>('[data-stop]')].filter((x) => x.offsetParent !== null);
    if (!stops.length) return;
    e.preventDefault();
    const at = stops.findIndex((x) => x.contains(document.activeElement));
    const to = stops[at < 0 ? 0 : (at + (e.shiftKey ? stops.length - 1 : 1)) % stops.length]!;
    // The group tree's stop is its focused item.
    (to.querySelector<HTMLElement>('[role=treeitem][tabindex="0"]') ?? to).focus({ preventScroll: true });
  }
</script>

{#if !target}
  <FullEmpty icon={GitCompare} title="No channel">Pick a game channel first.</FullEmpty>
{:else}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div bind:this={rootEl} class="flex h-full min-h-[420px] flex-col gap-3" onkeydown={onF6}>
    <div class="flex flex-wrap items-center gap-2" data-stop tabindex="-1">
      <span class="text-[12.5px] font-medium">A</span>
      <SelectField ariaLabel="Source A" size="default" {options} value={a} placeholder="Source…" onchange={(v) => void pick('a', v)} class="min-w-44 text-[13px]" />
      <ArrowRight class="text-muted-foreground size-4" aria-hidden="true" />
      <span class="text-[12.5px] font-medium">B</span>
      <SelectField ariaLabel="Source B" size="default" {options} value={b} placeholder="Source…" onchange={(v) => void pick('b', v)} class="min-w-44 text-[13px]" />
      <Button variant={compared ? 'outline' : 'default'} class="text-[13px]" disabled={!a || !b || a === b || running} onclick={() => void compare()}><GitCompare aria-hidden="true" /> {running ? 'Comparing…' : 'Compare'}</Button>
      {#if app.job?.kind === 'dev'}<JobProgress job={app.job} compact />{/if}
      {#if fetching}<span class="text-muted-foreground text-[12px]" role="status">Downloading LIVE {fetching}…</span>{/if}
      <span class="flex-1"></span>
      <ShowIdsToggle />
      {#if summary}<span class="text-muted-foreground text-[12px]">{label(summary.a)} → {label(summary.b)} · {int(summary.tables.length)} tables · {summary.ms} ms</span>{/if}
    </div>
    {#if sources.length < 2}
      <p class="text-muted-foreground text-[12.5px]">Two sources are needed: read another channel's game data (Apply or Preview changes), use WHERE TO GET again after a game update (the build before stays in the cache), download two published LIVE builds, or add a dataset folder on the Datasets screen.</p>
    {/if}
    {#if !dumpsOn}
      <p class="text-muted-foreground text-[12.5px]">
        Older LIVE builds can be downloaded from GitHub and compared here: turn on "Download published LIVE builds for Diff" in
        <button type="button" class="hover:text-foreground underline underline-offset-2" onclick={() => ((app.settingsSection = 'network'), app.go('settings'))}>Settings &gt; Network</button>.
      </p>
    {:else if toFetch}
      <p class="text-muted-foreground text-[12.5px]">The A and B lists also hold {toFetch} published LIVE {toFetch === 1 ? 'build' : 'builds'} from GitHub: picking one downloads it first.</p>
    {/if}
    {#if error}
      <ErrorState title="Could not compare" {error} />
    {:else if !summary}
      <FullEmpty icon={GitCompare} title="Pick A and B">Two builds (LIVE against PTU), an old LIVE build against a new one (published builds are in the A and B lists), two folders, or a folder against this build. Envelope fields like _extracted never count as a change.</FullEmpty>
    {:else}
      <div class="flex min-h-0 flex-1 gap-3">
        {#if railed}
          <div data-stop tabindex="-1" class="bg-card flex w-9 shrink-0 flex-col items-center rounded-lg border py-1">
            <Button variant="ghost" size="icon-sm" aria-label="Show groups" title="Show groups" onclick={() => (railed = false)}>
              <PanelLeftOpen aria-hidden="true" />
            </Button>
            <ListTree class="text-muted-foreground mt-2 size-4" aria-hidden="true" />
            {#if dnode !== null}<span class="bg-primary mt-1 size-1.5 rounded-full" title="A group is picked" aria-hidden="true"></span>{/if}
          </div>
        {:else}
          <aside class="bg-card flex w-44 shrink-0 flex-col overflow-hidden rounded-lg border xl:w-60" aria-label="Groups" data-stop tabindex="-1">
            <div class="flex h-9 items-center gap-1 border-b pr-1 pl-3">
              <h2 class="eyebrow text-muted-foreground flex-1">Groups</h2>
              <Button variant="ghost" size="icon-xs" aria-label="Hide groups" title="Hide groups" onclick={() => (railed = true)}>
                <PanelLeftClose aria-hidden="true" />
              </Button>
            </div>
            <div class="border-b p-1.5">
              <SelectField ariaLabel="Group changes by" options={diffByOptions} value={diffBy} onchange={setDiffBy} class="w-full" />
            </div>
            {#if !dgroups}
              <div class="grid gap-1 p-2">{#each { length: 6 } as _, i (i)}<Skeleton class="h-6 w-full" />{/each}</div>
            {:else if !dgroups.nodes.length}
              <Empty class="px-3 text-[12px]">Nothing differs.</Empty>
            {:else}
              <DataTree nodes={dgroups.nodes} total={dgroups.total} selected={dnode} onselect={(id) => void selectDiffNode(id)} bind:open={dopen} label="Changed records by group" allLabel="All changes" unit="records" class="flex-1 px-1" />
            {/if}
          </aside>
        {/if}
        <div class="flex min-w-0 flex-1 flex-col gap-3">
          <div class="flex items-center gap-2">
            <div class="relative max-w-md flex-1">
              <Search class="text-muted-foreground pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2" aria-hidden="true" />
              <Input
                type="search"
                aria-label="Search all tables by name or id"
                placeholder="Search all tables: Tiburon, Medusa, an id…"
                class="h-8 pl-8 text-[13px]"
                bind:value={allQuery}
                onkeydown={(e: KeyboardEvent) => {
                  if (e.key === 'Escape') allQuery = '';
                  else if (e.key === 'Enter' && allHits?.hits[0]) void openHit(allHits.hits[0]);
                }}
              />
            </div>
            {#if allQuery.trim().length >= 2}
              <span class="text-muted-foreground text-[12px]" aria-live="polite">{allBusy && !allHits ? 'Searching…' : allHits ? `${int(allHits.total)} ${allHits.total === 1 ? 'match' : 'matches'}${allHits.total > allHits.hits.length ? ` (first ${int(allHits.hits.length)})` : ''}` : ''}</span>
            {/if}
          </div>
          {#if allQuery.trim().length >= 2}
            <section class="bg-card max-h-[38%] min-h-24 shrink-0 overflow-auto rounded-lg border" aria-label="Search results">
              {#if allError}
                <div class="p-2"><ErrorState title="Search failed" error={allError} /></div>
              {:else if allHits && !allHits.hits.length}
                <Empty class="px-3 text-[12.5px]">
                  No changed record in any table matches “{allHits.q}”.
                  {#snippet action()}<Button variant="outline" size="sm" onclick={() => (allQuery = '')}>Clear search</Button>{/snippet}
                </Empty>
              {:else if allHits}
                <ul class="divide-border/60 divide-y" role="list">
                  {#each allHits.hits as h (h.dataset + '/' + h.table + '/' + h.record.id + h.record.state)}
                    {@const t = titled(h.record.id, h.record.label, dev.showIds)}
                    <li>
                      <button type="button" class="hover:bg-accent/60 grid w-full gap-0.5 px-3 py-1.5 text-left" onclick={() => void openHit(h)} title={h.record.label ? `${h.record.label}\n${h.record.id}` : h.record.id}>
                        <span class="flex min-w-0 items-baseline gap-2">
                          <span class={cn('shrink-0 rounded px-1 text-[10.5px] font-semibold uppercase', h.record.state === 'added' ? 'bg-success/15 text-success' : h.record.state === 'removed' ? 'bg-destructive/15 text-destructive' : 'bg-warning/15 text-warning')}>{h.record.state}</span>
                          <span class={cn('min-w-0 truncate text-[12px]', !t.secondary && 'mono', t.secondary && 'font-medium')}>{t.primary}</span>
                          <span class="text-muted-foreground mono ml-auto shrink-0 text-[11px]">{h.table}</span>
                        </span>
                        <span class="text-muted-foreground mono truncate text-[10.5px]">{h.dataset} · {h.record.id}</span>
                      </button>
                    </li>
                  {/each}
                </ul>
              {:else}
                <div class="grid gap-1 p-2">{#each { length: 4 } as _, i (i)}<Skeleton class="h-6 w-full" />{/each}</div>
              {/if}
            </section>
          {:else}
          <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
          <div
            role="listbox"
            aria-label="Tables"
            tabindex="0"
            data-stop
            aria-activedescendant="dt-row-{tableActive}"
            class="bg-card focus-visible:ring-ring/60 max-h-[38%] min-h-24 shrink-0 overflow-auto rounded-lg border outline-none focus-visible:ring-2"
            onkeydown={(e) => listKey(e, shownTables.length, tableActive, (i) => (tableActive = i), (i) => void pickTable(shownTables[i]!, null, false, true))}
          >
            <div class="text-muted-foreground bg-card sticky top-0 grid grid-cols-[minmax(0,1.4fr)_minmax(0,1fr)_repeat(4,72px)_minmax(0,0.8fr)] gap-3 border-b px-3 py-1.5 text-[11.5px] font-medium" aria-hidden="true">
              <span>Dataset</span><span>Table</span><span class="text-right">Added</span><span class="text-right">Removed</span><span class="text-right">Changed</span><span class="text-right">Same</span><span>Matched by</span>
            </div>
            {#each shownTables as t, i (t.dataset + '/' + t.table)}
              <!-- svelte-ignore a11y_click_events_have_key_events -->
              <div
                id="dt-row-{i}"
                data-i={i}
                role="option"
                aria-selected={picked?.dataset === t.dataset && picked?.table === t.table}
                tabindex="-1"
                class={cn('hover:bg-accent/60 grid cursor-pointer grid-cols-[minmax(0,1.4fr)_minmax(0,1fr)_repeat(4,72px)_minmax(0,0.8fr)] items-center gap-3 border-b border-border/60 px-3 py-1 text-[12px]', i === tableActive && 'bg-accent/70', picked?.table === t.table && picked?.dataset === t.dataset && 'text-primary')}
                onclick={() => {
                  tableActive = i;
                  void pickTable(t, null, false, true);
                }}
              >
                <span class={cn('mono truncate', !t.added && !t.removed && !t.changed && 'text-muted-foreground')}>{t.dataset}</span>
                <span class={cn('mono truncate', !t.added && !t.removed && !t.changed && 'text-muted-foreground')}>{t.table}{t.presence !== 'both' ? (t.presence === 'only-a' ? ' (only in A)' : ' (only in B)') : ''}</span>
                <span class={cn('mono text-right', t.added ? 'text-success font-semibold' : 'text-muted-foreground/60')}>{int(t.added)}</span>
                <span class={cn('mono text-right', t.removed ? 'text-destructive font-semibold' : 'text-muted-foreground/60')}>{int(t.removed)}</span>
                <span class={cn('mono text-right', t.changed ? 'text-warning font-semibold' : 'text-muted-foreground/60')}>{int(t.changed)}</span>
                <span class="text-muted-foreground mono text-right">{int(t.same)}</span>
                <span class="text-muted-foreground mono truncate">{t.identity ?? 'position'}</span>
              </div>
            {/each}
          </div>
          {/if}

          {#if picked}
            <!-- Narrow (1024 wide with the tree open): records above the field changes, so the
                 field table keeps its full width instead of clipping the delta column. -->
            <div class="@container/pair flex min-h-0 min-w-0 flex-1" bind:this={pairEl}>
              <div class="flex min-h-0 min-w-0 flex-1 flex-col gap-3 @2xl/pair:flex-row @2xl/pair:gap-0">
                <section class="bg-card flex max-h-[45%] min-h-28 w-full shrink-0 flex-col overflow-hidden rounded-lg border @2xl/pair:max-h-none @2xl/pair:w-[var(--rec-w)] @2xl/pair:max-w-[calc(100%-20rem)]" style="--rec-w: {recW}px" aria-label="Records">
                  <div class="flex flex-wrap items-center gap-2 border-b px-2 py-1.5">
                    <Segmented size="sm" ariaLabel="Records" options={[{ id: 'all', label: 'All' }, { id: 'changed', label: 'Changed' }, { id: 'added', label: 'Added' }, { id: 'removed', label: 'Removed' }] as { id: 'all' | RecordState; label: string }[]} bind:value={stateFilter} />
                    {#if records?.fields.length}
                      <SelectField ariaLabel="Changed field" size="sm" options={[{ id: '', label: 'Any field' }, ...records.fields.map((f) => ({ id: f.value, label: `${f.value} (${int(f.count)})` }))]} value={fieldFilter} onchange={(v) => (fieldFilter = v)} class="min-w-32" />
                    {/if}
                    <div class="relative min-w-36 flex-1">
                      <Search class="text-muted-foreground pointer-events-none absolute top-1/2 left-2 size-3.5 -translate-y-1/2" aria-hidden="true" />
                      <Input type="search" aria-label="Filter records by name or id" placeholder="Name or id" class="h-7 pl-7 text-[12px]" bind:value={recQuery} />
                    </div>
                    {#if records?.identity_options.length}
                      <SelectField ariaLabel="Match records by" size="sm" options={[{ id: '', label: `Match: ${records.summary.identity ?? 'position'}` }, ...records.identity_options.map((c) => ({ id: c, label: `Match by ${c}` }))]} value={identity ?? ''} onchange={(v) => (identity = v || null)} class="min-w-36" />
                    {/if}
                  </div>
                  {#if recError}
                    <div class="p-2"><ErrorState title="Could not list records" error={recError} /></div>
                  {:else if !records}
                    <div class="grid gap-1 p-2">{#each { length: 6 } as _, i (i)}<Skeleton class="h-6 w-full" />{/each}</div>
                  {:else if !records.records.length}
                    {#if stateFilter !== 'all' || fieldFilter || recQueryDebounced}
                      <Empty class="px-3 text-[12.5px]">
                        No record matches these filters.
                        {#snippet action()}<Button variant="outline" size="sm" onclick={() => ((stateFilter = 'all'), (fieldFilter = ''), (recQuery = ''))}>Clear filters</Button>{/snippet}
                      </Empty>
                    {:else}
                      <Empty class="px-3 text-[12.5px]">No record differs here.</Empty>
                    {/if}
                  {:else}
                    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
                    <div
                      bind:this={recScroller}
                      bind:clientHeight={recH}
                      role="listbox"
                      aria-label="Changed records"
                      tabindex="0"
                      data-stop
                      aria-activedescendant="dr-{recActive}"
                      class="focus-visible:ring-ring/60 relative min-h-0 flex-1 overflow-y-auto outline-none focus-visible:ring-2 focus-visible:ring-inset"
                      onscroll={() => (recTop = recScroller?.scrollTop ?? 0)}
                      onkeydown={(e) => {
                        listKey(e, records!.records.length, recActive, (i) => (recActive = i), (i) => void pickRecord(records!.records[i]!.id));
                        void revealRec(recActive);
                      }}
                    >
                      <div role="presentation" class="relative" style="height: {records.records.length * DROW}px">
                        {#each records.records.slice(recRange.first, recRange.end) as r, k (r.id + r.state)}
                          {@const i = recRange.first + k}
                          {@const t = titled(r.id, r.label, dev.showIds)}
                          <!-- svelte-ignore a11y_click_events_have_key_events -->
                          <div
                            id="dr-{i}"
                            data-i={i}
                            role="option"
                            aria-selected={field?.id === r.id}
                            tabindex="-1"
                            class={cn('hover:bg-accent/60 absolute right-0 left-0 grid cursor-pointer content-center gap-0.5 overflow-hidden border-b border-border/60 px-3', i === recActive && 'bg-accent/70')}
                            style="top: {i * DROW}px; height: {DROW}px"
                            onclick={() => {
                              recActive = i;
                              void pickRecord(r.id);
                            }}
                          >
                            <span class="flex min-w-0 items-baseline gap-2" title={r.label ? `${r.label}\n${r.id}` : r.id}>
                              <span class={cn('shrink-0 rounded px-1 text-[10.5px] font-semibold uppercase', r.state === 'added' ? 'bg-success/15 text-success' : r.state === 'removed' ? 'bg-destructive/15 text-destructive' : 'bg-warning/15 text-warning')}>{r.state}</span>
                              <span class={cn('min-w-0 truncate text-[12px]', !t.secondary && 'mono', t.secondary && 'font-medium')}>{t.primary}</span>
                              {#if t.secondary}<span class="text-muted-foreground mono min-w-0 shrink-[2] truncate text-[10.5px]">{t.secondary}</span>{/if}
                            </span>
                            {#if r.fields.length}<span class="text-muted-foreground mono truncate text-[11px]">{r.fields.join(', ')}</span>{/if}
                          </div>
                        {/each}
                      </div>
                    </div>
                    <div class="text-muted-foreground flex items-center justify-between gap-2 border-t px-3 py-1 text-[11.5px]">
                      <span>{int(records.records.length)} of {int(records.total)}</span>
                      {#if records.records.length < records.total}
                        <Button size="sm" variant="ghost" class="h-6 px-2 text-[11.5px]" disabled={loadingMore} onclick={() => void loadRecords(true)}>{loadingMore ? 'Loading…' : `Load ${int(Math.min(PAGE, records.total - records.records.length))} more`}</Button>
                      {/if}
                    </div>
                  {/if}
                </section>
                <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
                <div
                  role="separator"
                  aria-orientation="vertical"
                  aria-label="Resize record list"
                  aria-valuenow={Math.round(recW)}
                  aria-valuemin={REC_MIN}
                  tabindex="0"
                  title="Drag to resize; double-click to reset"
                  class="hover:bg-primary/40 focus-visible:bg-primary/60 mx-1 hidden w-1.5 shrink-0 cursor-col-resize touch-none rounded outline-none @2xl/pair:block"
                  onkeydown={recKey}
                  ondblclick={() => setRecW(REC_DEFAULT)}
                  onpointerdown={(e) => {
                    recDrag = { x: e.clientX, w: recW };
                    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
                  }}
                  onpointermove={(e) => recDrag && setRecW(recDrag.w + e.clientX - recDrag.x)}
                  onpointerup={() => (recDrag = null)}
                  onpointercancel={() => (recDrag = null)}
                ></div>
                <section class="bg-card flex min-w-0 flex-1 flex-col overflow-hidden rounded-lg border" aria-label="Field changes">
                  {#if field}
                    <!-- The list's label tells AI variants apart ("· PU AI CRIM"); the field reply alone cannot. -->
                    {@const fieldLabel = records?.records.find((x) => x.id === field!.id)?.label ?? field.label}
                    {@const t = titled(field.id, fieldLabel, dev.showIds)}
                    <div class="flex items-center gap-2 border-b px-3 py-2">
                      <h2 class="flex min-w-0 flex-1 items-baseline gap-2 truncate" title={fieldLabel ? `${fieldLabel}\n${field.id}` : field.id}>
                        <span class={cn('truncate text-[13px] font-semibold', !t.secondary && 'mono')}>{t.primary}</span>
                        {#if t.secondary}<span class="text-muted-foreground mono truncate text-[11.5px]">({t.secondary})</span>{/if}
                      </h2>
                      <Button variant="ghost" size="icon-xs" aria-label="Copy id {field.id}" title="Copy the id" onclick={() => void copyId(field!.id)}><Copy aria-hidden="true" /></Button>
                      <Button variant="ghost" size="xs" title="This record's full row, in Datasets" onclick={() => openInDatasets(field!.id)}><Sheet_ aria-hidden="true" /> Open in Datasets</Button>
                      <span class="text-muted-foreground text-[12px]">{fieldQuery.trim() ? `${int(shownChanges.length)} of ` : ''}{int(field.changes.length)} {field.changes.length === 1 ? 'field' : 'fields'}</span>
                    </div>
                    <div class="border-b px-3 py-1.5">
                      <div class="relative max-w-sm">
                        <Search class="text-muted-foreground pointer-events-none absolute top-1/2 left-2 size-3.5 -translate-y-1/2" aria-hidden="true" />
                        <Input type="search" aria-label="Filter changed fields" placeholder="Filter fields: shield, dps, Medusa…" class="h-7 pl-7 text-[12px]" bind:value={fieldQuery} />
                      </div>
                    </div>
                    <div class="min-h-0 flex-1 overflow-auto" data-stop tabindex="-1">
                      <table class="w-full text-[12px]">
                        <thead class="text-muted-foreground bg-card sticky top-0 text-left text-[11.5px]">
                          <tr><th class="px-3 py-1.5 font-medium">Field</th><th class="px-3 py-1.5 font-medium">{label(summary.a)}</th><th class="px-3 py-1.5 font-medium">{label(summary.b)}</th><th class="px-3 py-1.5 font-medium">Δ</th></tr>
                        </thead>
                        {#if !shownChanges.length}
                          <tbody>
                            <Empty colspan={4} class="px-3 text-[12px]">
                              No changed field matches “{fieldQuery.trim()}”.
                              {#snippet action()}<Button variant="outline" size="sm" onclick={() => (fieldQuery = '')}>Clear filter</Button>{/snippet}
                            </Empty>
                          </tbody>
                        {/if}
                        {#each groupChanges(shownChanges) as g, gi (gi)}
                          <tbody>
                            {#if g.group && !dev.showIds}
                              <tr class="bg-muted/40 border-t border-border/60"><th colspan="4" scope="rowgroup" class="px-3 py-1 text-left text-[11.5px] font-semibold">{g.group}</th></tr>
                            {/if}
                            {#each g.items as c (c.path)}
                              {@const [o, n] = changeTexts(c, dev.showIds)}
                              {@const path = !dev.showIds && c.path_label ? c.path_label : c.path}
                              <tr class="border-t border-border/60 align-top">
                                <td class="px-3 py-1 break-all" title={c.path}>
                                  <span class={cn(path === c.path && 'mono')}>{path}</span>
                                  {#each linksAt(field.row_links, c.path) as k (k.table + '/' + k.row)}
                                    <button
                                      type="button"
                                      class="text-primary hover:bg-accent/60 ml-1.5 inline-flex items-center gap-0.5 rounded px-1 align-baseline text-[11px] whitespace-nowrap"
                                      title={`${k.title ?? k.value} (${k.table})\n${k.diff_id !== null ? 'Changed too: open its changes' : 'Same on both sides: open its row in Datasets'}`}
                                      aria-label={`Open ${k.title ?? k.value} in ${k.table}`}
                                      onclick={() => void followLink(k)}
                                    >
                                      {#if k.diff_id !== null}<GitCompare class="size-3" aria-hidden="true" />{:else}<Sheet_ class="size-3" aria-hidden="true" />{/if}{k.table}
                                    </button>
                                  {/each}
                                  {#if path !== c.path}<span class="text-muted-foreground mono block text-[10.5px]">{c.path}</span>{/if}
                                </td>
                                <td class="text-destructive px-3 py-1 break-all" title={o.title}>
                                  <span class={cn(o.raw && 'mono')}>{o.primary}</span>{#if o.enhanced}<span class="text-primary ml-1 text-[10px] font-semibold uppercase">enh</span>{/if}
                                  {#if o.secondary}<span class="text-muted-foreground mono block text-[10.5px]">{o.secondary}</span>{/if}
                                </td>
                                <td class="text-success px-3 py-1 break-all" title={n.title}>
                                  <span class={cn(n.raw && 'mono')}>{n.primary}</span>{#if n.enhanced}<span class="text-primary ml-1 text-[10px] font-semibold uppercase">enh</span>{/if}
                                  {#if n.secondary}<span class="text-muted-foreground mono block text-[10.5px]">{n.secondary}</span>{/if}
                                </td>
                                <td class="mono text-muted-foreground px-3 py-1 whitespace-nowrap">{deltaUnit(c.delta, c.unit)}{pct(c.percent)}</td>
                              </tr>
                            {/each}
                          </tbody>
                        {/each}
                      </table>
                    </div>
                  {:else}
                    <Empty class="px-4 text-[12.5px]">Pick a record to see what changed.</Empty>
                  {/if}
                </section>
              </div>
            </div>
          {/if}
        </div>
      </div>
    {/if}
  </div>
{/if}
