// The ready-made cockpit Everywhere (lib/designer/builtins/designs/everywhere.ts): the page for what
// the player does, the shared pages one press away from each of them, and the way back.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { BUILTIN_DESIGNS } from '../src/lib/designer/builtins/designs.ts';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
import { MAX_PAGES, designPanelRefs, parseDesign } from '../src/lib/designer/designs.ts';
import { DANGEROUS_ACTIONS, buttonsOf, isPressPath, walk } from '../src/lib/designer/panel.ts';
import { backTo, goBack, openPage, pageRow, shownPage, startView, stepView } from '../src/lib/designer/pageGroups.ts';
import { wantedPage } from '../src/lib/designer/pageLogic.ts';
import { signalDef } from '../src/lib/designer/signals.ts';
import { SHAPES } from '../src/lib/designer/shapes.ts';
import { LIVE_DEFAULT_DESIGN } from '../src/lib/liveRoom.ts';

const built = BUILTIN_DESIGNS.find((b) => b.design.id === 'builtin-design-everywhere')!;
const d = built.design;
const ids = d.pages.map((p) => p.id);
const MAIN = ['pilot', 'turret', 'foot', 'ground', 'mining', 'passenger'];
const SHARED = ['missions', 'stats', 'team', 'timers', 'session'];

/** A state as the page logic reads it: its key. */
const st = (key: string) => key;
const seat = (mode: string, more: Record<string, unknown> = {}) => ({ 'game.mode': st(mode), 'game.in_ship': true, 'game.on_foot': false, 'ship.vehicle_type': 'spaceship', 'control.operator_mode': st('FLIGHT'), ...more });
const SITUATIONS: [string, Record<string, unknown>, string][] = [
  ['flying', seat('pilot'), 'pilot'],
  ['quantum travel', seat('pilot', { 'ship.quantum.state': st('traveling') }), 'quantum'],
  ['mining', seat('pilot', { 'control.operator_mode': st('MINING') }), 'mining'],
  ['salvage', seat('pilot', { 'control.operator_mode': st('SALVAGE') }), 'mining'],
  ['a turret', seat('gunner', { 'control.operator_mode': st('TURRET') }), 'turret'],
  ['a turret while the ship jumps', seat('gunner', { 'ship.quantum.state': st('traveling') }), 'turret'],
  ['a mining turret', seat('gunner', { 'control.operator_mode': st('MINING') }), 'mining'],
  ['a salvage turret', seat('gunner', { 'control.operator_mode': st('SALVAGE') }), 'mining'],
  ['a passenger', seat('crew'), 'passenger'],
  ['a passenger in a jump', seat('crew', { 'ship.quantum.state': st('traveling') }), 'passenger'],
  ['driving', seat('pilot', { 'ship.vehicle_type': 'ground' }), 'ground'],
  ['on foot', { 'game.mode': st('onfoot'), 'game.in_ship': false, 'game.on_foot': true }, 'foot'],
  ['no data yet', {}, 'pilot'],
];

test('it parses with no issues; six main pages with theirs under them, five shared, no more than a design holds', () => {
  const r = parseDesign(JSON.parse(JSON.stringify(d)))!;
  assert.deepEqual(r.issues, []);
  assert.deepEqual(r.design, d);
  assert.deepEqual(d.pages.filter((p) => !p.parent && !p.shared).map((p) => p.id), MAIN);
  assert.deepEqual(d.pages.filter((p) => p.shared).map((p) => p.id), SHARED);
  assert.ok(d.pages.length <= MAX_PAGES);
  assert.notEqual(LIVE_DEFAULT_DESIGN, d.id);
  assert.notEqual(BUILTIN_DESIGNS[0]!.design.id, d.id);
});

test('every situation has its page', () => {
  for (const [what, values, page] of SITUATIONS) assert.equal(wantedPage(d.logic!, values, ids), page, what);
  assert.deepEqual([...new Set(SITUATIONS.map((s) => s[2]))].filter((p) => MAIN.includes(p)).sort(), [...MAIN].sort());
});

test('from every page each shared page is one press away, and a key for it is on the upright main pages', () => {
  for (const p of d.pages) assert.deepEqual(SHARED.filter((s) => !pageRow(d.pages, p.id).tabs.includes(s)), [], p.id);
  const names: string[] = [];
  walk(BUILTIN_PANELS['builtin-always-pages']!.elements, '', (e) => { if (e.kind === 'page' && e.go === 'named') names.push(e.page!); });
  assert.deepEqual(names, SHARED.map((id) => d.pages.find((p) => p.id === id)!.name));
  for (const id of MAIN) {
    const p = d.pages.find((x) => x.id === id)!;
    const key = p.panels.find((x) => x.panel === 'builtin-always-pages')!.id;
    for (const s of ['tall', 'column'] as const) assert.ok(p.forms[s]!.some((i) => i.p === key), `${id} ${s}`);
  }
});

test('a shared page stays while the player does something else, and Back returns to the page for that', () => {
  const [ship, foot] = [seat('pilot'), SITUATIONS.find((s) => s[0] === 'on foot')![1]];
  const l = d.logic!;
  for (const id of SHARED) {
    let v = openPage(startView(d.pages, 'pilot'), d.pages, id, l, ship);
    for (const now of [0, 5000, 10_000, 20_000]) v = stepView(v, l, foot, ids, now);
    assert.equal(shownPage(v, d.pages), id);
    assert.equal(shownPage(goBack(v, d.pages, l, foot), d.pages), 'foot', id);
  }
});

test('no page lacks a way back: a page under another to it, a shared one to what is behind', () => {
  for (const p of d.pages) {
    const v = openPage(startView(d.pages, 'pilot'), d.pages, p.id, d.logic!, {});
    if (p.parent || p.shared) assert.equal(backTo(v, d.pages), p.parent ?? 'pilot', p.id);
    else assert.ok(MAIN.includes(p.id));
    if (p.parent) assert.ok(MAIN.includes(p.parent));
  }
});

test('a dangerous action keeps its arm step: none on an indicator, each other one marked', () => {
  let presses = 0;
  for (const id of designPanelRefs(d)) for (const b of buttonsOf(BUILTIN_PANELS[id]!)) {
    assert.equal(b.dangerous, DANGEROUS_ACTIONS.includes(b.action), `${id} ${b.path}`);
    if (!isPressPath(b.path)) continue;
    presses++;
    assert.ok(!b.dangerous, `${id} ${b.path}`);
  }
  assert.ok(presses > 0);
});

test('a press that switches shields or weapons off is a hold, never a tap', () => {
  for (const id of ['builtin-press-ship', 'builtin-press-turret']) for (const b of buttonsOf(BUILTIN_PANELS[id]!)) if (/_off$/.test(b.action)) assert.match(b.path, /\.hold$/);
});

test('its own panels read only values the app has, in every shape', () => {
  for (const id of ['builtin-press-ship', 'builtin-press-turret', 'builtin-trip', 'builtin-tool-controls']) {
    const p = BUILTIN_PANELS[id]!;
    for (const els of [p.elements, ...SHAPES.map((s) => p.shapes?.[s]?.elements ?? [])]) walk(els, '', (e) => {
      if (e.kind === 'lamps') for (const i of e.items) assert.ok(signalDef(i.signal), i.signal);
    });
  }
});
