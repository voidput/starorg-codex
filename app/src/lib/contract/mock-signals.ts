/**
 * `telemetry_signals` in the in-browser mock: what the Rust bus holds while its synthetic stream
 * runs, made up here on slow sine waves (the Rust mock reads its real bus, filled by its own
 * synthetic stream). Synthetic only: no game data, no player data; identity-class signals are
 * never in it, as in Rust. Pure, so node tests run it (tests/designerstore.test.ts).
 *
 * - No stream: every signal NO DATA (`null`), `game.link` off, `game.running` false.
 * - A stream: values that move with `t` (seconds since it began). The context demo's step picks
 *   what the player does: on foot every ship signal reads NO SHIP.
 * - A replay: as a stream, alerts NO DATA (a replay has no alert engine).
 */
import type * as L from './telemetry';
import { CATALOGUE_VERSION, SIGNALS, type SignalDef } from '../designer/signals.ts';

export type MockSignalStep = 'foot' | 'ship' | 'ground' | 'quantum' | 'mining' | 'salvage';

export interface MockSignalsInput {
  /** The mock streams (live or a replay). */
  streaming: boolean;
  replay: boolean;
  /** Seconds since the stream began. */
  t: number;
  step: MockSignalStep;
  /** The mock's own switches (presses flip them). */
  lights: boolean;
  gear: boolean;
  shields: boolean;
  /** What was last sent for the switches the game does not report (`control.sent.*`); left out: nothing. */
  sent?: Readonly<Record<string, string>>;
  /** Unix ms now. */
  now: number;
  /** A counter that goes up with each answer that changed something. */
  seq: number;
  /** Slots of the Game.log watches that are set up; left out (a designer's sample): all of them. */
  watches?: readonly number[];
  /** `&guns=12`: that many guns with long names, instead of the usual ones. */
  guns?: number;
  /** The player's position is shown here (`nav.*`), as the real answer has it only then. */
  position?: boolean;
  /** `&seat=`: the seat in a vehicle (`game.mode`); left out: the pilot's. */
  seat?: 'pilot' | 'gunner' | 'crew';
}

/** The sample moment the made-up light counts from (the designer's samples draw at a fixed `now`). */
const SUN_T0 = 1_767_000_000_000;

/**
 * The timers as the app publishes them (src-tauri/src/timers/signals.rs), with no stream too: the
 * hangars open, a printer and an own countdown running, a mine hole fallen in. Built-in names only.
 */
export function mockTimers(now: number): Record<string, L.SignalWire> {
  const rows: [string, string, number][] = [
    ['Carinite Mine Hole', 'imploded', now - 4 * 60_000],
    ['Ruin Green Keycard Printer (Crypt)', 'running', now + 12 * 60_000 + 5_000],
    ['Own countdown, 45 min', 'running', now + 38 * 60_000],
  ];
  const out: Record<string, L.SignalWire> = { 'timers.hangar': state('open'), 'timers.hangar.at': now + 41 * 60_000 + 7_000, 'timers.vault': NA, 'timers.vault.at': NA, 'timers.count': rows.length };
  for (let i = 0; i < 6; i++) {
    const r = rows[i];
    out[`timers.next${i + 1}.name`] = r ? r[0] : NA;
    out[`timers.next${i + 1}.state`] = r ? state(r[1]) : NA;
    out[`timers.next${i + 1}.at`] = r ? r[2] : NA;
  }
  return out;
}

/** Flying to a made-up place, the position worked out since the last reading. */
function mockWay(t: number, heading: number, step: MockSignalStep): Record<string, L.SignalWire> {
  const left = 9400 - ((t * 45) % 8000);
  const turn = Math.round(18 * Math.sin(t / 9));
  const spots: readonly (readonly [string, number, number])[] = [['Mock Mining Outpost', 1400, 40], ['Mock Cave', 2600, 155], ['Mock Guild Hall', 3100, 250], ['Mock Wreck', 5200, 310]];
  const out: Record<string, L.SignalWire> = {
    'nav.quality': state(step === 'foot' ? 'fix' : 'estimate'),
    'nav.step': state('fly'),
    'nav.dest': 'Mock Farmstead',
    'nav.dest.body': 'Mock Moon',
    'nav.distance': Math.round(left),
    'nav.bearing': (((heading + turn) % 360) + 360) % 360,
    'nav.turn': step === 'foot' ? NA : turn,
    'nav.eta': step === 'foot' ? NA : Math.round(left / 180),
    'nav.altitude_diff': -Math.round(1500 + 800 * Math.sin(t / 11)),
    'nav.fix_age': Math.round(t % 180),
    'nav.heading': step === 'foot' ? NA : heading,
    'nav.speed': step === 'foot' ? NA : r0(180 + 120 * Math.sin(t / 7)),
    // Light at the made-up place: 36 minutes of it left, a day of 2.48 h.
    'nav.sun': state('light'),
    'nav.sun.set': SUN_T0 + 36 * 60_000 - Math.round(t * 1000),
    'nav.sun.rise': SUN_T0 + 36 * 60_000 + 64 * 60_000 - Math.round(t * 1000),
    'nav.sun.day': Math.round(2.48 * 3600),
  };
  for (let i = 0; i < 6; i++) {
    const s = spots[i];
    out[`nav.near${i + 1}.name`] = s?.[0] ?? NA;
    out[`nav.near${i + 1}.distance`] = s?.[1] ?? NA;
    out[`nav.near${i + 1}.bearing`] = s?.[2] ?? NA;
  }
  return out;
}

const NA = { special: 'na' } as const;
const NO_SHIP = { special: 'no_ship' } as const;
const r0 = (x: number) => Math.round(x);
const r1 = (x: number) => Math.round(x * 10) / 10;
const r2 = (x: number) => Math.round(Math.min(1, Math.max(0, x)) * 100) / 100;
const state = (key: string, o: { on?: boolean | null; pending?: boolean; caution?: boolean } = {}): L.SignalWire => ({ key, on: o.on ?? null, pending: o.pending ?? false, caution: o.caution ?? false });
const onOff = (on: boolean, caution = false): L.SignalWire => state(on ? 'ON' : 'OFF', { on, caution });

/** The mock ship's guns: made-up names, one without power. */
const MOCK_GUNS: readonly (readonly [string, string])[] = [
  ['Mock Badger Repeater', 'ready'],
  ['Mock Badger Repeater', 'ready'],
  ['Mock Mantis Gatling', 'ready'],
  ['Mock Panther Laser Cannon', 'off'],
];

/** `n` made-up guns, names as long as the longest models', some off and some not ready. */
export function longGuns(n: number): { name: string; state: 'ready' | 'not_ready' | 'off' }[] {
  const names = ['Mock Badger Laser Repeater', 'Mock Longhorn CF-447 Heavy Laser Repeater', 'Mock Mantis GT-220 Ballistic Gatling Gun S3', 'Mock Attrition-6 Laser Repeater', 'Mock Tarantula GT-870 Mark 3 Ballistic Cannon', 'Mock Omnisky XVIII Laser Cannon'];
  return Array.from({ length: n }, (_, i) => ({ name: names[i % names.length]!, state: i % 6 === 4 ? 'off' : i % 3 === 1 ? 'not_ready' : 'ready' }));
}

/** Every plain signal of the catalogue, NO DATA. */
function empty(): Record<string, L.SignalWire> {
  const out: Record<string, L.SignalWire> = {};
  for (const d of SIGNALS) if (!d.identity) out[d.id] = null;
  return out;
}

export function mockSignals(i: MockSignalsInput): L.TelemetrySignals {
  const v = empty();
  // The timers need no stream.
  Object.assign(v, mockTimers(i.now));
  if (!i.streaming) {
    v['game.link'] = state('off');
    v['game.running'] = false;
    return { version: CATALOGUE_VERSION, seq: i.seq, at_ms: i.now, values: v };
  }
  const t = i.t;
  const foot = i.step === 'foot';
  const sin = (p: number, ph = 0) => Math.sin(t / p + ph);
  v['game.link'] = state('streaming');
  v['game.running'] = true;
  v['game.channel'] = 'PTU';
  v['game.mode'] = state(foot ? 'onfoot' : (i.seat ?? 'pilot'));
  v['game.in_ship'] = !foot;
  v['game.on_foot'] = foot;
  v['game.locomotion'] = foot ? 'walking' : 'seated';
  v['game.armistice'] = false;
  v['game.crime_stat'] = 0;
  v['game.perf.fps'] = r0(58 + 6 * sin(5));
  v['game.perf.frame_time'] = r1(1000 / (58 + 6 * sin(5)));
  v['game.perf.gpu_time'] = r1(11 + 2 * sin(7));
  v['game.net.ping'] = r0(42 + 10 * sin(9));
  v['game.net.packet_loss'] = 0;
  v['game.net.server_fps'] = r0(28 + 4 * sin(13));

  const hull = r2(0.82 + 0.1 * sin(13));
  const shield = i.shields ? r2(0.6 + 0.35 * sin(9)) : 0;
  const quantum = i.step === 'quantum';
  const ground = i.step === 'ground';
  const guns: readonly (readonly [string, string])[] = i.guns ? longGuns(i.guns).map((g) => [g.name, g.state] as const) : MOCK_GUNS.slice(0, ground ? 1 : 4);
  // A jump of 64 s over 24 million km: its share, the distance and the time left agree.
  const jump = ((t + 4) % 64) / 64;
  const ship: Record<string, L.SignalWire> = {
    'ship.speed': quantum ? 0 : r0(ground ? 18 + 12 * sin(4) : 180 + 120 * sin(7)),
    'ship.vertical_speed': r0(ground ? 0 : 10 * sin(5)),
    'ship.heading': r0(((t * 6) % 360 + 360) % 360),
    'ship.altitude': ground ? 0 : Math.round((1500 + 800 * sin(11)) / 10) * 10,
    'ship.g': r1(1 + 2.5 * Math.abs(sin(4))),
    'ship.g_peak': 4.2,
    'ship.hull': hull,
    'ship.shield': shield,
    'ship.shield.faces': i.shields ? [r2(shield + 0.1 * sin(3)), r2(shield - 0.1 * sin(3)), r2(shield + 0.05), r2(shield - 0.05)] : [0, 0, 0, 0],
    // Two faces count down after a hit, and the last one's time is up.
    ...Object.fromEntries(
      Array.from({ length: 6 }, (_, k): [string, L.SignalWire][] => {
        const left = !i.shields ? 0 : k === 0 ? 8 - (Math.floor(t) % 9) : k === 2 ? 14 - (Math.floor(t) % 15) : 0;
        const key = left > 0 ? 'counting' : i.shields && (k === 0 || k === 2 || k === 3) ? 'waiting' : 'none';
        return [
          [`ship.face${k + 1}.recharge`, k < 4 ? state(key) : NA],
          [`ship.face${k + 1}.recharge_in`, left > 0 ? left : NA],
        ];
      }).flat(),
    ),
    'ship.fuel.hydrogen': r2(0.7 - ((t / 600) % 0.6)),
    'ship.fuel.quantum': 0.55,
    'ship.boost': r2(0.5 + 0.5 * sin(3)),
    'ship.vehicle_type': state(ground ? 'ground' : 'ship'),
    'ship.class': 'SYN_Ship_001',
    'ship.lamp.pwr': state('nominal'),
    'ship.lamp.wpn': state('nominal'),
    'ship.lamp.thr': state('nominal'),
    'ship.lamp.shld': state(i.shields ? 'nominal' : 'off'),
    'ship.lamp.cool': state('nominal'),
    'ship.lamp.qdrv': state('nominal'),
    'ship.lamp.radr': state('nominal'),
    'ship.lamp.prox': state('off'),
    'ship.lamp.hit': state(sin(6) > 0.9 ? 'minor' : 'off', { pending: sin(6) > 0.9 }),
    'ship.lamp.misl': state('off'),
    'ship.countermeasures.decoy': 12,
    'ship.countermeasures.noise': 8,
    'ship.quantum.state': state(quantum ? 'traveling' : 'idle'),
    'ship.quantum.spool': quantum ? 1 : 0,
    'ship.quantum.calibration': quantum ? 1 : r2(0.5 + 0.5 * sin(8)),
    'ship.altitude_radar': r0(ground ? 1 : 380 + 200 * sin(11)),
    'ship.atmosphere': quantum ? 0 : 0.84,
    'ship.landed': false,
    'ship.boost.engaged': sin(3) > 0.6,
    'ship.boost.critical': 0.5 + 0.5 * sin(3) < 0.1,
    'ship.cruise': false,
    'ship.guns.total': guns.length,
    'ship.guns.ready': guns.filter(([, k]) => k === 'ready').length,
    ...Object.fromEntries(
      guns.slice(0, 8).flatMap(([name, key], k) => [
        [`ship.gun${k + 1}.name`, name],
        [`ship.gun${k + 1}.state`, state(key, { caution: key === 'off' })],
      ]),
    ),
    'ship.power.coolers': onOff(true),
    'ship.power.life_support': onOff(true),
    'ship.power.sensors': onOff(true),
    'ship.power.shield_emitters': onOff(true),
    'ship.power.gravity_generators': onOff(false),
    'ship.quantum.distance': quantum ? Math.round(2.4e7 * (1 - jump)) * 1000 : NA,
    'ship.quantum.progress': quantum ? r2(jump) : NA,
    'ship.quantum.destination_kind': quantum ? state('station') : NA,
    'ship.quantum.floor': quantum || ground ? NA : state(sin(11) > 0 ? 'clear' : 'low', { caution: sin(11) <= 0 }),
    'ship.quantum.eta': quantum ? r0(64 * (1 - jump)) : NA,
    'control.lights': onOff(i.lights),
    'control.gear': state(i.gear ? 'DOWN' : 'UP', { on: i.gear, caution: i.gear }),
    'control.vtol': NA,
    'control.transform': NA,
    'control.ifcs.g_safe': state('ON'),
    'control.ifcs.esp': state('ON'),
    'control.ifcs.decoupled': state('COUPLED', { on: false }),
    'control.master_mode': state(quantum ? 'NAV' : 'SCM'),
    'control.power.main': onOff(true),
    'control.power.shields': onOff(i.shields, !i.shields),
    'control.power.thrusters': onOff(true),
    'control.power.weapons': onOff(true),
    'control.light_amp': onOff(false),
    ...Object.fromEntries(['doors', 'door_locks', 'vtol'].map((k) => [`control.sent.${k}`, state(i.sent?.[k] ?? 'NONE')])),
    'control.g_meter': r1(1 + 2.5 * Math.abs(sin(4))),
    'control.quantum_drive': state('NOM'),
    'control.radar': state('NOM'),
    'control.weapons.gimbals': state('FREE'),
    'control.weapons.pip_lag': state('LEAD'),
  };
  for (const [id, x] of Object.entries(ship)) v[id] = foot ? NO_SHIP : x;
  v['actor.health'] = r2(0.86 + 0.08 * sin(17));
  v['actor.oxygen'] = r2(0.72 + 0.2 * sin(21));
  v['actor.heart_rate'] = r0(foot ? 96 + 18 * sin(6) : 68 + 6 * sin(6));
  v['actor.body_temperature'] = r1(37 + 0.4 * sin(19));
  v['actor.gravity'] = foot ? 0.9 : r1(1 + 2.5 * Math.abs(sin(4)));
  v['actor.food'] = r2(0.64 - ((t / 3000) % 0.4));
  v['actor.drink'] = r2(0.48 - ((t / 2400) % 0.3));
  v['actor.intoxication'] = 0;
  v['actor.environment.temperature'] = foot ? 14 : 21;
  v['actor.environment.radiation'] = 0;
  v['actor.environment.breathable'] = true;
  const mode = foot ? 'NONE' : i.step === 'mining' ? 'MINING' : i.step === 'salvage' ? 'SALVAGE' : quantum ? 'QUANTUM' : 'FLIGHT';
  v['control.operator_mode'] = state(mode);
  v['control.operator_guns'] = state('NOT GUNS');

  // Alerts: every level read, a low shield holds while it is low; pulses count up slowly.
  const shieldsLow = !foot && i.shields && shield < 0.3;
  let active = 0;
  for (const d of SIGNALS as readonly SignalDef[]) {
    if (d.kind.t === 'alert_level') {
      if (i.replay) v[d.id] = null;
      else {
        const on = d.id === 'alert.shields_low' && shieldsLow;
        if (on) active++;
        v[d.id] = { active: on, value: on ? shield : null };
      }
    } else if (d.kind.t === 'alert_pulse' || d.kind.t === 'pulse') {
      v[d.id] = { count: d.id === 'alert.qt_arrived' || d.id === 'alert.fired' ? Math.floor(t / 30) : 0 };
    }
  }
  v['alert.active.count'] = i.replay ? null : active;
  v['alert.active.severity'] = i.replay ? null : state(active ? 'warn' : 'none');

  // Game.log: each event some time ago (never the same for two), one that comes every 20 seconds.
  const LOG_EVERY = 20;
  let ago = 45;
  for (const d of SIGNALS) {
    if (d.id.startsWith('game.log.watch') || !d.id.startsWith('game.log.')) continue;
    if (d.id.endsWith('.since')) v[d.id] = d.id === 'game.log.quantum_routed.since' ? r0(t) % LOG_EVERY : r0(t) + (ago += 37);
  }
  v['game.log.quantum_routed'] = { count: Math.floor(t / LOG_EVERY) };
  v['game.log.last_event'] = `Quantum route set (${1 + Math.floor(t / LOG_EVERY)})`;
  v['game.log.in_session'] = true;
  v['game.log.place'] = state('game');
  v['game.log.session_time'] = 47 * 60 + r0(t);
  v['game.log.queue_position'] = NA;
  v['game.log.ships_nearby'] = 6;
  v['game.log.disconnects'] = 1;
  // The two injuries of the Rust mock's Game.log (gamelog/mock.rs).
  v['game.log.injuries'] = 'TORSO T1 · L ARM T3';
  v['game.log.injuries.count'] = 2;
  v['game.log.injuries.worst'] = state('severe');
  for (let n = 1; n <= 8; n++) {
    const set = i.watches?.includes(n) ?? true;
    // A watch that is not set up reads N/A, as in Rust.
    const since = (r0(t) + n * 7) % 60;
    v[`game.log.watch${n}`] = { count: set ? Math.floor((t + n * 7) / 60) : 0 };
    v[`game.log.watch${n}.count`] = set ? Math.floor((t + n * 7) / 60) : NA;
    v[`game.log.watch${n}.since`] = set ? since : NA;
    v[`game.log.watch${n}.active`] = set ? since < 10 : NA;
  }

  v['mission.active.count'] = 2;
  v['mission.tracked.objectives_done'] = 1;
  v['mission.tracked.objectives_total'] = 3;
  v['mission.tracked.ends_at'] = i.now + 20 * 60_000 - Math.round(t * 1000);
  v['mission.cooldown.running.count'] = 1;
  v['mission.cooldown.next_ready_at'] = i.now + 5 * 60_000 - Math.round(t * 1000);
  v['mission.server.health'] = state('ok');
  v['mission.server.score'] = 87;
  v['mission.tracked.present'] = true;
  v['mission.session.play_time'] = 2 * 3600 + 14 * 60 + r0(t);
  v['mission.session.accepted'] = 9;
  v['mission.session.completed'] = 6;
  v['mission.session.not_completed'] = 1;
  v['mission.session.deaths'] = 1;
  v['mission.session.disconnects'] = 0;
  v['mission.session.blueprints'] = 2;
  v['mission.session.ships_lost'] = 0;
  if (i.position) Object.assign(v, mockWay(t, r0(((t * 6) % 360 + 360) % 360), i.step));
  return { version: CATALOGUE_VERSION, seq: i.seq, at_ms: i.now, values: v };
}
