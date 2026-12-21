// Live telemetry: the page that fits the player's context (src/lib/followPage.ts).
// Synthetic contexts and snapshots only. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { followPage } from '../src/lib/followPage.ts';
import type { ContextMode, TelemetryContext, TelemetryShip, TelemetrySnapshot } from '../src/lib/contract/telemetry.ts';

const ctx = (mode: ContextMode, vehicle_type: string | null = null): TelemetryContext => ({ mode, vehicle_type, ship: null, master: null, since: 1 });
const ship = (o: Partial<TelemetryShip> = {}) => ({ vehicle_type: 'ship', quantum: null, ...o }) as TelemetryShip;
const snap = (s: TelemetryShip | null, mode: string | null = null) =>
  ({ ship: s, actor: { seat: null, operator_mode: mode, locomotion: null, crime_stat: null } }) as unknown as TelemetrySnapshot;
const qt = (state: 'idle' | 'aligning' | 'traveling') => ({ state, spool: 0, calibration: 0, destination: null, eta_s: null, distance_m: null });

test('no context, offline, loading or menu: stay', () => {
  assert.equal(followPage(null, null), null);
  for (const m of ['offline', 'loading', 'menu'] as const) assert.equal(followPage(ctx(m), snap(ship())), null, m);
});

test('on foot and EVA are the foot page', () => {
  assert.equal(followPage(ctx('onfoot'), snap(null)), 'foot');
  assert.equal(followPage(ctx('eva'), null), 'foot');
});

test('a seat: ship or ground by vehicle kind, from the context first', () => {
  assert.equal(followPage(ctx('pilot', 'ship'), snap(ship())), 'ship');
  assert.equal(followPage(ctx('gunner'), null), 'ship');
  for (const k of ['ground', 'gravlev', 'Boat']) assert.equal(followPage(ctx('pilot', k), null), 'ground', k);
  assert.equal(followPage(ctx('crew'), snap(ship({ vehicle_type: 'ground' }))), 'ground');
});

test('quantum travel beats the operator mode, which beats the vehicle kind', () => {
  assert.equal(followPage(ctx('pilot'), snap(ship({ quantum: qt('traveling') }), 'mining')), 'quantum');
  assert.equal(followPage(ctx('pilot'), snap(ship({ quantum: qt('aligning') }))), 'quantum');
  assert.equal(followPage(ctx('pilot'), snap(ship({ quantum: qt('idle') }))), 'ship');
  assert.equal(followPage(ctx('pilot', 'ground'), snap(ship(), 'Mining')), 'mining');
  assert.equal(followPage(ctx('crew'), snap(ship(), 'salvage')), 'salvage');
});
