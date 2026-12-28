// A panel's seat (lib/designer/seat.ts, panel.ts `needs.seat`; docs/plans/specs/v2-panel-designer.md
// 3.1): the document keeps it, the seat is read from game.mode, a panel outside its seat says one
// line, and the editor's changes keep the other fields.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { PANEL_FORMAT, parsePanel, type Panel, type PanelParse } from '../src/lib/designer/panel.ts';
import { SEATED, outsideOf, outsideWords, seatNow, seatWords, withContext, withEmpty, withSeat } from '../src/lib/designer/seat.ts';
import { signalsForDesign } from '../src/lib/designer/deviceSignals.ts';
import type { TelemetrySignals } from '../src/lib/contract/telemetry.ts';
import type { Design } from '../src/lib/designer/designs.ts';

const doc = (needs?: unknown) => ({ format: PANEL_FORMAT, version: 1, name: 'T', size: { default: [8, 6], min: [6, 4], max: [24, 12] }, ...(needs === undefined ? {} : { needs }), elements: [] });
function ok(r: PanelParse): Panel {
  assert.ok(r.ok, r.ok ? '' : r.error);
  return (r as Extract<PanelParse, { ok: true }>).panel;
}
const mode = (key: string | null): TelemetrySignals => ({ version: 1, seq: 1, at_ms: 0, values: { 'game.mode': key === null ? null : { key, on: null, pending: false, caution: false } } });

test('document: an old needs reads unchanged, seats are kept in their order, unknown ones left out', () => {
  const old = ok(parsePanel(doc({ context: ['ship'], empty: 'No ship' })));
  assert.deepEqual(old.needs, { context: ['ship'], empty: 'No ship' });
  assert.equal(JSON.stringify(ok(parsePanel(JSON.parse(JSON.stringify(old))))), JSON.stringify(old), 'round trip');
  const p = ok(parsePanel(doc({ empty: 'E', seat: ['crew', 'captain', 'pilot', 'pilot', 7], context: ['ship'] })));
  assert.deepEqual(p.needs, { context: ['ship'], seat: ['pilot', 'crew'], empty: 'E' });
  assert.deepEqual(Object.keys(p.needs!), ['context', 'seat', 'empty'], 'fixed field order');
  assert.equal(JSON.stringify(ok(parsePanel(JSON.parse(JSON.stringify(p))))), JSON.stringify(p), 'round trip');
  // Nothing known: no key; a seat without an activity is no need at all.
  assert.deepEqual(ok(parsePanel(doc({ context: ['ship'], seat: ['captain'] }))).needs, { context: ['ship'] });
  assert.deepEqual(ok(parsePanel(doc({ context: ['ship'], seat: 'pilot' }))).needs, { context: ['ship'] });
  assert.equal(ok(parsePanel(doc({ seat: ['pilot'] }))).needs, undefined);
});

test('seat now: from game.mode; on foot none; anything else not known', () => {
  assert.equal(seatNow(mode('pilot')), 'pilot');
  assert.equal(seatNow(mode('gunner')), 'gunner');
  assert.equal(seatNow(mode('crew')), 'crew');
  assert.equal(seatNow(mode('onfoot')), 'none');
  assert.equal(seatNow(mode('eva')), 'none');
  for (const k of ['loading', 'menu', 'offline', 'captain']) assert.equal(seatNow(mode(k)), null, k);
  assert.equal(seatNow(mode(null)), null, 'N/A');
  assert.equal(seatNow({ version: 1, seq: 1, at_ms: 0, values: {} }), null, 'no value');
  assert.equal(seatNow(null), null, 'no answer');
});

test('outside: activity first, then the seat; no context or an unknown seat draws', () => {
  const pilot = { context: [...SEATED], seat: ['pilot' as const] };
  assert.equal(outsideOf(pilot, 'ship', 'gunner'), 'seat', 'a pilot panel as gunner');
  assert.equal(outsideOf(pilot, 'ship', 'crew'), 'seat');
  assert.equal(outsideOf(pilot, 'ship', 'none'), 'seat', 'walking about the ship');
  assert.equal(outsideOf(pilot, 'ship', 'pilot'), null, 'as pilot');
  assert.equal(outsideOf(pilot, 'ship', null), null, 'mode not known yet');
  assert.equal(outsideOf(pilot, null, 'gunner'), null, 'no context: editor, preview, replay');
  assert.equal(outsideOf(pilot, 'foot', 'none'), 'context');
  assert.equal(outsideOf({ context: ['ship'], seat: ['pilot', 'gunner'] }, 'ship', 'gunner'), null);
  assert.equal(outsideOf({ context: ['ship'] }, 'ship', 'crew'), null, 'no seat need: every seat');
  assert.equal(outsideOf(undefined, 'ship', 'crew'), null);
});

test('words: the panel\'s own, else by seat, else Not now', () => {
  assert.equal(seatWords(['pilot']), 'Pilot seat only');
  assert.equal(seatWords(['gunner']), 'Gunner seat only');
  assert.equal(seatWords(['crew']), 'Crew seat only');
  assert.equal(seatWords(['gunner', 'pilot']), 'Pilot or gunner seat only');
  assert.equal(seatWords(['crew', 'gunner']), 'Gunner or crew seat only');
  assert.equal(seatWords(['pilot', 'gunner', 'crew']), 'In a seat only');
  assert.equal(outsideWords({ context: ['ship'], seat: ['pilot'] }), 'Pilot seat only');
  assert.equal(outsideWords({ context: ['ship'], seat: ['pilot'], empty: 'Fly first' }), 'Fly first');
  assert.equal(outsideWords({ context: ['ship'], empty: 'No ship' }), 'No ship');
  assert.equal(outsideWords({ context: ['ship'] }), 'Not now');
});

test('editor: each change keeps the other fields; a seat alone ticks the activities in a vehicle', () => {
  const n = withSeat(undefined, 'pilot', true);
  assert.deepEqual(n, { context: [...SEATED], seat: ['pilot'] });
  assert.deepEqual(withSeat(n, 'crew', true), { context: [...SEATED], seat: ['pilot', 'crew'] });
  assert.deepEqual(withSeat(n, 'pilot', false), { context: [...SEATED] });
  assert.equal(withSeat(undefined, 'pilot', false), undefined);
  const e = withEmpty(n!, 'Fly first');
  assert.deepEqual(e, { context: [...SEATED], seat: ['pilot'], empty: 'Fly first' });
  assert.deepEqual(withContext(e, 'foot', true), { context: ['foot', ...SEATED], seat: ['pilot'], empty: 'Fly first' });
  assert.deepEqual(withContext({ context: ['ship'], seat: ['pilot'] }, 'ship', false), undefined, 'no activity: no need');
  assert.deepEqual(withEmpty(e!, ''), { context: [...SEATED], seat: ['pilot'] });
  // Each result reads back as written.
  for (const x of [n, e]) assert.deepEqual(ok(parsePanel(doc(x))).needs, x);
});

test('a paired device asks for the seat when a panel on the screen needs one', () => {
  const panel = (needs?: Panel['needs']): Panel => ({ ...ok(parsePanel(doc())), ...(needs ? { needs } : {}) });
  const design = { id: 'd', name: 'D', hints: {}, pages: [{ panels: [{ panel: 'user-a' }] }] } as unknown as Design;
  assert.ok(!signalsForDesign(design, { 'user-a': { panel: panel({ context: ['ship'] }) } }).includes('game.mode'));
  assert.ok(signalsForDesign(design, { 'user-a': { panel: panel({ context: ['ship'], seat: ['pilot'] }) } }).includes('game.mode'));
});

test('the browser mock sits in the seat asked for (`&seat=`), the pilot\'s otherwise, none on foot', async () => {
  const { mockSignals } = await import('../src/lib/contract/mock-signals.ts');
  const at = (step: 'ship' | 'foot', seat?: 'pilot' | 'gunner' | 'crew') => seatNow(mockSignals({ streaming: true, replay: false, t: 1, step, lights: false, gear: false, shields: true, now: 0, seq: 1, ...(seat ? { seat } : {}) }));
  assert.equal(at('ship'), 'pilot');
  assert.equal(at('ship', 'gunner'), 'gunner');
  assert.equal(at('ship', 'crew'), 'crew');
  assert.equal(at('foot', 'gunner'), 'none');
});
