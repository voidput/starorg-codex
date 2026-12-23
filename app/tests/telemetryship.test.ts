// Package A of docs/plans/specs/telemetry-xeon-port.md: ship and place values of the Now tab
// and the glance bar. The snapshot rules mirror the Rust `frames.rs` tests on the same vectors;
// the screen rules (warnings, blind seat, quantum strip, where line, history groups) are pure
// functions in src/lib/telemetry.ts.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import {
  HISTORY_GROUPS,
  LAMP_KEYS,
  SERIES,
  altitudeText,
  annunciators,
  distanceText,
  headingText,
  historyGroup,
  lampLevel,
  lampViews,
  placeText,
  powerOffText,
  quantumStrip,
  seatLabel,
  seatLine,
  seatView,
  shieldView,
  snapshotFromRaw,
} from '../src/lib/telemetry.ts';
import { mockFrame, quantumPhase } from '../src/lib/contract/mock-telemetry.ts';
import type { TelemetryContext, TelemetryEvent, TelemetryLamp, TelemetryQuantum, TelemetrySnapshot } from '../src/lib/contract/telemetry.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
const frame = (samples.telemetry_event_frame as TelemetryEvent).frame!;

type Raw = Parameters<typeof snapshotFromRaw>[0];
const ship = (vs: Raw) => snapshotFromRaw({ vehicle: { state: vs } }).ship!;

test('the Rust sample carries every new field, and the TS reader agrees', () => {
  const s = frame.snapshot;
  assert.deepEqual(snapshotFromRaw(frame.raw), s);
  assert.equal(s.ship?.lamps.length, 10);
  assert.deepEqual(s.ship?.power_off, ['gravity_generators']);
  assert.deepEqual(s.ship?.countermeasures, { decoy: 24, noise: 12 });
  assert.equal(s.ship?.vehicle_type, 'ship');
  assert.equal(s.ship?.quantum?.state, 'idle');
  assert.equal(s.actor.seat, 'Pilot');
  assert.equal(s.actor.crime_stat, 1);
  assert.deepEqual(s.place?.path, ['Mock System', 'Mock Star', 'Mock Planet', 'Mock Station']);
  assert.equal(s.place?.jurisdiction, 'Mock Authority');
  assert.ok(s.vitals.hunger !== null && s.vitals.thirst !== null);
});

test('lamp levels: all six enum names, an unknown one, and only the keys the frame has', () => {
  const cases: [string, string, boolean][] = [
    ['ANNUNCIATOR_STATE_OFF', 'off', false],
    ['ANNUNCIATOR_STATE_NOMINAL', 'nominal', false],
    ['ANNUNCIATOR_STATE_MINOR_ON', 'minor', false],
    ['ANNUNCIATOR_STATE_MINOR_FLASHING', 'minor', true],
    ['ANNUNCIATOR_STATE_MAJOR_ON', 'major', false],
    ['ANNUNCIATOR_STATE_MAJOR_FLASHING', 'major', true],
    ['ANNUNCIATOR_STATE_UNSPECIFIED', 'unknown', false],
    ['ANNUNCIATOR_STATE_SOMETHING_NEW', 'unknown', false],
    ['', 'unknown', false],
  ];
  for (const [raw, level, flashing] of cases) assert.deepEqual(lampLevel(raw), { level, flashing }, raw);
  const s = ship({ annunciators: { misl: 'ANNUNCIATOR_STATE_MAJOR_FLASHING', pwr: 'ANNUNCIATOR_STATE_OFF', radr: 7 } });
  assert.deepEqual(s.lamps, [
    { key: 'pwr', level: 'off', flashing: false },
    { key: 'radr', level: 'unknown', flashing: false },
    { key: 'misl', level: 'major', flashing: true },
  ]);
  assert.deepEqual([...LAMP_KEYS], ['pwr', 'wpn', 'thr', 'shld', 'cool', 'qdrv', 'radr', 'prox', 'hit', 'misl']);
  assert.deepEqual(
    lampViews(s.lamps).map((l) => [l.label, l.word]),
    [
      ['Power', 'OFF'],
      ['Radar', 'UNKNOWN'],
      ['Missile', 'INBOUND'],
    ],
  );
  // The missile lamp's three stages: lock, locked, inbound; unlit lamps keep their words.
  assert.deepEqual(
    lampViews(([['misl', 'minor', false], ['misl', 'minor', true], ['misl', 'major', false], ['misl', 'major', true], ['misl', 'nominal', false], ['hit', 'major', false]] as const).map(([key, level, flashing]) => ({ key, level, flashing }))).map((l) => l.word),
    ['LOCK', 'LOCK', 'LOCKED', 'INBOUND', 'OK', 'WARNING'],
  );
  assert.deepEqual(lampViews(null), []);
});

test('altitude, heading, G peak and quantum rules match the Rust vectors', () => {
  const ins = (i: Raw) => ship({ flight: { instruments: i } });
  let s = ins({ altitude: 3.4028235e38, radar_altitude: 3.4028235e38, heading: 0 });
  assert.deepEqual([s.altitude, s.heading], [null, null]);
  assert.equal(ins({ heading: 359.6 }).heading, 0);
  assert.equal(ins({ heading: 271.4 }).heading, 271);
  s = ins({ altitude: 1234.4, radar_altitude: 99, heading: 0 });
  assert.deepEqual([s.altitude, s.heading], [1234, 0]);
  assert.equal(ins({ radar_altitude: 99.6 }).altitude, 100);
  assert.equal(ins({ g_meter: { max: 6.26 } }).g_peak, 6.3);
  const q = ship({ quantum_travel: { state: 'QUANTUM_TRAVEL_STATE_ALIGNING' } }).quantum!;
  assert.deepEqual([q.state, q.spool, q.calibration], ['aligning', 0, 0]);
  assert.equal(ship({ quantum_travel: { state: 'QUANTUM_TRAVEL_STATE_UNSPECIFIED', spool_ratio: 0.5 } }).quantum, null);
  const t = ship({ quantum_travel: { state: 'QUANTUM_TRAVEL_STATE_TRAVELING', spool_ratio: 1.7, eta_seconds: -1, remaining_distance_m: -5, destination: { display_name: `  Mock   ${'x'.repeat(60)}` } } }).quantum!;
  assert.deepEqual([t.spool, t.eta_s, t.distance_m], [1, null, null]);
  assert.ok(t.destination!.startsWith('Mock x') && [...t.destination!].length === 48);
});

test('power off order, countermeasures and absent blocks', () => {
  const f = snapshotFromRaw({
    vehicle: { state: { power: { gravity_generators: false, engines: false, powerplants: true, shield_emitters: false, sensors: 'x' } } },
    weapons: {
      countermeasures: [
        { type: 'COUNTERMEASURE_TYPE_NOISE', amount: 3 },
        { type: 'COUNTERMEASURE_TYPE_DECOY', amount: 1.5 },
        { type: 'COUNTERMEASURE_TYPE_OTHER', amount: 9 },
      ],
    },
  });
  assert.deepEqual(f.ship?.power_off, ['engines', 'shield_emitters', 'gravity_generators']);
  assert.equal(f.ship?.power_known, true);
  assert.deepEqual(f.ship?.countermeasures, { decoy: null, noise: 3 });
  assert.equal(powerOffText(f.ship), 'Engines, Shield emitters, Gravity generators');
  const none = ship({ name: 'X' });
  assert.deepEqual([none.lamps, none.power_off, none.power_known, none.countermeasures, none.quantum], [[], [], false, null, null]);
  assert.equal(powerOffText(none), null, 'no power block: nothing is said');
  assert.equal(powerOffText({ power_off: [], power_known: true }), 'None');
  const empty = snapshotFromRaw({ actor: { state: {} } });
  assert.equal(empty.place, null);
  assert.deepEqual(empty.actor, { seat: null, operator_mode: null, locomotion: null, crime_stat: null });
  const g = snapshotFromRaw({ actor: { vitals: { hunger: { current: 5, max: 0 }, thirst: { current: 5 } } } });
  assert.deepEqual([g.vitals.hunger, g.vitals.thirst], [null, null]);
  assert.equal(snapshotFromRaw({ actor: { vitals: { hunger: { current: 120, max: 100 } } } }).vitals.hunger, 1);
});

test('seat labels: ids of 8 and 12 digits, a class prefix in another case, no Seat word', () => {
  const cases: [string, string | null, string | null][] = [
    ['MOCK_Ship_Seat_Pilot_12345678', 'MOCK_Ship', 'Pilot'],
    ['MOCK_Ship_Seat_Pilot_123456789012', 'MOCK_Ship', 'Pilot'],
    ['mock_ship_Turret_Top_123456', 'MOCK_Ship', 'Turret Top'],
    ['Copilot_Chair', 'MOCK_Ship', 'Copilot Chair'],
    ['MOCK_Ship_Seat_12345678', 'MOCK_Ship', null],
    ['Seat_Gunner_12345', null, 'Gunner 12345'],
  ];
  for (const [raw, cls, want] of cases) assert.equal(seatLabel(raw, cls), want, raw);
  assert.equal([...seatLabel('a_'.repeat(40), null)!].length, 40);
  const a = snapshotFromRaw({ actor: { state: { locomotion: 'ACTOR_LOCOMOTION_STATE_UNSPECIFIED', operator_mode: 'ACTOR_OPERATOR_MODE_COMBAT', crime_stat: 3, location: { hierarchy: [{ display_name: 'Mock  System' }, { display_name: '  ' }, { id: 'x' }, { display_name: 'Mock Moon' }], armistice_zone: true } } } });
  assert.deepEqual(a.actor, { seat: null, operator_mode: 'guns', locomotion: null, crime_stat: 3 });
  assert.deepEqual(a.place, { path: ['Mock System', 'Mock Moon'], name: 'Mock Moon', jurisdiction: null, armistice: true });
});

const snap = (patch: Partial<NonNullable<TelemetrySnapshot['ship']>>, vitals: Partial<TelemetrySnapshot['vitals']> = {}): TelemetrySnapshot => ({
  ...frame.snapshot,
  vitals: { ...frame.snapshot.vitals, health: 90, oxygen: 1, ...vitals },
  ship: { ...frame.snapshot.ship!, hull: 1, shield: 1, hydrogen_fuel: 0.5, quantum_fuel: 0.5, g: 1, lamps: [], ...patch },
});
const lamp = (key: string, level: TelemetryLamp['level'], flashing = false): TelemetryLamp => ({ key, level, flashing });

test('warnings: lit lamps first with their tone and "(flashing)", then thresholds; the shields lamp drops the shields threshold', () => {
  const s = snap({ lamps: [lamp('pwr', 'nominal'), lamp('shld', 'minor'), lamp('prox', 'minor', true), lamp('misl', 'major', true), lamp('hit', 'off'), lamp('radr', 'unknown')], shield: 0.05, hydrogen_fuel: 0.05 });
  const w = annunciators(s, frame.raw);
  assert.deepEqual(
    w.map((a) => [a.id, a.label, a.tone]),
    [
      ['lamp-shld', 'Shields', 'warning'],
      ['lamp-prox', 'Proximity (flashing)', 'warning'],
      ['lamp-misl', 'Missile inbound', 'destructive'],
      ['fuel', 'Hydrogen low', 'warning'],
    ],
  );
  // A lamp in an unknown state (enum 0, or a name this build does not know) is not lit.
  assert.equal(lampLevel('ANNUNCIATOR_STATE_UNKNOWN').level, 'unknown');
  assert.deepEqual(annunciators(snap({ lamps: [lamp('pwr', 'unknown'), lamp('wpn', 'unknown', true)] }), frame.raw), []);
  // Without the lamp lit the threshold speaks again.
  const noLamp = annunciators(snap({ shield: 0.05 }), frame.raw).map((a) => a.id);
  assert.deepEqual(noLamp, ['shields-down']);
  const raw = structuredClone(frame.raw) as { vehicle: { state: { power: { shield_generators: boolean } } } };
  raw.vehicle.state.power.shield_generators = false;
  assert.deepEqual(annunciators(snap({}), raw as never).map((a) => a.id), ['shields-off']);
  assert.deepEqual(annunciators(snap({ lamps: [lamp('shld', 'major')] }), raw as never).map((a) => a.id), ['lamp-shld']);
});

test('G-safe off is a warning in the pilot seat only', () => {
  const s = snap({ g_safe: false });
  assert.deepEqual(annunciators(s, frame.raw, 'pilot').map((a) => a.id), ['gsafe-off']);
  assert.deepEqual(annunciators(s, frame.raw, 'gunner'), []);
  assert.deepEqual(annunciators(s, frame.raw), []);
  assert.deepEqual(annunciators(snap({ g_safe: true }), frame.raw, 'pilot'), []);
  assert.deepEqual(annunciators(snap({ g_safe: null }), frame.raw, 'pilot'), []);
});

test('blind seat: no fuel warnings while the fuels read 0 in another seat', () => {
  const zero = snap({ hydrogen_fuel: 0, quantum_fuel: 0 });
  assert.deepEqual(annunciators(zero, frame.raw, 'gunner'), []);
  assert.deepEqual(annunciators(zero, frame.raw, 'pilot').map((a) => a.id), ['fuel', 'qfuel']);
  assert.deepEqual(annunciators(snap({ hydrogen_fuel: 0.1, quantum_fuel: 0 }), frame.raw, 'gunner').map((a) => a.id), ['fuel', 'qfuel'], 'not blind with a real fuel value');
});

test('blind seat: another seat reading 0 fuel shows the pilot instruments as unknown', () => {
  const zero = snap({ hydrogen_fuel: 0, quantum_fuel: null, speed: 0, heading: 0, vsi: 0, g: 0 });
  assert.deepEqual(seatView(zero, 'gunner'), { blind: true, hydrogen_fuel: null, quantum_fuel: null, speed: null, heading: null, vsi: null, g: null });
  assert.deepEqual(seatView(zero, 'crew').blind, true);
  // The pilot reads what the frame says, even 0.
  assert.deepEqual(seatView(zero, 'pilot'), { blind: false, hydrogen_fuel: 0, quantum_fuel: null, speed: 0, heading: 0, vsi: 0, g: 0 });
  // A real speed (or heading) in another seat stays, as the reference does; so do vertical and G.
  const moving = seatView(snap({ hydrogen_fuel: 0, quantum_fuel: 0, speed: 120, heading: 0, vsi: 0, g: 1.2 }), 'gunner');
  assert.deepEqual([moving.blind, moving.speed, moving.heading, moving.hydrogen_fuel, moving.vsi, moving.g], [true, 120, 0, null, 0, 1.2]);
  // Another seat with real fuel values is not blind.
  assert.equal(seatView(snap({ hydrogen_fuel: 0.4, quantum_fuel: 0 }), 'gunner').blind, false);
  // No context (a replay) and no ship: taken as they are.
  assert.equal(seatView(zero, null).blind, false);
  assert.equal(seatView({ ship: null }, 'gunner').blind, false);
});

test('shields: emitters off read Off with dashed faces; a face at full tuning is never low', () => {
  const off = shieldView({ shield: 0.8, shield_faces: [0.5, 0.5], power_off: ['shield_emitters'] });
  assert.deepEqual(off, { off: true, level: null, faces: [null, null], faceLow: [false, false] });
  const full = shieldView({ shield: 0.95, shield_faces: [0.05, 1], power_off: [] });
  assert.deepEqual(full.faceLow, [false, false]);
  const low = shieldView({ shield: 0.5, shield_faces: [0.05, 1], power_off: [] });
  assert.deepEqual(low.faceLow, [true, false]);
});

test('altitude, heading and distance texts', () => {
  assert.equal(altitudeText({ altitude: 1234, vehicle_type: 'ship' }), '1,234 m');
  assert.equal(altitudeText({ altitude: null, vehicle_type: 'ship' }), 'No ground below');
  assert.equal(altitudeText({ altitude: null, vehicle_type: 'ground' }), null);
  assert.equal(altitudeText({ altitude: null, vehicle_type: null }), null);
  assert.equal(headingText(271), '271°');
  assert.equal(headingText(null), '—');
  assert.equal(distanceText(240_000_000), '240,000 km');
  assert.equal(distanceText(999_999_000), '999,999 km');
  assert.equal(distanceText(1_000_000_000), '1.0 Gm');
  assert.equal(distanceText(12_345_000_000), '12.3 Gm');
  assert.equal(distanceText(null), null);
});

const qt = (q: Partial<TelemetryQuantum>): TelemetryQuantum => ({ state: 'idle', spool: 0, calibration: 0, destination: null, eta_s: null, distance_m: null, ...q });

test('quantum strip: shown while aligning, traveling, cooling down or spooling', () => {
  assert.equal(quantumStrip(null), null);
  assert.equal(quantumStrip(qt({ state: 'idle' })), null);
  assert.equal(quantumStrip(qt({ state: 'off' })), null);
  assert.equal(quantumStrip(qt({ state: 'idle', spool: 0.3 }))?.state, 'Spooling');
  for (const state of ['aligning', 'traveling', 'cooldown'] as const) assert.ok(quantumStrip(qt({ state })), state);
  const t = quantumStrip(qt({ state: 'traveling', spool: 1, calibration: 1, destination: 'Mock Station', eta_s: 42, distance_m: 120_000_000 }))!;
  assert.deepEqual(t, { state: 'Traveling', spool: 1, calibration: 1, destination: 'Mock Station', eta: '0:42', distance: '120,000 km' });
  const bare = quantumStrip(qt({ state: 'traveling' }))!;
  assert.deepEqual([bare.eta, bare.distance, bare.destination], [null, null, null], 'left out when the frame has none');
});

test('where line: the path, the inner two when short, then the jurisdiction; null without a place', () => {
  const p = { path: ['Mock System', 'Mock Star', 'Mock Planet', 'Mock Station'], name: 'Mock Station', jurisdiction: 'Mock Authority', armistice: true };
  assert.deepEqual(placeText(p), { full: 'Mock System · Mock Star · Mock Planet · Mock Station · Mock Authority', short: 'Mock Planet · Mock Station · Mock Authority' });
  assert.deepEqual(placeText({ ...p, jurisdiction: null })?.short, 'Mock Planet · Mock Station');
  assert.equal(placeText(null), null);
  assert.equal(placeText({ path: [], name: null, jurisdiction: null, armistice: null }), null);
});

test('seat line: the seat and the operator mode, the vehicle type and since when', () => {
  const c: TelemetryContext = { mode: 'pilot', vehicle_type: 'ship', ship: 'MOCK_Ship', master: 'scm', since: 1_795_123_456 };
  const l = seatLine(c, { seat: 'Pilot', operator_mode: 'guns', locomotion: 'seated', crime_stat: 0 }, 'UTC');
  assert.deepEqual(l, { seat: 'Pilot · Guns', vehicle: 'Spaceship', since: 'since 21:24' });
  // Without a seat name the role is used; without anything, nothing.
  assert.equal(seatLine({ ...c, mode: 'gunner' }, { seat: null, operator_mode: null, locomotion: null, crime_stat: null }).seat, 'Gunner');
  assert.deepEqual(seatLine(null, null), { seat: null, vehicle: null, since: null });
});

test('history: three groups of four graphs, every series in exactly one, default by context', () => {
  const keys = HISTORY_GROUPS.flatMap((g) => g.keys);
  assert.equal(keys.length, 12);
  assert.deepEqual([...keys].sort(), SERIES.map((s) => s.key).sort());
  assert.ok(HISTORY_GROUPS.every((g) => g.keys.length === 4));
  assert.equal(historyGroup(null, 'pilot'), 'flight');
  assert.equal(historyGroup(null, 'gunner'), 'ship');
  assert.equal(historyGroup(null, 'crew'), 'ship');
  assert.equal(historyGroup(null, 'onfoot'), 'pilot');
  assert.equal(historyGroup(undefined, null), 'pilot');
  assert.equal(historyGroup('ship', 'pilot'), 'ship', 'a stored choice wins');
  assert.equal(historyGroup('__proto__', 'pilot'), 'flight');
});

test('the TS mock runs the same 90 s quantum cycle and lamps as the Rust mock', () => {
  assert.deepEqual(quantumPhase(10), ['IDLE', 10]);
  assert.deepEqual(quantumPhase(55), ['ALIGNING', 5]);
  assert.deepEqual(quantumPhase(70), ['TRAVELING', 10]);
  assert.deepEqual(quantumPhase(85), ['COOLDOWN', 5]);
  const st = { lights: true, gear: false, shields: true };
  const traveling = mockFrame(frame.raw, 1, 70, st, 1).snapshot;
  assert.deepEqual(traveling.ship?.quantum, { state: 'traveling', spool: 1, calibration: 1, destination: 'Mock Station', eta_s: 10, distance_m: 120_000_000 });
  const idle = mockFrame(frame.raw, 2, 10, st, 2).snapshot;
  assert.deepEqual([idle.ship?.quantum?.destination, idle.ship?.quantum?.eta_s, idle.ship?.quantum?.distance_m], [null, null, null]);
  const lit = (s: TelemetrySnapshot) => (s.ship?.lamps ?? []).filter((l) => l.level !== 'nominal').map((l) => l.key);
  assert.deepEqual(lit(mockFrame(frame.raw, 3, 55, st, 3).snapshot), ['qdrv']);
  assert.deepEqual(lit(mockFrame(frame.raw, 4, 61, { ...st, shields: false }, 4).snapshot), ['shld', 'prox']);
  assert.deepEqual(lit(idle), []);
  assert.equal(mockFrame(frame.raw, 5, 10, { ...st, gear: true }, 5).snapshot.place?.armistice, true);
});
