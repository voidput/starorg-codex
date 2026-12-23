// The cockpit's quantum floor readout (lib/cockpit/qtFloor.ts; docs/telemetry-qt-floor.md).
// Synthetic floors: the numbers are made up, not the game's.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { floorTitle, heightText, NO_DATA_HINT, qtFloorView } from '../src/lib/cockpit/qtFloor.ts';

const floor = { body: 'Mock Moon', floor_m: 3200, air_m: 3200, min_m: 2000 };

test('heights: whole metres below 1 km, one decimal in km from 1 km', () => {
  assert.equal(heightText(850.4), '850 m');
  assert.equal(heightText(1000), '1.0 km');
  assert.equal(heightText(3249), '3.2 km');
  assert.equal(heightText(-5), '0 m');
  assert.equal(heightText(999.4), '999 m');
  assert.equal(heightText(999.6), '1.0 km');
});

test('SCM: a quiet grey minimum only', () => {
  const v = qtFloorView({ altitude: 900, floor, master: 'SCM', vehicleType: 'ship' });
  assert.deepEqual(v.cell && { text: v.cell.text, tone: v.cell.tone }, { text: 'QT min 3.2 km est.', tone: 'muted' });
  assert.equal(v.low, null);
});

test('NAV below the floor: amber climb line and the Too low phase with its bar', () => {
  const v = qtFloorView({ altitude: 1800, floor, master: 'NAVIGATION', quantum: { state: 'idle', spool: 0 } });
  assert.equal(v.cell?.text, '↑ 1.4 km to QT est.');
  assert.equal(v.cell?.tone, 'warning');
  assert.equal(v.low?.text, 'Too low: climb 1.4 km');
  assert.equal(v.low?.blocked, false);
  assert.ok(Math.abs(v.low!.fill - 1800 / 3200) < 1e-9);
  // The quantum operator mode counts as NAV.
  assert.equal(qtFloorView({ altitude: 1800, floor, master: 'SCM', operator: 'quantum' }).cell?.tone, 'warning');
});

test('NAV spooling below the floor: blocked by atmosphere', () => {
  const v = qtFloorView({ altitude: 2900, floor, master: 'NAV', quantum: { state: 'idle', spool: 0.4 } });
  assert.equal(v.low?.blocked, true);
  assert.equal(v.low?.text, 'Blocked by atmosphere (est.)');
  assert.equal(v.cell?.text, '↑ 300 m to QT est.');
});

test('NAV spooling below a floor the air does not set: too low, not atmosphere', () => {
  // Airless, or air thinning out under the minimum: the minimum sets the floor.
  for (const air_m of [null, 0, 1500]) {
    const f = { body: 'Bare Rock', floor_m: 2000, air_m, min_m: 2000 };
    const v = qtFloorView({ altitude: 1500, floor: f, master: 'NAV', quantum: { state: 'idle', spool: 0.4 } });
    assert.equal(v.low?.text, 'Too low for quantum (est.)', String(air_m));
  }
  // No minimum in the data and some air: the air.
  const v = qtFloorView({
    altitude: 1500,
    floor: { body: 'X', floor_m: 2000, air_m: 2000, min_m: null },
    master: 'NAV',
    quantum: { state: 'idle', spool: 0.4 },
  });
  assert.equal(v.low?.text, 'Blocked by atmosphere (est.)');
});

test('no quantum drive in the frame: the climb line, but no Too low card', () => {
  const v = qtFloorView({ altitude: 1800, floor, master: 'NAVIGATION', quantum: null });
  assert.equal(v.cell?.text, '↑ 1.4 km to QT est.');
  assert.equal(v.low, null);
});

test('NAV at or above the floor: green clear, no card', () => {
  const v = qtFloorView({ altitude: 3200, floor, master: 'NAVIGATION' });
  assert.deepEqual(v.cell && { text: v.cell.text, tone: v.cell.tone }, { text: 'QT clear est.', tone: 'success' });
  assert.equal(v.low, null);
});

test('hidden: no floor, no altitude, not a ship, another seat, a jump on, an unknown mode', () => {
  const none = { cell: null, low: null };
  assert.deepEqual(qtFloorView({ altitude: 900, floor: null, master: 'NAVIGATION' }), none);
  assert.deepEqual(qtFloorView({ altitude: null, floor, master: 'NAVIGATION' }), none);
  assert.deepEqual(qtFloorView({ altitude: 900, floor, master: 'NAVIGATION', vehicleType: 'ground' }), none);
  assert.deepEqual(qtFloorView({ altitude: 900, floor, master: 'NAVIGATION', blind: true }), none);
  assert.deepEqual(qtFloorView({ altitude: 900, floor, master: 'NAVIGATION', quantum: { state: 'traveling', spool: 1 } }), none);
  assert.deepEqual(qtFloorView({ altitude: 900, floor, master: 'STEALTH' }), none);
  assert.deepEqual(qtFloorView({ altitude: 900, floor: { ...floor, floor_m: 0 }, master: 'SCM' }), none);
});

test('the title says it is an estimate and where the number comes from', () => {
  const t = floorTitle(floor);
  assert.match(t, /^Estimated lowest altitude for quantum travel at Mock Moon: 3\.2 km/);
  assert.match(t, /minimum of 2\.0 km/);
  assert.match(t, /never checked in flight/);
  assert.doesNotMatch(floorTitle({ ...floor, air_m: 0, floor_m: 2000 }), /air/);
});

test('data not read: only a hint for the Altitude tooltip, in a ship near a body', () => {
  const v = qtFloorView({ altitude: 1800, floor: null, master: 'NAVIGATION', vehicleType: 'ship', noData: true });
  assert.deepEqual(v, { cell: null, low: null, hint: NO_DATA_HINT });
  assert.match(NO_DATA_HINT, /Read game data/);
  // Deep space (no altitude), on foot or another seat: nothing.
  for (const i of [
    { altitude: null, floor: null, master: 'NAVIGATION', noData: true },
    { altitude: 1800, floor: null, master: 'NAVIGATION', vehicleType: 'ground', noData: true },
    { altitude: 1800, floor: null, master: 'NAVIGATION', blind: true, noData: true },
  ]) {
    assert.equal(qtFloorView(i).hint ?? null, null);
  }
  // Data read: a floor wins; no floor (a gas giant, deep space) says nothing.
  assert.equal(qtFloorView({ altitude: 1800, floor, master: 'SCM', noData: false }).hint ?? null, null);
  assert.equal(qtFloorView({ altitude: 1800, floor: null, master: 'SCM', noData: false }).hint ?? null, null);
});
