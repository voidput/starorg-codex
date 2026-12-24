/**
 * `telemetry_signals` in the in-browser mock: what the Rust bus holds while its synthetic stream
 * runs, made up here on slow sine waves (the Rust mock reads its real bus, filled by its own
 * synthetic stream). Synthetic only: no game data, no player data; identity-class signals are
 * never in it, as in Rust. Pure, so node tests run it (tests/designerstore.test.ts).
 *
 * - No stream: every signal NO DATA (`null`), `game.link` off, `game.running` false.
 * - A stream: values that move with `t` (seconds since it began). The context demo's step picks
 *   what the player does: on foot every ship signal reads NO SHIP.
 * - A replay: as a stream, alert levels N/A (a replay has no alert engine).
 */
import type * as L from './telemetry';
import { SIGNALS, type SignalDef } from '../designer/signals.ts';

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
  /** Unix ms now. */
  now: number;
  /** A counter that goes up with each answer that changed something. */
  seq: number;
}

const NA = { special: 'na' } as const;
const NO_SHIP = { special: 'no_ship' } as const;
const r0 = (x: number) => Math.round(x);
const r1 = (x: number) => Math.round(x * 10) / 10;
const r2 = (x: number) => Math.round(Math.min(1, Math.max(0, x)) * 100) / 100;
const state = (key: string, o: { on?: boolean | null; pending?: boolean; caution?: boolean } = {}): L.SignalWire => ({ key, on: o.on ?? null, pending: o.pending ?? false, caution: o.caution ?? false });
const onOff = (on: boolean, caution = false): L.SignalWire => state(on ? 'ON' : 'OFF', { on, caution });

/** Every plain signal of the catalogue, NO DATA. */
function empty(): Record<string, L.SignalWire> {
  const out: Record<string, L.SignalWire> = {};
  for (const d of SIGNALS) if (!d.identity) out[d.id] = null;
  return out;
}

export function mockSignals(i: MockSignalsInput): L.TelemetrySignals {
  const v = empty();
  if (!i.streaming) {
    v['game.link'] = state('off');
    v['game.running'] = false;
    return { version: 1, seq: i.seq, at_ms: i.now, values: v };
  }
  const t = i.t;
  const foot = i.step === 'foot';
  const sin = (p: number, ph = 0) => Math.sin(t / p + ph);
  v['game.link'] = state('streaming');
  v['game.running'] = true;
  v['game.channel'] = 'PTU';
  v['game.mode'] = state(foot ? 'onfoot' : 'pilot');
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
    'ship.quantum.eta': quantum ? r0(40 - (t % 40)) : NA,
    'control.lights': onOff(i.lights),
    'control.gear': state(i.gear ? 'DOWN' : 'UP', { on: i.gear, caution: i.gear }),
    'control.vtol': NA,
    'control.transform': NA,
    'control.ifcs.g_safe': state('ON'),
    'control.ifcs.esp': state('ON'),
    'control.ifcs.decoupled': state('COUPLED', { on: false }),
    'control.master_mode': state('SCM'),
    'control.power.main': onOff(true),
    'control.power.shields': onOff(i.shields, !i.shields),
    'control.power.thrusters': onOff(true),
    'control.power.weapons': onOff(true),
    'control.light_amp': onOff(false),
    'control.g_meter': r1(1 + 2.5 * Math.abs(sin(4))),
    'control.quantum_drive': state('NOM'),
    'control.radar': state('NOM'),
    'control.weapons.gimbals': state('FREE'),
    'control.weapons.pip_lag': state('LEAD'),
  };
  for (const [id, x] of Object.entries(ship)) v[id] = foot ? NO_SHIP : x;
  const mode = foot ? 'NONE' : i.step === 'mining' ? 'MINING' : i.step === 'salvage' ? 'SALVAGE' : quantum ? 'QUANTUM' : 'FLIGHT';
  v['control.operator_mode'] = state(mode);
  v['control.operator_guns'] = state('NOT GUNS');

  // Alerts: every level read, a low shield holds while it is low; pulses count up slowly.
  const shieldsLow = !foot && i.shields && shield < 0.3;
  let active = 0;
  for (const d of SIGNALS as readonly SignalDef[]) {
    if (d.kind.t === 'alert_level') {
      if (i.replay) v[d.id] = NA;
      else {
        const on = d.id === 'alert.shields_low' && shieldsLow;
        if (on) active++;
        v[d.id] = { active: on, value: on ? shield : null };
      }
    } else if (d.kind.t === 'alert_pulse' || d.kind.t === 'pulse') {
      v[d.id] = { count: d.id === 'alert.qt_arrived' || d.id === 'alert.fired' ? Math.floor(t / 30) : 0 };
    }
  }
  v['alert.active.count'] = i.replay ? NA : active;
  v['alert.active.severity'] = i.replay ? NA : state(active ? 'warn' : 'none');

  v['mission.active.count'] = 2;
  v['mission.tracked.objectives_done'] = 1;
  v['mission.tracked.objectives_total'] = 3;
  v['mission.tracked.ends_at'] = i.now + 20 * 60_000 - Math.round(t * 1000);
  v['mission.cooldown.running.count'] = 1;
  v['mission.cooldown.next_ready_at'] = i.now + 5 * 60_000 - Math.round(t * 1000);
  v['mission.server.health'] = state('ok');
  v['mission.server.score'] = 87;
  return { version: 1, seq: i.seq, at_ms: i.now, values: v };
}
