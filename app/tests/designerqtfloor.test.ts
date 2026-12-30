// The `qt_floor` part, "Climb height" (lib/designer/qtFloorPart.ts): what it says from a panel's own
// readings. The words themselves are lib/cockpit/qtFloor.ts's (tests/qtfloor.test.ts).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import type { SignalWire, TelemetrySignals } from '../src/lib/contract/telemetry.ts';
import { NO_DATA_HINT } from '../src/lib/cockpit/qtFloor.ts';
import { ELEMENT_KINDS, parsePanel, signalsOf } from '../src/lib/designer/panel.ts';
import { withPcHidden } from '../src/lib/designer/pcValues.ts';
import { QT_FLOOR_PC, QT_FLOOR_SIGNALS, qtFloorPart, spokenQtFloor } from '../src/lib/designer/qtFloorPart.ts';
import { signalDef } from '../src/lib/designer/signals.ts';
import { sampleValues } from '../src/lib/designer/viewer.ts';

const FLOOR = { 'pc.qt.floor': 21_000, 'pc.qt.body': 'Mock Planet', 'pc.qt.air': 21_000, 'pc.qt.min': 7_500, 'pc.qt.read': true };
/** In a ship at 2 km in SCM, the drive at rest, unless told otherwise. */
const at = (values: Record<string, SignalWire> = {}, pc: Record<string, SignalWire> | undefined = FLOOR): TelemetrySignals => {
  const base = sampleValues('ship', 10, 1_000);
  return { ...base, values: { ...base.values, 'ship.altitude': 2_000, 'ship.vehicle_type': 'ship', 'control.master_mode': 'SCM', 'control.operator_mode': 'FLIGHT', 'ship.quantum.state': 'idle', 'ship.quantum.spool': 0, 'ship.fuel.hydrogen': 0.6, 'ship.fuel.quantum': 0.5, ...values }, pc_values: pc };
};
const view = (s: TelemetrySignals) => {
  const v = qtFloorPart(s);
  assert.equal(v.t, 'view', JSON.stringify(v));
  return v as Extract<typeof v, { t: 'view' }>;
};

test('SCM: the quiet line, no bar', () => {
  const v = view(at());
  assert.deepEqual([v.head, v.tone, v.note, v.fill], ['QT min 21.0 km est.', 'muted', '', null]);
  assert.match(v.title, /Mock Planet/);
});

test('NAV below the floor: the climb, too low, a bar as far as you are; spooling says what blocks', () => {
  const v = view(at({ 'control.master_mode': 'NAV' }));
  assert.deepEqual([v.head, v.tone, v.note], ['↑ 19.0 km to QT est.', 'warning', 'Too low']);
  assert.ok(Math.abs(v.fill! - 2 / 21) < 1e-9);
  assert.equal(view(at({ 'control.master_mode': 'NAV', 'ship.quantum.spool': 0.3 })).note, 'Blocked by atmosphere (est.)');
  assert.equal(view(at({ 'control.master_mode': 'NAV', 'ship.quantum.spool': 0.3 }, { ...FLOOR, 'pc.qt.air': null })).note, 'Too low for quantum (est.)');
  assert.equal(view(at({ 'control.operator_mode': 'QUANTUM' })).tone, 'warning', 'the quantum mode counts as NAV');
  assert.match(spokenQtFloor(v), /19\.0 km.*Too low.*Mock Planet/);
});

test('NAV above it: clear', () => {
  const v = view(at({ 'control.master_mode': 'NAV', 'ship.altitude': 30_000 }));
  assert.deepEqual([v.head, v.tone, v.note, v.fill], ['QT clear est.', 'success', '', null]);
});

test('calm words where there is no height: the data not read, no body, a jump, a seat without instruments, a ground vehicle', () => {
  const none = { ...FLOOR, 'pc.qt.floor': null, 'pc.qt.body': null, 'pc.qt.air': null, 'pc.qt.min': null };
  const unread = view(at({}, { ...none, 'pc.qt.read': false }));
  assert.deepEqual([unread.head, unread.tone, unread.title], ['Read game data', null, NO_DATA_HINT]);
  assert.equal(view(at({}, none)).head, 'No quantum floor here');
  assert.equal(view(at({ 'ship.altitude': null })).head, 'No quantum floor here');
  for (const state of ['aligning', 'traveling']) assert.equal(view(at({ 'control.master_mode': 'NAV', 'ship.quantum.state': state })).head, 'In quantum travel');
  assert.equal(view(at({ 'ship.fuel.hydrogen': 0, 'ship.fuel.quantum': 0 })).head, 'No quantum floor here');
  assert.equal(view(at({ 'ship.vehicle_type': 'ground' })).head, 'No quantum floor here');
});

test('missing: on foot, nothing read yet, not for this window, hidden on it', () => {
  const r = (s: TelemetrySignals | null) => {
    const v = qtFloorPart(s);
    return v.t === 'missing' ? v.r.t : v.head;
  };
  const foot = sampleValues('foot', 10, 1_000);
  assert.equal(r({ ...foot, pc_values: FLOOR }), 'no_ship');
  assert.equal(r(null), 'no_data');
  assert.equal(r({ ...at(), pc_values: undefined }), 'not_here');
  assert.equal(r(withPcHidden(at())), 'hidden_here');
});

test('the element: its fixed sources, every one known', () => {
  assert.ok((ELEMENT_KINDS as readonly string[]).includes('qt_floor'));
  for (const id of QT_FLOOR_SIGNALS) assert.ok(signalDef(id), id);
  const p = parsePanel({ format: 'starorg-codex-panel', version: 1, name: 'C', size: { default: [8, 3] }, elements: [{ kind: 'qt_floor', at: [0, 0, 24, 24], size: 'l', signal: 'ship.speed' }] });
  assert.ok(p.ok && p.issues.length === 0 && p.newer.length === 0);
  assert.deepEqual(p.panel.elements[0], { kind: 'qt_floor', at: [0, 0, 24, 24], size: 'l' });
  assert.deepEqual(signalsOf(p.panel).sort(), [...QT_FLOOR_SIGNALS, ...QT_FLOOR_PC].sort());
});
