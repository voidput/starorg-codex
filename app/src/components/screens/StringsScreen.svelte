<script lang="ts">
  /**
   * Strings (spec 9.4): every key of the channel (about 91,000) in a virtualised grid. Rows are
   * fetched in pages as they scroll into view, so the DOM holds about 40 rows at any time.
   * Search, source facets, the generator (category) filter, groups and "changed only" filter
   * on the backend. Keyboard: arrows,
   * Page Up/Down, Home/End move the row; Enter opens the detail sheet. One row is always in the
   * tab order: the active row, or the first visible one once the active row has scrolled out of
   * the window. Columns follow the grid's width (Group goes first, then Original).
   *
   * Groups (addendum 8.5): a 240 px group tree beside the grid (a "Groups" popover below
   * 1,000 px, a 36 px rail when collapsed), group-by None / Type / Manufacturer / Size, and a
   * removable chip per selected group, manufacturer and size. Selection, open nodes and
   * group-by are remembered per channel in this webview's local storage. F6 / Shift+F6 move
   * between the tree, the filter bar and the grid.
   *
   * Owners: the first column says what a key is in words ("Bracer · description", from the
   * cached GameData, no Developer mode), with the raw key under it while "Show keys" is on
   * (remembered in local storage). A shared key reads "N records · field" and opens a list of
   * its owners. Ctrl+C on a row, or its copy button, copies the key.
   *
   * Text: one column. A changed row shows the result with added words highlighted and, under
   * it, a muted WAS line with the original and removed words struck ("Original" switch).
   * Rows are one line (32 px) or two (44 px: keys on, or a WAS line), so the window uses
   * per-row offsets (lib/stringsLayout.ts) with estimated heights for pages not loaded yet and
   * keeps the top row in place when a page arrives. Space expands a row to its full text.
   */
  import Search from '@lucide/svelte/icons/search';
  import Check from '@lucide/svelte/icons/check';
  import X from '@lucide/svelte/icons/x';
  import ListTree from '@lucide/svelte/icons/list-tree';
  import PanelLeftClose from '@lucide/svelte/icons/panel-left-close';
  import PanelLeftOpen from '@lucide/svelte/icons/panel-left-open';
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import Copy from '@lucide/svelte/icons/copy';
  import { Button } from '@/components/ui/button';
  import GroupTree from '@/components/strings/GroupTree.svelte';
  import { tick, untrack } from 'svelte';
  import { Input } from '@/components/ui/input';
  import { Skeleton } from '@/components/ui/skeleton';
  import SwitchRow from '@/components/common/SwitchRow.svelte';
  import SelectField from '@/components/common/SelectField.svelte';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import ErrorState from '@/components/common/ErrorState.svelte';
  import Empty from '@/components/common/Empty.svelte';
  import StringDetailSheet from '@/components/strings/StringDetailSheet.svelte';
  import TextPieces from '@/components/strings/TextPieces.svelte';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import Pencil from '@lucide/svelte/icons/pencil';
  import { anchorTop, buildLayout, estimateHeight, revealRow, rowHeight, type Layout } from '@/lib/stringsLayout';
  import { textLines, type TextLines } from '@/lib/stringsText';
  import { api, toContractError, type ContractError } from '@/lib/contract/client';
  import type { FacetCount, GroupBy, GroupNode, GroupState, KeyOwner, StringRow, StringSort, StringSource } from '@/lib/contract/types';
  import { ownerContext, ownerLabel, sharedLabel } from '@/lib/strowner';
  import { toast } from '@/lib/stores/toast.svelte';
  import { CATEGORY_LABEL, int, SOURCE_LABEL, SOURCE_TONE } from '@/lib/format';
  import { chips as groupChips, parsePrefs, sizeId, sizeOf, type GroupPrefs } from '@/lib/grouptree';
  import { app } from '@/lib/stores/app.svelte';
  import { cn } from '@/lib/utils';

  const PAGE = 200;
  const OVERSCAN = 8;

  // A loc key handed over from the Dev screens (Explorer, Datasets) becomes the search.
  let search = $state(app.stringsSearch ?? '');
  let debounced = $state(app.stringsSearch ?? '');
  app.stringsSearch = null;
  let sources = $state<StringSource[]>([]);
  let changedOnly = $state(false);
  /** Which generator touched the row (`StringRow.category`); separate from the group tree. */
  let category = $state<string>('all');
  let categoryFacets = $state<FacetCount[]>([]);
  let sort = $state<StringSort>('group');

  let total = $state<number | null>(null);
  let all = $state(0);
  let sourceFacets = $state<FacetCount[]>([]);
  let groupNodes = $state<GroupNode[]>([]);
  let groupState = $state<GroupState>('exact');
  /** `dim:id` -> label of every node seen, for chips of a dimension the tree is not showing. */
  const known = new Map<string, string>();
  let pages = $state<Record<number, StringRow[]>>({});
  let error = $state<ContractError | null>(null);
  let gen = 0;
  const loading = new Set<number>();

  let scroller = $state<HTMLElement | null>(null);
  let scrollTop = $state(0);
  let viewH = $state(600);
  let gridW = $state(1000);
  let grid = $state<HTMLElement | null>(null);
  let active = $state(0);
  let openKey = $state<string | null>(null);
  let sheet = $state(false);

  $effect(() => {
    const s = search;
    const t = setTimeout(() => (debounced = s.trim()), 200);
    return () => clearTimeout(t);
  });

  // A mission picked in Ctrl+K: its title key as the search, its texts open beside it.
  $effect(() => {
    const p = app.takePick('strings');
    if (p?.to !== 'mission-text') return;
    untrack(() => {
      search = debounced = p.key;
      openRow(p.key);
    });
  });

  const target = $derived(app.target);
  const tkey = $derived(target ? `${target.install}/${target.channel}` : '');

  // Group prefs per channel (local storage; may be blocked or stale, so always validated).
  const PREFS = (k: string) => `starorg.strings.groups.${k}`;
  const RAIL = 'starorg.strings.tree-collapsed';
  let prefs = $state<GroupPrefs>(parsePrefs(null));
  let prefsFor = '';
  let railed = $state(readRail());
  const SHOW_KEYS = 'starorg.strings.show-keys';
  let showKeys = $state(readFlag(SHOW_KEYS));
  /** The WAS line (the original) under changed texts. */
  const SHOW_ORIG = 'starorg.strings.show-original';
  let showOrig = $state(readFlag(SHOW_ORIG));
  function readFlag(k: string): boolean {
    try {
      return localStorage.getItem(k) !== '0';
    } catch {
      return true;
    }
  }
  $effect(() => {
    const v = [showKeys ? '1' : '0', showOrig ? '1' : '0'] as const;
    try {
      localStorage.setItem(SHOW_KEYS, v[0]);
      localStorage.setItem(SHOW_ORIG, v[1]);
    } catch {
      /* ignore */
    }
  });
  function readRail(): boolean {
    try {
      return localStorage.getItem(RAIL) === '1';
    } catch {
      return false;
    }
  }
  $effect(() => {
    const k = tkey;
    if (!k || k === prefsFor) return;
    untrack(() => {
      try {
        prefs = parsePrefs(localStorage.getItem(PREFS(k)));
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
      localStorage.setItem(PREFS(prefsFor), v);
    } catch {
      /* storage blocked: prefs last for this session only */
    }
  });
  $effect(() => {
    const v = railed ? '1' : '0';
    try {
      localStorage.setItem(RAIL, v);
    } catch {
      /* ignore */
    }
  });

  let groupsRev = $state(0);
  const groupBy = $derived<GroupBy>(prefs.groupBy);
  const effSort = $derived<StringSort>(groupBy === 'none' && sort === 'group' ? 'key' : sort);
  const qkey = $derived(
    JSON.stringify([tkey, prefsFor === tkey, debounced, sources, category, changedOnly, effSort, prefs.groupBy, prefs.groups, prefs.manufacturers, prefs.sizes, app.rev, groupsRev]),
  );

  function query(offset: number) {
    return {
      target: $state.snapshot(target!),
      search: debounced,
      sources: [...sources],
      categories: category === 'all' ? [] : [category],
      changed_only: changedOnly,
      sort: effSort,
      offset,
      limit: PAGE,
      groups: [...prefs.groups],
      manufacturers: [...prefs.manufacturers],
      sizes: [...prefs.sizes],
      group_by: prefs.groupBy,
    };
  }

  async function loadPage(p: number, g: number) {
    if (loading.has(p) || pages[p] || !target) return;
    loading.add(p);
    try {
      const r = await api.queryStrings(query(p * PAGE));
      if (g !== gen) return;
      pages[p] = r.rows;
      total = r.total;
      all = r.all;
      groupState = r.group_state;
      // Facets and the tree come with the first page only; later pages keep them.
      if (r.offset === 0) {
        sourceFacets = r.sources;
        categoryFacets = r.categories;
        groupNodes = r.groups;
        const dim = r.groups.length && prefs.groupBy !== 'none' ? ({ type: 'groups', manufacturer: 'manufacturers', size: 'sizes' } as const)[prefs.groupBy] : null;
        if (dim) for (const n of r.groups) known.set(`${dim}:${n.id}`, n.label);
      }
      error = null;
    } catch (e) {
      if (g === gen) error = toContractError(e);
    } finally {
      loading.delete(p);
    }
  }

  // A new query resets the cache and scrolls to the top.
  $effect(() => {
    void qkey;
    if (!tkey || prefsFor !== tkey) return;
    untrack(() => {
      gen++;
      pages = {};
      loading.clear();
      total = null;
      active = 0;
      exp = -1;
      expH = 0;
      if (scroller) scroller.scrollTop = 0;
      scrollTop = 0;
      void loadPage(0, gen);
    });
  });

  // Row geometry: real heights for loaded pages, an estimate for the rest, one expanded row.
  /** The expanded row (full text under it) and the height it adds. */
  let exp = $state(-1);
  let expH = $state(0);
  const est = $derived(estimateHeight(showKeys, showOrig, sourceFacets, sources, changedOnly));
  const layout = $derived.by<Layout>(() => {
    const k = showKeys;
    const o = showOrig;
    return buildLayout(
      total ?? 0,
      PAGE,
      est,
      (p) => pages[p]?.map((r) => rowHeight(r, k, o)) ?? null,
      exp >= 0 ? { index: exp, h: expH } : null,
    );
  });
  // A page arriving (or keys, originals, an expanded row) changes heights above the view:
  // keep the row at the top of the view where it was. Runs after the DOM update, before paint.
  let prevLayout: Layout | null = null;
  $effect(() => {
    const l = layout;
    untrack(() => {
      const prev = prevLayout;
      prevLayout = l;
      if (!prev || !scroller || prev === l) return;
      const t = anchorTop(prev, l, scrollTop);
      if (Math.abs(t - scroller.scrollTop) > 0.5) scroller.scrollTop = t;
      scrollTop = scroller.scrollTop;
    });
  });
  /** Measures the expanded row; its height beyond the normal row goes into the layout. */
  function measureRow(el: HTMLElement) {
    const i = Number(el.dataset.row);
    const r = rowAt(i);
    if (i !== exp || !r) return;
    const extra = Math.max(0, el.getBoundingClientRect().height - rowHeight(r, showKeys, showOrig));
    if (Math.abs(extra - expH) > 0.5) expH = extra;
  }
  function measureExp(el: HTMLElement, on: boolean) {
    let ro: ResizeObserver | null = null;
    const set = (v: boolean) => {
      ro?.disconnect();
      ro = null;
      if (!v) return;
      ro = new ResizeObserver(() => measureRow(el));
      // Border box: the expanded row's top padding counts too.
      ro.observe(el, { box: 'border-box' });
    };
    set(on);
    return { update: set, destroy: () => ro?.disconnect() };
  }
  // Keys or Original change the normal row's height while a row stays expanded, and the
  // expanded row itself may not resize: measure it again after the DOM update.
  $effect(() => {
    void showKeys;
    void showOrig;
    const i = exp;
    if (i < 0) return;
    void tick().then(() => {
      const el = scroller?.querySelector<HTMLElement>(`[data-row="${i}"]`);
      if (el) untrack(() => measureRow(el));
    });
  });
  function toggleExp(i: number) {
    expH = 0;
    exp = exp === i ? -1 : i;
    active = i;
  }

  const first = $derived(Math.max(0, layout.indexAt(scrollTop) - OVERSCAN));
  const last = $derived(Math.min((total ?? 0) - 1, layout.indexAt(scrollTop + viewH) + OVERSCAN));
  $effect(() => {
    if (total === null) return;
    const lo = Math.floor(first / PAGE);
    const hi = Math.floor(Math.max(last, 0) / PAGE);
    untrack(() => {
      for (let p = lo; p <= hi; p++) void loadPage(p, gen);
    });
  });
  const visible = $derived.by(() => {
    const out: { i: number; row: StringRow | null }[] = [];
    for (let i = first; i <= last; i++) out.push({ i, row: pages[Math.floor(i / PAGE)]?.[i % PAGE] ?? null });
    return out;
  });

  $effect(() => {
    if (!scroller) return;
    const ro = new ResizeObserver(() => (viewH = scroller!.clientHeight));
    ro.observe(scroller);
    return () => ro.disconnect();
  });
  $effect(() => {
    if (!grid) return;
    const ro = new ResizeObserver(() => (gridW = grid!.clientWidth));
    ro.observe(grid);
    return () => ro.disconnect();
  });
  const showGroup = $derived(gridW >= 880);
  const colCount = $derived(4 + Number(showGroup));
  const cols = $derived(
    showGroup
      ? 'grid grid-cols-[24px_minmax(200px,270px)_minmax(0,1fr)_92px_140px]'
      : gridW >= 640
        ? 'grid grid-cols-[24px_minmax(170px,220px)_minmax(0,1fr)_92px]'
        : 'grid grid-cols-[24px_minmax(130px,170px)_minmax(0,1fr)_88px]',
  );
  /** Width of the Text column, for where a one-line excerpt starts. */
  let textW = $state(500);
  const textCols = $derived(Math.max(20, Math.floor(textW / 6.9)));
  /** Text lines of the drawn rows, cached per key and text until the width or search changes. */
  let linesFor = '';
  let linesCache = new Map<string, TextLines>();
  function lines(r: StringRow, full = false): TextLines {
    const ctx = `${textCols}\u0001${debounced}`;
    if (ctx !== linesFor) {
      linesFor = ctx;
      linesCache = new Map();
    }
    const k = `${full ? 1 : 0}\u0001${r.key}\u0001${r.original}\u0001${r.result}`;
    let v = linesCache.get(k);
    if (!v) {
      if (linesCache.size > 600) linesCache.clear();
      v = textLines(r.original, r.result, { cols: textCols, search: debounced, excerpt: !full });
      linesCache.set(k, v);
    }
    return v;
  }
  /** The text as a tooltip: line breaks real, tags dropped. */
  const plain = (s: string) => s.replace(/\\n/g, '\n').replace(/<\/?EM\d>/g, '');
  /** The row in the tab order: the active one while it is in the DOM, else the first visible one. */
  const firstShown = $derived(Math.min(Math.max(0, (total ?? 1) - 1), layout.indexAt(scrollTop)));
  const tabRow = $derived(active >= first && active <= last ? active : firstShown);

  function rowAt(i: number) {
    return pages[Math.floor(i / PAGE)]?.[i % PAGE] ?? null;
  }

  async function focusRow(i: number) {
    if (!scroller || total === null || total === 0) return;
    active = Math.max(0, Math.min(total - 1, i));
    const t = revealRow(layout, active, scroller.scrollTop, scroller.clientHeight);
    if (t !== null) scroller.scrollTop = t;
    scrollTop = scroller.scrollTop;
    await tick();
    scroller.querySelector<HTMLElement>(`[data-row="${active}"]`)?.focus();
  }

  function onKey(e: KeyboardEvent) {
    if (total === null) return;
    const per = Math.max(1, Math.floor(viewH / est) - 1);
    const map: Record<string, number> = { ArrowDown: active + 1, ArrowUp: active - 1, PageDown: active + per, PageUp: active - per, Home: 0, End: total - 1 };
    // Keys on a button in a row (owners, copy, expand, the expanded row's actions) are that
    // button's; only moving between rows passes through a mouse-only one (tabindex -1, focused
    // by a click), so the arrows keep working after clicking the expand chevron.
    const btn = (e.target as HTMLElement).closest?.('button');
    if (btn && !(btn.tabIndex < 0 && e.key in map)) return;
    if (e.key in map) {
      e.preventDefault();
      void focusRow(map[e.key]!);
    } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'c' && !window.getSelection()?.toString()) {
      const r = rowAt(active);
      if (r) {
        e.preventDefault();
        void copyKey(r.key);
      }
    } else if (e.key.toLowerCase() === 'o' && !e.ctrlKey && !e.metaKey && !e.altKey) {
      const r = rowAt(active);
      const anchor = r && r.owners > 1 ? scroller?.querySelector<HTMLElement>(`[data-row="${active}"] [data-owners]`) : null;
      if (r && anchor) {
        e.preventDefault();
        void openOwners(anchor, r);
      }
    } else if (e.key === ' ') {
      if (rowAt(active)) {
        e.preventDefault();
        toggleExp(active);
      }
    } else if (e.key === 'Enter') {
      const r = rowAt(active);
      if (r) {
        e.preventDefault();
        openRow(r.key);
      }
    }
  }

  function openRow(key: string) {
    openKey = key;
    sheet = true;
  }

  async function copyKey(key: string) {
    try {
      await navigator.clipboard.writeText(key);
      toast('success', 'Copied the key', key);
    } catch {
      toast('error', 'The clipboard is not available here');
    }
  }

  // Owners of a shared key, in a popover beside its cell.
  let ownersPop = $state<{ key: string; top: number; left: number; list: KeyOwner[] | null; failed: boolean } | null>(null);
  let ownersEl = $state<HTMLElement | null>(null);
  let ownersFrom: HTMLElement | null = null;
  /** Open the owners of `r` beside `anchor` (its "N records" button); focus returns to the row. */
  async function openOwners(anchor: HTMLElement, r: StringRow) {
    if (!target) return;
    if (ownersPop?.key === r.key) {
      ownersPop = null;
      return;
    }
    ownersFrom = anchor.closest<HTMLElement>('[role=row]');
    const b = anchor.getBoundingClientRect();
    const left = Math.max(8, Math.min(b.left, innerWidth - 328));
    const top = b.bottom + 4 + 260 > innerHeight ? Math.max(8, b.top - 264) : b.bottom + 4;
    ownersPop = { key: r.key, top, left, list: null, failed: false };
    const key = r.key;
    try {
      const d = await api.stringDetail({ target: $state.snapshot(target), key });
      if (ownersPop?.key === key) ownersPop.list = d.owners;
    } catch {
      if (ownersPop?.key === key) ownersPop.failed = true;
    }
    await tick();
    ownersEl?.focus();
  }
  function closeOwners(refocus = false) {
    ownersPop = null;
    if (refocus) ownersFrom?.focus();
  }
  $effect(() => {
    if (!ownersPop) return;
    const away = (e: PointerEvent) => {
      if (ownersEl && !ownersEl.contains(e.target as Node) && !(e.target as HTMLElement).closest?.('[data-owners]')) closeOwners();
    };
    const off = () => closeOwners();
    window.addEventListener('pointerdown', away, true);
    window.addEventListener('resize', off);
    scroller?.addEventListener('scroll', off, { passive: true });
    return () => {
      window.removeEventListener('pointerdown', away, true);
      window.removeEventListener('resize', off);
      scroller?.removeEventListener('scroll', off);
    };
  });
  $effect(() => {
    void qkey;
    untrack(() => (ownersPop = null));
  });

  function toggleSource(s: StringSource) {
    sources = sources.includes(s) ? sources.filter((x) => x !== s) : [...sources, s];
  }

  function patchRow(row: StringRow) {
    for (const [p, rows] of Object.entries(pages)) {
      const i = rows.findIndex((r) => r.key === row.key);
      if (i >= 0) pages[Number(p)]![i] = row;
    }
  }

  const facetCount = (id: string) => sourceFacets.find((f) => f.id === id)?.count ?? 0;
  const sorts = $derived<{ id: StringSort; label: string }[]>([
    ...(groupBy === 'none' ? [] : [{ id: 'group' as const, label: 'Sort: Group' }]),
    { id: 'owner', label: 'Sort: Name A–Z' },
    { id: 'key', label: 'Sort: Key A–Z' },
    { id: 'key-desc', label: 'Sort: Key Z–A' },
    { id: 'category', label: 'Sort: Kind' },
    { id: 'source', label: 'Sort: Changed first' },
  ]);
  const catOptions = $derived([
    { id: 'all', label: 'Kind: All' },
    ...(categoryFacets.length ? categoryFacets : Object.keys(CATEGORY_LABEL).map((id) => ({ id, count: 0 }))).map((f) => ({
      id: f.id,
      label: `Kind: ${CATEGORY_LABEL[f.id] ?? f.id} (${int(f.count)})`,
    })),
  ]);
  const groupBys: { id: GroupBy; label: string }[] = [
    { id: 'type', label: 'Group by: Type' },
    { id: 'manufacturer', label: 'Group by: Manufacturer' },
    { id: 'size', label: 'Group by: Size' },
    { id: 'none', label: 'Group by: None' },
  ];
  /** "/" focuses the search (not while typing elsewhere). */
  let searchEl = $state<HTMLInputElement | null>(null);
  function onSlash(e: KeyboardEvent) {
    if (e.key !== '/' || e.ctrlKey || e.metaKey || e.altKey || e.defaultPrevented) return;
    const t = e.target as HTMLElement | null;
    if (t?.closest?.('input, textarea, select, [contenteditable=""], [contenteditable="true"], [role=dialog]')) return;
    e.preventDefault();
    searchEl?.focus();
  }

  // The tree shows the dimension of group-by; its selection is that dimension's filter.
  const treeSelected = $derived(
    groupBy === 'manufacturer' ? prefs.manufacturers : groupBy === 'size' ? prefs.sizes.map(sizeId) : prefs.groups,
  );
  function onTreeSelect(ids: string[]) {
    if (groupBy === 'manufacturer') prefs.manufacturers = ids;
    else if (groupBy === 'size') prefs.sizes = ids.map(sizeOf);
    else prefs.groups = ids;
  }
  const chipList = $derived.by(() => {
    void groupNodes;
    return groupChips(prefs, known);
  });
  function removeChip(dim: 'groups' | 'manufacturers' | 'sizes', id: string) {
    if (dim === 'sizes') prefs.sizes = prefs.sizes.filter((n) => n !== sizeOf(id));
    else prefs[dim] = prefs[dim].filter((x) => x !== id);
  }
  function clearGroups() {
    prefs.groups = [];
    prefs.manufacturers = [];
    prefs.sizes = [];
  }
  /** Every filter back to its default: search, sources, enhancement, changed only, groups. */
  function clearAll() {
    search = '';
    debounced = '';
    sources = [];
    category = 'all';
    changedOnly = false;
    clearGroups();
  }
  const filtered = $derived(!!search.trim() || sources.length > 0 || category !== 'all' || changedOnly || chipList.length > 0);
  const allLabel = $derived(groupBy === 'manufacturer' ? 'All manufacturers' : groupBy === 'size' ? 'All sizes' : 'All groups');
  /** "All groups" count: the facet total of the tree's dimension. */
  const treeTotal = $derived(groupNodes.filter((n) => !n.parent).reduce((a, n) => a + n.count, 0));

  // Narrow windows get a popover instead of the pane.
  let winW = $state(1280);
  const narrow = $derived(winW < 1000);
  const showPane = $derived(groupBy !== 'none' && !narrow);
  let pop = $state(false);
  let popEl = $state<HTMLElement | null>(null);
  /** Open the popover towards the left when the button sits near the right edge. */
  let popRight = $state(false);
  function togglePop() {
    if (!pop && popEl) {
      const r = popEl.getBoundingClientRect();
      const edge = (root?.getBoundingClientRect().right ?? innerWidth) - 8;
      popRight = r.left + 288 > edge;
    }
    pop = !pop;
  }
  $effect(() => {
    if (!pop) return;
    const close = (e: MouseEvent) => {
      if (popEl && !popEl.contains(e.target as Node)) pop = false;
    };
    window.addEventListener('pointerdown', close, true);
    return () => window.removeEventListener('pointerdown', close, true);
  });
  $effect(() => {
    if (!narrow || groupBy === 'none') pop = false;
  });

  // Approximate groups: read the game data once per channel and session (addendum 8.2).
  let readFor = $state('');
  let reading = $state(false);
  let readError = $state<ContractError | null>(null);
  async function readGroups() {
    if (!target) return;
    const t = $state.snapshot(target);
    reading = true;
    readError = null;
    try {
      const st = await api.readStringGroups(t);
      if (st === 'exact') groupsRev++;
    } catch (e) {
      readError = toContractError(e);
    } finally {
      reading = false;
    }
  }
  $effect(() => {
    if (groupState !== 'approximate' || total === null || groupBy === 'none') return;
    const k = tkey;
    untrack(() => {
      if (readFor === k) return;
      readFor = k;
      void readGroups();
    });
  });

  // F6 / Shift+F6: tree -> filter bar -> grid.
  let root = $state<HTMLElement | null>(null);
  function onF6(e: KeyboardEvent) {
    if (e.key !== 'F6' || !root) return;
    const tree = root.querySelector<HTMLElement>('[role=tree] [tabindex="0"]');
    const bar = root.querySelector<HTMLElement>('input[type=search]');
    const row = root.querySelector<HTMLElement>('[role=grid] [role=row][tabindex="0"]');
    const stops = [tree, bar, row].filter((x): x is HTMLElement => !!x);
    if (!stops.length) return;
    e.preventDefault();
    const at = stops.findIndex((x) => x === document.activeElement || (x.closest('[role=tree],[role=search],[role=grid]')?.contains(document.activeElement) ?? false));
    const next = at < 0 ? 0 : (at + (e.shiftKey ? stops.length - 1 : 1)) % stops.length;
    stops[next]!.focus();
  }
  const SRC: StringSource[] = ['unmodified', 'enhanced', 'patched', 'edited'];
</script>

<svelte:window bind:innerWidth={winW} onkeydown={onSlash} />

{#snippet wasTag()}<span class="mono text-muted-foreground/80 mr-1.5 inline-block rounded-[3px] border px-[3px] align-[1px] text-[9.5px] leading-[13px] font-semibold tracking-[.08em] uppercase">Was</span>{/snippet}

{#snippet approx()}
  {#if groupState === 'approximate'}
    <div class="text-muted-foreground flex items-start gap-1.5 px-2 py-1.5 text-[11.5px]" role="status">
      {#if reading}
        <LoaderCircle class="mt-0.5 size-3.5 shrink-0 animate-spin motion-reduce:animate-none" aria-hidden="true" />
        <span>Approximate groups – reading game data…</span>
      {:else if readError}
        <span class="min-w-0 flex-1">Approximate groups. {readError.code === 'busy' ? 'Another extraction is running.' : 'Could not read the game data.'}</span>
        <Button variant="link" size="xs" class="h-auto p-0" onclick={() => void readGroups()}>Retry</Button>
      {:else}
        <span>Approximate groups (from key names).</span>
      {/if}
    </div>
  {/if}
{/snippet}

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div bind:this={root} class="flex h-full min-h-[420px] gap-3" onkeydown={onF6}>
  {#if showPane}
    {#if railed}
      <div class="bg-card flex w-9 shrink-0 flex-col items-center rounded-lg border py-1.5">
        <Button variant="ghost" size="icon-sm" aria-label="Show groups" title="Show groups" onclick={() => (railed = false)}>
          <PanelLeftOpen aria-hidden="true" />
        </Button>
        <ListTree class="text-muted-foreground mt-2 size-4" aria-hidden="true" />
        {#if treeSelected.length}<span class="bg-primary mt-1 size-1.5 rounded-full" title="Groups selected" aria-hidden="true"></span>{/if}
      </div>
    {:else}
      <aside class="bg-card flex w-60 shrink-0 flex-col overflow-hidden rounded-lg border" aria-label="Groups">
        <div class="flex h-9 items-center gap-1 border-b pr-1 pl-3">
          <h2 class="eyebrow text-muted-foreground flex-1">{groupBy === 'manufacturer' ? 'Manufacturers' : groupBy === 'size' ? 'Sizes' : 'Groups'}</h2>
          <Button variant="ghost" size="icon-xs" aria-label="Hide groups" title="Hide groups" onclick={() => (railed = true)}>
            <PanelLeftClose aria-hidden="true" />
          </Button>
        </div>
        {@render approx()}
        <GroupTree nodes={groupNodes} total={treeTotal} selected={treeSelected} onselect={onTreeSelect} bind:open={prefs.open} label="Groups" {allLabel} class="flex-1 px-1" />
        <p class="text-muted-foreground flex gap-3 border-t px-3 py-2 text-[11px]">
          <span><span class="text-primary mono" aria-hidden="true">+</span> enhanced</span>
          <span><span class="text-warning mono" aria-hidden="true">✎</span> your edits</span>
        </p>
      </aside>
    {/if}
  {/if}
<div class="flex min-w-0 flex-1 flex-col gap-2">
  <div class="flex flex-wrap items-center gap-x-2 gap-y-2" role="search" aria-label="Filter strings">
    <div class={cn('relative w-full min-w-56 flex-1', narrow ? 'basis-full' : 'max-w-md')}>
      <Search class="text-muted-foreground pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2" aria-hidden="true" />
      <Input type="search" aria-label="Search names, keys and text" aria-keyshortcuts="/" placeholder="Search names, keys and text" class="h-8 pl-8 pr-8" bind:ref={searchEl} bind:value={search} />
      {#if !search}<kbd class="mono text-muted-foreground bg-secondary pointer-events-none absolute top-1/2 right-2 -translate-y-1/2 rounded border px-1.5 text-[11px] leading-4" aria-hidden="true">/</kbd>{/if}
    </div>
    <SelectField ariaLabel="Group by" options={groupBys} value={groupBy} onchange={(v) => (prefs.groupBy = v)} class="min-w-36" />
    {#if narrow && groupBy !== 'none'}
      <div class="relative" bind:this={popEl}>
        <Button variant="outline" size="sm" aria-expanded={pop} aria-controls="groups-pop" onclick={togglePop}>
          <ListTree aria-hidden="true" /> Groups{treeSelected.length ? ` (${treeSelected.length})` : ''}
        </Button>
        {#if pop}
          <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
          <div
            id="groups-pop"
            role="dialog"
            aria-label="Groups"
            tabindex="-1"
            class="bg-popover text-popover-foreground absolute top-full z-30 {popRight ? 'right-0' : 'left-0'} mt-1 flex max-h-[min(60vh,480px)] w-72 flex-col rounded-lg border p-1 shadow-lg"
            onkeydown={(e) => {
              if (e.key === 'Escape' && !e.defaultPrevented) {
                e.stopPropagation();
                pop = false;
              }
            }}
          >
            {@render approx()}
            <GroupTree nodes={groupNodes} total={treeTotal} selected={treeSelected} onselect={onTreeSelect} bind:open={prefs.open} label="Groups" {allLabel} class="flex-1" />
          </div>
        {/if}
      </div>
    {/if}
    <SelectField ariaLabel="Kind" options={catOptions} value={category} onchange={(v) => (category = v)} class="min-w-32" />
    <SelectField ariaLabel="Sort" options={sorts} value={effSort} onchange={(v) => (sort = v)} />
    <SwitchRow id="changed-only" size="sm" label="Changed only" checked={changedOnly} onchange={(v) => (changedOnly = v)} class="py-0" />
  </div>
  <div class="flex flex-wrap items-center gap-2">
    <span class="text-muted-foreground text-[12px]" id="src-label">Source</span>
    <div role="group" aria-labelledby="src-label" class="flex flex-wrap gap-1.5">
      {#each SRC as s (s)}
        <button
          type="button"
          aria-pressed={sources.includes(s)}
          class={cn(
            'focus-visible:ring-ring/60 inline-flex h-7 items-center gap-1.5 rounded-full border px-2.5 text-[12px] outline-none focus-visible:ring-2',
            sources.includes(s) ? 'border-primary bg-primary/10 text-foreground' : 'text-muted-foreground hover:text-foreground',
          )}
          onclick={() => toggleSource(s)}
        >
          {#if sources.includes(s)}<Check class="text-primary size-3.5" aria-hidden="true" />{/if}
          {SOURCE_LABEL[s]} <span class="mono text-[11px]">{int(facetCount(s))}</span>
        </button>
      {/each}
    </div>
    {#if chipList.length}
      <span class="bg-border mx-1 h-4 w-px" aria-hidden="true"></span>
      <div role="group" aria-label="Group filters" class="flex flex-wrap items-center gap-1.5">
        {#each chipList as c (c.dim + c.id)}
          <span class="border-primary bg-primary/10 inline-flex h-7 items-center gap-1 rounded-full border pr-1 pl-2.5 text-[12px]">
            {c.label}
            <button
              type="button"
              data-chip={c.dim + ':' + c.id}
              aria-label="Remove filter {c.label}"
              class="text-muted-foreground hover:text-foreground focus-visible:ring-ring/60 grid size-5 place-items-center rounded-full outline-none focus-visible:ring-2"
              onclick={() => removeChip(c.dim, c.id)}
            >
              <X class="size-3" aria-hidden="true" />
            </button>
          </span>
        {/each}
      </div>
    {/if}
    {#if filtered}<Button variant="link" size="xs" class="h-7 px-1" onclick={clearAll}>Clear all</Button>{/if}
    <span class="flex-1"></span>
    <div class="flex flex-wrap items-center gap-x-4 gap-y-1">
      <SwitchRow id="show-original" size="sm" label="Original" checked={showOrig} onchange={(v) => (showOrig = v)} class="py-0" />
      <SwitchRow id="show-keys" size="sm" label="Keys" checked={showKeys} onchange={(v) => (showKeys = v)} class="py-0" />
      <span class="text-muted-foreground text-[12px] whitespace-nowrap" aria-live="polite">
        {#if total === null}Loading…{:else}<b class="text-foreground font-semibold">{int(total)}</b> of {int(all)}<span class="sr-only"> text lines</span>{/if}
      </span>
    </div>
  </div>

  {#if error}
    <ErrorState title="Could not read the strings" {error} onretry={() => app.refresh()} />
  {:else}
    <div
      role="grid"
      aria-label="Strings"
      aria-rowcount={(total ?? 0) + 1}
      aria-colcount={colCount}
      bind:this={grid}
      tabindex="-1"
      class="bg-card flex min-h-0 flex-1 flex-col overflow-hidden rounded-lg border"
      onkeydown={onKey}
    >
      <div role="rowgroup" class="border-b">
        <div role="row" aria-rowindex={1} class={cn(cols, 'text-muted-foreground bg-muted/30 h-8 items-center gap-3 pr-3 pl-1.5 text-[12px] font-medium')}>
          <span role="columnheader"><span class="sr-only">Expand</span></span>
          <span role="columnheader">String</span>
          <span role="columnheader" class="flex min-w-0 items-baseline gap-2.5" bind:clientWidth={textW}>
            Text
            {#if showOrig && textW >= 360}<small class="text-muted-foreground/70 truncate text-[11px] font-normal">changed rows show the original underneath</small>{/if}
          </span>
          <span role="columnheader">Source</span>
          {#if showGroup}<span role="columnheader">Group</span>{/if}
        </div>
      </div>
      <div bind:this={scroller} role="rowgroup" class="relative min-h-0 flex-1 overflow-y-auto [overflow-anchor:none]" onscroll={() => (scrollTop = scroller?.scrollTop ?? 0)}>
        {#if total === null}
          <div class="grid gap-1 p-3">{#each { length: 8 } as _, i (i)}<Skeleton class="h-6 w-full" />{/each}</div>
        {:else if total === 0}
          <Empty class="py-10">
            {filtered ? 'No text matches these filters.' : 'No text in this channel yet.'}
            {#snippet action()}{#if filtered}<Button variant="outline" size="sm" onclick={clearAll}>Clear all filters</Button>{/if}{/snippet}
          </Empty>
        {:else}
          <div style="height: {layout.height}px" class="relative">
            {#each visible as v (v.i)}
              {@const r = v.row}
              {@const ex = exp === v.i && !!r}
              <!-- Keys are handled once on the grid (onKey): arrows, Page Up/Down, Home/End, Space, Enter. -->
              <!-- svelte-ignore a11y_click_events_have_key_events -->
              <div
                role="row"
                data-row={v.i}
                aria-rowindex={v.i + 2}
                aria-selected={active === v.i}
                aria-expanded={r ? ex : undefined}
                aria-keyshortcuts={r && r.owners > 1 ? 'Enter Space Control+C O' : 'Enter Space Control+C'}
                tabindex={tabRow === v.i ? 0 : -1}
                use:measureExp={ex}
                class={cn(
                  cols,
                  'group hover:bg-accent/50 focus-visible:ring-ring/60 absolute right-0 left-0 cursor-pointer gap-3 border-b border-border/60 pr-3 pl-1.5 outline-none focus-visible:ring-2 focus-visible:ring-inset',
                  ex ? 'bg-primary/5 items-start pt-1.5' : 'items-center',
                  active === v.i && 'bg-accent/70 before:bg-primary before:absolute before:inset-y-0 before:left-0 before:w-0.5',
                )}
                style="top: {layout.top(v.i)}px;{ex ? '' : ` height: ${layout.rowH(v.i)}px`}"
                onclick={() => {
                  active = v.i;
                  if (r) openRow(r.key);
                }}
                onfocus={() => (active = v.i)}
              >
                {#if r}
                  {@const ctx = ownerContext(r.owner)}
                  {@const fallback = !r.owner || r.owner.kind === 'key'}
                  <span role="gridcell" class={cn('flex', ex && 'h-8 items-center')}>
                    <button
                      type="button"
                      tabindex="-1"
                      aria-label={ex ? 'Hide the full text' : 'Show the full text'}
                      title="{ex ? 'Hide' : 'Show'} the full text (Space)"
                      aria-expanded={ex}
                      class={cn('text-muted-foreground/70 hover:bg-accent hover:text-foreground grid size-5 place-items-center rounded outline-none', ex && 'text-primary')}
                      onclick={(e) => {
                        e.stopPropagation();
                        toggleExp(v.i);
                      }}
                    >
                      <ChevronRight class={cn('size-3.5 transition-transform motion-reduce:transition-none', ex && 'rotate-90')} aria-hidden="true" />
                    </button>
                  </span>
                  <span role="gridcell" class={cn('relative flex min-w-0 items-center', ex && 'min-h-8')} title={[ownerLabel(r.owner, r.key), ctx, r.key].filter(Boolean).join('\n')}>
                    <span class="grid min-w-0 flex-1 leading-tight">
                      {#if r.owners > 1}
                        <button
                          type="button"
                          tabindex="-1"
                          data-owners={r.key}
                          aria-haspopup="dialog"
                          aria-expanded={ownersPop?.key === r.key}
                          class="decoration-muted-foreground/60 hover:text-primary w-fit max-w-full truncate text-left text-[12.5px] underline decoration-dotted underline-offset-2 outline-none"
                          onclick={(e) => {
                            e.stopPropagation();
                            active = v.i;
                            void openOwners(e.currentTarget, r);
                          }}
                        >{sharedLabel(r.owners, r.owner)}</button>
                      {:else}
                        <span class={cn('truncate text-[12.5px]', fallback && 'text-muted-foreground')}>{ownerLabel(r.owner, r.key)}</span>
                      {/if}
                      {#if showKeys}<span class="mono text-muted-foreground truncate text-[11px]">{r.key}</span>{/if}
                    </span>
                    <button
                      type="button"
                      tabindex="-1"
                      aria-label="Copy key {r.key}"
                      title="Copy key"
                      class="text-muted-foreground hover:text-foreground bg-card pointer-events-none absolute top-1/2 right-0 grid size-6 -translate-y-1/2 place-items-center rounded border opacity-0 shadow-sm outline-none group-hover:pointer-events-auto group-hover:opacity-100 group-focus:pointer-events-auto group-focus:opacity-100"
                      onclick={(e) => {
                        e.stopPropagation();
                        void copyKey(r.key);
                      }}
                    >
                      <Copy class="size-3.5" aria-hidden="true" />
                    </button>
                  </span>
                  {#if ex}
                    {@const full = lines(r, true)}
                    <!-- The expanded text: selecting it must not open the sheet. -->
                    <span role="gridcell" class="min-w-0">
                    <!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
                    <span class="grid cursor-default gap-2 pt-1.5 pb-3" onclick={(e) => e.stopPropagation()}>
                      <span class="text-[12.5px] leading-relaxed [overflow-wrap:anywhere]"><TextPieces pieces={full.now} block /></span>
                      {#if full.changed}
                        <span class="border-input bg-background/40 text-muted-foreground rounded-r-md border-l-2 px-2.5 py-1.5 text-[12px] leading-relaxed [overflow-wrap:anywhere]">{@render wasTag()}<TextPieces pieces={full.was} block /></span>
                      {/if}
                      <span class="flex flex-wrap items-center gap-2">
                        <Button size="xs" onclick={() => openRow(r.key)}><Pencil aria-hidden="true" /> Edit text</Button>
                        <Button variant="outline" size="xs" onclick={() => void copyKey(r.key)}>Copy key</Button>
                        {#if r.owners > 1}
                          <Button variant="outline" size="xs" aria-haspopup="dialog" onclick={(e) => void openOwners(e.currentTarget, r)}>Used by {int(r.owners)} records</Button>
                        {/if}
                      </span>
                    </span>
                    </span>
                  {:else}
                    {@const tl = lines(r)}
                    <span role="gridcell" class="flex min-w-0 flex-col justify-center leading-[1.3]" title={plain(r.result)}>
                      <span class="truncate text-[12.5px]">{#if tl.cut}<span class="text-muted-foreground" aria-hidden="true">…</span>{/if}<TextPieces pieces={tl.now} /></span>
                      {#if tl.changed && showOrig}
                        <span class="text-muted-foreground mt-px truncate text-[11.5px]">{@render wasTag()}{#if tl.cut}<span aria-hidden="true">…</span>{/if}<TextPieces pieces={tl.was} /></span>
                      {/if}
                    </span>
                  {/if}
                  <span role="gridcell" class={cn(ex && 'flex h-8 items-center')}>{#if r.source === 'unmodified'}<span class="text-muted-foreground text-[12px]">{SOURCE_LABEL[r.source]}</span>{:else}<ToneBadge tone={SOURCE_TONE[r.source]} label={SOURCE_LABEL[r.source]} icon={null} />{/if}</span>
                  {#if showGroup}<span role="gridcell" class={cn('text-muted-foreground truncate text-[12px]', ex && 'leading-8')} title={r.group_label}>{r.group_label || (CATEGORY_LABEL[r.category] ?? r.category)}</span>{/if}
                {:else}
                  <span role="gridcell" class="col-span-full self-center"><Skeleton class="h-4 w-2/3" /></span>
                {/if}
              </div>
            {/each}
          </div>
        {/if}
      </div>
    </div>
    <div class="text-muted-foreground flex min-h-5 items-center justify-between gap-4 text-[11.5px]">
      <p class="flex min-w-0 flex-wrap gap-x-3 gap-y-1">
        <span><kbd class="kbd">↑↓</kbd> move</span>
        <span><kbd class="kbd">Space</kbd> full text</span>
        <span><kbd class="kbd">Enter</kbd> details and edit</span>
        <span><kbd class="kbd">Ctrl C</kbd> copy key</span>
        <span><kbd class="kbd">O</kbd> records sharing the text</span>
      </p>
      {#if !narrow}
        <p class="flex shrink-0 items-center gap-2.5 whitespace-nowrap">
          <span class="str-add px-1">added</span>
          <del class="str-del px-1">removed</del>
          <span><span aria-hidden="true">↵</span> line break</span>
        </p>
      {/if}
    </div>
  {/if}
</div>

</div>

{#if ownersPop}
  {@const p = ownersPop}
  <div
    bind:this={ownersEl}
    role="dialog"
    aria-label="Records that use {p.key}"
    tabindex="-1"
    class="bg-popover text-popover-foreground fixed z-40 flex max-h-64 w-80 flex-col rounded-lg border shadow-lg outline-none"
    style="top: {p.top}px; left: {p.left}px"
    onkeydown={(e) => {
      if (e.key === 'Escape' || e.key === 'Tab') {
        e.preventDefault();
        e.stopPropagation();
        closeOwners(true);
      }
    }}
  >
    <div class="text-muted-foreground border-b px-3 py-1.5 text-[11.5px]">
      Used by {p.list ? int(p.list.length) : '…'} records <span class="mono">{p.key}</span>
    </div>
    {#if p.failed}
      <p class="text-muted-foreground px-3 py-2 text-[12px]">Could not read the owners.</p>
    {:else if !p.list}
      <div class="grid gap-1 p-2"><Skeleton class="h-4 w-3/4" /><Skeleton class="h-4 w-2/3" /></div>
    {:else}
      <ul class="min-h-0 flex-1 overflow-y-auto py-1">
        {#each p.list as o, i (i)}
          <li class="px-3 py-1">
            <span class="block truncate text-[12.5px]">{ownerLabel(o, p.key)}</span>
            {#if ownerContext(o)}<span class="text-muted-foreground block truncate text-[11px]">{ownerContext(o)}</span>{/if}
          </li>
        {/each}
      </ul>
    {/if}
  </div>
{/if}

<StringDetailSheet bind:open={sheet} target={target} rowKey={openKey} onchanged={patchRow} />

<style>
  .kbd {
    font-family: var(--font-mono, ui-monospace, monospace);
    font-size: 10.5px;
    border: 1px solid var(--input);
    border-radius: 4px;
    padding: 0 5px;
    margin-right: 3px;
    background: var(--secondary);
  }
</style>
