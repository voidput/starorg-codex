// The Diff tree (dataset › table › group › record) as plain data. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { chipCounts, summaryItems, closeBelow, countWords, datasetId, nodeId, offsets, openFirstChain, parentOf, revealAt, ROW_H, searchRows, smallGroups, step, summaryRows, tableId, totals, treeRows, visibleRows, type LeafPage } from '../src/lib/difftree.ts';
import type { DataGroup, DiffRecord, DiffTable } from '../src/lib/contract/dev.ts';

const tb = (dataset: string, table: string, added = 0, removed = 0, changed = 0, same = 5): DiffTable => ({ dataset, table, presence: 'both', added, removed, changed, same, identity: 'recordName' });
const rec = (id: string, state: DiffRecord['state'] = 'changed'): DiffRecord => ({ id, state, fields: ['/health'], a: 0, b: 0, label: `Sample ${id}` });
const node = (keys: string[], parent: string | null, children: number, diff = { added: 0, removed: 0, changed: 1 }, more = 0): DataGroup => ({ id: nodeId(keys), parent, label: keys.at(-1)!, depth: keys.length - 1, count: 1, children, more, diff });

const TABLES = [tb('game.json', 'components', 1, 0, 3), tb('game.json', 'ships', 0, 0, 0, 12), tb('game.json', 'weapons', 0, 1, 0), tb('shops.json', 'inventory', 0, 0, 2)];
const C = tableId(TABLES[0]!);
const NODES = [node(['game.json', 'components'], null, 2), node(['game.json', 'components', 'Shields'], C, 0, { added: 0, removed: 0, changed: 3 }), node(['game.json', 'components', 'Quantum'], C, 0, { added: 1, removed: 0, changed: 0 }), node(['game.json', 'weapons'], null, 0, { added: 0, removed: 1, changed: 0 })];
const page = (records: DiffRecord[], total = records.length, loading = false): LeafPage => ({ records, total, loading, error: null });

test('closed datasets show one row each with summed counts', () => {
  const { rows } = treeRows({ tables: TABLES, nodes: NODES, open: new Set(), leaves: new Map(), state: 'all', showSame: new Set() });
  assert.deepEqual(
    rows.map((r) => r.kind),
    ['ds', 'ds'],
  );
  assert.deepEqual(rows[0]!.kind === 'ds' && rows[0]!.counts, { added: 1, removed: 1, changed: 3 });
});

test('an open table lists its groups, an open group its records, and unchanged tables fold into one row', () => {
  const S = nodeId(['game.json', 'components', 'Shields']);
  const open = new Set([datasetId('game.json'), C, S]);
  const { rows, need } = treeRows({ tables: TABLES, nodes: NODES, open, leaves: new Map([[S, page([rec('a'), rec('b')], 3)]]), state: 'all', showSame: new Set() });
  assert.deepEqual(
    rows.map((r) => r.kind),
    ['ds', 'tb', 'opts', 'gp', 'rec', 'rec', 'more', 'gp', 'tb', 'samesum', 'ds'],
  );
  assert.deepEqual(need, []);
  const more = rows.find((r) => r.kind === 'more');
  assert.equal(more?.kind === 'more' && more.left, 1);
  const sum = rows.find((r) => r.kind === 'samesum');
  assert.deepEqual(sum?.kind === 'samesum' && sum.names, ['ships']);
});

test('an open leaf without records asks for them', () => {
  const W = tableId(TABLES[2]!);
  const { rows, need } = treeRows({ tables: TABLES, nodes: NODES, open: new Set([datasetId('game.json'), W]), leaves: new Map(), state: 'all', showSame: new Set() });
  assert.deepEqual(need, [W]);
  assert.ok(rows.some((r) => r.kind === 'wait'));
});

test('a loaded leaf with no record says so', () => {
  const W = tableId(TABLES[2]!);
  const { rows } = treeRows({ tables: TABLES, nodes: NODES, open: new Set([datasetId('game.json'), W]), leaves: new Map([[W, page([])]]), state: 'all', showSame: new Set() });
  assert.ok(rows.some((r) => r.kind === 'none'));
});

test('a state filter hides nodes without that state and the unchanged tables', () => {
  const open = new Set([datasetId('game.json'), C]);
  const { rows } = treeRows({ tables: TABLES, nodes: NODES, open, leaves: new Map(), state: 'added', showSame: new Set() });
  assert.deepEqual(
    rows.map((r) => r.key),
    [`d:${datasetId('game.json')}`, `t:${C}`, `o:${C}`, `g:${nodeId(['game.json', 'components', 'Quantum'])}`],
  );
});

test('shown unchanged tables are listed above the fold row', () => {
  const { rows } = treeRows({ tables: TABLES, nodes: NODES, open: new Set([datasetId('game.json')]), leaves: new Map(), state: 'all', showSame: new Set(['game.json']) });
  assert.deepEqual(
    rows.map((r) => r.kind),
    ['ds', 'tb', 'tb', 'same', 'samesum', 'ds'],
  );
});

test('search rows group hits by dataset and table, filtered by state; closed nodes stay closed', () => {
  const hits = [
    { dataset: 'game.json', table: 'components', record: rec('a') },
    { dataset: 'game.json', table: 'weapons', record: rec('w', 'removed') },
    { dataset: 'shops.json', table: 'inventory', record: rec('s') },
  ];
  assert.deepEqual(
    searchRows(TABLES, hits, 'all', new Set()).map((r) => r.kind),
    ['ds', 'tb', 'rec', 'tb', 'rec', 'ds', 'tb', 'rec'],
  );
  assert.deepEqual(
    searchRows(TABLES, hits, 'removed', new Set()).map((r) => r.kind),
    ['ds', 'tb', 'rec'],
  );
  assert.deepEqual(
    searchRows(TABLES, hits, 'all', new Set([datasetId('game.json')])).map((r) => r.kind),
    ['ds', 'ds', 'tb', 'rec'],
  );
  assert.deepEqual(chipCounts(TABLES, hits), { added: 0, removed: 1, changed: 2, all: 3 });
});

test('totals and the summary order (changed tables first, most changed first)', () => {
  assert.deepEqual(totals(TABLES), { records: 7, changedTables: 3, tables: 4, same: 27 });
  assert.deepEqual(
    summaryRows(TABLES).map((t) => t.table),
    ['components', 'inventory', 'weapons', 'ships'],
  );
  assert.deepEqual(chipCounts(TABLES, null), { added: 1, removed: 1, changed: 5, all: 7 });
});

test('opening the first chain walks down one listed level at a time', () => {
  assert.deepEqual(openFirstChain(C, null, new Set()), [datasetId('game.json'), C]);
  assert.deepEqual(openFirstChain(C, NODES, new Set([datasetId('game.json'), C])), [nodeId(['game.json', 'components', 'Shields'])]);
  assert.deepEqual(smallGroups(C, NODES), [nodeId(['game.json', 'components', 'Shields']), nodeId(['game.json', 'components', 'Quantum'])]);
  assert.deepEqual(smallGroups(C, NODES, 1), []);
});

test('closing a node closes what is below it, not its siblings', () => {
  const S = nodeId(['game.json', 'components', 'Shields']);
  const other = nodeId(['game.json', 'componentsX']);
  const left = closeBelow(new Set([datasetId('game.json'), C, S, other]), C);
  assert.deepEqual([...left], [datasetId('game.json'), other]);
});

test('windowing over mixed row heights', () => {
  const { rows } = treeRows({ tables: TABLES, nodes: NODES, open: new Set([datasetId('game.json'), C, nodeId(['game.json', 'components', 'Shields'])]), leaves: new Map([[nodeId(['game.json', 'components', 'Shields']), page([rec('a'), rec('b')])]]), state: 'all', showSame: new Set() });
  const offs = offsets(rows);
  assert.equal(offs[1], ROW_H.ds);
  assert.equal(offs.at(-1), rows.reduce((s, r) => s + ROW_H[r.kind], 0));
  const v = visibleRows(offs, 0, 70, 0);
  assert.deepEqual(v, { first: 0, end: 3 });
  assert.equal(revealAt(offs, 0, 0, 70), null);
  assert.equal(revealAt(offs, 5, 0, 70), offs[6]! - 70);
  assert.equal(revealAt(offs, 1, 40, 70), offs[1]);
  assert.deepEqual(visibleRows([0], 0, 100), { first: 0, end: 0 });
});

test('arrow keys skip the options row; left goes to the parent', () => {
  const { rows } = treeRows({ tables: TABLES, nodes: NODES, open: new Set([datasetId('game.json'), C]), leaves: new Map(), state: 'all', showSame: new Set() });
  // ds, tb, opts, gp, gp, tb, samesum, ds
  assert.equal(step(rows, 1, 1), 3);
  assert.equal(step(rows, 3, -1), 1);
  assert.equal(parentOf(rows, 3), 1);
  assert.equal(parentOf(rows, 1), 0);
  assert.equal(parentOf(rows, 0), -1);
  assert.equal(step(rows, rows.length - 1, 1), rows.length - 1);
});

test('count words', () => {
  assert.equal(countWords({ added: 1, removed: 0, changed: 71 }), '1 added, 71 changed');
  assert.equal(countWords({ added: 0, removed: 0, changed: 0 }), 'no changes');
});

test('summary items: a dataset row with its sums, then its tables, changed first', () => {
  const items = summaryItems(TABLES);
  assert.deepEqual(
    items.map((x) => (x.kind === 'ds' ? `#${x.dataset}` : x.table.table)),
    ['#game.json', 'components', 'weapons', 'ships', '#shops.json', 'inventory'],
  );
  const first = items[0]!;
  assert.deepEqual(first.kind === 'ds' && [first.counts, first.same, first.tables], [{ added: 1, removed: 1, changed: 3 }, 22, 3]);
});
