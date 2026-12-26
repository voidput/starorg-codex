// Refinery orders (lib/refinery.ts): add / edit / delete, time left, Clear finished, Game.log
// refinery notices marking a station's soonest orders READY, and the defensive storage parse.
// Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  MAX_ORDERS,
  MAX_SEEN,
  ORDERS_KEY,
  SEEN_KEY,
  addOrder,
  applyRefineryEvents,
  clearFinished,
  clearOld,
  deleteOrder,
  durationMs,
  editOrder,
  eventsKey,
  inputProblem,
  markReady,
  noticeKey,
  orderLabel,
  orderStatus,
  parseOrders,
  parseSeen,
  readOld,
  sortOrders,
  stationNames,
  takeOver,
  timeLeftMs,
  timeLeftText,
  type OrderInput,
  type RefineryOrder,
} from '../src/lib/refinery.ts';
import type { GameLogEvent } from '../src/lib/contract/telemetry.ts';

const T0 = 1_800_000_000_000;
const H = 3_600_000;
const M = 60_000;
const input = (over: Partial<OrderInput> = {}): OrderInput => ({ station: 'Mock Station Two', ores: 'Quantanium 32 SCU', note: '', hours: 2, minutes: 30, ...over });

function build(specs: [string, number, number][]): RefineryOrder[] {
  // [station, created offset ms, duration ms]
  let list: RefineryOrder[] = [];
  for (const [station, at, dur] of specs) {
    list = addOrder(list, input({ station, hours: Math.floor(dur / H), minutes: Math.round((dur % H) / M) }), T0 + at)!;
  }
  return list;
}

const notice = (seq: number, t: number | null, station: string, count: number): GameLogEvent => ({
  seq,
  kind: 'refinery_done',
  t_ms: t,
  detail: `Refinery work order ready at ${station}`,
  data: { type: 'refinery_done', count, station },
});

test('durationMs takes whole hours and minutes in range, not zero', () => {
  assert.equal(durationMs(2, 30), 2 * H + 30 * M);
  assert.equal(durationMs(0, 1), M);
  assert.equal(durationMs(0, 0), null);
  assert.equal(durationMs(-1, 10), null);
  assert.equal(durationMs(1, 60), null);
  assert.equal(durationMs(1000, 0), null);
  assert.equal(durationMs(1.5, 0), null);
  assert.equal(durationMs(Number.NaN, 5), null);
});

test('inputProblem names the station and the time', () => {
  assert.equal(inputProblem(input()), null);
  assert.match(inputProblem(input({ station: '  ' }))!, /station/);
  assert.match(inputProblem(input({ hours: 0, minutes: 0 }))!, /Time left/);
});

test('addOrder sets the due time from now and trims the fields', () => {
  const list = addOrder([], input({ station: '  Mock Station Two ', ores: ' Gold ', note: ' run 3 ' }), T0)!;
  assert.equal(list.length, 1);
  const o = list[0];
  assert.deepEqual({ ...o, id: 'x' }, { id: 'x', station: 'Mock Station Two', ores: 'Gold', note: 'run 3', readyAtMs: T0 + 2 * H + 30 * M, createdMs: T0, state: 'pending' });
  assert.equal(addOrder([], input({ station: '' }), T0), null);
  // Two orders in the same ms still get distinct ids.
  const two = addOrder(list, input(), T0)!;
  assert.notEqual(two[0].id, two[1].id);
});

test('addOrder refuses past the cap', () => {
  let list: RefineryOrder[] = [];
  for (let i = 0; i < MAX_ORDERS; i++) list = addOrder(list, input(), T0 + i)!;
  assert.equal(addOrder(list, input(), T0 + 999), null);
});

test('editOrder changes fields; a new time restarts the countdown and un-READYs it', () => {
  let list = build([['A', 0, H]]);
  const id = list[0].id;
  list = markReady(list, id);
  assert.equal(list[0].state, 'ready');
  const notes = editOrder(list, id, { note: 'collected half', ores: 'Laranite' }, T0 + 2 * H)!;
  assert.equal(notes[0].note, 'collected half');
  assert.equal(notes[0].ores, 'Laranite');
  assert.equal(notes[0].state, 'ready', 'text edits keep the state');
  const timed = editOrder(list, id, { hours: 0, minutes: 45 }, T0 + 2 * H)!;
  assert.equal(timed[0].readyAtMs, T0 + 2 * H + 45 * M);
  assert.equal(timed[0].state, 'pending');
  assert.equal(editOrder(list, id, { station: ' ' }, T0), null);
  assert.equal(editOrder(list, id, { hours: 0, minutes: 0 }, T0), null);
  assert.equal(editOrder(list, 'nope', { note: 'x' }, T0), null);
  assert.equal(list[0].note, '', 'the input list is not changed');
});

test('deleteOrder removes one', () => {
  const list = build([['A', 0, H], ['B', 1, H]]);
  assert.deepEqual(deleteOrder(list, list[0].id).map((o) => o.station), ['B']);
});

test('status, time left and its text', () => {
  const [o] = build([['A', 0, 2 * H + 5 * M]]);
  assert.equal(orderStatus(o, T0), 'running');
  assert.equal(timeLeftText(timeLeftMs(o, T0)), '2h 05m');
  assert.equal(timeLeftText(12 * M + 5000), '12m 05s');
  assert.equal(timeLeftText(45_000), '45s');
  assert.equal(timeLeftText(44_001), '45s', 'rounds up so 0s means due');
  assert.equal(timeLeftText(30 * H), '30h 00m');
  assert.equal(timeLeftText(-5), '0s');
  assert.equal(orderStatus(o, o.readyAtMs), 'due');
  assert.equal(timeLeftMs(o, o.readyAtMs + 10), 0);
  assert.equal(orderStatus({ ...o, state: 'ready' }, T0), 'ready');
});

test('clearFinished keeps only running orders', () => {
  let list = build([['A', 0, H], ['B', 0, 3 * H], ['C', 0, 3 * H]]);
  list = markReady(list, list[2].id);
  const now = T0 + 2 * H;
  assert.deepEqual(clearFinished(list, now).map((o) => o.station), ['B']);
});

test('sortOrders: READY, due, then soonest running', () => {
  let list = build([['run-late', 0, 5 * H], ['due', 0, H], ['run-soon', 0, 3 * H], ['ready', 0, 4 * H]]);
  list = markReady(list, list[3].id);
  assert.deepEqual(sortOrders(list, T0 + 2 * H).map((o) => o.station), ['ready', 'due', 'run-soon', 'run-late']);
});

test('stationNames: distinct, case-insensitive, sorted', () => {
  const list = build([['Mock B', 0, H], ['mock b', 1, H], ['Mock A', 2, H]]);
  assert.deepEqual(stationNames(list), ['Mock A', 'Mock B']);
});

test('a notice marks the station\'s soonest unfinished orders READY, by count, case-insensitive', () => {
  const list = build([
    ['Mock Station Two', 0, 3 * H],
    ['Mock Station Two', 0, H],
    ['Mock Station Two', 0, 2 * H],
    ['Mock Station Three', 0, 30 * M],
  ]);
  const r = applyRefineryEvents(list, [notice(1, T0 + 4 * H, 'MOCK STATION TWO', 2)], []);
  const ready = r.orders.filter((o) => o.state === 'ready').map((o) => o.readyAtMs - T0);
  assert.deepEqual(ready.sort((a, b) => a - b), [H, 2 * H]);
  assert.equal(r.marked.length, 2);
  assert.deepEqual(r.seen, [noticeKey(T0 + 4 * H, 'mock station two', 2)]);
  // The other station is untouched.
  assert.equal(r.orders[3].state, 'pending');
});

test('a notice already applied does not mark more; a READY order is not counted again', () => {
  const list = build([['A', 0, H], ['A', 0, 2 * H]]);
  const ev = [notice(5, T0 + 3 * H, 'A', 1)];
  const first = applyRefineryEvents(list, ev, []);
  assert.equal(first.marked.length, 1);
  const again = applyRefineryEvents(first.orders, ev, first.seen);
  assert.equal(again.marked.length, 0);
  assert.deepEqual(again.orders, first.orders);
  // The same notice under a new reader (seq restarted) is still the same notice.
  const reread = applyRefineryEvents(first.orders, [notice(1, T0 + 3 * H, 'a', 1)], first.seen);
  assert.equal(reread.marked.length, 0);
  // A second notice takes the next unfinished one.
  const next = applyRefineryEvents(first.orders, [notice(6, T0 + 3 * H + 1, 'A', 1)], first.seen);
  assert.deepEqual(next.marked, [list[1].id]);
});

test('a notice older than an order does not mark it; one without a time or count is skipped', () => {
  const list = build([['A', 2 * H, H]]);
  const r = applyRefineryEvents(list, [notice(1, T0 + H, 'A', 1), notice(2, null, 'A', 1), notice(3, T0 + 4 * H, 'A', 0)], []);
  assert.equal(r.marked.length, 0);
  assert.equal(r.orders[0].state, 'pending');
  assert.equal(r.seen.length, 1, 'only the timed, counted notice is remembered');
});

test('other events and junk are ignored', () => {
  const list = build([['A', 0, H]]);
  const junk = [
    { seq: 1, kind: 'zone', t_ms: T0 + 2 * H, detail: '', data: { type: 'zone', kind: 'armistice' } },
    { seq: 2, kind: 'refinery_done', t_ms: T0 + 2 * H, detail: '', data: null },
    null,
  ] as unknown as GameLogEvent[];
  const r = applyRefineryEvents(list, junk, []);
  assert.equal(r.marked.length, 0);
  assert.deepEqual(applyRefineryEvents(list, null, ['k']).seen, ['k']);
});

test('a count larger than the open orders marks what there is', () => {
  const list = build([['A', 0, H]]);
  const r = applyRefineryEvents(list, [notice(1, T0 + 2 * H, 'A', 5)], []);
  assert.equal(r.marked.length, 1);
});

test('fresh counts only notices not seen before (the store writes the seen list only then)', () => {
  const list = build([['A', 0, H]]);
  const ev = [notice(1, T0 + 2 * H, 'A', 1)];
  const first = applyRefineryEvents(list, ev, []);
  assert.equal(first.fresh, 1);
  const again = applyRefineryEvents(first.orders, ev, first.seen);
  assert.equal(again.fresh, 0);
  assert.deepEqual(again.seen, first.seen);
  // A new notice for a station with no open order is still new (remembered, nothing marked).
  const other = applyRefineryEvents(first.orders, [...ev, notice(2, T0 + 3 * H, 'B', 1)], first.seen);
  assert.equal(other.fresh, 1);
  assert.equal(other.marked.length, 0);
  assert.equal(other.seen.length, 2);
  // Junk and other kinds are not notices.
  assert.equal(applyRefineryEvents(list, [{ seq: 3, kind: 'zone', t_ms: T0, detail: '', data: { type: 'zone', kind: 'armistice' } } as unknown as GameLogEvent], []).fresh, 0);
  assert.equal(applyRefineryEvents(list, null, []).fresh, 0);
});

test('the seen list keeps the newest MAX_SEEN notice keys', () => {
  const old = Array.from({ length: MAX_SEEN }, (_, i) => `old-${i}`);
  const ev = [notice(1, T0 + H, 'A', 1), notice(2, T0 + H + 1, 'A', 1)];
  const r = applyRefineryEvents([], ev, old);
  assert.equal(r.seen.length, MAX_SEEN);
  assert.equal(r.seen[0], 'old-2', 'the oldest two dropped');
  assert.deepEqual(r.seen.slice(-2), [noticeKey(T0 + H, 'a', 1), noticeKey(T0 + H + 1, 'a', 1)]);
});

test('a notice at the exact time the order was created counts for it; a ms earlier does not', () => {
  const list = build([['A', H, H]]);
  assert.equal(applyRefineryEvents(list, [notice(1, T0 + H - 1, 'A', 1)], []).marked.length, 0);
  assert.deepEqual(applyRefineryEvents(list, [notice(1, T0 + H, 'A', 1)], []).marked, [list[0].id]);
});

test('eventsKey changes with each new event, also when the view is full', () => {
  assert.equal(eventsKey(null), '');
  assert.equal(eventsKey([]), '');
  const a = [notice(1, T0, 'A', 1), notice(2, T0 + 1, 'A', 1)];
  const b = [notice(2, T0 + 1, 'A', 1), notice(3, T0 + 2, 'A', 1)];
  assert.notEqual(eventsKey(a), '');
  assert.notEqual(eventsKey(a), eventsKey(b), 'same length, newer last event');
  assert.equal(eventsKey(a), eventsKey([...a]));
});

test('orderLabel tells rows at one station apart', () => {
  const list = build([['Mock Station Two', 0, H], ['Mock Station Two', 0, 2 * H]]);
  const withOres = [{ ...list[0], ores: 'Laranite 12 SCU' }, { ...list[1], ores: '' }];
  assert.equal(orderLabel(withOres[0], T0), 'Mock Station Two, Laranite 12 SCU, 1h 00m left');
  assert.equal(orderLabel(withOres[1], T0), 'Mock Station Two, 2h 00m left');
  assert.notEqual(orderLabel(list[0], T0), orderLabel(list[1], T0));
  assert.equal(orderLabel(withOres[1], T0 + 3 * H), 'Mock Station Two, time up');
  assert.equal(orderLabel({ ...withOres[1], state: 'ready' }, T0), 'Mock Station Two, ready');
});

test('parseOrders is defensive', () => {
  assert.deepEqual(parseOrders(null), []);
  assert.deepEqual(parseOrders('not json'), []);
  assert.deepEqual(parseOrders('{"a":1}'), []);
  const good = { id: 'r1', station: 'A', ores: 'Gold', note: '', readyAtMs: T0 + H, createdMs: T0, state: 'ready' };
  const raw = JSON.stringify([
    good,
    { ...good }, // duplicate id
    { ...good, id: 'r2', station: '' },
    { ...good, id: 'r3', readyAtMs: 'soon' },
    { ...good, id: 'r4', state: 'weird', ores: 7, note: 'x'.repeat(500) },
    42,
    null,
  ]);
  const out = parseOrders(raw);
  assert.deepEqual(out.map((o) => o.id), ['r1', 'r4']);
  assert.equal(out[1].state, 'pending');
  assert.equal(out[1].ores, '');
  assert.equal(out[1].note.length, 200);
});

test('parseSeen is defensive', () => {
  assert.deepEqual(parseSeen('[1,"a",null,"b"]'), ['a', 'b']);
  assert.deepEqual(parseSeen('{'), []);
  assert.deepEqual(parseSeen('"a"'), []);
});

test('the localStorage copy of 2.0 is read, moved once and then forgotten', () => {
  const m = new Map<string, string>();
  (globalThis as { localStorage?: unknown }).localStorage = {
    getItem: (k: string) => m.get(k) ?? null,
    removeItem: (k: string) => void m.delete(k),
  };
  assert.equal(takeOver({ orders: [], seen: [] }, readOld()), null);
  const list = build([['A', 0, H], ['B', 1, H]]);
  m.set(ORDERS_KEY, JSON.stringify(list));
  m.set(SEEN_KEY, '["k1"]');
  assert.deepEqual(takeOver({ orders: [], seen: [] }, readOld()), { list: { orders: list, seen: ['k1'] }, left: 0 });
  clearOld();
  assert.equal(m.size, 0);
  const blocked = () => {
    throw new Error('blocked');
  };
  (globalThis as { localStorage?: unknown }).localStorage = { getItem: blocked, removeItem: blocked };
  assert.deepEqual(readOld(), { orders: [], seen: [] });
  assert.doesNotThrow(clearOld);
  delete (globalThis as { localStorage?: unknown }).localStorage;
});

test('an old copy adds only what the file does not have and never passes the cap', () => {
  const [a, b] = build([['A', 0, H], ['B', 1, H]]);
  const changed = markReady([a], a.id);
  const r = takeOver({ orders: changed, seen: ['k2'] }, { orders: [a, b], seen: ['k1', 'k2'] });
  assert.deepEqual(r, { list: { orders: [...changed, b], seen: ['k1', 'k2'] }, left: 0 });
  const full = Array.from({ length: MAX_ORDERS }, (_, i) => ({ ...a, id: `f${i}` }));
  const over = takeOver({ orders: full, seen: [] }, { orders: [a, b], seen: [] });
  assert.equal(over?.list.orders.length, MAX_ORDERS);
  assert.equal(over?.left, 2);
});

test('text is never cut through a two-part character', () => {
  const [o] = addOrder([], { station: 'x'.repeat(79) + '\u{1F680}', ores: '', note: '', hours: 1, minutes: 0 }, 0)!;
  assert.equal(o.station, 'x'.repeat(79));
});
