// Live telemetry: the player's context from a snapshot, and the hold before a page follows it
// (src/lib/telemetryContext.ts). Synthetic snapshots only. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { CONTEXT_START, contextOf, stepContext, type TelemetryContext } from '../src/lib/telemetryContext.ts';
import type { TelemetrySnapshot, TelemetryShip } from '../src/lib/contract/telemetry.ts';

const ship = (o: Partial<TelemetryShip> = {}): TelemetryShip => ({
  name: 'Test', class_name: null, speed: 0, hydrogen_fuel: null, quantum_fuel: null, hull: null, shield: null, shield_faces: [], g: null,
  boost: null, vsi: null, master_mode: null, gear: null, lights: null, heading: null, altitude: null, g_peak: null, g_safe: null,
  vehicle_type: 'ship', lamps: [], power_off: [], power_known: false, countermeasures: null, quantum: null, ...o,
});
const snap = (s: TelemetryShip | null, mode: string | null = null): TelemetrySnapshot =>
  ({ vitals: {} as TelemetrySnapshot['vitals'], ship: s, actor: { seat: null, operator_mode: mode, locomotion: s ? 'seated' : 'on_foot', crime_stat: null }, place: null, perf: null });
const qt = (state: 'idle' | 'aligning' | 'traveling') => ({ state, spool: 0, calibration: 0, destination: null, eta_s: null, distance_m: null });

test('contextOf: no snapshot, on foot, ship, ground', () => {
  assert.equal(contextOf(null), 'unknown');
  assert.equal(contextOf(snap(null)), 'foot');
  assert.equal(contextOf(snap(ship())), 'ship');
  assert.equal(contextOf(snap(ship({ vehicle_type: null }))), 'ship');
  for (const k of ['ground', 'gravlev', 'Boat']) assert.equal(contextOf(snap(ship({ vehicle_type: k }))), 'ground', k);
});

test('contextOf: quantum travel beats mining, mining and salvage beat the vehicle kind', () => {
  assert.equal(contextOf(snap(ship({ quantum: qt('traveling') }), 'mining')), 'quantum');
  assert.equal(contextOf(snap(ship({ quantum: qt('aligning') }))), 'quantum');
  assert.equal(contextOf(snap(ship({ quantum: qt('idle') }))), 'ship');
  assert.equal(contextOf(snap(ship({ vehicle_type: 'ground' }), 'Mining')), 'mining');
  assert.equal(contextOf(snap(ship(), 'salvage')), 'salvage');
});

test('stepContext: the first known context shows at once, a change waits for the hold', () => {
  let s = stepContext(CONTEXT_START, 'foot', 0);
  assert.equal(s.shown, 'foot');
  s = stepContext(s, 'ship', 100);
  assert.equal(s.shown, 'foot');
  s = stepContext(s, 'ship', 1000);
  assert.equal(s.shown, 'foot');
  s = stepContext(s, 'ship', 1600);
  assert.equal(s.shown, 'ship');
});

test('stepContext: a one-frame blip and unknown frames never switch', () => {
  const seq: [TelemetryContext, number][] = [['ship', 0], ['foot', 500], ['ship', 600], ['unknown', 700], ['foot', 800], ['unknown', 2000], ['foot', 2100]];
  let s = CONTEXT_START;
  for (const [c, t] of seq) s = stepContext(s, c, t);
  assert.equal(s.shown, 'ship', 'foot never held 1.5 s in a row');
  s = stepContext(s, 'foot', 3700);
  assert.equal(s.shown, 'foot');
});
