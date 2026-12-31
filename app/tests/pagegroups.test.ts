// Page groups, shared pages and the overview (src/lib/designer/pageGroups.ts), and the fields in
// a design (designs.ts), its file (share.ts) and its page logic (pageLogic.ts).
import test from 'node:test';
import assert from 'node:assert/strict';
import { DESIGN_KIND, MAX_PAGES, addPage, parseDesign, removePage, type Design } from '../src/lib/designer/designs.ts';
import { backTo, fitTabs, followAgain, goBack, isPaused, openPage, outline, overview, pageRow, pageWords, peers, possibleParents, setParent, setShared, shiftPage, shownPage, startView, stays, stepView } from '../src/lib/designer/pageGroups.ts';
import type { PageLogic } from '../src/lib/designer/pageLogic.ts';
import { BUILTIN_DESIGNS } from '../src/lib/designer/builtins/designs.ts';
import { pageTarget, pagesTarget, type PageNav } from '../src/lib/designer/keys.ts';
import { applyImport, buildPreview, exportDesign, readShareText } from '../src/lib/designer/share.ts';
import { newElement, patchElement } from '../src/lib/designer/editor.ts';
import { parsePanel } from '../src/lib/designer/panel.ts';
import { ELEMENTS } from '../scripts/gen-design-guide.ts';

type P = { id: string; parent?: unknown; shared?: unknown };
const design = (pages: P[], logic?: unknown) => ({ kind: DESIGN_KIND, id: 'design-a', name: 'Test', hints: { shape: 'wide', look: 'hud' }, pages: pages.map((p) => ({ name: p.id.toUpperCase(), panels: [], forms: {}, ...p })), ...(logic ? { logic } : {}) });
const parsed = (pages: P[], logic?: unknown): Design => parseDesign(design(pages, logic))!.design;
const parents = (d: Design) => Object.fromEntries(d.pages.map((p) => [p.id, p.parent ?? null]));

const SHIP: P[] = [{ id: 'flight' }, { id: 'targets', parent: 'flight' }, { id: 'power', parent: 'flight' }, { id: 'foot' }, { id: 'comms', shared: true }, { id: 'calls', parent: 'comms' }];
const LOGIC = { on: true, rules: [{ when: { signal: 'game.on_foot', is: true }, page: 'foot' }, { when: { signal: 'game.in_ship', is: true }, page: 'flight' }], default: 'flight', wait_ms: 0 };
const onFoot = { 'game.on_foot': true, 'game.in_ship': false };
const inShip = { 'game.on_foot': false, 'game.in_ship': true };

test('a parent is a page of the top level: bad, own, circular and deeper ones go, the page stays', () => {
  const r = parseDesign(design([{ id: 'a', parent: 'b' }, { id: 'b', parent: 'a' }, { id: 'c', parent: 'c' }, { id: 'd', parent: 'gone' }, { id: 'e', parent: 7 }, { id: 'f' }, { id: 'g', parent: 'f' }, { id: 'h', parent: 'g' }]))!;
  assert.deepEqual(parents(r.design), { a: null, b: null, c: null, d: null, e: null, f: null, g: 'f', h: null });
  assert.equal(r.design.pages.length, 8);
  assert.equal(r.issues.filter((i) => i.path.endsWith('.parent')).length, 6);
});

test('shared only on the top level, and only as true', () => {
  const d = parsed([{ id: 'a', shared: true }, { id: 'b', shared: 'yes' }, { id: 'c', parent: 'a', shared: true }]);
  assert.deepEqual(d.pages.map((p) => p.shared), [true, undefined, undefined]);
});

test('designs without groups are read back byte for byte', () => {
  for (const b of BUILTIN_DESIGNS) {
    const read = parseDesign(b.design)!.design;
    assert.deepEqual(read, b.design, b.design.id);
    assert.equal(JSON.stringify(parseDesign(read)!.design), JSON.stringify(read), b.design.id);
    // Everywhere is the one ready-made design with groups (tests/everywhere.test.ts).
    assert.equal(/"(parent|shared|tabs)"/.test(JSON.stringify(read)), b.design.id === 'builtin-design-everywhere', b.design.id);
  }
});

test('as many pages as the limit, and no more', () => {
  let d: Design | null = parsed([{ id: 'page-1' }]);
  while (d!.pages.length < MAX_PAGES) d = addPage(d!, 'x');
  assert.equal(addPage(d!, 'x'), null);
  assert.equal(parseDesign(d)!.design.pages.length, MAX_PAGES);
});

test('the row: the top level without the pages under others, shared ones last; inside a group its pages', () => {
  const pages = parsed([{ id: 'comms', shared: true }, ...SHIP.filter((p) => p.id !== 'comms')]).pages;
  assert.deepEqual(pageRow(pages, 'foot').tabs, ['flight', 'foot', 'comms']);
  const inside = pageRow(pages, 'power');
  assert.deepEqual([inside.parent, inside.order, inside.tabs], ['flight', ['targets', 'power'], ['targets', 'power', 'comms']]);
  assert.deepEqual(pageRow(pages, 'calls').tabs, ['calls']);
});

test('a design without groups keeps its row, all pages in order', () => {
  const pages = parsed([{ id: 'a' }, { id: 'b' }, { id: 'c' }]).pages;
  const r = pageRow(pages, 'b');
  assert.deepEqual([r.parent, r.order, r.tabs], [null, ['a', 'b', 'c'], ['a', 'b', 'c']]);
  assert.equal(backTo(startView(pages, 'b'), pages), null);
});

test('a shared page stays while the page behind it follows; Back lands on the page for now', () => {
  const d = parsed(SHIP, LOGIC);
  const l = d.logic as PageLogic;
  const ids = d.pages.map((p) => p.id);
  let v = startView(d.pages, 'flight');
  for (const t of [0, 10]) v = stepView(v, l, inShip, ids, t);
  v = openPage(v, d.pages, 'comms', l, inShip);
  assert.ok(isPaused(v));
  for (const t of [20, 30, 5000]) v = stepView(v, l, onFoot, ids, t);
  assert.equal(shownPage(v, d.pages), 'comms');
  assert.equal(backTo(v, d.pages), 'foot');
  assert.equal(shownPage(goBack(v, d.pages, l, onFoot), d.pages), 'foot');
  assert.ok(!isPaused(goBack(v, d.pages, l, onFoot)));
  const again = followAgain(v);
  assert.deepEqual([shownPage(again, d.pages), isPaused(again)], ['foot', false]);
});

test('a page under a shared one stays too, and Back goes up one level at a time', () => {
  const d = parsed(SHIP, LOGIC);
  assert.ok(stays(d.pages, 'calls'));
  let v = openPage(startView(d.pages, 'flight'), d.pages, 'calls', d.logic, inShip);
  v = goBack(v, d.pages, d.logic, inShip);
  assert.equal(shownPage(v, d.pages), 'comms');
  assert.equal(shownPage(goBack(v, d.pages, d.logic, inShip), d.pages), 'flight');
});

test('a page of a group pauses the following until what the player does changes; its Back is the page above', () => {
  const d = parsed(SHIP, LOGIC);
  const l = d.logic as PageLogic;
  const ids = d.pages.map((p) => p.id);
  let v = stepView(startView(d.pages, 'flight'), l, inShip, ids, 0);
  v = openPage(v, d.pages, 'targets', l, inShip);
  v = stepView(v, l, inShip, ids, 50);
  assert.deepEqual([shownPage(v, d.pages), backTo(v, d.pages)], ['targets', 'flight']);
  for (const t of [100, 200, 5000]) v = stepView(v, l, onFoot, ids, t);
  assert.equal(shownPage(v, d.pages), 'foot');
});

test('page logic may pick a page under another, and a shared one it picks does not stay', () => {
  const d = parsed(SHIP, { ...LOGIC, rules: [{ when: { signal: 'game.on_foot', is: true }, page: 'comms' }, { when: { signal: 'game.in_ship', is: true }, page: 'power' }] });
  const l = d.logic as PageLogic;
  assert.equal(l.rules.length, 2);
  const ids = d.pages.map((p) => p.id);
  let v = startView(d.pages, 'foot');
  for (const t of [0, 10]) v = stepView(v, l, onFoot, ids, t);
  assert.deepEqual([shownPage(v, d.pages), backTo(v, d.pages), isPaused(v)], ['comms', null, false]);
  for (const t of [20, 30]) v = stepView(v, l, inShip, ids, t);
  assert.equal(shownPage(v, d.pages), 'power');
});

test('a window that closed on a shared page opens on it, over the first page', () => {
  const { pages } = parsed(SHIP);
  const v = startView(pages, 'comms');
  assert.deepEqual([shownPage(v, pages), backTo(v, pages)], ['comms', 'flight']);
});

test('a page deleted while it is shown over another gives way', () => {
  const d = parsed(SHIP, LOGIC);
  const v = openPage(startView(d.pages, 'flight'), d.pages, 'comms', d.logic, inShip);
  assert.equal(shownPage(v, d.pages.filter((p) => p.id !== 'comms')), 'flight');
});

test('tabs that do not fit are left out: never the one shown, a shared one last', () => {
  const w = [100, 100, 100, 100, 100];
  assert.deepEqual(fitTabs(w, 10, 540, 0), [0, 1, 2, 3, 4]);
  assert.deepEqual(fitTabs(w, 10, 430, 3, [4]), [0, 1, 3, 4]);
  assert.deepEqual(fitTabs(w, 10, 60, 2, [4]), [2]);
});

test('the overview has every page once, in its group', () => {
  const { pages } = parsed([...SHIP, { id: 'map' }]);
  assert.deepEqual(overview(pages), [
    { head: 'flight', shared: false, pages: ['flight', 'targets', 'power'] },
    { head: null, shared: false, pages: ['foot', 'map'] },
    { head: 'comms', shared: true, pages: ['comms', 'calls'] },
  ]);
  assert.equal(pageWords(pages, 'power'), 'FLIGHT: POWER');
});

test('the editor: under a page, out again, shared, moved; what cannot be is refused', () => {
  const d = parsed([{ id: 'a' }, { id: 'b' }, { id: 'c' }, { id: 'd' }]);
  const text = JSON.stringify(d);
  const g = setParent(setParent(d, 'd', 'a')!, 'c', 'a')!;
  assert.deepEqual(g.pages.map((p) => p.id), ['a', 'd', 'c', 'b']);
  assert.equal(setParent(g, 'a', 'b'), null, 'pages are under it');
  assert.equal(setParent(g, 'b', 'd'), null, 'one level only');
  assert.deepEqual(possibleParents(g.pages, 'b').map((p) => p.id), ['a']);
  assert.deepEqual(peers(g.pages, 'c'), ['d', 'c']);
  assert.deepEqual(shiftPage(g, 'c', -1)!.pages.map((p) => p.id), ['a', 'c', 'd', 'b']);
  assert.deepEqual(shiftPage(g, 'a', 1)!.pages.map((p) => p.id), ['b', 'a', 'd', 'c'], 'its pages go with it');
  assert.equal(shiftPage(g, 'd', -1), null);
  assert.deepEqual(outline(g.pages).map((o) => o.depth), [0, 1, 1, 0]);
  assert.equal(JSON.stringify(setParent(setParent(d, 'd', 'c')!, 'd', null)), text, 'there and back is the same text');
  assert.equal(JSON.stringify(setShared(setShared(d, 'b', true)!, 'b', false)), text);
  assert.equal(setShared(g, 'c', true), null);
  for (const x of [g, setShared(g, 'b', true)!]) assert.equal(JSON.stringify(parseDesign(x)!.design), JSON.stringify(x), 'the fields stand as the parser has them');
});

test('a page removed: those under it are on the top level, the logic without it', () => {
  const d = removePage(parsed(SHIP, LOGIC), 0);
  assert.deepEqual([parents(d).targets, parents(d).power], [null, null]);
  assert.equal(d.logic!.rules.length, 1);
});

test('groups through a file: exported, read and imported', () => {
  const read = readShareText(exportDesign(parsed(SHIP, LOGIC), '1', () => null, () => null).text);
  assert.ok(read.ok);
  const p = buildPreview(read.doc as never);
  assert.ok(p.ok);
  const back = applyImport(p.preview, { panelIds: [], lookIds: [], designIds: [], panelNames: [], lookNames: [], designNames: [] }).design!;
  assert.deepEqual(back.pages.map((p) => [p.name, back.pages.find((x) => x.id === p.parent)?.name ?? null, !!p.shared]), [
    ['FLIGHT', null, false], ['TARGETS', 'FLIGHT', false], ['POWER', 'FLIGHT', false], ['FOOT', null, false], ['COMMS', null, true], ['CALLS', 'COMMS', false],
  ]);
});

test('the page keys go through this level; the overview and Back have a key of their own', () => {
  const pages = parsed(SHIP).pages;
  const nav: PageNav = { pages, current: 1, paused: false, follows: false, go() {}, follow() {}, order: [1, 2], near: [1, 2], above: 'Flight', open: false };
  assert.equal(pageTarget({ kind: 'page', at: [0, 0, 1, 1], go: 'next' }, nav).index, 2);
  assert.equal(pageTarget({ kind: 'page', at: [0, 0, 1, 1], go: 'previous' }, nav).reason, 'The first page');
  assert.deepEqual(pagesTarget({ go: 'back' }, nav).reason, null);
  assert.equal(pagesTarget({ go: 'back' }, { ...nav, above: null }).reason, 'Nothing to go back to');
  assert.equal(pagesTarget({ go: 'overview' }, { ...nav, open: true }).on, true);
  assert.equal(pagesTarget({ go: 'overview' }, null).reason, 'Only on a screen design');
  assert.deepEqual(ELEMENTS.pages.fields.go!.of, ['overview', 'back']);
});

test('the editor swaps a page button and an all-pages key, and no other kind', () => {
  const made = parsePanel({ format: 'starorg-codex-panel', version: 1, name: 'K', size: { default: [4, 4] }, elements: [{ ...newElement('page', [0, 0, 8, 8]), label: 'Go' }, newElement('sounds', [8, 0, 8, 8])] });
  assert.ok(made.ok);
  const layer = { arr: 'default' } as const;
  const p = patchElement(made.panel, layer, 0, { kind: 'pages', go: 'overview', page: undefined });
  assert.deepEqual(p.elements[0], { kind: 'pages', at: [0, 0, 8, 8], go: 'overview', label: 'Go' });
  assert.deepEqual(patchElement(p, layer, 0, { kind: 'page', go: 'next' }).elements[0], { kind: 'page', at: [0, 0, 8, 8], go: 'next', label: 'Go' });
  assert.equal(patchElement(p, layer, 1, { kind: 'pages' }).elements[1]!.kind, 'sounds');
});

test('a page never lies over itself: Back does not lead to the page already shown', () => {
  const d = parsed(SHIP, { ...LOGIC, rules: [{ when: { signal: 'game.on_foot', is: true }, page: 'comms' }] });
  const ids = d.pages.map((p) => p.id);
  // The rules show the shared page, and it is picked by hand as well.
  let v = stepView(startView(d.pages, 'flight'), d.logic!, onFoot, ids, 0);
  assert.equal(shownPage(v, d.pages), 'comms');
  v = openPage(v, d.pages, 'comms', d.logic, onFoot);
  assert.deepEqual([v.over, backTo(v, d.pages), isPaused(v)], [null, null, false]);
  // Picked first, and the rules come to it later.
  v = openPage(stepView(startView(d.pages, 'flight'), d.logic!, inShip, ids, 0), d.pages, 'comms', d.logic, inShip);
  assert.deepEqual([v.over, backTo(v, d.pages)], ['comms', 'flight']);
  v = stepView(v, d.logic!, onFoot, ids, 10);
  assert.deepEqual([v.over, v.follow.shown, backTo(v, d.pages)], [null, 'comms', null]);
  // Every page of the top level is shared.
  const all = parsed([{ id: 'a', shared: true }, { id: 'b', shared: true }, { id: 'c', parent: 'a' }]).pages;
  v = startView(all, 'a');
  assert.deepEqual([v.over, backTo(v, all)], [null, null]);
  v = openPage(startView(all, 'b'), all, 'a', undefined, {});
  assert.deepEqual([shownPage(v, all), backTo(v, all)], ['a', null]);
  v = goBack(openPage(v, all, 'c', undefined, {}), all, undefined, {});
  assert.deepEqual([shownPage(v, all), backTo(v, all)], ['a', null]);
});

test('view only and following: a shared page goes when what the player does changes, and is not kept', () => {
  const d = parsed(SHIP, LOGIC);
  const ids = d.pages.map((p) => p.id);
  const l = d.logic!;
  assert.deepEqual(startView(d.pages, 'comms', true), { ...startView(d.pages, 'flight') });
  assert.equal(startView(d.pages, 'comms').over, 'comms', 'with page controls it is there again');
  let v = openPage(stepView(startView(d.pages, 'flight', true), l, inShip, ids, 0, true), d.pages, 'comms', l, inShip);
  for (const t of [10, 20]) v = stepView(v, l, inShip, ids, t, true);
  assert.equal(shownPage(v, d.pages), 'comms');
  assert.equal(stepView(v, l, inShip, ids, 30, true), v, 'nothing new, nothing drawn again');
  assert.equal(shownPage(stepView(v, l, onFoot, ids, 40, true), d.pages), 'foot');
  // A touch screen made view only: from then on.
  v = openPage(stepView(startView(d.pages, 'flight'), l, inShip, ids, 0), d.pages, 'comms', l, inShip);
  v = stepView(v, l, onFoot, ids, 10);
  assert.equal(shownPage(v, d.pages), 'comms', 'it stays where Back is');
  v = stepView(v, l, onFoot, ids, 20, true);
  assert.equal(shownPage(v, d.pages), 'comms');
  assert.equal(shownPage(stepView(v, l, inShip, ids, 30, true), d.pages), 'flight');
  // With a wait it goes when the page for it comes, not to the page before.
  const slow = { ...l, wait_ms: 100 };
  v = stepView(openPage(stepView(startView(d.pages, 'flight', true), slow, inShip, ids, 0, true), d.pages, 'comms', slow, inShip), slow, inShip, ids, 5, true);
  v = stepView(v, slow, onFoot, ids, 10, true);
  assert.equal(shownPage(v, d.pages), 'comms');
  assert.equal(shownPage(stepView(v, slow, onFoot, ids, 120, true), d.pages), 'foot');
});
