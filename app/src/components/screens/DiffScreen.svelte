<script lang="ts">
  /**
   * Diff (addendum 7.6, 7.8, 7.14, 7.15): pick A and B among the dataset sources (two builds, a
   * channel's current build and an older one kept in the dataset cache, two downloaded published
   * LIVE builds, two folders, or a folder against this build) and compare. The changes read as
   * one tree: dataset › table › group (the table's default grouping, or path folders, or none) ›
   * changed record, each node with its +added / −removed / ~changed counts; unchanged tables fold
   * into one row per dataset. An open table carries its own filters (changed field, which column
   * matches records). The search above the tree looks through every table by name or id; the
   * chips filter by state. "Summary" swaps the tree for the per-table counts. The picked record's
   * field changes show on the right (a drawer in narrow windows). F6 cycles the panes, "/" goes
   * to the search. The tree is windowed (rows have a few fixed heights, lib/difftree.ts).
   */
  import { tick, untrack } from 'svelte';
  import { SvelteMap, SvelteSet } from 'svelte/reactivity';
  import GitCompare from '@lucide/svelte/icons/git-compare';
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import Database from '@lucide/svelte/icons/database';
  import Table2 from '@lucide/svelte/icons/table-2';
  import Sheet_ from '@lucide/svelte/icons/sheet';
  import Search from '@lucide/svelte/icons/search';
  import X from '@lucide/svelte/icons/x';
  import ChevronsUpDown from '@lucide/svelte/icons/chevrons-up-down';
  import ChevronsDownUp from '@lucide/svelte/icons/chevrons-down-up';
  import TableProperties from '@lucide/svelte/icons/table-properties';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import { Skeleton } from '@/components/ui/skeleton';
  import SelectField from '@/components/common/SelectField.svelte';
  import FilterChip from '@/components/common/FilterChip.svelte';
  import ErrorState from '@/components/common/ErrorState.svelte';
  import FullEmpty from '@/components/common/FullEmpty.svelte';
  import Empty from '@/components/common/Empty.svelte';
  import JobProgress from '@/components/common/JobProgress.svelte';
  import ShowIdsToggle from '@/components/dev/ShowIdsToggle.svelte';
  import DiffFieldPane from '@/components/dev/DiffFieldPane.svelte';
  import DiffSummaryTable from '@/components/dev/DiffSummaryTable.svelte';
  import DiffCountsView from '@/components/dev/DiffCounts.svelte';
  import StateTag from '@/components/dev/DiffStateTag.svelte';
  import { pickDiffBy, readPref, writePref } from '@/lib/datatree';
  import { titled } from '@/lib/readable';
  import { dev } from '@/lib/stores/dev.svelte';
  import { toast } from '@/lib/stores/toast.svelte';
  import {
    devApi,
    type DataGroup,
    type DevDiffSummary,
    type DevFieldDiff,
    type DevSource,
    type DiffGroupBy,
    type DiffRecord,
    type DiffSearchHit,
    type DiffTable,
    type DumpRelease,
    type RecordState,
    type RowLink,
    type ValueCount,
  } from '@/lib/contract/dev';
  import { toContractError, type ContractError } from '@/lib/contract/client';
  import { app } from '@/lib/stores/app.svelte';
  import { int } from '@/lib/format';
  import { cn } from '@/lib/utils';
  import { guard } from '@/lib/loadstate';
  import { dumpId, fetchCount, fetchTag, keepPair, pickOptions, visibleSources } from '@/lib/diffpick';
  import {
    chipCounts,
    closeBelow,
    countWords,
    datasetId,
    expandable,
    keysOf,
    nodeId,
    offsets,
    openFirstChain,
    parentOf,
    revealAt,
    ROW_H,
    searchRows,
    smallGroups,
    step,
    tableId,
    totals,
    treeRows,
    visibleRows,
    type LeafPage,
    type StateFilter,
    type TreeRow,
  } from '@/lib/difftree';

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
      // Older channels hidden by Settings > "Show older channels" are not offered (lib/channelvis.ts).
      const got = visibleSources((await devApi.sources(t)).filter((s) => s.state === 'ready'), app.hiddenChannels.map((h) => h.channel));
      if (!live()) return;
      sources = got;
      // First visit: the channel's previous cached build → its current one, when kept. A
      // pick no longer listed (an older cached build pruned since) is picked afresh.
      ({ a, b } = keepPair(got, t.channel, { a, b }));
      const sum = await devApi.diffSummary(t).catch(() => null);
      if (!live()) return;
      const fresh = JSON.stringify(sum) !== JSON.stringify(summary);
      summary = sum;
      if (summary) ({ a, b } = keepPair(got, t.channel, { a: summary.a, b: summary.b }));
      if (fresh) startTree();
      const rel = await devApi.dumpReleases(t).catch(() => null);
      if (!live()) return;
      releases = Array.isArray(rel?.releases) ? rel.releases : [];
    } catch (e) {
      if (live()) error = toContractError(e);
    }
  }
  /** The hidden older channels as a key: turning "Show older channels" on or off lists the sources again. */
  const hiddenKey = $derived(app.hiddenChannels.map((h) => h.channel).join(','));
  $effect(() => {
    void tkey;
    void hiddenKey;
    untrack(() => void load());
  });
  // Published LIVE builds (github.com/voidput/sc-gamedata-dumps) not downloaded yet are offered
  // in both pickers while the Network switch is on: picking one downloads it, then selects it.
  const dumpsOn = $derived(!!app.settings?.network.published_dumps);
  let releases = $state<DumpRelease[]>([]);
  let fetching = $state<string | null>(null);
  const options = $derived(pickOptions(sources, releases, dumpsOn));
  const toFetch = $derived(fetchCount(options));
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
    summary = null;
    error = null;
    resetTree();
    if (app.targetKey === key && (side === 'a' ? a : b) === before) {
      if (side === 'a') a = dumpId(tag);
      else b = dumpId(tag);
    }
    await load();
  }
  async function compare() {
    if (!target || !a || !b) return;
    running = true;
    try {
      summary = await devApi.diff({ target: $state.snapshot(target), a, b });
      error = null;
      startTree();
    } catch (e) {
      error = toContractError(e);
    } finally {
      running = false;
    }
  }
  /** The comparison on screen is the one A and B name now: Compare steps back to outline. */
  const compared = $derived(!!summary && summary.a === a && summary.b === b && !running);
  const label = (id: string) => sources.find((s) => s.id === id)?.label ?? id;
  const sum = $derived(totals(summary?.tables ?? []));

  // --- Tree state ---------------------------------------------------------------------------
  const DIFF_BY = 'starorg.dev.diff.groupby';
  let diffBy = $state<DiffGroupBy>(pickDiffBy(readPref(DIFF_BY)));
  const diffByOptions: { id: DiffGroupBy; label: string }[] = [
    { id: 'auto', label: 'Table › type' },
    { id: 'folders', label: 'Table › path folders' },
    { id: 'tables', label: 'Tables only' },
  ];
  /** Open node ids (datasets, tables, groups), as the backend's tree takes them. */
  const open = new SvelteSet<string>();
  /** Tables just opened by hand: their first-level groups open too once listed (when few). */
  const autoExpand = new SvelteSet<string>();
  /** The table whose first record is picked once it shows (after Compare). */
  let autoTable = $state<string | null>(null);
  let nodes = $state<DataGroup[] | null>(null);
  const leaves = new SvelteMap<string, LeafPage>();
  /** Bumped when every loaded page is stale (filters, grouping, comparison). */
  let gen = 0;
  /** Bumped per table when its own filters change. */
  const tgen = new Map<string, number>();
  let stateFilter = $state<StateFilter>('all');
  const showSame = new SvelteSet<string>();
  /** Per table: the changed-field filter and the column records are matched by. */
  const tableField = new SvelteMap<string, string>();
  const tableIdent = new SvelteMap<string, string>();
  const meta = new SvelteMap<string, { fields: ValueCount[]; options: string[]; identity: string | null } | 'loading'>();
  let summaryView = $state(false);
  const PAGE = 100;

  function resetTree() {
    gen++;
    tgen.clear();
    open.clear();
    autoExpand.clear();
    autoTable = null;
    nodes = null;
    leaves.clear();
    meta.clear();
    tableField.clear();
    tableIdent.clear();
    showSame.clear();
    searchClosed.clear();
    sel = null;
    field = null;
    fieldError = null;
    activeKey = '';
  }
  /** A new comparison: the first changed table opens down to its first record, which is picked. */
  function startTree() {
    resetTree();
    const first = summary?.tables.find((t) => t.added + t.removed + t.changed > 0);
    if (!first) return;
    const tid = tableId(first);
    open.add(datasetId(first.dataset));
    open.add(tid);
    autoExpand.add(tid);
    autoTable = tid;
    activeKey = `t:${tid}`;
  }

  const tablesRev = $derived(JSON.stringify(summary?.tables ?? []));
  let nseq = 0;
  $effect(() => {
    const k = JSON.stringify([summary?.a, summary?.b, summary?.ms, tablesRev, diffBy, [...open].sort()]);
    untrack(async () => {
      void k;
      const seq = ++nseq;
      if (!target || !summary) {
        nodes = null;
        return;
      }
      try {
        const g = await devApi.diffGroups({ target: $state.snapshot(target), by: diffBy, open: [...open] });
        if (seq === nseq) nodes = g.nodes;
      } catch {
        if (seq === nseq) nodes = [];
      }
    });
  });
  // Opened tables show their groups open (when few); after Compare, down to the first record.
  $effect(() => {
    const n = nodes;
    untrack(() => {
      if (!n) return;
      const add: string[] = [];
      for (const tid of [...autoExpand]) {
        const node = n.find((x) => x.id === tid);
        if (!node) continue;
        autoExpand.delete(tid);
        add.push(...smallGroups(tid, n));
      }
      if (autoTable) add.push(...openFirstChain(autoTable, n, new Set([...open, ...add])));
      for (const id of add) open.add(id);
    });
  });

  // --- Search across all tables -------------------------------------------------------------
  let query = $state('');
  let hits = $state<{ q: string; hits: DiffSearchHit[]; total: number } | null>(null);
  let searchError = $state<ContractError | null>(null);
  let searchBusy = $state(false);
  const searchClosed = new SvelteSet<string>();
  const SEARCH_LIMIT = 100;
  const q2 = $derived(query.trim());
  const searching = $derived(q2.length >= 2);
  $effect(() => {
    const q = q2;
    const tgt = target;
    void summary;
    if (q.length < 2 || !tgt) {
      hits = null;
      searchError = null;
      searchBusy = false;
      return;
    }
    let live = true;
    searchBusy = true;
    const t = setTimeout(async () => {
      try {
        const r = await devApi.diffSearch({ target: $state.snapshot(tgt), query: q, state: null, limit: SEARCH_LIMIT });
        if (live) {
          hits = { q, hits: r.hits, total: r.total };
          searchError = null;
          searchClosed.clear();
        }
      } catch (e) {
        if (live) searchError = toContractError(e);
      } finally {
        if (live) searchBusy = false;
      }
    }, 250);
    return () => {
      live = false;
      clearTimeout(t);
    };
  });

  // --- Rows ---------------------------------------------------------------------------------
  const built = $derived.by(() => {
    if (!summary) return { rows: [] as TreeRow[], need: [] as string[] };
    if (searching) return { rows: hits ? searchRows(summary.tables, hits.hits, stateFilter, searchClosed) : [], need: [] };
    return treeRows({ tables: summary.tables, nodes, open, leaves, state: stateFilter, showSame });
  });
  const rows = $derived(built.rows);
  const offs = $derived(offsets(rows));
  const chips = $derived(chipCounts(summary?.tables ?? [], searching && hits ? hits.hits : null));
  const found = $derived.by(() => {
    if (!searching || !hits) return null;
    const shown = hits.hits.filter((h) => stateFilter === 'all' || h.record.state === stateFilter);
    return { n: shown.length, tables: new Set(shown.map((h) => h.dataset + '/' + h.table)).size };
  });

  // Records of open leaves, a page at a time.
  $effect(() => {
    const need = built.need;
    untrack(() => {
      for (const id of need) void loadLeaf(id, false);
    });
  });
  async function loadLeaf(id: string, more: boolean) {
    const k = keysOf(id);
    if (!k || k.length < 2 || !target || !summary) return;
    const ds = k[0] ?? '';
    const tb = k[1] ?? '';
    const tid = nodeId([ds, tb]);
    const g = gen;
    const tg = tgen.get(tid) ?? 0;
    const cur = leaves.get(id);
    const kept = more && cur ? cur.records : [];
    leaves.set(id, { records: kept, total: cur?.total ?? 0, loading: true, error: null });
    try {
      const page = await devApi.diffRecords({
        target: $state.snapshot(target),
        dataset: ds,
        table: tb,
        state: stateFilter === 'all' ? null : stateFilter,
        field: tableField.get(tid) || null,
        identity: tableIdent.get(tid) ?? null,
        query: null,
        offset: kept.length,
        limit: PAGE,
        group: k.length > 2 ? { by: diffBy, node: id } : null,
      });
      if (g !== gen || tg !== (tgen.get(tid) ?? 0)) return;
      leaves.set(id, { records: [...kept, ...page.records], total: page.total, loading: false, error: null });
      syncTable(page.summary);
    } catch (e) {
      if (g !== gen || tg !== (tgen.get(tid) ?? 0)) return;
      leaves.set(id, { records: kept, total: cur?.total ?? 0, loading: false, error: toContractError(e).message });
    }
  }
  /** A 'Match by' change re-diffs a table on the backend: keep its counts current. */
  function syncTable(s: DiffTable) {
    if (!summary) return;
    const i = summary.tables.findIndex((t) => t.dataset === s.dataset && t.table === s.table);
    if (i >= 0 && JSON.stringify(summary.tables[i]) !== JSON.stringify(s)) summary.tables[i] = s;
  }
  // The options of each open table: its changed fields and the columns that can match records.
  $effect(() => {
    if (searching || !summary) return;
    const want = [...open].filter((id) => keysOf(id)?.length === 2 && !meta.has(id));
    untrack(() => {
      for (const tid of want) void loadMeta(tid);
    });
  });
  async function loadMeta(tid: string) {
    const k = keysOf(tid);
    if (!k || !target) return;
    const g = gen;
    const tg = tgen.get(tid) ?? 0;
    meta.set(tid, 'loading');
    try {
      const page = await devApi.diffRecords({ target: $state.snapshot(target), dataset: k[0] ?? '', table: k[1] ?? '', state: null, field: null, identity: tableIdent.get(tid) ?? null, query: null, offset: 0, limit: 1, group: null });
      if (g !== gen || tg !== (tgen.get(tid) ?? 0)) return;
      meta.set(tid, { fields: page.fields, options: page.identity_options, identity: page.summary.identity });
      syncTable(page.summary);
    } catch {
      if (g === gen && tg === (tgen.get(tid) ?? 0)) meta.set(tid, { fields: [], options: [], identity: null });
    }
  }
  /** Drops the loaded pages of one table (its own filters changed). */
  function staleTable(tid: string) {
    tgen.set(tid, (tgen.get(tid) ?? 0) + 1);
    const prefix = tid.slice(0, -1);
    for (const id of [...leaves.keys()]) if (id === tid || id.startsWith(prefix + ',')) leaves.delete(id);
  }
  function setField(tid: string, v: string) {
    if (v) tableField.set(tid, v);
    else tableField.delete(tid);
    staleTable(tid);
  }
  function setIdentity(tid: string, v: string) {
    if (v) tableIdent.set(tid, v);
    else tableIdent.delete(tid);
    staleTable(tid);
    meta.delete(tid);
    if (sel && tableId(sel) === tid) {
      sel = null;
      field = null;
    }
  }
  function setState(s: StateFilter) {
    stateFilter = s;
    gen++;
    leaves.clear();
  }
  function setDiffBy(v: DiffGroupBy) {
    diffBy = v;
    writePref(DIFF_BY, v);
    gen++;
    leaves.clear();
    for (const id of [...open]) {
      const n = keysOf(id)?.length ?? 0;
      if (n > 2) open.delete(id);
      else if (n === 2) autoExpand.add(id);
    }
  }

  // --- Opening, closing, picking -----------------------------------------------------------
  function toggle(r: TreeRow, want?: boolean) {
    if (!expandable(r)) return;
    const next = want ?? !r.open;
    if (next === r.open) return;
    if (searching) {
      if (next) searchClosed.delete(r.id);
      else searchClosed.add(r.id);
      return;
    }
    if (next) {
      open.add(r.id);
      if (r.kind === 'tb') autoExpand.add(r.id);
    } else {
      const left = closeBelow(open, r.id);
      for (const id of [...open]) if (!left.has(id)) open.delete(id);
    }
  }
  function expandAll() {
    if (!summary) return;
    if (searching) {
      searchClosed.clear();
      return;
    }
    for (const t of summary.tables) {
      if (!(t.added + t.removed + t.changed)) continue;
      open.add(datasetId(t.dataset));
      const tid = tableId(t);
      if (!open.has(tid)) autoExpand.add(tid);
      open.add(tid);
    }
  }
  function collapseAll() {
    if (searching) {
      for (const r of rows) if (r.kind === 'tb') searchClosed.add(r.id);
    } else for (const id of [...open]) if ((keysOf(id)?.length ?? 0) >= 2) open.delete(id);
    autoTable = null;
  }

  interface Picked {
    dataset: string;
    table: string;
    id: string;
    group: string | null;
    record: DiffRecord | null;
  }
  let sel = $state<Picked | null>(null);
  let field = $state<DevFieldDiff | null>(null);
  let fieldError = $state<ContractError | null>(null);
  let fieldLoading = $state(false);
  let fseq = 0;
  async function pickRecord(p: Picked, show = true): Promise<boolean> {
    sel = p;
    autoTable = null;
    if (!target) return false;
    const seq = ++fseq;
    if (field && field.id !== p.id) field = null;
    fieldError = null;
    fieldLoading = true;
    if (show && narrow) openDrawer();
    try {
      const got = await devApi.diffRecord({ target: $state.snapshot(target), dataset: p.dataset, table: p.table, id: p.id, identity: tableIdent.get(nodeId([p.dataset, p.table])) ?? null });
      if (seq !== fseq) return true;
      field = got;
      return true;
    } catch (e) {
      if (seq === fseq) {
        field = null;
        fieldError = toContractError(e);
      }
      return false;
    } finally {
      if (seq === fseq) fieldLoading = false;
    }
  }
  const groupAbove = (i: number): string | null => {
    for (let j = parentOf(rows, i); j >= 0; j = parentOf(rows, j)) {
      const r = rows[j]!;
      if (r.kind === 'gp') return r.label;
      if (r.kind === 'tb') return null;
    }
    return null;
  };
  function activate(i: number) {
    const r = rows[i];
    if (!r) return;
    activeKey = r.key;
    if (r.kind === 'rec') void pickRecord({ dataset: r.table.dataset, table: r.table.table, id: r.record.id, group: groupAbove(i), record: r.record });
    else if (r.kind === 'more') void loadLeaf(r.leaf, true);
    else if (r.kind === 'wait' && r.error !== null) leaves.delete(r.leaf);
    else if (r.kind === 'samesum') {
      if (r.shown) showSame.delete(r.dataset);
      else showSame.add(r.dataset);
    } else if (r.kind === 'same') openTableInDatasets(r.table);
    else toggle(r);
  }
  /** Shows a dataset or table in the tree (breadcrumb, Summary pick) and puts the cursor on it. */
  async function reveal(dataset: string, table: string | null) {
    summaryView = false;
    query = '';
    const did = datasetId(dataset);
    open.add(did);
    let key = `d:${did}`;
    if (table !== null) {
      const t = summary?.tables.find((x) => x.dataset === dataset && x.table === table);
      if (t && t.added + t.removed + t.changed > 0) {
        if (!open.has(tableId(t))) autoExpand.add(tableId(t));
        open.add(tableId(t));
        key = `t:${tableId(t)}`;
      } else if (t) {
        showSame.add(dataset);
        key = `s:${tableId(t)}`;
      }
    }
    if (stateFilter !== 'all') setState('all');
    activeKey = key;
    if (narrow) closeDrawer(false);
    await tick();
    revealActive();
    treeEl?.focus({ preventScroll: true });
  }
  /** A record named by id (Datasets hand-off, a changed linked row): searched for, then picked. */
  function jumpTo(dataset: string, table: string, id: string): Promise<boolean> {
    summaryView = false;
    query = id;
    return pickRecord({ dataset, table, id, group: null, record: null });
  }
  const pickedRecord = $derived(sel?.record ?? (sel && hits ? (hits.hits.find((h) => h.dataset === sel!.dataset && h.table === sel!.table && h.record.id === sel!.id)?.record ?? null) : null));
  function openInDatasets() {
    const r = pickedRecord;
    if (!r || !summary || !sel) {
      toast('info', 'Row not known yet', 'Pick the record in the tree, then try again.');
      return;
    }
    const at = r.b !== null ? { source: summary.b, row: r.b } : r.a !== null ? { source: summary.a, row: r.a } : null;
    if (!at) return;
    dev.openRow({ ...at, dataset: sel.dataset, table: sel.table }, () => app.go('datasets'));
  }
  function openTableInDatasets(t: DiffTable) {
    if (!summary) return;
    dev.openRow({ source: t.presence === 'only-a' ? summary.a : summary.b, dataset: t.dataset, table: t.table, row: 0 }, () => app.go('datasets'));
  }
  /** A row the record names: its own changes when it changed, else its row in Datasets. */
  function followLink(k: RowLink) {
    if (!sel) return;
    if (k.diff_id !== null) void jumpTo(sel.dataset, k.table, k.diff_id);
    else if (k.source !== null) dev.openRow({ source: k.source, dataset: sel.dataset, table: k.table, row: k.row }, () => app.go('datasets'));
  }
  // Hand-offs from Datasets ("Show changes in Diff").
  $effect(() => {
    void dev.seq;
    const p = dev.pendingDiff;
    if (!p || !summary) return;
    untrack(async () => {
      dev.pendingDiff = null;
      const ok = await jumpTo(p.dataset, p.table, p.id);
      const s = summary;
      if (!ok && s) toast('info', 'No changes for this row', `${p.table} · ${p.id} is the same in ${label(s.a)} and ${label(s.b)}.`);
    });
  });
  // After Compare: the first record shown is picked (the field pane is never empty for nothing).
  $effect(() => {
    if (!autoTable || sel) return;
    const prefix = autoTable.slice(0, -1);
    const r = rows.findIndex((x) => x.kind === 'rec' && (x.leaf === autoTable || x.leaf.startsWith(prefix + ',')));
    if (r < 0) return;
    untrack(() => {
      const x = rows[r]!;
      if (x.kind !== 'rec') return;
      activeKey = x.key;
      void pickRecord({ dataset: x.table.dataset, table: x.table.table, id: x.record.id, group: groupAbove(r), record: x.record }, false);
    });
  });

  // --- Windowing and keys -------------------------------------------------------------------
  let treeEl = $state<HTMLElement | null>(null);
  let treeTop = $state(0);
  let treeH = $state(500);
  let activeKey = $state('');
  const activeIndex = $derived(Math.max(0, rows.findIndex((r) => r.key === activeKey)));
  const vis = $derived(visibleRows(offs, treeTop, treeH));
  function revealActive() {
    if (!treeEl) return;
    const t = revealAt(offs, activeIndex, treeEl.scrollTop, treeEl.clientHeight);
    if (t !== null) treeTop = treeEl.scrollTop = t;
  }
  function moveTo(i: number) {
    const r = rows[i];
    if (!r) return;
    activeKey = r.key;
    void tick().then(revealActive);
  }
  function treeKey(e: KeyboardEvent) {
    const el = e.target as HTMLElement;
    if (el !== treeEl && el.getAttribute('role') !== 'treeitem') return;
    const i = activeIndex;
    const r = rows[i];
    if (!r) return;
    const page = Math.max(1, Math.floor((treeEl?.clientHeight ?? 300) / 36));
    if (e.key === 'ArrowDown') moveTo(step(rows, i, 1));
    else if (e.key === 'ArrowUp') moveTo(step(rows, i, -1));
    else if (e.key === 'Home') moveTo(step(rows, -1, 1));
    else if (e.key === 'End') moveTo(step(rows, rows.length, -1));
    else if (e.key === 'PageDown') moveTo(Math.min(rows.length - 1, i + page));
    else if (e.key === 'PageUp') moveTo(Math.max(0, i - page));
    else if (e.key === 'ArrowRight') {
      if (expandable(r) && !r.open) toggle(r, true);
      else moveTo(step(rows, i, 1));
    } else if (e.key === 'ArrowLeft') {
      if (expandable(r) && r.open) toggle(r, false);
      else if (parentOf(rows, i) >= 0) moveTo(parentOf(rows, i));
    } else if (e.key === 'Enter' || e.key === ' ') activate(i);
    else return;
    e.preventDefault();
  }
  const isPicked = (r: TreeRow) => r.kind === 'rec' && !!sel && sel.dataset === r.table.dataset && sel.table === r.table.table && sel.id === r.record.id;

  // --- Layout: tree width, narrow drawer, F6 --------------------------------------------------
  const TREE_W = 'starorg.dev.diff.tree.width';
  const TREE_MIN = 400;
  const TREE_DEFAULT = 600;
  const DETAIL_MIN = 380;
  let treeW = $state(Math.max(TREE_MIN, Number(readPref(TREE_W)) || TREE_DEFAULT));
  $effect(() => writePref(TREE_W, String(Math.round(treeW))));
  let bodyW = $state(1200);
  /** Below this the tree takes the width and the field changes open as a drawer. */
  const narrow = $derived(bodyW < TREE_MIN + DETAIL_MIN + 120);
  const treeMax = () => Math.max(TREE_MIN, bodyW - DETAIL_MIN - 12);
  const shownW = $derived(Math.min(treeW, Math.max(TREE_MIN, bodyW - DETAIL_MIN - 12)));
  const setTreeW = (w: number) => (treeW = Math.min(treeMax(), Math.max(TREE_MIN, w)));
  let drag: { x: number; w: number } | null = null;
  function dividerKey(e: KeyboardEvent) {
    const d = e.key === 'ArrowLeft' ? -16 : e.key === 'ArrowRight' ? 16 : 0;
    if (e.key === 'Home') setTreeW(TREE_MIN);
    else if (e.key === 'End') setTreeW(treeMax());
    else if (d) setTreeW(shownW + d);
    else return;
    e.preventDefault();
  }
  let drawer = $state(false);
  let headingEl = $state<HTMLElement | null>(null);
  async function openDrawer() {
    drawer = true;
    await tick();
    headingEl?.focus({ preventScroll: true });
  }
  function closeDrawer(focusTree = true) {
    if (!drawer) return;
    drawer = false;
    if (focusTree) treeEl?.focus({ preventScroll: true });
  }
  $effect(() => {
    if (!narrow) drawer = false;
  });

  let rootEl = $state<HTMLElement | null>(null);
  let searchEl = $state<HTMLInputElement | null>(null);
  function onRootKey(e: KeyboardEvent) {
    if (e.key === 'Escape' && narrow && drawer) {
      e.preventDefault();
      closeDrawer();
      return;
    }
    if (e.key !== 'F6' || !rootEl) return;
    const stops = [...rootEl.querySelectorAll<HTMLElement>('[data-stop]')].filter((x) => x.offsetParent !== null && !x.closest('[inert]'));
    if (!stops.length) return;
    e.preventDefault();
    const at = stops.findIndex((x) => x.contains(document.activeElement));
    const to = stops[at < 0 ? 0 : (at + (e.shiftKey ? stops.length - 1 : 1)) % stops.length]!;
    (to.querySelector<HTMLElement>('[role=tree]') ?? to).focus({ preventScroll: true });
  }
  function onWindowKey(e: KeyboardEvent) {
    if (e.key !== '/' || e.defaultPrevented || e.ctrlKey || e.metaKey || e.altKey) return;
    const t = e.target as HTMLElement | null;
    if (t && (t.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName))) return;
    if (!searchEl || document.querySelector('[role=dialog]')) return;
    e.preventDefault();
    summaryView = false;
    searchEl.focus();
  }
  const indent = (d: number) => `padding-left: ${8 + d * 18}px`;
  const fieldsLine = (r: DiffRecord) => (r.state === 'added' ? `New in ${summary ? label(summary.b) : 'B'}` : r.state === 'removed' ? `Only in ${summary ? label(summary.a) : 'A'}` : r.fields.join(', '));
  const stateChips: { id: StateFilter; label: string }[] = [
    { id: 'all', label: 'All' },
    { id: 'changed', label: 'Changed' },
    { id: 'added', label: 'Added' },
    { id: 'removed', label: 'Removed' },
  ];
  const chipCount = (id: StateFilter) => (id === 'all' ? chips.all : chips[id as RecordState]);
</script>

<svelte:window onkeydown={onWindowKey} />

{#snippet chev(r: TreeRow)}
  {#if expandable(r)}
    <ChevronRight class={cn('text-muted-foreground size-3.5 shrink-0 transition-transform', r.open && 'rotate-90')} aria-hidden="true" />
  {:else}
    <span class="w-3.5 shrink-0" aria-hidden="true"></span>
  {/if}
{/snippet}

{#if !target}
  <FullEmpty icon={GitCompare} title="No channel">Pick a game channel first.</FullEmpty>
{:else}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div bind:this={rootEl} class="@container/diff flex h-full min-h-[420px] flex-col gap-2.5" onkeydown={onRootKey}>
    <div class="flex flex-wrap items-center gap-2" data-stop tabindex="-1">
      <span class="text-[12.5px] font-semibold">A</span>
      <SelectField ariaLabel="Source A" size="default" {options} value={a} placeholder="Source…" onchange={(v) => void pick('a', v)} class="max-w-64 min-w-40 text-[13px]" />
      <ArrowRight class="text-muted-foreground size-4" aria-hidden="true" />
      <span class="text-[12.5px] font-semibold">B</span>
      <SelectField ariaLabel="Source B" size="default" {options} value={b} placeholder="Source…" onchange={(v) => void pick('b', v)} class="max-w-64 min-w-40 text-[13px]" />
      <Button variant={compared ? 'outline' : 'default'} class="text-[13px]" disabled={!a || !b || a === b || running} onclick={() => void compare()}>
        <GitCompare aria-hidden="true" />
        {running ? 'Comparing…' : a && a === b ? 'Pick two different sources' : compared ? 'Compare again' : 'Compare'}
      </Button>
      {#if app.job?.kind === 'dev'}<JobProgress job={app.job} compact />{/if}
      {#if fetching}<span class="text-muted-foreground text-[12px]" role="status">Downloading LIVE {fetching}…</span>{/if}
      {#if summary}
        <span class="text-muted-foreground order-last basis-full text-[12px] @5xl/diff:order-none @5xl/diff:basis-auto">
          <b class="text-foreground font-medium">{label(summary.a)}</b> → <b class="text-foreground font-medium">{label(summary.b)}</b>{' · '}{int(sum.records)} changed {sum.records === 1 ? 'record' : 'records'}{' · '}{int(sum.tables)} tables{' · '}{summary.ms} ms
        </span>
      {/if}
      <span class="flex-1"></span>
      <ShowIdsToggle />
    </div>
    {#if summary && Array.isArray(summary.corrections) && summary.corrections.length}
      {#each summary.corrections as line (line)}
        <p class="text-muted-foreground m-0 text-[12.5px]" role="note">{line}. Those records count as the same.</p>
      {/each}
    {/if}
    {#if sources.length < 2}
      <p class="text-muted-foreground m-0 text-[12.5px]">Two sources are needed: read another channel's game data (Apply or Preview changes), use WHERE TO GET again after a game update (the build before stays in the cache), download two published LIVE builds, or add a dataset folder on the Datasets screen.</p>
    {/if}
    {#if !dumpsOn}
      <p class="text-muted-foreground m-0 text-[12.5px]">
        Older LIVE builds can be downloaded and compared here: turn on "Download published LIVE builds for Diff" in
        <button type="button" class="hover:text-foreground underline underline-offset-2" onclick={() => ((app.settingsSection = 'network'), app.go('settings'))}>Settings &gt; Online and privacy</button>.
      </p>
    {:else if toFetch}
      <p class="text-muted-foreground m-0 text-[12.5px]">The A and B lists also hold {toFetch} published LIVE {toFetch === 1 ? 'build' : 'builds'} from GitHub: picking one downloads it first.</p>
    {/if}
    {#if error}
      <ErrorState title="Could not compare" {error} />
    {:else if !summary}
      <FullEmpty icon={GitCompare} title="Pick A and B">Two builds (LIVE against PTU), an old LIVE build against a new one (published builds are in the A and B lists), two folders, or a folder against this build. Envelope fields like _extracted never count as a change.</FullEmpty>
    {:else}
      <div class="relative flex min-h-0 flex-1" bind:clientWidth={bodyW}>
        <section
          class="bg-card flex min-h-0 min-w-0 flex-col overflow-hidden rounded-lg border"
          style={narrow ? 'width: 100%' : `width: ${shownW}px; flex: none`}
          aria-label="Changes"
          data-stop
          tabindex="-1"
          inert={narrow && drawer}
        >
          <div class="flex flex-col gap-2 border-b px-2.5 pt-2.5 pb-2">
            <div class="flex min-w-0 items-center gap-2">
              <div class="relative min-w-0 flex-1">
                <Search class="text-muted-foreground pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2" aria-hidden="true" />
                <Input
                  bind:ref={searchEl}
                  type="search"
                  aria-label="Search every changed record by name or id"
                  placeholder="Search every change: a name or an id"
                  class="h-8 pr-14 pl-8 text-[13px] [&::-webkit-search-cancel-button]:hidden"
                  bind:value={query}
                  oninput={() => (summaryView = false)}
                  onkeydown={(e: KeyboardEvent) => {
                    if (e.key === 'Escape' && query) {
                      query = '';
                      e.stopPropagation();
                    } else if (e.key === 'ArrowDown') {
                      e.preventDefault();
                      const i = rows.findIndex((r) => r.kind === 'rec');
                      if (i >= 0) moveTo(i);
                      treeEl?.focus();
                    } else if (e.key === 'Enter') {
                      const i = rows.findIndex((r) => r.kind === 'rec');
                      if (i >= 0) activate(i);
                    }
                  }}
                />
                {#if query}
                  <button type="button" class="text-muted-foreground hover:text-foreground absolute top-1/2 right-2 grid size-5 -translate-y-1/2 place-items-center rounded" aria-label="Clear search" title="Clear (Esc)" onclick={() => ((query = ''), searchEl?.focus())}><X class="size-3.5" aria-hidden="true" /></button>
                {:else}
                  <kbd class="mono text-muted-foreground bg-secondary pointer-events-none absolute top-1/2 right-2 -translate-y-1/2 rounded border px-1.5 text-[11px]" aria-hidden="true">/</kbd>
                {/if}
              </div>
              <SelectField ariaLabel="Group changes by" options={diffByOptions} value={diffBy} onchange={setDiffBy} class="w-40 shrink-0 text-[12px]" />
            </div>
            <div class="flex min-w-0 flex-wrap items-center gap-1.5">
              <div class="flex flex-wrap gap-1" role="group" aria-label="Show records">
                {#each stateChips as c (c.id)}
                  <FilterChip pressed={stateFilter === c.id} label={c.label} count={chipCount(c.id)} onclick={() => setState(c.id)} />
                {/each}
              </div>
              <span class="flex-1"></span>
              {#if searching}
                <span class="text-muted-foreground text-[12px] whitespace-nowrap">
                  {#if searchBusy && !hits}Searching…{:else if found}<b class="text-foreground font-semibold">{int(found.n)}</b> in {int(found.tables)} {found.tables === 1 ? 'table' : 'tables'}{#if hits && hits.total > hits.hits.length}{' · '}first {int(hits.hits.length)} of {int(hits.total)}{/if}{/if}
                </span>
              {/if}
              <Button variant={summaryView ? 'secondary' : 'ghost'} size="xs" aria-pressed={summaryView} title="Counts per table instead of the tree" onclick={() => (summaryView = !summaryView)}><TableProperties aria-hidden="true" /> Summary</Button>
              <Button variant="ghost" size="icon-xs" aria-label="Open every table" title="Open every table" disabled={summaryView} onclick={expandAll}><ChevronsUpDown aria-hidden="true" /></Button>
              <Button variant="ghost" size="icon-xs" aria-label="Close every table" title="Close every table" disabled={summaryView} onclick={collapseAll}><ChevronsDownUp aria-hidden="true" /></Button>
            </div>
          </div>

          {#if summaryView}
            <DiffSummaryTable tables={summary.tables} onpick={(ds, t) => void reveal(ds, t)} />
          {:else if searching && searchError}
            <div class="p-2"><ErrorState title="Search failed" error={searchError} /></div>
          {:else if searching && !hits}
            <div class="grid gap-1.5 p-2.5">{#each { length: 6 } as _, i (i)}<Skeleton class="h-7 w-full" />{/each}</div>
          {:else if !rows.length}
            {#if searching}
              <Empty class="px-4 text-[12.5px]">
                No changed record matches “{q2}”{stateFilter !== 'all' ? ` among ${stateFilter} records` : ''}. The search looks at record names and ids in every table.
                {#snippet action()}<Button variant="outline" size="sm" onclick={() => ((query = ''), setState('all'))}>Clear search and filters</Button>{/snippet}
              </Empty>
            {:else if stateFilter !== 'all'}
              <Empty class="px-4 text-[12.5px]">
                No {stateFilter} record in this comparison.
                {#snippet action()}<Button variant="outline" size="sm" onclick={() => setState('all')}>Show all records</Button>{/snippet}
              </Empty>
            {:else}
              <Empty class="px-4 text-[12.5px]">No table in the comparison.</Empty>
            {/if}
          {:else}
            <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
            <div
              bind:this={treeEl}
              bind:clientHeight={treeH}
              role="tree"
              aria-label="Changes by dataset, table and group"
              tabindex="0"
              aria-activedescendant="dft-{activeIndex}"
              class="group/tree focus-visible:ring-ring/60 relative min-h-0 flex-1 overflow-auto outline-none focus-visible:ring-2 focus-visible:ring-inset"
              onscroll={() => (treeTop = treeEl?.scrollTop ?? 0)}
              onkeydown={treeKey}
            >
              <div role="presentation" class="relative" style="height: {offs.at(-1)}px">
                {#each rows.slice(vis.first, vis.end) as r, k (r.key)}
                  {@const i = vis.first + k}
                  {@const act = i === activeIndex}
                  {@const pos = `top: ${offs[i]}px; height: ${ROW_H[r.kind]}px;`}
                  {#if r.kind === 'opts'}
                    {@const m = meta.get(r.id)}
                    {@const ident = m && m !== 'loading' ? m.identity : r.table.identity}
                    <div role="none" class="absolute right-0 left-0 flex items-center gap-2 pr-2.5" style="{pos} padding-left: {8 + r.depth * 18 + 6}px">
                      {#if m && m !== 'loading' && m.fields.length}
                        <SelectField ariaLabel="Only records where this field changed" options={[{ id: '', label: 'Any changed field' }, ...m.fields.map((f) => ({ id: f.value, label: `${f.value} (${int(f.count)})` }))]} value={tableField.get(r.id) ?? ''} onchange={(v) => setField(r.id, v)} class="max-w-[42%] min-w-0 text-[12px]" />
                      {/if}
                      {#if m && m !== 'loading' && m.options.length}
                        <SelectField ariaLabel="Match records of {r.table.table} by" options={[{ id: '', label: `Match by ${ident ?? 'position'}` }, ...m.options.filter((c) => c !== ident).map((c) => ({ id: c, label: `Match by ${c}` }))]} value={tableIdent.get(r.id) ?? ''} onchange={(v) => setIdentity(r.id, v)} class="max-w-[38%] min-w-0 text-[12px]" />
                      {/if}
                      <span class="flex-1"></span>
                      <Button variant="outline" size="xs" class="shrink-0" title="The whole table, in Datasets" onclick={() => openTableInDatasets(r.table)}><Sheet_ aria-hidden="true" /> Open table in Datasets</Button>
                    </div>
                  {:else}
                    <!-- svelte-ignore a11y_click_events_have_key_events -->
                    <div
                      id="dft-{i}"
                      role="treeitem"
                      aria-level={r.depth + 1}
                      aria-expanded={expandable(r) ? r.open : undefined}
                      aria-selected={r.kind === 'rec' ? isPicked(r) : undefined}
                      tabindex="-1"
                      class={cn(
                        'absolute right-0 left-0 flex min-w-0 cursor-pointer items-center gap-2 pr-2.5',
                        'hover:bg-accent/45',
                        act && 'group-focus/tree:bg-accent/60 group-focus/tree:shadow-[inset_0_0_0_1px_color-mix(in_srgb,var(--primary)_45%,transparent)]',
                        isPicked(r) && 'bg-primary/12 shadow-[inset_3px_0_0_var(--primary)]',
                        (r.kind === 'tb' || r.kind === 'samesum' || (r.kind === 'same' && i > 0 && rows[i - 1]?.kind !== 'same')) && 'border-t border-border/70',
                      )}
                      style="{pos} {indent(r.depth)}"
                      onclick={() => {
                        // The tree keeps focus (active descendant), so the arrow keys work after a click.
                        treeEl?.focus({ preventScroll: true });
                        activate(i);
                      }}
                    >
                      {#if r.kind === 'ds'}
                        {@render chev(r)}
                        <Database class="text-muted-foreground size-3.5 shrink-0" aria-hidden="true" />
                        <span class="mono min-w-0 truncate text-[12.5px] font-semibold">{r.dataset}</span>
                        <span class="sr-only">{countWords(r.counts)}</span>
                        <DiffCountsView counts={r.counts} />
                      {:else if r.kind === 'tb'}
                        {@render chev(r)}
                        <Table2 class="text-muted-foreground size-3.5 shrink-0" aria-hidden="true" />
                        <span class="min-w-0 truncate text-[13px] font-semibold">{r.table.table}</span>
                        {#if r.table.presence !== 'both'}<span class="text-muted-foreground shrink-0 rounded border px-1 text-[10.5px] font-semibold whitespace-nowrap">{r.table.presence === 'only-a' ? 'only in A' : 'only in B'}</span>{/if}
                        <span class="mono text-muted-foreground shrink-0 text-[11.5px] whitespace-nowrap" title="Records that are the same on both sides">{int(r.table.same)} same</span>
                        <span class="sr-only">{countWords(r.counts)}</span>
                        <DiffCountsView counts={r.counts} />
                      {:else if r.kind === 'gp'}
                        {@render chev(r)}
                        <span class="min-w-0 truncate text-[12.5px]">{r.label}</span>
                        <span class="sr-only">{countWords(r.counts)}</span>
                        <DiffCountsView counts={r.counts} />
                      {:else if r.kind === 'rec'}
                        {@const t = titled(r.record.id, r.record.label, dev.showIds)}
                        {@render chev(r)}
                        <StateTag state={r.record.state} />
                        <span class="flex min-w-0 flex-1 flex-col gap-px" title={t.secondary ? `${t.primary}\n${r.record.id}` : r.record.id}>
                          <span class="flex min-w-0 items-baseline gap-2">
                            <span class={cn('min-w-0 truncate text-[12.5px] font-medium', !t.secondary && 'mono text-[12px]')}>{t.primary}</span>
                            {#if t.secondary}<span class="text-muted-foreground mono min-w-0 shrink-[2] truncate text-[10.5px]">{t.secondary}</span>{/if}
                          </span>
                          <span class={cn('text-muted-foreground truncate text-[11.5px]', r.record.state === 'changed' && 'mono text-[11px]')}>{fieldsLine(r.record)}</span>
                        </span>
                      {:else if r.kind === 'more'}
                        {@render chev(r)}
                        <span class="text-primary text-[12px] font-medium">{r.loading ? 'Loading…' : `Show ${int(Math.min(PAGE, r.left))} more`}</span>
                        <span class="text-muted-foreground text-[11.5px]">{int(r.left)} not shown</span>
                      {:else if r.kind === 'gmore'}
                        {@render chev(r)}
                        <span class="text-muted-foreground text-[12px]">{int(r.more)} more groups not listed: search by name or id to reach them</span>
                      {:else if r.kind === 'wait'}
                        {@render chev(r)}
                        {#if r.error !== null}
                          <span class="text-destructive min-w-0 truncate text-[12px]" title={r.error}>Could not list these records</span>
                          <span class="text-primary shrink-0 text-[12px] font-medium">Try again</span>
                        {:else}
                          <Skeleton class="h-3.5 w-40" /><span class="sr-only">Loading</span>
                        {/if}
                      {:else if r.kind === 'none'}
                        {@render chev(r)}
                        <span class="text-muted-foreground text-[12px]">No record here matches the field filter.</span>
                      {:else if r.kind === 'same'}
                        {@render chev(r)}
                        <Table2 class="text-muted-foreground size-3.5 shrink-0" aria-hidden="true" />
                        <span class="text-muted-foreground min-w-0 truncate text-[13px] font-medium">{r.table.table}</span>
                        <span class="mono text-muted-foreground shrink-0 text-[11.5px] whitespace-nowrap">{int(r.table.same)} same</span>
                        <span class="mono text-muted-foreground ml-auto shrink-0 text-[11px]" title="No record differs. Click to open it in Datasets.">no changes</span>
                      {:else if r.kind === 'samesum'}
                        {@render chev(r)}
                        {#if r.shown}
                          <span class="text-muted-foreground text-[12px]">Hide the {r.names.length} unchanged {r.names.length === 1 ? 'table' : 'tables'}</span>
                        {:else}
                          <span class="text-muted-foreground min-w-0 truncate text-[12px]">{r.names.length} {r.names.length === 1 ? 'table' : 'tables'} unchanged<span class="opacity-70">{' · '}{r.names.join(', ')}</span></span>
                          <span class="text-primary ml-auto shrink-0 text-[12px] font-medium">Show</span>
                        {/if}
                      {/if}
                    </div>
                  {/if}
                {/each}
              </div>
            </div>
          {/if}
          <div class="text-muted-foreground flex items-center justify-between gap-3 overflow-hidden border-t px-3 py-1.5 text-[11.5px] whitespace-nowrap">
            <span class="truncate">{int(sum.records)} changed {sum.records === 1 ? 'record' : 'records'} in {int(sum.changedTables)} of {int(sum.tables)} tables</span>
            <span class="hidden items-center gap-2.5 @3xl/diff:flex" aria-hidden="true">
              <span><kbd class="mono rounded border px-1 text-[10.5px]">↑</kbd><kbd class="mono ml-0.5 rounded border px-1 text-[10.5px]">↓</kbd> move</span>
              <span><kbd class="mono rounded border px-1 text-[10.5px]">→</kbd><kbd class="mono ml-0.5 rounded border px-1 text-[10.5px]">←</kbd> open / close</span>
              <span><kbd class="mono rounded border px-1 text-[10.5px]">F6</kbd> next pane</span>
            </span>
          </div>
        </section>

        {#if !narrow}
          <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
          <div
            role="separator"
            aria-orientation="vertical"
            aria-label="Resize the change list"
            aria-valuenow={Math.round(shownW)}
            aria-valuemin={TREE_MIN}
            tabindex="0"
            title="Drag to resize; double-click to reset"
            class="hover:bg-primary/40 focus-visible:bg-primary/60 mx-0.5 w-1.5 shrink-0 cursor-col-resize touch-none rounded outline-none"
            onkeydown={dividerKey}
            ondblclick={() => setTreeW(TREE_DEFAULT)}
            onpointerdown={(e) => {
              drag = { x: e.clientX, w: shownW };
              (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
            }}
            onpointermove={(e) => drag && setTreeW(drag.w + e.clientX - drag.x)}
            onpointerup={() => (drag = null)}
            onpointercancel={() => (drag = null)}
          ></div>
        {/if}

        {#if narrow && drawer}
          <button type="button" class="absolute inset-0 z-20 cursor-default rounded-lg bg-black/40" aria-label="Close the field changes" tabindex="-1" onclick={() => closeDrawer()}></button>
        {/if}
        <section
          class={cn(
            'bg-card flex min-h-0 min-w-0 flex-col overflow-hidden rounded-lg border',
            narrow ? 'absolute inset-y-0 right-0 z-30 w-[min(600px,94%)] shadow-[-16px_0_40px_rgb(0_0_0/0.6)]' : 'flex-1',
            narrow && !drawer && 'hidden',
          )}
          style={narrow ? '' : `min-width: ${DETAIL_MIN}px`}
          aria-label="Field changes"
          role={narrow && drawer ? 'dialog' : undefined}
          aria-modal={narrow && drawer ? 'true' : undefined}
          data-stop
          tabindex="-1"
        >
          {#if sel}
            <DiffFieldPane
              {field}
              loading={fieldLoading}
              error={fieldError}
              dataset={sel.dataset}
              table={sel.table}
              group={sel.group}
              identity={summary.tables.find((t) => t.dataset === sel!.dataset && t.table === sel!.table)?.identity ?? null}
              listLabel={pickedRecord?.label ?? null}
              aLabel={label(summary.a)}
              bLabel={label(summary.b)}
              showClose={narrow}
              bind:headingEl
              oncrumb={(lv) => void reveal(sel!.dataset, lv === 'table' ? sel!.table : null)}
              onopen={openInDatasets}
              onlink={followLink}
              onclose={() => closeDrawer()}
            />
          {:else}
            <div class="m-auto max-w-[340px] p-6 text-center">
              <p class="m-0 mb-1 text-[13.5px] font-semibold">{sum.records ? 'Pick a changed record' : 'Nothing differs'}</p>
              <p class="text-muted-foreground m-0 text-[12.5px]">
                {sum.records ? `Open a table on the left and pick a record to see each field in ${label(summary.a)} and ${label(summary.b)}.` : `Every table is the same in ${label(summary.a)} and ${label(summary.b)}.`}
              </p>
            </div>
          {/if}
        </section>
      </div>
    {/if}
  </div>
{/if}
