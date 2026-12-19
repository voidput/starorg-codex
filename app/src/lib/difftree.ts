/**
 * The Diff screen's one tree (dataset › table › group › changed record), as plain data: which
 * rows show for the comparison, the group nodes the backend sent, the record pages loaded so
 * far and the filters; plus the windowing (rows have a few fixed heights), keyboard moves and
 * the per-table summary. Pure TS, unit-tested in tests/difftree.test.ts.
 *
 * Node ids are the backend's: the JSON array of keys from the root (`["gamedata.json"]`,
 * `["gamedata.json","components"]`, `["gamedata.json","components","Shields"]`).
 */
import type { DataGroup, DiffCounts, DiffRecord, DiffSearchHit, DiffTable, RecordState } from './contract/dev';

export type StateFilter = 'all' | RecordState;

/** Records of one leaf node (a table without groups, or a group without sub-groups). */
export interface LeafPage {
  records: DiffRecord[];
  total: number;
  loading: boolean;
  error: string | null;
}

export type TreeRow =
  | { kind: 'ds'; key: string; depth: number; id: string; dataset: string; counts: DiffCounts; open: boolean; tables: number }
  | { kind: 'tb'; key: string; depth: number; id: string; table: DiffTable; counts: DiffCounts; open: boolean }
  | { kind: 'opts'; key: string; depth: number; id: string; table: DiffTable }
  | { kind: 'gp'; key: string; depth: number; id: string; label: string; counts: DiffCounts; open: boolean; table: DiffTable }
  | { kind: 'gmore'; key: string; depth: number; id: string; more: number }
  | { kind: 'rec'; key: string; depth: number; leaf: string; record: DiffRecord; table: DiffTable }
  | { kind: 'more'; key: string; depth: number; leaf: string; left: number; loading: boolean }
  | { kind: 'wait'; key: string; depth: number; leaf: string; error: string | null }
  | { kind: 'none'; key: string; depth: number; leaf: string }
  | { kind: 'same'; key: string; depth: number; table: DiffTable }
  | { kind: 'samesum'; key: string; depth: number; dataset: string; names: string[]; shown: boolean };

export type RowKind = TreeRow['kind'];

/** Row heights in px (the windowing relies on them; the component draws each kind at this height). */
export const ROW_H: Record<RowKind, number> = { ds: 32, tb: 32, opts: 36, gp: 30, gmore: 28, rec: 44, more: 30, wait: 30, none: 28, same: 30, samesum: 30 };

export const nodeId = (k: (string | null)[]): string => JSON.stringify(k);
export const tableId = (t: { dataset: string; table: string }): string => nodeId([t.dataset, t.table]);
export const datasetId = (dataset: string): string => nodeId([dataset]);

export const total = (c: DiffCounts): number => c.added + c.removed + c.changed;
export const countsOf = (t: DiffTable): DiffCounts => ({ added: t.added, removed: t.removed, changed: t.changed });
const zero = (): DiffCounts => ({ added: 0, removed: 0, changed: 0 });
const add = (a: DiffCounts, b: DiffCounts): DiffCounts => ({ added: a.added + b.added, removed: a.removed + b.removed, changed: a.changed + b.changed });
const passes = (c: DiffCounts, state: StateFilter) => (state === 'all' ? total(c) > 0 : c[state] > 0);

/** Datasets in the order their first table comes in the summary. */
export function datasetsOf(tables: readonly DiffTable[]): string[] {
  const out: string[] = [];
  for (const t of tables) if (!out.includes(t.dataset)) out.push(t.dataset);
  return out;
}

export interface TreeInput {
  tables: readonly DiffTable[];
  /** The backend's group nodes for `open` (null while none came yet). */
  nodes: readonly DataGroup[] | null;
  open: ReadonlySet<string>;
  leaves: ReadonlyMap<string, LeafPage>;
  state: StateFilter;
  /** Datasets whose unchanged tables are listed. */
  showSame: ReadonlySet<string>;
}

/**
 * The rows of the tree, plus the open leaves whose records are not asked for yet. A table node
 * the backend has not sent yet (a reply on its way) shows a "Loading" row.
 */
export function treeRows(q: TreeInput): { rows: TreeRow[]; need: string[] } {
  const rows: TreeRow[] = [];
  const need: string[] = [];
  const byId = new Map<string, DataGroup>();
  const kids = new Map<string, DataGroup[]>();
  for (const n of q.nodes ?? []) {
    byId.set(n.id, n);
    if (n.parent !== null) {
      const l = kids.get(n.parent);
      if (l) l.push(n);
      else kids.set(n.parent, [n]);
    }
  }
  const leaf = (id: string, depth: number, table: DiffTable) => {
    const page = q.leaves.get(id);
    if (!page) {
      need.push(id);
      rows.push({ kind: 'wait', key: `w:${id}`, depth, leaf: id, error: null });
      return;
    }
    for (const r of page.records) rows.push({ kind: 'rec', key: `r:${id}:${r.state}:${r.id}`, depth, leaf: id, record: r, table });
    if (page.error !== null || (page.loading && !page.records.length)) rows.push({ kind: 'wait', key: `w:${id}`, depth, leaf: id, error: page.error });
    else if (!page.records.length) rows.push({ kind: 'none', key: `n:${id}`, depth, leaf: id });
    else if (page.records.length < page.total) rows.push({ kind: 'more', key: `m:${id}`, depth, leaf: id, left: page.total - page.records.length, loading: page.loading });
  };
  const group = (n: DataGroup, depth: number, table: DiffTable) => {
    const c = n.diff ?? zero();
    if (!passes(c, q.state)) return;
    const open = q.open.has(n.id);
    rows.push({ kind: 'gp', key: `g:${n.id}`, depth, id: n.id, label: n.label, counts: c, open, table });
    if (!open) return;
    if (n.children === 0) return leaf(n.id, depth + 1, table);
    for (const k of kids.get(n.id) ?? []) group(k, depth + 1, table);
    if (n.more > 0) rows.push({ kind: 'gmore', key: `gm:${n.id}`, depth: depth + 1, id: n.id, more: n.more });
  };
  for (const ds of datasetsOf(q.tables)) {
    const tables = q.tables.filter((t) => t.dataset === ds);
    const changed = tables.filter((t) => total(countsOf(t)) > 0);
    const same = tables.filter((t) => total(countsOf(t)) === 0);
    const counts = changed.reduce((s, t) => add(s, countsOf(t)), zero());
    if (q.state !== 'all' && !passes(counts, q.state)) continue;
    const did = datasetId(ds);
    const dsOpen = q.open.has(did);
    rows.push({ kind: 'ds', key: `d:${did}`, depth: 0, id: did, dataset: ds, counts, open: dsOpen, tables: tables.length });
    if (!dsOpen) continue;
    for (const t of changed) {
      const c = countsOf(t);
      if (!passes(c, q.state)) continue;
      const id = tableId(t);
      const open = q.open.has(id);
      rows.push({ kind: 'tb', key: `t:${id}`, depth: 1, id, table: t, counts: c, open });
      if (!open) continue;
      rows.push({ kind: 'opts', key: `o:${id}`, depth: 2, id, table: t });
      const node = byId.get(id);
      if (!node) {
        rows.push({ kind: 'wait', key: `w:${id}`, depth: 2, leaf: id, error: null });
        continue;
      }
      if (node.children === 0) {
        leaf(id, 2, t);
        continue;
      }
      for (const k of kids.get(id) ?? []) group(k, 2, t);
      if (node.more > 0) rows.push({ kind: 'gmore', key: `gm:${id}`, depth: 2, id, more: node.more });
    }
    if (q.state === 'all' && same.length) {
      const shown = q.showSame.has(ds);
      if (shown) for (const t of same) rows.push({ kind: 'same', key: `s:${tableId(t)}`, depth: 1, table: t });
      rows.push({ kind: 'samesum', key: `ss:${did}`, depth: 1, dataset: ds, names: same.map((t) => t.table), shown });
    }
  }
  return { rows, need };
}

/**
 * The tree while searching every table: dataset › table › matching record, in the order the
 * search answered. `closed` holds the dataset and table ids the user closed while searching.
 */
export function searchRows(tables: readonly DiffTable[], hits: readonly DiffSearchHit[], state: StateFilter, closed: ReadonlySet<string>): TreeRow[] {
  const rows: TreeRow[] = [];
  const shown = hits.filter((h) => state === 'all' || h.record.state === state);
  const count = (list: readonly DiffSearchHit[]) => list.reduce((s, h) => ({ ...s, [h.record.state]: s[h.record.state] + 1 }), zero());
  const order: string[] = [];
  for (const h of shown) if (!order.includes(h.dataset)) order.push(h.dataset);
  for (const ds of order) {
    const inDs = shown.filter((h) => h.dataset === ds);
    const did = datasetId(ds);
    const dsOpen = !closed.has(did);
    rows.push({ kind: 'ds', key: `d:${did}`, depth: 0, id: did, dataset: ds, counts: count(inDs), open: dsOpen, tables: tables.filter((t) => t.dataset === ds).length });
    if (!dsOpen) continue;
    const names: string[] = [];
    for (const h of inDs) if (!names.includes(h.table)) names.push(h.table);
    for (const name of names) {
      const inT = inDs.filter((h) => h.table === name);
      const t = tables.find((x) => x.dataset === ds && x.table === name) ?? { dataset: ds, table: name, presence: 'both', added: 0, removed: 0, changed: 0, same: 0, identity: null };
      const id = tableId(t);
      const open = !closed.has(id);
      rows.push({ kind: 'tb', key: `t:${id}`, depth: 1, id, table: t, counts: count(inT), open });
      if (open) for (const h of inT) rows.push({ kind: 'rec', key: `r:${id}:${h.record.state}:${h.record.id}`, depth: 2, leaf: id, record: h.record, table: t });
    }
  }
  return rows;
}

/** Counts behind the All / Changed / Added / Removed chips. */
export function chipCounts(tables: readonly DiffTable[], hits: readonly DiffSearchHit[] | null): DiffCounts & { all: number } {
  const c = hits ? hits.reduce((s, h) => ({ ...s, [h.record.state]: s[h.record.state] + 1 }), zero()) : tables.reduce((s, t) => add(s, countsOf(t)), zero());
  return { ...c, all: total(c) };
}

/** Totals of the comparison: changed records, tables with a change, all tables. */
export function totals(tables: readonly DiffTable[]): { records: number; changedTables: number; tables: number; same: number } {
  let records = 0;
  let changedTables = 0;
  let same = 0;
  for (const t of tables) {
    const n = total(countsOf(t));
    records += n;
    same += t.same;
    if (n) changedTables++;
  }
  return { records, changedTables, tables: tables.length, same };
}

/** The per-table summary: tables with a change first (most changed first), then the rest, each in summary order. */
export function summaryRows(tables: readonly DiffTable[]): DiffTable[] {
  const idx = new Map(tables.map((t, i) => [t, i]));
  return [...tables].sort((a, b) => {
    const na = total(countsOf(a));
    const nb = total(countsOf(b));
    if ((na > 0) !== (nb > 0)) return na > 0 ? -1 : 1;
    if (na !== nb) return nb - na;
    return idx.get(a)! - idx.get(b)!;
  });
}

export type SummaryItem = { kind: 'ds'; dataset: string; counts: DiffCounts; same: number; tables: number } | { kind: 't'; table: DiffTable };

/** The per-table summary as rows: each dataset (summed), then its tables in {@link summaryRows} order. */
export function summaryItems(tables: readonly DiffTable[]): SummaryItem[] {
  const out: SummaryItem[] = [];
  const sorted = summaryRows(tables);
  for (const ds of datasetsOf(tables)) {
    const list = sorted.filter((t) => t.dataset === ds);
    out.push({ kind: 'ds', dataset: ds, counts: list.reduce((s, t) => add(s, countsOf(t)), zero()), same: list.reduce((s, t) => s + t.same, 0), tables: list.length });
    for (const t of list) out.push({ kind: 't', table: t });
  }
  return out;
}

/**
 * The ids to open so a table shows with its first record: the dataset, the table, and down the
 * first group of each level the reply already lists (one level per reply: call again after the
 * next one). Returns the ids to add (empty when the chain is open to its leaf).
 */
export function openFirstChain(tableNodeId: string, nodes: readonly DataGroup[] | null, open: ReadonlySet<string>): string[] {
  const k = keysOf(tableNodeId);
  if (!k || k.length < 2) return [];
  const out: string[] = [];
  const ds = datasetId(k[0] ?? '');
  if (!open.has(ds)) out.push(ds);
  if (!open.has(tableNodeId)) out.push(tableNodeId);
  let at = (nodes ?? []).find((n) => n.id === tableNodeId);
  while (at && at.children > 0 && (open.has(at.id) || out.includes(at.id))) {
    const first = (nodes ?? []).find((n) => n.parent === at!.id && n.diff !== null && total(n.diff) > 0);
    if (!first) break;
    if (!open.has(first.id)) out.push(first.id);
    at = first;
  }
  return out;
}

/** The first group ids below a just-opened table, when there are few enough to open them all. */
export function smallGroups(tableNodeId: string, nodes: readonly DataGroup[] | null, max = 8): string[] {
  const kids = (nodes ?? []).filter((n) => n.parent === tableNodeId);
  return kids.length > 0 && kids.length <= max ? kids.map((n) => n.id) : [];
}

/** The key path of a node id, or null. */
export function keysOf(id: string): (string | null)[] | null {
  try {
    const v = JSON.parse(id) as unknown;
    return Array.isArray(v) && v.every((x) => x === null || typeof x === 'string') ? (v as (string | null)[]) : null;
  } catch {
    return null;
  }
}

/** Closes a node and everything below it (ids that start with its key path). */
export function closeBelow(open: ReadonlySet<string>, id: string): Set<string> {
  const prefix = id.slice(0, -1);
  return new Set([...open].filter((x) => x !== id && !(x.startsWith(prefix) && x.length > id.length && x[prefix.length] === ',')));
}

// --- Windowing (a few fixed row heights) -----------------------------------------------------

/** Top offset of each row, plus the full height as the last entry. */
export function offsets(rows: readonly TreeRow[]): number[] {
  const out = new Array<number>(rows.length + 1);
  out[0] = 0;
  for (let i = 0; i < rows.length; i++) out[i + 1] = out[i]! + ROW_H[rows[i]!.kind];
  return out;
}

/** The row at height `y` (binary search over {@link offsets}). */
function rowAt(offs: readonly number[], y: number): number {
  let lo = 0;
  let hi = offs.length - 2;
  if (hi < 0) return 0;
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1;
    if (offs[mid]! <= y) lo = mid;
    else hi = mid - 1;
  }
  return lo;
}

/** The rows to draw, `[first, end)`, around the visible part with `overscan` rows either side. */
export function visibleRows(offs: readonly number[], scrollTop: number, viewHeight: number, overscan = 6): { first: number; end: number } {
  const n = offs.length - 1;
  if (n <= 0) return { first: 0, end: 0 };
  const first = Math.max(0, rowAt(offs, Math.max(0, scrollTop)) - overscan);
  const end = Math.min(n, rowAt(offs, Math.max(0, scrollTop) + Math.max(0, viewHeight)) + 1 + overscan);
  return { first, end };
}

/** Where to scroll so row `i` shows, or null when it already does. */
export function revealAt(offs: readonly number[], i: number, scrollTop: number, viewHeight: number): number | null {
  if (i < 0 || i >= offs.length - 1) return null;
  const top = offs[i]!;
  const bottom = offs[i + 1]!;
  if (top < scrollTop) return top;
  if (bottom > scrollTop + viewHeight) return Math.max(0, bottom - viewHeight);
  return null;
}

// --- Keyboard --------------------------------------------------------------------------------

/** Rows the arrow keys stop on (the per-table options row holds its own controls). */
export const focusable = (r: TreeRow): boolean => r.kind !== 'opts' && r.kind !== 'none';

/** The next row the arrow keys stop on from `i` in direction `dir`, or `i` at the ends. */
export function step(rows: readonly TreeRow[], i: number, dir: 1 | -1): number {
  for (let j = i + dir; j >= 0 && j < rows.length; j += dir) if (focusable(rows[j]!)) return j;
  return i;
}

/** The row's parent (the nearest row above it that is less deep), or -1. */
export function parentOf(rows: readonly TreeRow[], i: number): number {
  const d = rows[i]?.depth ?? 0;
  for (let j = i - 1; j >= 0; j--) if (rows[j]!.depth < d && focusable(rows[j]!)) return j;
  return -1;
}

/** Whether a row opens and closes (dataset, table, group). */
export const expandable = (r: TreeRow): r is Extract<TreeRow, { open: boolean }> => r.kind === 'ds' || r.kind === 'tb' || r.kind === 'gp';

/** Words for a row's counts, for its accessible name: "2 added, 1 removed, 71 changed". */
export function countWords(c: DiffCounts): string {
  const parts: string[] = [];
  if (c.added) parts.push(`${c.added} added`);
  if (c.removed) parts.push(`${c.removed} removed`);
  if (c.changed) parts.push(`${c.changed} changed`);
  return parts.length ? parts.join(', ') : 'no changes';
}
