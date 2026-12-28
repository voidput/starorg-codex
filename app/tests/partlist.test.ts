// The overlay's list of parts to add (lib/designer/partList.ts): groups in the list's order, the
// sub-line without what the heading says, the search and the folded groups as saved.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { PARTS_FOLDED_KEY, foldText, parseFolded, partGroups, searchParts, searchWords, toggleFolded } from '../src/lib/designer/partList.ts';
import { panelOffers } from '../src/lib/designer/overlayEdit.ts';
import { BUILTIN_PANELS, PANEL_GROUPS } from '../src/lib/designer/builtins/index.ts';

const row = (ref: string | null, name: string, from: string) => ({ ref, name, from, cells: [4, 4] as const });
const LIST = [
  row(null, 'Alerts in words', 'cards, only while an alert shows'),
  row('a', 'Écran de bord', 'yours'),
  row('builtin-speed', 'Speed', 'built-in, Flight'),
  row('builtin-vitals', 'Vitals', 'built-in, On foot'),
  row('builtin-oxygen', 'Oxygen', 'built-in, On foot'),
  row('p1', 'Cargo hold', 'pack: Hauler kit'),
  row('b', 'Mine too', 'yours'),
];

test('groups: what is no panel, then yours, then the list order; counts; the sub-line keeps only what is new', () => {
  const g = partGroups(LIST);
  assert.deepEqual(g.map((x) => [x.id, x.name, x.rows.length]), [['alerts', 'Alerts', 1], ['yours', 'Your panels', 2], ['built-in:Flight', 'Flight', 1], ['built-in:On foot', 'On foot', 2], ['pack:Hauler kit', 'Pack: Hauler kit', 1]]);
  assert.deepEqual(g[0]!.rows.map((r) => r.note), ['cards, only while an alert shows']);
  assert.ok(g.slice(1).every((x) => x.rows.every((r) => r.note === '')), 'yours, built-in, pack: the heading says it');
  assert.deepEqual(g[1]!.rows.map((r) => r.it.name), ['Écran de bord', 'Mine too']);
});

test('the built-in groups are the panel files’ own, in their order', () => {
  const offers = panelOffers({}, []).map((o) => ({ ref: o.ref, name: o.panel.name, from: o.from }));
  const g = partGroups(offers);
  assert.deepEqual(g.map((x) => x.name), PANEL_GROUPS.map((x) => x.label));
  assert.equal(g.reduce((n, x) => n + x.rows.length, 0), Object.keys(BUILTIN_PANELS).length);
});

test('search: name, group and sub-line, any case, no accents, every word', () => {
  const g = partGroups(LIST);
  assert.deepEqual(searchParts(g, '').hits, LIST.length);
  assert.equal(searchParts(g, '   ').searching, false);
  const ecran = searchParts(g, 'ECRAN');
  assert.deepEqual([ecran.hits, ecran.groups.map((x) => x.id), ecran.searching], [1, ['yours'], true]);
  assert.deepEqual(searchParts(g, 'foot').groups.map((x) => [x.id, x.rows.length]), [['built-in:On foot', 2]], 'the group’s name');
  assert.equal(searchParts(g, 'built-in').hits, 3, 'the old sub-line');
  assert.deepEqual(searchParts(g, 'foot  oxy').groups[0]!.rows.map((r) => r.it.name), ['Oxygen'], 'every word');
  assert.deepEqual(searchParts(g, 'foot cargo'), { groups: [], hits: 0, searching: true }, 'no hit');
  assert.equal(searchParts(g, 'hauler').hits, 1);
  assert.equal(searchParts(g, 'alert').groups[0]!.id, 'alerts');
  assert.deepEqual([foldText('Écran ÑÖ'), searchWords(' Gö  foot ')], ['ecran no', ['go', 'foot']]);
});

test('the folded groups as saved: strings only, junk none', () => {
  assert.equal(PARTS_FOLDED_KEY, 'starorg:overlay-parts-folded');
  assert.deepEqual(parseFolded('["yours", 3, null, "built-in:On foot"]'), ['yours', 'built-in:On foot']);
  for (const bad of [null, undefined, '', '{', '{"a":1}', '5']) assert.deepEqual(parseFolded(bad), []);
  assert.deepEqual(toggleFolded(toggleFolded([], 'a'), 'b'), ['a', 'b']);
  assert.deepEqual(toggleFolded(['a', 'b'], 'a'), ['b']);
});

test('Navigation: its four parts in a group of their own, in the editor and on screen alike, each saying where it shows', () => {
  const offers = panelOffers({}, []).map((o) => ({ ref: o.ref, name: o.panel.name, from: o.from }));
  const nav = partGroups(offers).find((g) => g.id === 'built-in:Navigation');
  assert.ok(nav);
  assert.deepEqual(nav!.rows.map((r) => [r.it.ref, r.it.name]), [['builtin-nav-strip', 'Heading strip'], ['builtin-nav-way', 'Way to a place'], ['builtin-nav-radar', 'Planet radar'], ['builtin-nav-light', 'Light at a place']]);
  assert.ok(nav!.rows.every((r) => r.note === 'Over the game; never on a stream'));
  // The search finds them by the group's name; the drawer's catalogue is the same list.
  assert.equal(searchParts([nav!], 'navigation').hits, 4);
  assert.equal(searchParts(partGroups(offers), 'radar planet').groups[0]!.id, 'built-in:Navigation');
});

test('Timers: a group of its own that says it runs with Live telemetry off', () => {
  const offers = panelOffers({}, []).map((o) => ({ ref: o.ref, name: o.panel.name, from: o.from }));
  const timers = partGroups(offers).find((g) => g.id === 'built-in:Timers');
  assert.deepEqual(timers?.rows.map((r) => [r.it.ref, r.note]), [
    ['builtin-timers', 'Runs with Live telemetry off'],
    ['builtin-timers-started', 'Runs with Live telemetry off'],
  ]);
  assert.equal(searchParts(partGroups(offers), 'hangar').groups[0]?.id, 'built-in:Timers');
});
