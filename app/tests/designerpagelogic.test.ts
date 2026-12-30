// Page logic (lib/designer/pageLogic.ts): first rule wins, the default page, wait_ms with an
// injected clock, a manual pick pauses until the context changes, Follow again; the built-in list.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { FOLLOW_RULES, MAX_LOGIC_RULES, builtinLogic, dropPageRefs, SEAT_SETTLE_MS, followStep, matching, parseLogic, pickPage, resumeFollow, startFollow, wantedPage, type PageLogic } from '../src/lib/designer/pageLogic.ts';
import { followPage } from '../src/lib/followPage.ts';
import { addPage, newDesign, parseDesign, removePage } from '../src/lib/designer/designs.ts';

const pages = ['flight', 'mining', 'foot'];
const logic: PageLogic = {
  on: true,
  rules: [
    { when: { signal: 'control.operator_mode', is: 'MINING' }, page: 'mining' },
    { when: { signal: 'game.on_foot', is: true }, page: 'foot' },
    { when: { signal: 'game.in_ship', is: true }, page: 'flight' },
  ],
  default: 'flight',
  wait_ms: 1000,
};
const ship = { 'game.in_ship': true, 'game.on_foot': false, 'control.operator_mode': 'FLIGHT' };
const mine = { ...ship, 'control.operator_mode': 'MINING' };
const foot = { 'game.in_ship': false, 'game.on_foot': true };

test('the first rule that holds wins; none: the default, else the first page', () => {
  assert.equal(wantedPage(logic, mine, pages), 'mining', 'mining before in-ship');
  assert.equal(wantedPage(logic, foot, pages), 'foot');
  assert.equal(wantedPage(logic, {}, pages), 'flight');
  assert.equal(wantedPage({ ...logic, default: null, rules: [] }, {}, pages), 'flight');
  assert.equal(matching(logic, {}), -1);
});

test('a change waits wait_ms before it shows (no flicker); a short blip changes nothing', () => {
  let s = startFollow('flight');
  s = followStep(s, logic, mine, pages, 0);
  assert.equal(s.shown, 'flight');
  s = followStep(s, logic, mine, pages, 999);
  assert.equal(s.shown, 'flight');
  s = followStep(s, logic, mine, pages, 1000);
  assert.equal(s.shown, 'mining');
  // A blip back to flight shorter than wait_ms.
  s = followStep(s, logic, ship, pages, 1100);
  s = followStep(s, logic, mine, pages, 1500);
  assert.equal(s.shown, 'mining');
  assert.equal(s.pending, null);
  assert.equal(followStep(startFollow('flight'), { ...logic, wait_ms: 0 }, mine, pages, 0).shown, 'mining');
});

test('a new seat: the last ship\'s operator mode is not believed until the seat has settled', () => {
  // On foot, then seated while the game still sends MINING from the last ship, then FLIGHT.
  let s = followStep(startFollow('foot'), logic, foot, pages, 0);
  assert.equal(s.seated, null);
  s = followStep(s, logic, mine, pages, 100);
  s = followStep(s, logic, mine, pages, 1200);
  assert.equal(s.shown, 'flight', 'the ship page after the usual wait, never the mining page');
  s = followStep(s, logic, ship, pages, 2500);
  s = followStep(s, logic, ship, pages, 9000);
  assert.equal(s.shown, 'flight');
  // A mining mode that stays is real: it shows once the seat has settled and the wait has passed.
  let m = followStep(startFollow('foot'), logic, foot, pages, 0);
  for (const t of [100, 1200, 100 + SEAT_SETTLE_MS - 1]) m = followStep(m, logic, mine, pages, t);
  assert.equal(m.shown, 'flight');
  m = followStep(m, logic, mine, pages, 100 + SEAT_SETTLE_MS);
  m = followStep(m, logic, mine, pages, 100 + SEAT_SETTLE_MS + 1000);
  assert.equal(m.shown, 'mining');
  // Seated already when the page opens: no wait beyond the usual one.
  let o = followStep(startFollow('flight'), logic, mine, pages, 50);
  o = followStep(o, logic, mine, pages, 1050);
  assert.equal(o.shown, 'mining');
  // Leaving the seat and sitting down again starts the settling again.
  o = followStep(o, logic, foot, pages, 2000);
  assert.equal(o.seated, null);
  o = followStep(o, logic, mine, pages, 2100);
  assert.equal(o.seated, 2100);
});

test('a manual pick pauses following until the context changes; Follow again resumes', () => {
  let s = pickPage(startFollow('flight'), 'foot', logic, mine);
  assert.equal(s.shown, 'foot');
  assert.ok(s.paused);
  s = followStep(s, logic, mine, pages, 5000);
  s = followStep(s, logic, mine, pages, 9000);
  assert.equal(s.shown, 'foot', 'the same context: still paused');
  s = followStep(s, logic, ship, pages, 10000);
  assert.equal(s.paused, null, 'the context changed: following again');
  s = followStep(s, logic, ship, pages, 11000);
  assert.equal(s.shown, 'flight');
  // Follow again by hand.
  let t = pickPage(startFollow('flight'), 'foot', logic, mine);
  t = resumeFollow(t);
  t = followStep(t, logic, mine, pages, 0);
  t = followStep(t, logic, mine, pages, 1000);
  assert.equal(t.shown, 'mining');
  // Following off: picks never pause, nothing moves.
  const off = { ...logic, on: false };
  assert.equal(followStep(pickPage(startFollow('flight'), 'foot', off, mine), off, mine, pages, 9e9).shown, 'foot');
});

test('the built-in list is the Follow table: same context order, every rule to one page', () => {
  const l = builtinLogic('p1');
  assert.equal(l.rules.length, FOLLOW_RULES.length);
  assert.ok(l.rules.every((r) => r.page === 'p1'));
  // Each built-in rule holds for the values of its own context and picks it first.
  const cases: [string, Record<string, unknown>][] = [
    ['quantum', { 'game.in_ship': true, 'ship.quantum.state': 'traveling', 'control.operator_mode': 'MINING' }],
    ['mining', { 'game.in_ship': true, 'control.operator_mode': 'MINING' }],
    ['salvage', { 'game.in_ship': true, 'control.operator_mode': 'SALVAGE' }],
    ['ground', { 'game.in_ship': true, 'ship.vehicle_type': 'gravlev' }],
    ['ship', { 'game.in_ship': true, 'ship.vehicle_type': 'ship' }],
    ['foot', { 'game.on_foot': true }],
  ];
  for (const [ctx, values] of cases) assert.equal(FOLLOW_RULES[matching(l, values)]!.context, ctx, ctx);
  // The contexts are followPage's, in its order.
  assert.deepEqual(new Set(FOLLOW_RULES.map((r) => r.context)), new Set(['foot', 'ship', 'ground', 'quantum', 'mining', 'salvage']));
  assert.equal(typeof followPage, 'function');
});

test('parse: allowlist, caps, pages that exist; designs carry it and drop refs to a removed page', () => {
  const raw = { on: false, rules: [...Array.from({ length: 20 }, () => ({ when: { signal: 'game.on_foot', is: true }, page: 'foot' })), { when: { bad: 1 }, page: 'foot' }, { when: { signal: 'game.on_foot', is: true }, page: 'nowhere' }], default: 'gone', wait_ms: 99_999, evil: 1 };
  const r = parseLogic(raw, pages)!;
  assert.equal(r.logic.rules.length, MAX_LOGIC_RULES);
  assert.equal(r.dropped, 6);
  assert.equal(r.logic.on, false);
  assert.equal(r.logic.default, null);
  assert.equal(r.logic.wait_ms, 1000);
  assert.ok(!('evil' in r.logic));
  assert.equal(parseLogic(7, pages), null);
  let d = newDesign('d', 'D', 'wide', 'hud');
  assert.equal(d.logic!.rules.length, 6);
  d = addPage(d, 'Two')!;
  d = { ...d, logic: { ...d.logic!, rules: [{ when: { signal: 'game.on_foot', is: true }, page: 'page-2' }], default: 'page-2' } };
  assert.deepEqual(parseDesign(JSON.parse(JSON.stringify(d)))!.design.logic, d.logic);
  const gone = removePage(d, 1);
  assert.deepEqual(gone.logic!.rules, []);
  assert.equal(gone.logic!.default, null);
  assert.deepEqual(dropPageRefs(logic, ['flight']).rules.length, 1);
});
