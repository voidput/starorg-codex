// The lists of panels as a player asks for them (lib/designer/partList.ts): grouping, order, filters
// together with the search, what the page has, and the choices as saved.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { FOLDED_KEY, PARTS_FOLDED_KEY, VIEW_KEY, VIEW_START, countUsed, parseView, partGroups, sortParts, sourceOf, sourcesIn, sourcesOn, usedOf, viewParts, type PartView } from '../src/lib/designer/partList.ts';
import { panelRows } from '../src/lib/designer/panelTopic.ts';
import { BUILTIN_PANELS, PANEL_GROUPS } from '../src/lib/designer/builtins/index.ts';

const T = { flight: { id: 'flight', name: 'Flight', order: 2 }, foot: { id: 'foot', name: 'On foot', order: 1 }, mixed: { id: 'mixed', name: 'Mixed', order: 1000 } };
const row = (ref: string, name: string, from: string, topic: keyof typeof T, w = 4, h = 4) => ({ ref, name, from, topic: T[topic], cells: [w, h] as const });
const LIST = [
  row('a', 'Panel 10', 'yours', 'flight', 6, 3),
  row('b', 'Panel 2', 'yours', 'foot', 12, 6),
  row('c', 'École', 'yours', 'mixed', 6, 3),
  row('builtin-speed', 'Speed', 'built-in, Flight', 'flight', 6, 4),
  row('builtin-vitals', 'Vitals', 'built-in, On foot', 'foot', 9, 5),
  row('p', 'Cargo', 'pack: Hauler kit', 'mixed', 2, 2),
];
const view = (v: Partial<PartView> = {}): PartView => ({ ...VIEW_START.cockpit, ...v, sources: [...(v.sources ?? [])] });
const ids = (r: { groups: { rows: { it: { ref: string | null } }[] }[] }) => r.groups.flatMap((g) => g.rows.map((x) => x.it.ref));

test('by what it shows: the built-in groups’ order, Mixed last; each row says whose it is', () => {
  const g = partGroups(LIST, 'topic');
  assert.deepEqual(g.map((x) => [x.name, x.rows.map((r) => r.it.ref)]), [['On foot', ['b', 'builtin-vitals']], ['Flight', ['a', 'builtin-speed']], ['Mixed', ['c', 'p']]]);
  assert.deepEqual(g.flatMap((x) => x.rows.map((r) => r.note)), ['yours', 'built-in', 'yours', 'built-in', 'yours', 'pack: Hauler kit']);
});

test('with no panel of your own, the groups by what it shows are the built-in groups', () => {
  const g = partGroups(panelRows({}, []), 'topic');
  assert.deepEqual(g.map((x) => [x.name, x.rows.length]), PANEL_GROUPS.map((x) => [x.label, Object.keys(x.panels).length]));
});

test('no groups: one without a name, everything in it; a part that is no panel keeps its own by subject', () => {
  const alerts = { ref: null, name: 'Alerts in words', from: 'cards, only while an alert shows' };
  const none = partGroups([alerts, ...LIST], 'none');
  assert.deepEqual([none.length, none[0]!.name, none[0]!.rows.length], [1, '', 7]);
  assert.deepEqual(partGroups([...LIST, alerts], 'topic')[0]!.name, 'Alerts');
  // What an overlay's group says of its parts goes with the row.
  const nav = partGroups([{ ...row('n', 'Strip', 'built-in, Navigation', 'mixed') }], 'none')[0]!.rows[0]!;
  assert.equal(nav.note, 'built-in · Over the game; never on a stream');
});

test('two packs with one id: both listed, each with a key of its own', () => {
  const g = partGroups([row('x', 'One', 'pack: A', 'flight'), row('x', 'Two', 'pack: B', 'flight')], 'topic');
  assert.equal(new Set(g[0]!.rows.map((r) => r.key)).size, 2);
});

test('sort: numbers in names count, accents do not; size largest first, then by name; listed as it is', () => {
  assert.deepEqual(sortParts(LIST, 'name').map((r) => r.name), ['Cargo', 'École', 'Panel 2', 'Panel 10', 'Speed', 'Vitals']);
  assert.deepEqual(sortParts(LIST, 'size').map((r) => r.name), ['Panel 2', 'Vitals', 'Speed', 'École', 'Panel 10', 'Cargo']);
  assert.deepEqual(sortParts(LIST, 'listed'), LIST);
  const g = viewParts(LIST, view({ sort: 'name' }), '').groups;
  assert.deepEqual(g.find((x) => x.name === 'Flight')!.rows.map((r) => r.it.name), ['Panel 10', 'Speed'], 'within each group');
});

test('filters: any of the chips, with the search, and what the page has not', () => {
  assert.deepEqual(LIST.map(sourceOf), ['yours', 'yours', 'yours', 'built-in', 'built-in', 'pack']);
  const yours = viewParts(LIST, view({ sources: ['yours'] }), '');
  assert.deepEqual([yours.hits, yours.total, yours.filtering, yours.searching], [3, 6, true, false]);
  assert.equal(viewParts(LIST, view({ sources: ['yours', 'pack'] }), '').hits, 4);
  assert.deepEqual(ids(viewParts(LIST, view({ sources: ['yours'] }), 'flight')), ['a'], 'yours under Flight');
  const used = countUsed([{ panel: 'a' }, { panel: 'builtin-speed' }, { panel: 'a' }]);
  assert.deepEqual([usedOf(used, 'a'), usedOf(used, 'b'), usedOf(used, 'constructor'), usedOf(undefined, 'a')], [2, 0, 0, 0]);
  assert.deepEqual(ids(viewParts(LIST, view({ unused: true }), 'flight', used)), []);
  assert.deepEqual(ids(viewParts(LIST, view({ unused: true, sources: ['yours'], sort: 'name', group: 'none' }), '', used)), ['c', 'b']);
  const none = viewParts(LIST, view({ sources: ['pack'] }), 'speed');
  assert.deepEqual([none.hits, none.groups, none.filtering, none.searching], [0, [], true, true]);
});

test('a filter that can do nothing does nothing: Packs with no pack, the page’s where there is none', () => {
  const own = LIST.slice(0, 5);
  assert.deepEqual([sourcesIn(own), sourcesIn(LIST)], [['yours', 'built-in'], ['yours', 'built-in', 'pack']]);
  assert.deepEqual(sourcesOn(own, view({ sources: ['pack'] })), []);
  const r = viewParts(own, view({ sources: ['pack'], unused: true }), '');
  assert.deepEqual([r.hits, r.filtering], [5, false]);
});

test('the start of each list: the overlay’s and the page’s by where from, the cockpit editor’s by what it shows', () => {
  assert.deepEqual([VIEW_START.overlay.group, VIEW_START.panels.group, VIEW_START.cockpit.group], ['from', 'from', 'topic']);
  assert.ok(Object.values(VIEW_START).every((v) => v.sort === 'listed' && !v.sources.length && !v.unused));
  assert.equal(FOLDED_KEY('overlay'), PARTS_FOLDED_KEY, 'shared with Build on screen');
  assert.equal(new Set([VIEW_KEY('cockpit'), VIEW_KEY('panels'), VIEW_KEY('overlay'), FOLDED_KEY('cockpit'), FOLDED_KEY('panels'), FOLDED_KEY('overlay')]).size, 6);
  const rows = panelRows({}, []);
  assert.deepEqual(viewParts(rows, VIEW_START.overlay, '').groups, partGroups(rows));
});

test('choices as saved: each read by itself, anything odd as the list starts', () => {
  const start = VIEW_START.cockpit;
  assert.deepEqual(parseView(JSON.stringify({ group: 'none', sort: 'size', sources: ['pack', 'yours'], unused: true }), start), { group: 'none', sort: 'size', sources: ['yours', 'pack'], unused: true });
  for (const bad of [null, undefined, '', '{', '5', 'null', '[]', '"topic"', '{"group":"newest","sort":7,"sources":"yours","unused":"yes"}', '{"group":["topic"],"sources":null}']) assert.deepEqual(parseView(bad, start), start, String(bad));
  assert.deepEqual(parseView('{"group":"x","sort":"name","sources":["yours",3,"theirs","yours"]}', start), { group: 'topic', sort: 'name', sources: ['yours'], unused: false });
  const a = parseView(null, start);
  a.sources.push('yours');
  assert.deepEqual(VIEW_START.cockpit.sources, [], 'the start is not shared');
});

test('256 panels of your own are sorted, filtered and searched in a moment', () => {
  const some = Object.values(BUILTIN_PANELS);
  const own = Object.fromEntries(Array.from({ length: 256 }, (_, i) => [`panel-${i}`, { panel: { ...structuredClone(some[i % some.length]!), name: `Panel ${i}` } }]));
  const rows = panelRows(own, []);
  const t = performance.now();
  for (const q of ['p', 'pa', 'pan', 'panel 2']) viewParts(rows, view({ sort: 'name', sources: ['yours'] }), q);
  assert.ok(performance.now() - t < 400, `${performance.now() - t} ms for four keys`);
});
