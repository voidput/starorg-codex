/**
 * Live telemetry in the in-browser mock: the same behaviour as the Rust mock
 * (app/src-tauri/src/contract/mock_telemetry.rs) seeded from its samples. The stream is a
 * synthetic generator in the shape of the Rust one (`starorg_telemetry::mock::frame`): 10
 * frames a second, values on slow sine waves, lights, gear and shields flipped by presses,
 * and threshold alerts (mockAlertEngine) once Notifications is on.
 * No game, no socket, no CIG data. No JSON import here, so node can load it.
 *
 * Around it, as the Rust host: a 10-minute history (one sample a second) for the graphs,
 * "Record sessions" as a list in memory (seeded from the samples), and a replay of a
 * recording that plays the generator over its length, with pause, seek and speed. With "Read
 * Game.log events" on, the stream also sends the Rust mock's synthetic Game.log view (fake
 * handles; People only with its own switch on). With "Missions" on as well,
 * `telemetry_missions` answers the Rust mock's synthetic missions view, and
 * `telemetry_mission_cooldowns` its cooldowns. In the browser the missions' times are moved
 * to now (`missionsNow`), and `missionsDemo` shows one of MISSIONS_DEMO_STATES (an empty
 * fold, a busy history for the stats, a bad server health, a quiet visit). The cooldowns
 * carry the Rust farm of the samples, moved the same way. `telemetry_usage` answers the Rust
 * mock's long-term totals (moved the same way); the shard history's Clear empties them too.
 * `awayDemo` shows one of AWAY_DEMO_STATES on the Now tab (the main menu, a loading screen,
 * the game closed, an Arena Commander match).
 */
import type * as T from './types';
import type * as L from './telemetry';
import { LAMP_KEYS, at, snapshotFromRaw } from '../telemetry.ts';
import { DISPLAY_SLOTS, type DisplaySlot } from '../display.ts';
import { planEvent, planRule } from '../soundPlan.ts';
import { SYSTEM_VOICE, voicePack } from '../voicePacks.ts';
import { validActionName } from '../designer/panel.ts';
import { patternProblem } from '../logWatches.ts';
import { longGuns, mockSignals } from './mock-signals.ts';

export interface TelemetryMockData {
  status: L.TelemetryStatus;
  actions: L.TelemetryActions;
  /** A frame event of the Rust mock (its raw frame is the template). */
  frame: L.TelemetryEvent;
  /** The Rust mock's seeded recordings (and their bounds). */
  recordings: L.TelemetryRecordings;
  /** The Rust mock's alert view with notifications off (the rules and their defaults). */
  alerts: L.TelemetryAlerts;
  /** The Rust mock's synthetic Game.log view (with people). */
  gamelog?: L.GameLogView | null;
  /** The Rust mock's seeded join history. */
  sessions?: L.TelemetrySessions;
  /** The Rust mock's synthetic missions view (fake contracts, no mission id). */
  missions?: L.MissionsView | null;
  /** The Rust mock's cooldowns of those missions (absent from samples written before the cooldowns command). */
  missionCooldowns?: L.MissionCooldowns | null;
  /** The Rust resolver's control states on the mock frame (shown while the mock streams). */
  controlStates?: L.TelemetryControlStates;
  /** Move the missions' times so the sample's latest one is a minute ago (the browser preview). */
  missionsNow?: boolean;
  /** A missions state to show instead of the sample's (MISSIONS_DEMO_STATES). */
  missionsDemo?: MissionsDemo | null;
  /** The Rust mock's long-term totals (absent from samples written before the usage command). */
  usage?: L.TelemetryUsage;
  /** An away state for the Now tab (AWAY_DEMO_STATES). */
  awayDemo?: AwayDemo | null;
  /** A game context to show instead of the sample's pilot seat, or a walk through them (CONTEXT_DEMO_STATES). */
  contextDemo?: ContextDemo | null;
  /** A quantum floor state to show (QT_DEMO_STATES): `&qt=<state>`. */
  qtDemo?: QtDemo | null;
  /** `&hit=1`: the hull and shields take hits (applyHitDemo), for the cockpit's damage flash. */
  hitDemo?: boolean;
  /** `&guns=12`: a ship with that many guns, long names. */
  gunsDemo?: number;
  /** `&seat=gunner` (or `crew`, `pilot`): the seat the player sits in while in a vehicle, instead of the pilot's (lib/designer/seat.ts). */
  seatDemo?: SeatDemo | null;
  /** `&nav=shown`: Navigation shows the player's position on the cockpit. */
  position?: boolean;
  /** `&hold=<link state>`: the stream holds this link and sends no frame (the standby's link diagram). */
  holdLink?: L.LinkStatus | null;
  /** `&maker=<id>`: every event carries this `maker` word, as the PC's LAN projection does (LAN view's paired page reads it). */
  maker?: string;
  /** `&feed=stale`: the live stream stops sending frames after this many seconds, link still up (the frame goes stale). */
  freezeAfterS?: number | null;
}

/**
 * `?context=<state>` in the browser preview, for "Follow what I'm doing" (lib/follow.ts): one
 * context held (`foot`, `ship`, `ground` a ground vehicle, `quantum` traveling, `mining` and
 * `salvage` an operator mode), or `walk` through them all, `CONTEXT_WALK_S` seconds each.
 */
export const CONTEXT_DEMO_STATES = ['foot', 'ship', 'ground', 'quantum', 'mining', 'salvage', 'walk'] as const;
export type ContextDemo = (typeof CONTEXT_DEMO_STATES)[number];
/** `&seat=`: the seats a player in a vehicle can sit in (game.mode). */
export const SEAT_DEMO_STATES = ['pilot', 'gunner', 'crew'] as const;
export type SeatDemo = (typeof SEAT_DEMO_STATES)[number];
/** A made-up seat name of each kind, as the game writes one. */
const SEAT_NAME: Record<SeatDemo, string> = { pilot: 'MOCK_Gladius_Seat_Pilot_100000000001', gunner: 'MOCK_Gladius_Seat_Turret_Top_100000000001', crew: 'MOCK_Gladius_Seat_Passenger_100000000001' };
export type ContextStep = Exclude<ContextDemo, 'walk'>;
/** The walk's order and how long each context holds (longer than following's 10 s wait). */
export const CONTEXT_WALK: readonly ContextStep[] = ['foot', 'ship', 'quantum', 'ground', 'mining', 'salvage'];
export const CONTEXT_WALK_S = 15;

/** The context a demo shows `t` seconds into the stream, and since when (seconds into it). */
export function contextStepAt(demo: ContextDemo, t: number): { step: ContextStep; from: number } {
  if (demo !== 'walk') return { step: demo, from: 0 };
  const i = Math.max(0, Math.floor(t / CONTEXT_WALK_S));
  return { step: CONTEXT_WALK[i % CONTEXT_WALK.length]!, from: i * CONTEXT_WALK_S };
}

/**
 * A synthetic frame turned into one context: on foot it has no vehicle; in a seat the vehicle's
 * type, the quantum drive (traveling for `quantum`, else idle) and the operator mode are set. The
 * snapshot is read again from the raw frame. Returns the context the stream would commit.
 */
export function applyContextDemo(f: L.TelemetryFrame, step: ContextStep, since: number | null): L.TelemetryContext {
  const raw = f.raw as Obj;
  if (step === 'foot') {
    delete raw.vehicle;
    put(raw, 'actor.state.operator_mode', 'ACTOR_OPERATOR_MODE_INACTIVE');
    f.snapshot = snapshotFromRaw(raw);
    return { mode: 'onfoot', vehicle_type: null, ship: null, master: null, since };
  }
  const vs = 'vehicle.state';
  const ground = step === 'ground';
  put(raw, `${vs}.type`, ground ? 'VEHICLE_TYPE_GROUND' : 'VEHICLE_TYPE_SPACESHIP');
  const q = `${vs}.quantum_travel`;
  const qt = at(raw, q);
  if (qt && typeof qt === 'object' && !Array.isArray(qt)) {
    delete qt.destination;
    delete qt.eta_seconds;
    delete qt.remaining_distance_m;
  }
  if (step === 'quantum') {
    put(raw, `${q}.state`, 'QUANTUM_TRAVEL_STATE_TRAVELING');
    put(raw, `${q}.spool_ratio`, 1);
    put(raw, `${q}.calibration_ratio`, 1);
    put(raw, `${q}.destination`, { id: 'MockStation', display_name: 'Mock Station' });
    put(raw, `${q}.eta_seconds`, 12);
    put(raw, `${q}.remaining_distance_m`, 144_000_000);
  } else {
    put(raw, `${q}.state`, 'QUANTUM_TRAVEL_STATE_IDLE');
    put(raw, `${q}.spool_ratio`, 0);
    put(raw, `${q}.calibration_ratio`, 0);
  }
  const op = step === 'mining' ? 'MINING' : step === 'salvage' ? 'SALVAGE' : step === 'quantum' ? 'QUANTUM_NAVIGATION' : 'FLIGHT';
  put(raw, 'actor.state.operator_mode', `ACTOR_OPERATOR_MODE_${op}`);
  f.snapshot = snapshotFromRaw(raw);
  return { mode: 'pilot', vehicle_type: ground ? 'ground' : 'ship', ship: f.snapshot.ship?.class_name ?? null, master: null, since };
}

/**
 * `?qt=<state>` in the browser preview, for the cockpit's quantum floor (lib/cockpit/qtFloor.ts)
 * and a jump's speed (lib/cockpit/qtSpeed.ts), held: `scm` (grey minimum), `low` (NAV below the
 * floor: amber, "Too low"), `clear` (NAV above it: green), `spool` (NAV spooling below it:
 * blocked), `nobody` (no body: nothing), `travel` (a jump at about 212K km/s, its speed derived
 * from the falling remaining distance while the frame's speed keeps the flight speed). The floor
 * is made up (3,200 m on "Mock Planet"), not the game's.
 */
export const QT_DEMO_STATES = ['scm', 'low', 'clear', 'spool', 'nobody', 'travel'] as const;
export type QtDemo = (typeof QT_DEMO_STATES)[number];
export const QT_DEMO_FLOOR: L.TelemetryQtFloor = { body: 'Mock Planet', floor_m: 3200, air_m: 3200, min_m: 2000 };

/** `?hold=<state>` in the browser preview: the link the stream holds, with no frame. */
export function holdDemo(p: string | null): L.LinkStatus | null {
  switch (p) {
    case 'waiting':
      return { state: 'game_not_running' };
    case 'connected':
      return { state: 'connected' };
    case 'refused':
      return { state: 'passphrase_refused', tried: ['USER.cfg'] };
    case 'no_passphrase':
      return { state: 'no_passphrase_yet' };
    case 'unreachable':
      return { state: 'unreachable', reason: 'Mock: the port did not answer' };
    case 'no_schema':
      return { state: 'no_schema', reason: 'Mock: no schema for this build' };
    default:
      return null;
  }
}

/**
 * `?hit=1` in the browser preview, for the cockpit's damage flash (lib/cockpit/damageFlash.ts):
 * every 2 s the hull falls 6 points and the shields 12, from 62 % and full again every 16 s, so
 * the hull goes under 25 % (and blinks) once a round. Made up, not the game's.
 */
export function applyHitDemo(f: L.TelemetryFrame, t: number): void {
  const raw = f.raw as Obj;
  const k = Math.floor(t / 2) % 8;
  put(raw, 'vehicle.state.health', f32(0.62 - 0.06 * k));
  put(raw, 'vehicle.state.shields.level', f32(Math.max(0, 1 - 0.12 * k)));
  f.snapshot = snapshotFromRaw(raw);
}

/** A synthetic frame turned into one quantum floor state, `t` seconds into the stream. */
export function applyQtDemo(f: L.TelemetryFrame, demo: QtDemo, t: number): void {
  const raw = f.raw as Obj;
  const vs = 'vehicle.state';
  const ins = `${vs}.flight.instruments`;
  const q = `${vs}.quantum_travel`;
  put(raw, `${vs}.type`, 'VEHICLE_TYPE_SPACESHIP');
  put(raw, `${vs}.master_mode.mode`, demo === 'scm' ? 'VEHICLE_MASTER_MODE_SCM' : 'VEHICLE_MASTER_MODE_NAVIGATION');
  put(raw, 'actor.state.operator_mode', 'ACTOR_OPERATOR_MODE_FLIGHT');
  const alt = demo === 'clear' ? 4100 : demo === 'spool' ? 2950 : demo === 'travel' ? 40_000 : 1840;
  put(raw, `${ins}.altitude`, f32(alt));
  put(raw, `${ins}.radar_altitude`, f32(alt - 120));
  const qt = at(raw, q);
  if (qt && typeof qt === 'object' && !Array.isArray(qt)) {
    delete qt.destination;
    delete qt.eta_seconds;
    delete qt.remaining_distance_m;
  }
  if (demo === 'travel') {
    // 212,000 km/s: the distance falls by 2.12e8 m a second; the frame's speed stays put.
    const left = Math.max(1e9, 4e10 - t * 2.12e8);
    put(raw, `${q}.state`, 'QUANTUM_TRAVEL_STATE_TRAVELING');
    put(raw, `${q}.spool_ratio`, 1);
    put(raw, `${q}.calibration_ratio`, 1);
    put(raw, `${q}.destination`, { id: 'MockStation', display_name: 'Mock Station' });
    put(raw, `${q}.eta_seconds`, f32(left / 2.12e8));
    put(raw, `${q}.remaining_distance_m`, left);
    put(raw, `${ins}.speed`, f32(212));
    put(raw, 'actor.state.operator_mode', 'ACTOR_OPERATOR_MODE_QUANTUM_NAVIGATION');
  } else {
    put(raw, `${q}.state`, 'QUANTUM_TRAVEL_STATE_IDLE');
    put(raw, `${q}.spool_ratio`, demo === 'spool' ? f32(0.55) : 0);
    put(raw, `${q}.calibration_ratio`, demo === 'spool' ? f32(0.3) : 0);
  }
  f.snapshot = snapshotFromRaw(raw);
  f.qt_floor = demo === 'nobody' || demo === 'travel' ? null : { ...QT_DEMO_FLOOR };
}

/** `?away=<state>` in the browser preview: `menu` and `loading` (frames with that game state and no ship), `closed` (no frames and a Game.log quiet for 20 minutes), `arena` (an Arena Commander match: the `arena` missions state). */
export const AWAY_DEMO_STATES = ['menu', 'loading', 'closed', 'arena'] as const;
export type AwayDemo = (typeof AWAY_DEMO_STATES)[number];

/** Totals with nothing counted, counting from `since` (a fresh file or a Clear). */
export const emptyUsage = (since: number | null): L.TelemetryUsageTotals => ({ since_ms: since, launches: 0, menu_s: 0, arena_s: 0, arena_matches: 0, ships: [] });

/** `?missions=<state>` in the browser preview: `empty` (nothing accepted yet), `busy` (two weeks of runs for the stats), `bad` (a bad server health, with poor debug values), `quiet` (joined, no contract touched on this visit: the farm and the timers hide), `arena` (an Arena Commander match: the Rust mock's second scene). */
export const MISSIONS_DEMO_STATES = ['empty', 'busy', 'bad', 'quiet', 'arena'] as const;
export type MissionsDemo = (typeof MISSIONS_DEMO_STATES)[number];

/** Every Unix-ms time of a missions view moved by `d`. */
function shiftMissions(v: L.MissionsView, d: number): void {
  const m = (x: number | null) => (x === null ? null : x + d);
  v.session.start_ms = m(v.session.start_ms);
  v.session.game_start_ms = m(v.session.game_start_ms);
  for (const a of v.active) {
    a.accepted_ms = m(a.accepted_ms);
    a.expires_ms = m(a.expires_ms);
  }
  for (const r of v.recent) {
    r.accepted_ms = m(r.accepted_ms);
    r.ended_ms = m(r.ended_ms);
  }
  v.tracked_contract.ends_at_ms = m(v.tracked_contract.ends_at_ms);
  v.wallet.series = v.wallet.series.map(([t, n]) => [t + d, n] as [number, number]);
  for (const e of v.summary.timeline) e.t_ms = m(e.t_ms);
  if (v.summary.arena) v.summary.arena.since_ms = m(v.summary.arena.since_ms);
}

/** The play time and the per-hour rate at `now`, as the Rust view works them out (to now while the game runs; per hour only from 15 minutes). */
export function summaryAt(s: L.SessionSummary, startMs: number | null, net: number | null, now: number): L.SessionSummary {
  const play_s = startMs === null ? null : Math.round(Math.max(0, now - startMs) / 100) / 10;
  const rate_h = play_s !== null && net !== null && play_s >= 900 ? Math.round((net / play_s) * 3600) : null;
  return { ...s, play_s, rate_h };
}

/** The latest time a missions view carries (null: none). */
function latestOf(v: L.MissionsView): number | null {
  const ts = [...v.active.map((a) => a.accepted_ms), ...v.recent.map((r) => r.ended_ms), v.session.start_ms, ...(v.summary?.timeline ?? []).map((e) => e.t_ms)].filter((x): x is number => x !== null);
  return ts.length ? Math.max(...ts) : null;
}

/** Two weeks of synthetic runs ending before `now` (the `busy` demo), newest end first. Their
 * titles stand for the in-game titles a real backend fills from game data at read time. */
export function demoRuns(now: number): L.MissionRun[] {
  const kinds: [string, string, string][] = [
    ['Mock_Delivery_Easy', 'Mock Delivery Run', 'Delivery'],
    ['Mock_Bounty_Medium', 'Mock Bounty', 'Bounty'],
    ['Mock_Salvage_Easy', 'Mock Salvage Job', 'Salvage'],
    ['Mock_Mining_Hard', 'Mock Mining Claim', 'Mining'],
  ];
  const results: L.MissionResult[] = ['complete', 'complete', 'complete', 'fail', 'complete', 'abandon', 'complete', 'expired'];
  const out: L.MissionRun[] = [];
  for (let i = 0; i < 48; i++) {
    const [contract, title, type] = kinds[(i * 7) % kinds.length]!;
    const ended = now - Math.round(i * 6.7 * 3600_000) - 600_000;
    const dur = 300 + ((i * 131) % 1500);
    out.push({ key: `demo${String(i).padStart(8, '0')}`, contract, title, mission_type: type, accepted_ms: ended - dur * 1000, ended_ms: ended, dur_s: dur, result: results[i % results.length]!, shared: i % 9 === 4 });
  }
  return out;
}

export interface TelemetryMockCtx {
  fail(code: T.ErrorCode, message: string): never;
  log(message: string, channel: string | null): void;
  /** `setInterval` / `clearInterval`, swappable in tests. */
  every?(ms: number, f: () => void): () => void;
  /** Open a telemetry display page (a browser popup); none in tests. */
  openDisplay?(req: L.DisplayOpenRequest, slot: DisplaySlot): { closed: boolean; close(): void; focus(): void } | null;
  /** The desktop places windows (`&session=wayland`). */
  wayland?: boolean;
  /** Which screens are connected (`&monitors=desk` or `one`). */
  desk?: string | null;
  /** How many monitors the PC has (`&monitors=1` to `6`): a desk as Windows names it, two of one model; else two mock ones. */
  monitors?: number;
}

type H<A, R> = (args: A) => R | Promise<R>;
export interface TelemetryHandlers {
  telemetry_status: H<Record<string, never>, L.TelemetryStatus>;
  telemetry_configure: H<{ req: L.TelemetryConfigureRequest }, L.TelemetryConfigureResult>;
  telemetry_start: H<{ req: T.ChannelRef }, L.TelemetryStatus>;
  telemetry_stop: H<Record<string, never>, L.TelemetryStatus>;
  telemetry_release: H<Record<string, never>, L.TelemetryStatus>;
  telemetry_display_open: H<{ req: L.DisplayOpenRequest; slot?: DisplaySlot; place?: boolean }, L.DisplayStatus>;
  telemetry_display_close: H<{ slot?: DisplaySlot }, L.DisplayStatus>;
  telemetry_display_status: H<{ slot?: DisplaySlot }, L.DisplayStatus>;
  telemetry_display_windows: H<Record<string, never>, L.DisplayWindow[]>;
  telemetry_display_mode: H<{ req: L.DisplayModeRequest; slot?: DisplaySlot }, L.DisplayStatus>;
  telemetry_display_monitors: H<Record<string, never>, L.DisplayMonitors>;
  telemetry_actions: H<Record<string, never>, L.TelemetryActions>;
  telemetry_trigger: H<{ req: L.TelemetryTriggerRequest }, L.TelemetryTriggerResult>;
  telemetry_history: H<{ req: L.TelemetryHistoryRequest }, L.TelemetryHistory>;
  telemetry_record: H<{ req: { on: boolean } }, L.TelemetryStatus>;
  telemetry_passphrase: H<{ req: { value: string | null } }, L.TelemetryStatus>;
  telemetry_passphrase_remember: H<{ req: { on: boolean } }, L.TelemetryStatus>;
  telemetry_passphrase_forget: H<Record<string, never>, L.TelemetryStatus>;
  telemetry_port_choice: H<{ req: L.TelemetryPortChoiceRequest }, L.TelemetryStatus>;
  telemetry_recordings: H<Record<string, never>, L.TelemetryRecordings>;
  telemetry_recording_delete: H<{ req: L.TelemetryRecordingRef }, L.TelemetryRecordings>;
  telemetry_replay_start: H<{ req: L.TelemetryRecordingRef }, L.TelemetryStatus>;
  telemetry_replay_control: H<{ req: L.TelemetryReplayControl }, L.TelemetryStatus>;
  telemetry_alerts: H<Record<string, never>, L.TelemetryAlerts>;
  telemetry_alerts_configure: H<{ req: L.TelemetryAlertSettings }, L.TelemetryAlerts>;
  telemetry_alerts_mute: H<{ req: L.TelemetryAlertsMute }, L.TelemetryAlerts>;
  telemetry_alert_test: H<{ req: L.TelemetryAlertTestRequest }, L.TelemetryAlert>;
  telemetry_sounds: H<Record<string, never>, L.TelemetrySoundLibrary>;
  telemetry_sound_import: H<Record<string, never>, L.TelemetrySoundLibrary>;
  telemetry_sound_rename: H<{ req: L.TelemetrySoundRename }, L.TelemetrySoundLibrary>;
  telemetry_sound_delete: H<{ req: L.TelemetrySoundRef }, L.TelemetrySoundLibrary>;
  telemetry_sound_data: H<{ req: L.TelemetrySoundRef }, L.TelemetrySoundData>;
  telemetry_log_watches: H<Record<string, never>, L.TelemetryLogWatches>;
  telemetry_log_watch_save: H<{ req: L.TelemetryLogWatch }, L.TelemetryLogWatches>;
  telemetry_log_watch_remove: H<{ req: { slot: number } }, L.TelemetryLogWatches>;
  telemetry_log_watch_test: H<{ req: { pattern: string } }, L.TelemetryLogWatchResult>;
  telemetry_gamelog: H<Record<string, never>, L.GameLogView | null>;
  telemetry_people_clear: H<Record<string, never>, L.GameLogView | null>;
  telemetry_sessions: H<Record<string, never>, L.TelemetrySessions>;
  telemetry_sessions_clear: H<Record<string, never>, L.TelemetrySessions>;
  telemetry_usage: H<Record<string, never>, L.TelemetryUsage>;
  telemetry_missions: H<Record<string, never>, L.MissionsView | null>;
  telemetry_mission_history: H<Record<string, never>, L.TelemetryMissionHistory>;
  telemetry_mission_history_clear: H<Record<string, never>, L.TelemetryMissionHistory>;
  telemetry_mission_cooldowns: H<Record<string, never>, L.MissionCooldowns | null>;
  telemetry_control_states: H<Record<string, never>, L.TelemetryControlStates>;
  telemetry_signals: H<Record<string, never>, L.TelemetrySignals>;
  telemetry_bridge_status: H<Record<string, never>, L.TelemetryBridgeStatus>;
  telemetry_bridge_configure: H<{ req: L.TelemetryBridgeSettings }, L.TelemetryBridgeStatus>;
  telemetry_bridge_triggers: H<{ req: L.TelemetryBridgeTriggers }, L.TelemetryBridgeStatus>;
}

/** A desk as Windows tells it: device paths for names, the model apart, two of one model, one nobody names. */
const WINDOWS_DESK: readonly (readonly [string | null, number, number, number, number])[] = [
  ['ULTRAGEAR', 0, 0, 2560, 1440],
  ['DELL U2412M', -1920, 200, 1920, 1200],
  ['ULTRAGEAR', 2560, 0, 2560, 1440],
  ['XENEON EDGE', 0, 1440, 2560, 720],
  [null, 0, -1080, 1920, 1080],
  ['ULTRAGEAR', 5120, 0, 2560, 1440],
];
const windowsDesk = (n: number): L.DisplayMonitor[] =>
  WINDOWS_DESK.slice(0, n).map(([model, x, y, width, height], i) => ({ name: `\\\\.\\DISPLAY${i + 1}`, model, x, y, width, height, scale: 1, primary: i === 0, pixel_width: width, pixel_height: height }));

/** The port the telemetry bridge uses unless set otherwise (`BRIDGE_PORT` in starorg-core). */
export const BRIDGE_DEFAULT_PORT = 8765;

const SERIES_KEYS: readonly L.TelemetrySeriesKey[] = ['speed', 'g', 'hydrogen_fuel', 'quantum_fuel', 'hull', 'shield', 'health', 'oxygen', 'heart_rate', 'body_temperature', 'boost', 'vsi'];
const HISTORY_LEN = 600;

/** The Rust `History`: one sample a second, the last 600. */
class MockHistory {
  epoch = 1;
  t: number[] = [];
  v: Record<L.TelemetrySeriesKey, (number | null)[]> = this.empty();

  private empty(): Record<L.TelemetrySeriesKey, (number | null)[]> {
    return Object.fromEntries(SERIES_KEYS.map((k) => [k, []])) as unknown as Record<L.TelemetrySeriesKey, (number | null)[]>;
  }

  clear(): void {
    this.t = [];
    this.v = this.empty();
    this.epoch++;
  }

  push(t: number, s: L.TelemetrySnapshot): void {
    const last = this.t.at(-1);
    if (last !== undefined) {
      if (t < last) this.clear();
      else if (t - last < 1000) return;
    }
    const sh = s.ship;
    const row: Record<L.TelemetrySeriesKey, number | null> = {
      speed: sh?.speed ?? null,
      g: sh?.g ?? null,
      hydrogen_fuel: sh?.hydrogen_fuel ?? null,
      quantum_fuel: sh?.quantum_fuel ?? null,
      hull: sh?.hull ?? null,
      shield: sh?.shield ?? null,
      health: s.vitals.health,
      oxygen: s.vitals.oxygen,
      heart_rate: s.vitals.heart_rate,
      body_temperature: s.vitals.body_temperature,
      boost: sh?.boost ?? null,
      vsi: sh?.vsi ?? null,
    };
    this.t.push(t);
    for (const k of SERIES_KEYS) this.v[k].push(row[k]);
    if (this.t.length > HISTORY_LEN) {
      this.t.shift();
      for (const k of SERIES_KEYS) this.v[k].shift();
    }
  }

  since(epoch: number | null, sinceMs: number | null): L.TelemetryHistory {
    const reset = epoch !== this.epoch;
    const after = reset ? null : sinceMs;
    const keep = this.t.map((t, i) => [t, i] as const).filter(([t]) => after === null || t > after);
    const series = Object.fromEntries(SERIES_KEYS.map((k) => [k, keep.map(([, i]) => this.v[k][i] ?? null)])) as unknown as L.TelemetrySeries;
    return { epoch: this.epoch, reset, interval_ms: 1000, capacity: HISTORY_LEN, t_ms: keep.map(([t]) => t), series };
  }
}

/** `YYYYMMDD-HHMMSS` (UTC), as the Rust `record::stamp`. */
export function stamp(ms: number): string {
  const d = new Date(ms);
  const p = (n: number) => String(n).padStart(2, '0');
  return `${d.getUTCFullYear()}${p(d.getUTCMonth() + 1)}${p(d.getUTCDate())}-${p(d.getUTCHours())}${p(d.getUTCMinutes())}${p(d.getUTCSeconds())}`;
}

const clone = <X>(x: X): X => JSON.parse(JSON.stringify(x)) as X;

/** `{pct}`, `{pct_words}` (as digits here), `{value}` and `{value:.Nf}` (the Rust engine's `render`). */
export function renderAlert(template: string, value: number | null): string {
  const pct = value === null ? null : Math.round(Math.min(1, Math.max(0, value)) * 100);
  return template.replace(/\{(value|pct|pct_words)(?::\.(\d)f)?\}/g, (_, name: string, d: string | undefined) => {
    const n = name === 'value' ? value : pct;
    if (n === null) return '?';
    return d ? n.toFixed(Number(d)) : String(n);
  });
}

/**
 * The mock's alerts: threshold rules on plain frame paths only (the Rust engine does the rest),
 * with the same baseline, hysteresis and cooldown. Enough for the browser preview.
 */
export function mockAlertEngine() {
  const st = new Map<string, { armed: boolean; last: number; on: boolean }>();
  let t0: number | null = null;
  return {
    reset(): void {
      st.clear();
      t0 = null;
    },
    /** Rule ids whose condition held at the last frame, fired or not (the Rust `active`). */
    held(): string[] {
      return [...st.entries()].filter(([, s]) => s.on).map(([id]) => id);
    },
    evaluate(rules: readonly L.TelemetryAlertRule[], raw: Obj, t: number, atMs: number): L.TelemetryAlert[] {
      t0 ??= t;
      const settling = t - t0 < 1.5;
      const out: L.TelemetryAlert[] = [];
      for (const r of rules) {
        if (!r.enabled || r.kind !== 'threshold' || !r.path || r.path.startsWith('$') || r.threshold === null) continue;
        const v = r.path.split('.').reduce<L.TelemetryJson | undefined>((o, k) => (o && typeof o === 'object' && !Array.isArray(o) ? o[k] : undefined), raw);
        if (typeof v !== 'number') continue;
        const below = r.op === '<' || r.op === '<=';
        const on = r.op === '<' ? v < r.threshold : r.op === '<=' ? v <= r.threshold : r.op === '>' ? v > r.threshold : v >= r.threshold;
        const s = st.get(r.id) ?? { armed: false, last: -Infinity, on: false };
        s.on = on;
        st.set(r.id, s);
        if (settling) {
          s.armed = !on;
          continue;
        }
        if (!s.armed) {
          const past = r.rearm === null ? !on : below ? v >= r.rearm : v <= r.rearm;
          if (past && !on) s.armed = true;
          continue;
        }
        if (!on || t - s.last < r.cooldown_s) continue;
        s.armed = false;
        s.last = t;
        out.push({ rule: r.id, severity: r.severity, text: renderAlert(r.message, v), speech: r.speech ? renderAlert(r.speech, v) : null, sound: r.sound, value: v, at_ms: atMs, test: false, plan: null, pc_sound: false, sound_only: false });
      }
      return out;
    },
  };
}

/** The Rust `deliver`: the rule's or event's sound choice as its plan unless Notifications is Off; the PC itself plays it (`pc_sound`) only with "In app + sound". */
export function shape(a: L.TelemetryAlert, s: L.TelemetryAlertSettings): L.TelemetryAlert {
  const plan =
    s.notifications === 'off' ? null : a.sound_only ? planEvent(s.sounds, a.rule.replace(/^event:/, ''), a.text) : planRule(s.sounds, a.rule, a.severity, a.sound !== null, a.speech, a.text);
  const pc_sound = s.notifications === 'in_app_sound';
  return { ...a, plan, pc_sound, sound: (pc_sound && plan?.tone) || null, speech: (pc_sound && plan?.speech) || null };
}

/** Synthetic lines for a watch's Test. */
const MOCK_LOG = ['<Mock Door> Door 1 is open', '<Mock Door> Door 1 is shut', '<Mock Door> Door 2 is open', '<Mock Lift> Lift called'];

/** A short mono 16-bit WAV of a 440 Hz tone (the mock's "own" sounds; no audio file in the repo). */
export function synthWav(ms: number, rate = 8000): Uint8Array<ArrayBuffer> {
  const n = Math.floor((rate * ms) / 1000);
  const b = new Uint8Array(44 + n * 2);
  const v = new DataView(b.buffer);
  const str = (at: number, t: string) => [...t].forEach((c, i) => (b[at + i] = c.charCodeAt(0)));
  str(0, 'RIFF');
  v.setUint32(4, 36 + n * 2, true);
  str(8, 'WAVEfmt ');
  v.setUint32(16, 16, true);
  v.setUint16(20, 1, true);
  v.setUint16(22, 1, true);
  v.setUint32(24, rate, true);
  v.setUint32(28, rate * 2, true);
  v.setUint16(32, 2, true);
  v.setUint16(34, 16, true);
  str(36, 'data');
  v.setUint32(40, n * 2, true);
  // The Rust mock's `synth_wav`, sample for sample (same bytes, same library id).
  for (let i = 0; i < n; i++) v.setInt16(44 + i * 2, Math.trunc(Math.sin((i * 440 * (2 * Math.PI)) / rate) * 8000), true);
  return b;
}

function b64(bytes: Uint8Array): string {
  let s = '';
  for (const x of bytes) s += String.fromCharCode(x);
  return btoa(s);
}

interface MockState {
  lights: boolean;
  gear: boolean;
  shields: boolean;
}

type Obj = { [k: string]: L.TelemetryJson };

function put(raw: Obj, path: string, v: L.TelemetryJson): void {
  const ks = path.split('.');
  let o = raw;
  for (const k of ks.slice(0, -1)) {
    const next = o[k];
    if (next === null || typeof next !== 'object' || Array.isArray(next)) o[k] = {};
    o = o[k] as Obj;
  }
  o[ks.at(-1)!] = v;
}

const f32 = (x: number) => Math.round(x * 10_000) / 10_000;

/** The Rust mock's `quantum_phase`: a 90 s cycle, idle 50 s, aligning 10 s, traveling 20 s, cooldown 10 s. */
export function quantumPhase(t: number): ['IDLE' | 'ALIGNING' | 'TRAVELING' | 'COOLDOWN', number] {
  const p = ((t % 90) + 90) % 90;
  if (p < 50) return ['IDLE', p];
  if (p < 60) return ['ALIGNING', p - 50];
  if (p < 80) return ['TRAVELING', p - 60];
  return ['COOLDOWN', p - 80];
}

/** One synthetic frame at `t` seconds, from the template's raw frame. */
export function mockFrame(template: Obj, seq: number, t: number, st: MockState, now = Date.now()): L.TelemetryFrame {
  const raw = clone(template);
  const s = Math.sin;
  const g = f32(1 + 0.5 * s(t / 2));
  put(raw, 'actor.vitals.health.current', f32(80 + 20 * s(t / 9)));
  put(raw, 'actor.vitals.oxygen.current', f32(0.7 + 0.3 * s(t / 13)));
  put(raw, 'actor.vitals.body_temperature.current', f32(37 + 0.6 * s(t / 7)));
  put(raw, 'actor.vitals.heart_rate', f32(78 + 25 * (0.5 + 0.5 * s(t / 5))));
  put(raw, 'actor.vitals.gravity', g);
  const vs = 'vehicle.state';
  put(raw, `${vs}.health`, f32(0.75 + 0.25 * s(t / 17)));
  put(raw, `${vs}.lights_enabled`, st.lights);
  put(raw, `${vs}.shields.level`, f32(0.5 + 0.5 * s(t / 6)));
  put(raw, `${vs}.shields.faces`, [0, 1, 2, 3].map((k) => f32(Math.min(1, Math.max(0, 0.6 + 0.4 * s(t / 3 + k))))));
  put(raw, `${vs}.master_mode.mode`, Math.floor(t / 15) % 2 === 1 ? 'VEHICLE_MASTER_MODE_SCM' : 'VEHICLE_MASTER_MODE_NAVIGATION');
  put(raw, `${vs}.power.shield_generators`, st.shields);
  put(raw, `${vs}.flight.state.gear`, st.gear ? 'VEHICLE_COMPONENT_DEPLOYMENT_STATE_DEPLOYED' : 'VEHICLE_COMPONENT_DEPLOYMENT_STATE_RETRACTED');
  const ins = `${vs}.flight.instruments`;
  put(raw, `${ins}.speed`, f32(180 + 120 * s(t / 4)));
  put(raw, `${ins}.hydrogen_fuel`, f32(Math.max(0, 1 - (t % 300) / 300)));
  put(raw, `${ins}.g_meter.current`, g);
  put(raw, `${ins}.boost.engaged`, s(t / 4) > 0.6);
  put(raw, `${ins}.boost.output`, f32(Math.max(0, s(t / 4))));
  put(raw, `${ins}.boost.reserves`, f32(0.5 + 0.5 * s(t / 8)));
  put(raw, `${ins}.radar_altitude`, f32(850 + 100 * s(t / 30)));
  put(raw, `${ins}.vertical_speed_indicator`, f32(50 * s(t / 6)));
  put(raw, `${ins}.heading`, f32((t * 12) % 360));
  // The running peak of `g` since t = 0 (1.5 G from t = π on).
  put(raw, `${ins}.g_meter.max`, t / 2 >= Math.PI / 2 ? 1.5 : Math.max(1, g));
  // As the Rust mock (crates/starorg-telemetry/src/mock.rs): food and drink fall slowly, a
  // 90 s quantum cycle, lamps nominal but for qdrv (aligning), shld (shields off) and prox.
  put(raw, 'actor.vitals.hunger.current', f32(82 - (t % 3600) / 360));
  put(raw, 'actor.vitals.thirst.current', f32(64 - (t % 3600) / 240));
  put(raw, 'actor.state.location.armistice_zone', st.gear);
  const [phase, into] = quantumPhase(t);
  const lamp = (k: string): string => (k === 'qdrv' && phase === 'ALIGNING' ? 'MINOR_FLASHING' : k === 'shld' && !st.shields ? 'MINOR_ON' : k === 'prox' && ((t % 60) + 60) % 60 < 3 ? 'MINOR_FLASHING' : 'NOMINAL');
  for (const k of LAMP_KEYS) put(raw, `${vs}.annunciators.${k}`, `ANNUNCIATOR_STATE_${lamp(k)}`);
  const q = `${vs}.quantum_travel`;
  const [spool, calibration] = phase === 'ALIGNING' ? [into / 10, Math.min(1, into / 8)] : phase === 'TRAVELING' ? [1, 1] : [0, 0];
  put(raw, `${q}.state`, `QUANTUM_TRAVEL_STATE_${phase}`);
  put(raw, `${q}.spool_ratio`, f32(spool));
  put(raw, `${q}.calibration_ratio`, f32(calibration));
  const qt = at(raw, q);
  if (qt && typeof qt === 'object' && !Array.isArray(qt)) {
    delete qt.destination;
    delete qt.eta_seconds;
    delete qt.remaining_distance_m;
  }
  if (phase === 'TRAVELING') {
    const left = 20 - into;
    put(raw, `${q}.destination`, { id: 'MockStation', display_name: 'Mock Station' });
    put(raw, `${q}.eta_seconds`, f32(left));
    put(raw, `${q}.remaining_distance_m`, (240_000_000 * left) / 20);
  }
  // As the Rust mock's two guns (mock_telemetry.rs `mock_gun_names`): ready in combat mode only.
  const list = at(raw, 'weapons.weapons');
  const guns = (Array.isArray(list) ? list : []).map((w, i): L.TelemetryGun => ({
    name: ['Mock Badger Repeater', 'MOCK Ballistic Gatling S3'][i % 2]!,
    state: (w as Obj | null)?.ready_to_fire === true ? 'ready' : 'not_ready',
  }));
  return { seq, received_ms: now, snapshot: snapshotFromRaw(raw), raw, guns };
}

const TOGGLES: [keyof MockState, string, string, string][] = [
  ['lights', 'v_lights', 'v_lights_on', 'v_lights_off'],
  ['gear', 'v_toggle_landing_system', 'v_deploy_landing_system', 'v_retract_landing_system'],
  ['shields', 'v_power_toggle_shields', 'v_power_set_shields_on', 'v_power_set_shields_off'],
];

/** As the app keeps it (Rust `starorg-telemetry` sent.rs): the action that sets a value is remembered, the game's blind toggle forgets it. */
const SENT: [string, RegExp, Record<string, string>][] = [
  ['doors', /^v_toggle_all_doors$/, { v_open_all_doors: 'OPEN', v_close_all_doors: 'CLOSED' }],
  ['door_locks', /^v_toggle_all_doorlocks$/, { v_lock_all_doors: 'LOCKED', v_unlock_all_doors: 'UNLOCKED' }],
  ['vtol', /^v_vtol_toggle$/, { v_vtol_on: 'ON', v_vtol_off: 'OFF' }],
];
function lastSent(was: Record<string, string>, action: string): Record<string, string> {
  const s = SENT.find(([, flips, sets]) => flips.test(action) || Object.hasOwn(sets, action));
  if (!s) return was;
  const { [s[0]]: _, ...rest } = was;
  const now = s[2][action];
  return now ? { ...rest, [s[0]]: now } : rest;
}

export function createTelemetryMock(data: TelemetryMockData, ctx: TelemetryMockCtx) {
  const every =
    ctx.every ??
    ((ms: number, f: () => void) => {
      const id = setInterval(f, ms);
      return () => clearInterval(id);
    });
  const listeners = new Set<(e: L.TelemetryEvent) => void>();
  const displayListeners = new Set<(e: L.DisplayStatus) => void>();
  /** The open popups by display: their mode and monitor as asked (a browser popup has no frame to change). */
  const displays = new Map<DisplaySlot, { win: { closed: boolean; close(): void; focus(): void }; mode: L.DisplayMode; monitor: L.DisplayMonitor | null }>();
  const displayOf = (slot: DisplaySlot) => {
    const d = displays.get(slot);
    return d && !d.win.closed ? d : null;
  };
  const displayStatus = (slot: DisplaySlot): L.DisplayStatus => {
    const d = displayOf(slot);
    return { slot, open: !!d, mode: d?.mode ?? null };
  };
  const tellDisplay = (slot: DisplaySlot): L.DisplayStatus => {
    const st = displayStatus(slot);
    for (const l of displayListeners) l(st);
    return st;
  };
  // A desk with a main screen and a touch panel below it (the names display.rs tests use).
  const monitor = (name: string, x: number, y: number, width: number, height: number, primary = false): L.DisplayMonitor => ({ name, x, y, width, height, scale: 1, primary, pixel_width: width, pixel_height: height });
  // `&monitors=desk`: an ultrawide, a strip above it and an upright one on each side; `one`: a single screen.
  const DESKS: Record<string, L.DisplayMonitor[]> = {
    desk: [monitor('MOCK-ULTRAWIDE', 1152, 720, 4096, 1728, true), monitor('MOCK-EDGE', 1920, 0, 2560, 720), monitor('MOCK-LEFT', 0, 560, 1152, 2048), monitor('MOCK-RIGHT', 5248, 560, 1152, 2048)],
    one: [monitor('MOCK-MAIN', 0, 0, 2560, 1440, true)],
  };
  const MONITORS: L.DisplayMonitor[] = ctx.monitors ? windowsDesk(ctx.monitors) : DESKS[ctx.desk ?? ''] ?? [
    { name: 'MOCK-MAIN', x: 0, y: 0, width: 2560, height: 1440, scale: 1, primary: true, pixel_width: 2560, pixel_height: 1440 },
    { name: 'MOCK-EDGE', x: 0, y: 1440, width: 2560, height: 720, scale: 1, primary: false, pixel_width: 2560, pixel_height: 720 },
  ];
  const template = (data.frame.frame?.raw ?? {}) as Obj;
  const base = data.status;
  let settings: L.TelemetrySettings = clone(base.settings);
  /** `install/CHANNEL` -> lines held. */
  const lines = new Map<string, { telemetry: boolean; triggers: boolean; displayinfo: boolean }>();
  let session = 0;
  let streaming: T.ChannelRef | null = null;
  /** When the current stream began (the context demo's clock). */
  let streamT0: number | null = null;
  let link: L.LinkStatus = { state: 'disabled' };
  let stopTimer: (() => void) | null = null;
  const st: MockState = { lights: true, gear: false, shields: true };
  /** What was last sent for the switches the game does not report, as the app keeps it. */
  let sent: Record<string, string> = {};
  /** `telemetry_signals`'s sequence number. */
  let signalSeq = 0;
  const lastPress = new Map<string, number>();
  let sessions: L.TelemetrySessions = clone(data.sessions ?? { items: [], max_items: 2000, path: null, revision: 0, backfill_pending: 0, error: null });
  /** The mission run history (memory only): the synthetic runs that ended while "Missions" was on, as the Rust host writes them. */
  let missionHistory: L.TelemetryMissionHistory = { items: [], max_items: 2000, path: null, revision: 0, cleared_ms: null, error: null };
  /** Ended after the last Clear (a log read again brings nothing back). */
  const afterClear = (r: L.MissionRun) => r.ended_ms !== null && (missionHistory.cleared_ms === null || r.ended_ms > missionHistory.cleared_ms);
  /** The missions demo state; the `arena` away state is the `arena` missions state. */
  const missionsDemo: MissionsDemo | null = data.missionsDemo ?? (data.awayDemo === 'arena' ? 'arena' : null);
  /** The sample's missions moved to now (browser), then the demo state applied. */
  const missionsBase: L.MissionsView | null = (() => {
    if (!data.missions) return null;
    const v = clone(data.missions);
    const latest = latestOf(v);
    if (data.missionsNow && latest !== null) shiftMissions(v, Date.now() - 60_000 - latest);
    if (missionsDemo === 'empty') {
      v.active = [];
      v.recent = [];
      v.session.counts = { accepted: 0, complete: 0, fail: 0, abandon: 0, withdrawn: 0, expired: 0, dropped: 0, inventory_ok: 0, inventory_failed: 0 };
      v.wallet = { net: null, income: null, spent: null, partial: true, series: [], mission_income: null, payouts: {} };
      v.tracked_contract = { present: false, has_details: false, title: null, objective: null, objectives_completed: null, objectives_total: null, ends_at_ms: null, matched: null };
      v.summary = { ...v.summary, deaths: 0, blueprints: 0, blueprint_names: [], ships_lost: 0, ships_disabled: 0, last_place: null, timeline: v.summary.timeline.filter((e) => e.kind === 'join') };
      v.net = null;
    } else if (missionsDemo === 'quiet') {
      // Joined and touched nothing since: the farm goes quiet (the runs stay).
      v.active = [];
      v.session.visit_touched = 0;
    } else if (missionsDemo === 'bad') {
      v.health = { level: 'bad', score: 35, reasons: ['inventory 40% failed (5 min, 15 requests)', 'backend hub link down', '1 dropped connection in the last hour'], inventory_fail_pct: 40, inventory_requests: 15, disconnects_1h: 1, hub_down: true };
      v.session.counts.dropped = 1;
      v.net = { ping_ms: 450, packet_loss_pct: 5.5, server_fps: 4.2 };
      const drop: L.TimelineEntry = { t_ms: v.session.start_ms === null ? null : v.session.start_ms + 600_000, kind: 'disconnect', text: 'Dropped: Mock timeout (after 9m 00s)', auec: null };
      v.summary = { ...v.summary, disconnects: 1, timeline: [drop, ...v.summary.timeline].sort((a, b) => (b.t_ms ?? 0) - (a.t_ms ?? 0)) };
    } else if (missionsDemo === 'arena') {
      // The Rust mock's arena scene (gamelog::mock::arena_lines): a match, no contracts.
      const since = (data.missionsNow ? Date.now() : (latest ?? 0)) - 30_000;
      v.place = 'arena';
      v.active = [];
      v.session.start_ms = since;
      v.session.counts = { accepted: 0, complete: 0, fail: 0, abandon: 0, withdrawn: 0, expired: 0, dropped: 0, inventory_ok: 0, inventory_failed: 0 };
      v.summary = { play_s: null, rate_h: null, shards: 0, disconnects: 0, deaths: 0, blueprints: 0, blueprint_names: [], ships_lost: 0, ships_disabled: 0, last_place: null, arena: { mode: 'Mock Mode', map: 'Mock Arena', since_ms: since, deaths: 0, ships_lost: 0 }, timeline: [{ t_ms: since, kind: 'arena', text: 'Arena Commander: Mock Mode · Mock Arena', auec: null }] };
    }
    return v;
  })();
  /** Moved like the missions (the cooldown rows belong to those runs). */
  const missionsShift = (() => {
    if (!data.missions || !data.missionsNow) return 0;
    const latest = latestOf(data.missions);
    return latest === null ? 0 : Date.now() - 60_000 - latest;
  })();
  // The shard history and the stint you are on move with the missions (the Server card's
  // "here for" and "last here" stay in step with the session).
  if (missionsShift) {
    const m = (x: number | null) => (x === null ? null : x + missionsShift);
    sessions = { ...sessions, items: sessions.items.map((r) => ({ ...r, joined_ms: r.joined_ms + missionsShift, left_ms: m(r.left_ms) })) };
  }
  /** The long-term totals (memory only), moved like the missions. */
  let usage: L.TelemetryUsage = clone(data.usage ?? { usage: emptyUsage(null), path: null, revision: 0, error: null });
  if (missionsShift && usage.usage.since_ms !== null) usage.usage.since_ms += missionsShift;
  if (missionsDemo === 'busy') missionHistory = { ...missionHistory, items: demoRuns(Date.now()), revision: 1 };
  const missionsView = (): L.MissionsView | null => {
    if (!gamelogView() || !settings.missions || !missionsBase) return null;
    const v = clone(missionsBase);
    v.recent = v.recent.filter(afterClear);
    // The runs that ended go to the history once each (newest end first), without the
    // toast's title (it can name a player; the real file never keeps it, and the mock has no
    // game data to fill one in).
    const known = new Set(missionHistory.items.map((r) => r.key));
    const added = v.recent.filter((r) => !known.has(r.key));
    if (added.length > 0) {
      const items = [...missionHistory.items, ...clone(added).map((r) => ({ ...r, title: null }))].sort((a, b) => (b.ended_ms ?? 0) - (a.ended_ms ?? 0)).slice(0, missionHistory.max_items);
      missionHistory = { ...missionHistory, items, revision: missionHistory.revision + 1 };
    }
    v.history_rev = missionHistory.revision;
    v.backfill_pending = 0;
    // The browser preview's clock moves: the play time runs on to now.
    if (data.missionsNow) v.summary = summaryAt(v.summary, v.session.start_ms, v.wallet.net, Date.now());
    return v;
  };
  const history = new MockHistory();
  /** What the history holds (`live <install>/<CHANNEL>` or `replay <name>`). */
  let historyOf: string | null = null;
  /** Newest first. */
  let recordings: L.TelemetryRecording[] = clone(data.recordings.items);
  /** The recording growing with the stream (by name), and its stream. */
  let recording: { session: number; name: string } | null = null;
  interface Replay {
    state: L.TelemetryReplayState;
    stop: () => void;
  }
  let replay: Replay | null = null;
  /** A typed passphrase is held (the mock keeps no value at all). */
  let typedPass = false;
  /** "Remember passphrase on this PC" (memory only; the mock keeps no value, only the channels). */
  let rememberOn = false;
  const rememberedFor = new Set<string>();
  /** The port the mock's pretend game log names (the Rust mock's `MOCK_LOG_PORT`). */
  const LOG_PORT = 2942;
  /** "Keep <Settings port>" answered for this log port. */
  let keptOver: number | null = null;
  /** The Rust rule (`port_is_choice`): the game's ports and the app's earlier default are not a choice. */
  const portIsChoice = (p: number) => p >= 1024 && ![2942, 2943, 2944, 2945, 50051].includes(p);
  const key = (r: T.ChannelRef) => `${r.install}/${r.channel.toUpperCase()}`;
  const emit = (e: L.TelemetryEvent) => {
    if (data.maker !== undefined) e = { ...e, maker: data.maker };
    for (const l of listeners) l(e);
  };
  const cfgLine = (on: boolean, line: string): L.TelemetryCfgLine => ({ line, state: on ? 'set' : 'missing', value: null });

  function status(): L.TelemetryStatus {
    const kept = keptOver === LOG_PORT && portIsChoice(settings.port);
    const notice = portIsChoice(settings.port) && settings.port !== LOG_PORT && keptOver !== LOG_PORT;
    const dialPort = kept ? settings.port : LOG_PORT;
    return {
      ...clone(base),
      settings: clone(settings),
      endpoint: `127.0.0.1:${streaming ? dialPort : 2942}`,
      env_help: base.env_help,
      discovery: streaming
        ? {
            dialling: `127.0.0.1:${dialPort}`,
            dialling_from: kept ? 'from Settings' : "from the game's log",
            launcher_var: 'Launcher port variable: not set (game default 2942).',
            external_warning: null,
            notes: [],
            refused_tried: null,
            unusable: [],
            typed: typedPass,
            worked_with: null,
            remembered: rememberedFor.has(key(streaming)),
            port_notice: notice ? { log_port: LOG_PORT, settings_port: settings.port } : null,
          }
        : null,
      passphrase_memory: { remember: rememberOn, saved: rememberedFor.size > 0, store: rememberedFor.size > 0 ? 'keyring' : null },
      port_kept_over: keptOver,
      channels: base.channels.map((c) => {
        const l = lines.get(`${c.install}/${c.channel.toUpperCase()}`) ?? { telemetry: false, triggers: false, displayinfo: false };
        return {
          ...clone(c),
          telemetry_line: cfgLine(l.telemetry, c.telemetry_line.line),
          triggers_line: cfgLine(l.triggers, c.triggers_line.line),
          displayinfo_line: cfgLine(l.displayinfo, c.displayinfo_line.line),
        };
      }),
      link: clone(link),
      streaming: streaming ? clone(streaming) : null,
      session,
      schema: streaming ? { key: 'mock', origin: 'synthetic', files: 2 } : null,
      replay: replay ? clone(replay.state) : null,
      recording: recording?.name ?? null,
      record_error: null,
    };
  }

  function recordingsView(): L.TelemetryRecordings {
    return { ...clone(data.recordings), items: clone(recordings), recording: recording?.name ?? null, replaying: replay?.state.name ?? null };
  }

  /** A live frame goes into the history and, with "Record sessions" on, the recording. */
  function took(me: number, f: L.TelemetryFrame, channel: string): void {
    history.push(f.received_ms, f.snapshot);
    if (!(settings.enabled && settings.record)) return;
    if (recording?.session !== me) {
      const base = `${stamp(f.received_ms)}-${channel}`;
      let name = `${base}.jsonl`;
      for (let n = 2; recordings.some((r) => r.name === name); n++) name = `${base}-${n}.jsonl`;
      recordings = [{ name, bytes: 0, started_ms: f.received_ms, duration_ms: 0, channel, schema: 'mock' }, ...recordings].slice(0, data.recordings.max_files);
      recording = { session: me, name };
    }
    const r = recordings.find((x) => x.name === recording!.name);
    if (r) {
      r.duration_ms = f.received_ms - (r.started_ms ?? f.received_ms);
      r.bytes = 200 + (Math.floor(r.duration_ms / 250) + 1) * 1800;
    }
  }

  function begin(of: string): void {
    stop();
    if (historyOf !== of) {
      history.clear();
      historyOf = of;
    }
  }

  function offered(r: T.ChannelRef): void {
    const c = base.channels.find((x) => x.install === r.install && x.channel === r.channel) ?? ctx.fail('not-found', `No channel ${r.channel} in install ${r.install}`);
    if (!c.offered) ctx.fail('invalid', c.reason ?? 'Live telemetry is not offered for this channel.');
  }

  function stop(): void {
    stopTimer?.();
    stopTimer = null;
    recording = null;
    if (replay) {
      replay.stop();
      replay = null;
      history.clear();
      historyOf = null;
      session++;
    }
    if (streaming) session++;
    streaming = null;
    sent = {};
    link = { state: 'disabled' };
  }

  function startReplay(rec: L.TelemetryRecording): void {
    const of = `replay ${rec.name}`;
    begin(of);
    history.clear();
    session++;
    const me = session;
    const start = rec.started_ms ?? 0;
    const duration = rec.duration_ms ?? 0;
    const state: L.TelemetryReplayState = { name: rec.name, start_ms: start, position_ms: 0, duration_ms: duration, playing: true, speed: 1, ended: false };
    let seq = 0;
    const frameAt = (pos: number) => mockFrame(template, ++seq, pos / 1000, { lights: true, gear: false, shields: true }, start + pos);
    const show = (pos: number) => {
      const f = frameAt(pos);
      history.push(f.received_ms, f.snapshot);
      emit({ session: me, status: null, frame: f, replay: clone(state), alerts: [], gamelog: null, context: null });
    };
    const timer = every(100, () => {
      if (me !== session || !state.playing) return;
      state.position_ms = Math.min(duration, state.position_ms + 100 * state.speed);
      if (state.position_ms >= duration) {
        state.playing = false;
        state.ended = true;
      }
      show(state.position_ms);
    });
    replay = {
      state,
      stop: timer,
    };
    show(0);
  }

  /** After a seek: the history of what led there, one sample a second, then that frame. */
  function seek(r: Replay, pos: number): void {
    history.clear();
    const start = r.state.start_ms;
    for (let p = Math.max(0, pos - HISTORY_LEN * 1000); p < pos; p += 1000) {
      const f = mockFrame(template, 0, p / 1000, { lights: true, gear: false, shields: true }, start + p);
      history.push(f.received_ms, f.snapshot);
    }
    r.state.position_ms = pos;
    r.state.ended = false;
    const f = mockFrame(template, 1, pos / 1000, { lights: true, gear: false, shields: true }, start + pos);
    history.push(f.received_ms, f.snapshot);
    emit({ session, status: null, frame: f, replay: clone(r.state), alerts: [], gamelog: null, context: null });
  }

  const triggersOn = () => settings.enabled && settings.triggers;
  /** The People panel's Clear empties the roster until the reader starts over. */
  let peopleCleared = false;
  /** The Game.log view of the running stream, as the Rust host would hold it. */
  function gamelogView(): L.GameLogView | null {
    if (!streaming || !settings.enabled || !settings.gamelog || !data.gamelog) return null;
    const v = clone(data.gamelog);
    if (v.stint && missionsShift) v.stint = { ...v.stint, joined_ms: v.stint.joined_ms + missionsShift, left_ms: v.stint.left_ms === null ? null : v.stint.left_ms + missionsShift };
    v.usage_rev = usage.revision;
    // The game closed: the log has not been written for a while.
    if (data.awayDemo === 'closed') v.log_written_ms = Date.now() - 20 * 60_000;
    if (!settings.people) v.people = null;
    else if (peopleCleared && v.people) v.people = { ...v.people, people: [], counts: { crew: 0, party: 0, party_likely: 0, nearby: 0, total: 0 } };
    return v;
  }
  const sendGamelog = () => {
    const g = gamelogView();
    if (g) emit({ session, status: null, frame: null, replay: null, alerts: [], gamelog: g, context: null });
  };

  let alertSettings: L.TelemetryAlertSettings = clone(data.alerts.settings);
  /** The sound library (memory): each import adds a synthetic beep. */
  let sounds: { file: L.TelemetrySoundFile; bytes: Uint8Array }[] = [];
  let watches: L.TelemetryLogWatch[] = [];
  const logWatches = (): L.TelemetryLogWatches => ({ watches: watches.map((w) => ({ ...w })), max: 8, pattern_min: 4, pattern_max: 200, active_max_s: 3600 });
  const soundView = (): L.TelemetrySoundLibrary => ({ files: sounds.map((x) => clone(x.file)), max_files: 32, max_bytes: 2 * 1024 * 1024, max_duration_ms: 10_000, path: '/synthetic/data/telemetry/sounds' });
  let recent: L.TelemetryAlert[] = [];
  const engine = mockAlertEngine();

  /** The default rules with the overrides applied (the Rust `apply_overrides`, without its checks). */
  function rules(): L.TelemetryAlertRule[] {
    return data.alerts.rules.map((d) => {
      const o = alertSettings.overrides[d.id];
      if (!o) return clone(d);
      const threshold = o.value ?? d.default_threshold;
      const gap = d.default_rearm !== null && d.default_threshold !== null ? d.default_rearm - d.default_threshold : null;
      const rearm = o.rearm ?? (o.value !== null && gap !== null ? Math.round((o.value + gap) * 10_000) / 10_000 : d.default_rearm);
      return { ...clone(d), enabled: o.enabled ?? d.default_enabled, cooldown_s: o.cooldown_s ?? d.default_cooldown_s, threshold, rearm };
    });
  }

  const alertView = (): L.TelemetryAlerts => ({
    settings: clone(alertSettings),
    rules: rules(),
    recent: clone(recent),
    recent_max: data.alerts.recent_max,
    evaluating: !!streaming && alertSettings.notifications !== 'off',
    active: streaming && alertSettings.notifications !== 'off' ? engine.held() : [],
    warnings: [],
    tones: clone(data.alerts.tones ?? []),
    event_sounds: clone(data.alerts.event_sounds ?? []),
  });

  function frameAlerts(raw: Obj, t: number, atMs: number): L.TelemetryAlert[] {
    if (alertSettings.notifications === 'off') return [];
    const fired = engine.evaluate(rules(), raw, t, atMs).map((a) => shape(a, alertSettings));
    recent = [...fired.reverse(), ...recent].slice(0, data.alerts.recent_max);
    return fired;
  }

  /** `[bridge]`, off by default. No socket here: "listening" is only shown, as the host would. */
  let bridge: L.TelemetryBridgeSettings = { enabled: false, port: BRIDGE_DEFAULT_PORT };
  let bridgeListening: number | null = null;
  /** Key presses from the bridge, off and empty by default (no socket, so no press ever comes). */
  let bridgeKeys: L.TelemetryBridgeTriggers = { allow_triggers: false, approved: [] };
  function bridgeStatus(): L.TelemetryBridgeStatus {
    const channelReady = status().channels.some((c) => c.offered && c.telemetry_line.state === 'set');
    const want = bridge.enabled && settings.enabled && channelReady ? bridge.port : null;
    if (want !== bridgeListening) {
      if (bridgeListening !== null) ctx.log(`Telemetry bridge: stopped (127.0.0.1:${bridgeListening})`, null);
      if (want !== null) ctx.log(`Telemetry bridge: listening on 127.0.0.1:${want}`, null);
      bridgeListening = want;
    }
    let state: L.TelemetryBridgeState = 'off';
    let detail: string | null = null;
    if (bridge.enabled && want !== null) state = 'listening';
    else if (bridge.enabled) {
      state = 'waiting';
      detail = settings.enabled ? 'Waiting for a game channel set up for Live telemetry.' : 'Waiting for Live telemetry to be turned on.';
    }
    return {
      settings: clone(bridge),
      default_port: BRIDGE_DEFAULT_PORT,
      state,
      listening_port: want,
      detail,
      streams: 0,
      triggers: clone(bridgeKeys),
      game_actions_on: triggersOn(),
      dangerous: [...data.actions.dangerous].sort(),
    };
  }

  const handlers: TelemetryHandlers = {
    telemetry_bridge_status: () => bridgeStatus(),
    telemetry_bridge_configure: ({ req }) => {
      if (!Number.isInteger(req.port) || req.port < 1024 || req.port > 65535) ctx.fail('invalid', 'Choose a bridge port from 1024 to 65535.');
      if (req.port === settings.port) ctx.fail('invalid', `Port ${req.port} is the one Live telemetry gives the game. Choose another port for the bridge.`);
      bridge = { enabled: req.enabled, port: req.port };
      return bridgeStatus();
    },
    telemetry_bridge_triggers: ({ req }) => {
      const bad = req.approved.find((a) => !data.actions.dangerous.includes(a));
      if (bad !== undefined) ctx.fail('invalid', `Only dangerous actions need approving; "${bad.slice(0, 64)}" is not one of them.`);
      const approved = [...new Set(req.approved)].sort();
      if (req.allow_triggers !== bridgeKeys.allow_triggers)
        ctx.log(`Telemetry bridge: key presses from programs on this PC ${req.allow_triggers ? 'allowed' : 'turned off'}`, null);
      if (approved.join() !== bridgeKeys.approved.join())
        ctx.log(`Telemetry bridge: dangerous actions approved: ${approved.length ? approved.join(', ') : 'none'}`, null);
      bridgeKeys = { allow_triggers: req.allow_triggers, approved };
      return bridgeStatus();
    },
    telemetry_status: () => status(),
    telemetry_configure: ({ req }) => {
      const s = req.settings;
      if (s.port < 1024 || s.port > 65535) ctx.fail('invalid', `port ${s.port} is below 1024; the game accepts 1024 to 65535`);
      if (s.enabled) {
        if (!req.target) ctx.fail('invalid', 'Pick the channel whose USER.cfg gets the telemetry line.');
        offered(req.target);
      }
      const none = { telemetry: false, triggers: false, displayinfo: false };
      const was = req.target ? (lines.get(key(req.target)) ?? none) : none;
      const was_record = settings.record;
      const readerChanged = s.gamelog !== settings.gamelog || s.people !== settings.people || s.sessions !== settings.sessions || s.missions !== settings.missions;
      // A port typed in Settings is a new choice: "Keep" was about the old one.
      if (s.port !== settings.port) keptOver = null;
      settings = clone(s);
      if (!s.enabled) {
        lines.clear();
        stop();
      } else if (readerChanged) {
        peopleCleared = false;
        sendGamelog();
      }
      const outcome = (on: boolean, had: boolean): L.LineOutcome => (on ? (had ? 'already-set' : 'written') : had ? 'reverted' : 'not-ours');
      let tl: L.TelemetryLineChange | null = null;
      let gl: L.TelemetryLineChange | null = null;
      let dl: L.TelemetryLineChange | null = null;
      if (req.target) {
        const now = { telemetry: s.enabled, triggers: s.enabled && s.triggers, displayinfo: s.enabled };
        lines.set(key(req.target), now);
        const c = base.channels[0]!;
        tl = { line: c.telemetry_line.line, outcome: outcome(now.telemetry, was.telemetry), value: null };
        gl = { line: c.triggers_line.line, outcome: outcome(now.triggers, was.triggers), value: null };
        dl = { line: c.displayinfo_line.line, outcome: outcome(now.displayinfo, was.displayinfo), value: null };
      }
      // "Record sessions" has its own command: a configure keeps it.
      settings.record = was_record;
      ctx.log(s.enabled ? `Live telemetry on (port ${s.port}, game actions ${s.triggers ? 'allowed' : 'off'})` : 'Live telemetry off; its USER.cfg lines were released', req.target?.channel ?? null);
      return { status: status(), telemetry_line: tl, triggers_line: gl, displayinfo_line: dl, warnings: [] };
    },
    telemetry_start: ({ req }) => {
      if (!settings.enabled) ctx.fail('invalid', 'Turn on Live telemetry under Settings > Add-ons > Live telemetry first.');
      offered(req);
      begin(`live ${req.install}/${req.channel}`);
      session++;
      const me = session;
      streaming = clone(req);
      sent = {};
      link = { state: 'connecting' };
      const t0 = Date.now();
      streamT0 = t0;
      let seq = 0;
      let started = false;
      engine.reset();
      peopleCleared = false;
      stopTimer = every(100, () => {
        if (me !== session) return;
        if (!started) {
          started = true;
          emit({ session: me, status: { state: 'connecting' }, frame: null, replay: null, alerts: [], gamelog: null, context: null });
          // The game closed: no frame comes, the reader still holds its last Game.log.
          link = data.holdLink ? clone(data.holdLink) : data.awayDemo === 'closed' ? { state: 'game_not_running' } : { state: 'connected' };
          emit({ session: me, status: clone(link), frame: null, replay: null, alerts: [], gamelog: null, context: null });
          sendGamelog();
          return;
        }
        if (data.awayDemo === 'closed' || data.holdLink) return;
        if (data.freezeAfterS != null && Date.now() - t0 > data.freezeAfterS * 1000) return;
        seq += 2;
        const t = (Date.now() - t0) / 1000;
        const f = mockFrame(template, seq, t, st);
        let context = clone(data.frame.context ?? null);
        if (data.awayDemo === 'menu' || data.awayDemo === 'loading') {
          // At the menu or loading: the game says so and there is no ship or body.
          delete f.raw.vehicle;
          delete f.raw.actor;
          put(f.raw, 'game.state', data.awayDemo === 'menu' ? 'GAME_STATE_FRONT_END' : 'GAME_STATE_LOADING');
          f.snapshot = snapshotFromRaw(f.raw);
          if (context) context = { mode: data.awayDemo, vehicle_type: null, ship: null, master: null, since: Math.round(t0 / 1000) - 300 };
        } else if (data.contextDemo) {
          const { step, from } = contextStepAt(data.contextDemo, t);
          context = applyContextDemo(f, step, Math.round(t0 / 1000 + from));
        }
        if (data.seatDemo && context && (context.mode === 'pilot' || context.mode === 'gunner' || context.mode === 'crew')) {
          // The frame names a seat of that kind too (the cockpit's "Pilot · Flight" line reads it).
          put(f.raw, 'actor.state.crew_role', `ACTOR_CREW_ROLE_${data.seatDemo.toUpperCase()}`);
          put(f.raw, 'actor.state.seat_name', SEAT_NAME[data.seatDemo]);
          f.snapshot = snapshotFromRaw(f.raw);
          context = { ...context, mode: data.seatDemo };
        }
        if (data.qtDemo && f.raw.vehicle) applyQtDemo(f, data.qtDemo, t);
        if (data.hitDemo && f.raw.vehicle) applyHitDemo(f, t);
        if (data.gunsDemo && f.raw.vehicle) f.guns = longGuns(data.gunsDemo);
        took(me, f, req.channel);
        emit({ session: me, status: null, frame: f, replay: null, alerts: frameAlerts(f.raw, t, f.received_ms), gamelog: null, context });
      });
      return status();
    },
    telemetry_stop: () => {
      typedPass = false;
      stop();
      return status();
    },
    // One mock per page, so one window: its release is the last one out and stops.
    telemetry_release: () => {
      stop();
      return status();
    },
    // In a browser: the display page in a popup (its own mock and synthetic stream); in tests
    // and headless renders, where no popup opens, it stays closed.
    telemetry_display_open: ({ req, slot = 1, place = false }) => {
      const was = displayOf(slot);
      if (was && !place) {
        was.win.focus();
        return displayStatus(slot);
      }
      const win = was?.win ?? ctx.openDisplay?.(req, slot) ?? null;
      if (!win) return tellDisplay(slot);
      const name = req.on?.name ?? req.monitor;
      const frame = req.frame ?? (req.width !== null || req.height !== null ? 'borderless' : 'windowed');
      const { x, y } = req;
      const monitor = MONITORS.find((m) => m.name === name && (!req.on || (m.x === req.on.x && m.y === req.on.y))) ?? MONITORS.find((m) => x !== null && y !== null && x >= m.x && x < m.x + m.width && y >= m.y && y < m.y + m.height) ?? MONITORS[0]!;
      displays.set(slot, { win, mode: req.fullscreen ? 'fullscreen' : frame, monitor });
      return tellDisplay(slot);
    },
    telemetry_display_close: ({ slot = 1 }) => {
      displays.get(slot)?.win.close();
      displays.delete(slot);
      return tellDisplay(slot);
    },
    telemetry_display_status: ({ slot = 1 }) => displayStatus(slot),
    telemetry_display_windows: () =>
      DISPLAY_SLOTS.flatMap((slot) => {
        const d = displayOf(slot);
        return d ? [{ slot, mode: d.mode, monitor: d.monitor }] : [];
      }),
    telemetry_display_mode: ({ req, slot = 1 }) => {
      const d = displayOf(slot);
      if (!d) return displayStatus(slot);
      d.mode = req.mode;
      return tellDisplay(slot);
    },
    telemetry_display_monitors: () => ({ monitors: clone(MONITORS), can_place: ctx.wayland !== true }),
    telemetry_actions: () => ({ ...clone(data.actions), triggers_active: triggersOn(), source: streaming ? 'mock' : 'none', actions: streaming ? clone(data.actions.actions) : [] }),
    telemetry_trigger: ({ req }) => {
      const refuse = (reason: L.RefusalReason, message: string): L.TelemetryTriggerResult => ({ action: req.action, outcome: null, refused: { reason, message }, error: null });
      if (!triggersOn()) return refuse('disabled', 'game action triggers are off');
      if (!streaming) return { action: req.action, outcome: null, refused: null, error: 'live telemetry is not running; open the Live telemetry page' };
      if (!validActionName(req.action)) return refuse('invalid_name', 'action names are 1-64 characters of a-z, 0-9 and _');
      if (req.hold_ms !== null && (req.hold_ms < 1 || req.hold_ms > 10_000)) return refuse('invalid_hold', 'a hold is 1-10000 ms');
      const a = data.actions.actions.find((x) => x.action_name === req.action);
      if (!a) return refuse('not_listed', 'the game does not list this action as triggerable');
      if (req.hold_ms !== null && !a.holdable) return refuse('hold_not_allowed', 'this action cannot be held');
      if (data.actions.dangerous.includes(req.action) && !req.confirmed) return refuse('needs_confirm', 'this action needs a confirmation');
      const now = Date.now();
      if (now - (lastPress.get(req.action) ?? -Infinity) < 1000) return refuse('debounced', 'pressed too soon after the last press');
      lastPress.set(req.action, now);
      for (const [k, toggle, on, off] of TOGGLES) {
        if (req.action === toggle) st[k] = !st[k];
        else if (req.action === on) st[k] = true;
        else if (req.action === off) st[k] = false;
      }
      if (replay === null) sent = lastSent(sent, req.action);
      ctx.log(`Game action ${req.action}: OK`, null);
      return { action: req.action, outcome: { status: 'OK', message: 'mock: accepted' }, refused: null, error: null };
    },
    telemetry_history: ({ req }) => history.since(req.epoch, req.since_ms),
    telemetry_record: ({ req }) => {
      settings.record = req.on;
      if (!req.on) recording = null;
      ctx.log(`Live telemetry: Record sessions ${req.on ? 'on' : 'off'}`, null);
      return status();
    },
    telemetry_passphrase: ({ req }) => {
      if (!streaming) ctx.fail('invalid', 'Start Live telemetry for a channel first, then type the passphrase.');
      if (req.value !== null) {
        const v = req.value.trim();
        if (!v) ctx.fail('invalid', 'Not used: the passphrase is empty.');
        if (!/^[\x20-\x7e]+$/.test(v)) ctx.fail('invalid', 'Not used: the passphrase may hold printable ASCII characters only (letters, digits, spaces and symbols on a US keyboard).');
        if (v.length > 128) ctx.fail('invalid', 'Not used: the passphrase is longer than 128 characters.');
      }
      typedPass = req.value !== null;
      const k = key(streaming!);
      if (req.value !== null && rememberOn) {
        rememberedFor.add(k);
        ctx.log('Live telemetry: passphrase remembered on this PC (in the system keyring)', null);
      } else if (req.value === null && rememberedFor.delete(k)) {
        ctx.log('Live telemetry: remembered passphrase forgotten', null);
      }
      return status();
    },
    telemetry_passphrase_remember: ({ req }) => {
      if (req.on) {
        if (!rememberOn) ctx.log('Live telemetry: Remember passphrase on this PC turned on', null);
        rememberOn = true;
        if (streaming && typedPass) rememberedFor.add(key(streaming));
      } else {
        if (rememberOn) ctx.log('Live telemetry: Remember passphrase on this PC turned off', null);
        rememberOn = false;
        rememberedFor.clear();
      }
      return status();
    },
    telemetry_passphrase_forget: () => {
      rememberedFor.clear();
      ctx.log('Live telemetry: remembered passphrase forgotten', null);
      return status();
    },
    telemetry_port_choice: ({ req }) => {
      if (req.log_port < 1024 || req.log_port > 65535) ctx.fail('invalid', `Port ${req.log_port} is not one the game can use (1024 to 65535).`);
      if (req.choice === 'use_log') {
        ctx.log(`Live telemetry: port ${req.log_port} from the game's log saved to Settings (was ${settings.port})`, null);
        settings.port = req.log_port;
        keptOver = null;
      } else {
        if (!portIsChoice(settings.port) || settings.port === req.log_port) ctx.fail('invalid', "Settings holds no port of your own to keep; the game's log port is used.");
        keptOver = req.log_port;
        ctx.log(`Live telemetry: keeping port ${settings.port} from Settings over port ${req.log_port} from the game's log`, null);
      }
      return status();
    },
    telemetry_recordings: () => recordingsView(),
    telemetry_recording_delete: ({ req }) => {
      if (replay?.state.name === req.name) ctx.fail('busy', 'This recording is playing; stop the replay first.');
      if (recording?.name === req.name) ctx.fail('busy', 'This recording is being written; stop the stream first.');
      if (!recordings.some((r) => r.name === req.name)) ctx.fail('busy', `No recording ${req.name}`);
      recordings = recordings.filter((r) => r.name !== req.name);
      return recordingsView();
    },
    telemetry_replay_start: ({ req }) => {
      if (!settings.enabled) ctx.fail('invalid', 'Turn on Live telemetry under Settings > Add-ons > Live telemetry first.');
      if (recording?.name === req.name) recording = null;
      const rec = recordings.find((r) => r.name === req.name) ?? ctx.fail('invalid', `No recording ${req.name}`);
      startReplay(rec);
      ctx.log(`Live telemetry: replaying ${req.name}`, null);
      return status();
    },
    telemetry_replay_control: ({ req }) => {
      const r = replay ?? ctx.fail('invalid', 'No replay is playing.');
      if (req.speed !== null) r.state.speed = Math.min(16, Math.max(0.25, Number.isNaN(req.speed) ? 1 : req.speed));
      if (req.seek_ms !== null) seek(r, Math.min(Math.max(0, req.seek_ms), r.state.duration_ms));
      if (req.playing !== null) {
        if (req.playing && r.state.ended) seek(r, 0);
        r.state.playing = req.playing;
      }
      emit({ session, status: null, frame: null, replay: clone(r.state), alerts: [], gamelog: null, context: null });
      return status();
    },
    telemetry_alerts: () => alertView(),
    telemetry_alerts_configure: ({ req }) => {
      for (const [id, o] of Object.entries(req.overrides)) {
        const d = data.alerts.rules.find((r) => r.id === id) ?? ctx.fail('invalid', `${id}: no such alert rule`);
        if (o.cooldown_s !== null && (o.cooldown_s < 0 || o.cooldown_s > 3600)) ctx.fail('invalid', `${id}: the cooldown is 0 to 3600 seconds, not ${o.cooldown_s}`);
        if ((o.value !== null || o.rearm !== null) && d.kind !== 'threshold') ctx.fail('invalid', `${id}: only a threshold rule has a value to change`);
        if (d.unit === 'fraction' && [o.value, o.rearm].some((x) => x !== null && (x < 0 || x > 1))) ctx.fail('invalid', `${id}: a fraction is 0 to 1 (0 to 100 %)`);
      }
      const snd = req.sounds;
      const tones = data.alerts.tones ?? [];
      // A pack id need only be well formed (one no longer bundled plays the rule's default), and only a rule may name one.
      // Bundled voice pack ids, or content pack ids (Settings -> Add-ons), as the Rust `valid_pack_ref`.
      const okPack = (p: string) => p !== SYSTEM_VOICE && (/^[a-z0-9_]{1,48}$/.test(p) || /^[a-z0-9][a-z0-9.-]{1,62}[a-z0-9]$/.test(p)) && !p.includes('..');
      const okChoice = (c: L.TelemetrySoundChoice, rule = false): boolean => {
        if (c.kind === 'silent' || c.kind === 'speech') return true;
        if (c.kind === 'file') return sounds.some((x) => x.file.id === c.file);
        if (c.kind === 'voice') return rule && okPack(c.pack);
        if (c.kind === 'pack_sound') return okPack(c.pack) && /^[a-z0-9_]{1,48}$/.test(c.sound);
        return tones.includes(c.tone) && (c.kind !== 'tone_voice' || (rule && okPack(c.pack)));
      };
      for (const [id, c] of [['info', snd.info], ['warn', snd.warn], ['critical', snd.critical]] as const) if (!okChoice(c)) ctx.fail('invalid', `${id}: no such sound`);
      for (const [id, c] of Object.entries(snd.rules)) if (!data.alerts.rules.some((r) => r.id === id) || !okChoice(c, true)) ctx.fail('invalid', `${id}: no such alert rule or sound`);
      for (const [kind, c] of Object.entries(snd.events)) if (!(data.alerts.event_sounds ?? []).some((e) => e.kind === kind) || !okChoice(c)) ctx.fail('invalid', `${kind}: no such Game.log event or sound`);
      for (const sev of ['info', 'warn', 'critical'] as const) if (snd.stream[sev] && !okChoice(snd.stream[sev])) ctx.fail('invalid', `stream ${sev}: no such sound`);
      for (const [id, c] of Object.entries(snd.stream.rules)) if (!data.alerts.rules.some((r) => r.id === id) || (c && !okChoice(c, true))) ctx.fail('invalid', `stream ${id}: no such alert rule or sound`);
      if (snd.voice !== null && snd.voice !== SYSTEM_VOICE && !voicePack(snd.voice) && !okPack(snd.voice)) ctx.fail('invalid', `${snd.voice}: no such voice`);
      if (req.notifications !== alertSettings.notifications) ctx.log(`Live telemetry notifications: ${req.notifications}`, null);
      if (alertSettings.notifications === 'off' && req.notifications !== 'off') engine.reset();
      alertSettings = clone(req);
      return alertView();
    },
    telemetry_alerts_mute: ({ req }) => {
      const only = req.critical_only ?? null;
      alertSettings = { ...alertSettings, notifications: only !== null && !req.muted ? 'in_app_sound' : alertSettings.notifications, sounds: { ...alertSettings.sounds, muted: req.muted, critical_only: only ?? alertSettings.sounds.critical_only } };
      return alertView();
    },
    telemetry_alert_test: ({ req }) => {
      if (alertSettings.notifications === 'off') ctx.fail('invalid', 'Turn on Notifications under Settings > Add-ons > Live telemetry > Alerts and sounds first.');
      if (req.rule.startsWith('event:')) {
        const e = (data.alerts.event_sounds ?? []).find((x) => `event:${x.kind}` === req.rule) ?? ctx.fail('not-found', `No Game.log event ${req.rule.slice(6)}`);
        return shape({ rule: req.rule, severity: 'info', text: `TEST: ${e.label}`, speech: null, sound: null, value: null, at_ms: Date.now(), test: true, plan: null, pc_sound: false, sound_only: true }, alertSettings);
      }
      const r = rules().find((x) => x.id === req.rule) ?? ctx.fail('not-found', `No alert rule ${req.rule}`);
      const a: L.TelemetryAlert = { rule: r.id, severity: r.severity, text: `TEST: ${renderAlert(r.message, r.threshold)}`, speech: r.speech ? renderAlert(r.speech, r.threshold) : null, sound: r.sound, value: r.threshold, at_ms: Date.now(), test: true, plan: null, pc_sound: false, sound_only: false };
      return shape(a, alertSettings);
    },
    telemetry_sounds: () => soundView(),
    telemetry_sound_import: async () => {
      if (sounds.length >= 32) ctx.fail('invalid', 'The library holds 32 sounds at most. Delete one first.');
      const n = sounds.length + 1;
      const bytes = synthWav(200 + 100 * n);
      const digest = new Uint8Array(await crypto.subtle.digest('SHA-256', bytes));
      const sha256 = [...digest].map((x) => x.toString(16).padStart(2, '0')).join('');
      sounds = [...sounds, { file: { id: sha256.slice(0, 16), name: `Mock beep ${n}`, format: 'wav', bytes: bytes.length, duration_ms: 200 + 100 * n, sha256 }, bytes }];
      return soundView();
    },
    telemetry_sound_rename: ({ req }) => {
      const x = sounds.find((s) => s.file.id === req.id) ?? ctx.fail('not-found', `No sound ${req.id}`);
      const name = req.name.trim().slice(0, 60);
      if (!name) ctx.fail('invalid', 'A name is needed.');
      x.file = { ...x.file, name };
      return soundView();
    },
    telemetry_sound_delete: ({ req }) => {
      if (!sounds.some((s) => s.file.id === req.id)) ctx.fail('not-found', `No sound ${req.id}`);
      sounds = sounds.filter((s) => s.file.id !== req.id);
      // Every choice naming it falls back (the Rust `forget_file`).
      const s = clone(alertSettings.sounds);
      for (const sev of ['info', 'warn', 'critical'] as const) {
        const c = s[sev];
        if (c.kind === 'file' && c.file === req.id) s[sev] = { kind: 'tone', tone: sev };
      }
      for (const m of [s.rules, s.events]) for (const [k, c] of Object.entries(m)) if (c.kind === 'file' && c.file === req.id) delete m[k];
      const named = (c: L.TelemetrySoundChoice | null) => c?.kind === 'file' && c.file === req.id;
      for (const sev of ['info', 'warn', 'critical'] as const) if (named(s.stream[sev])) s.stream[sev] = { kind: 'tone', tone: sev };
      for (const [k, c] of Object.entries(s.stream.rules)) if (named(c)) s.stream.rules[k] = null;
      alertSettings = { ...alertSettings, sounds: s };
      return soundView();
    },
    telemetry_sound_data: ({ req }) => {
      const x = sounds.find((s) => s.file.id === req.id) ?? ctx.fail('not-found', `No sound ${req.id}`);
      return { id: x.file.id, mime: 'audio/wav', data: b64(x.bytes) };
    },
    telemetry_log_watches: () => logWatches(),
    telemetry_log_watch_save: ({ req }) => {
      const w = { ...req, name: req.name.trim(), pattern: req.pattern.trim() };
      const bad = !w.name || w.name.length > 40 ? 'Give the watch a name of 1 to 40 characters.' : !(w.active_s >= 1 && w.active_s <= 3600) ? '"Active for" is 1 to 3600 seconds.' : patternProblem(w.pattern, logWatches());
      if (bad || !(w.slot >= 1 && w.slot <= 8)) ctx.fail('invalid', bad ?? 'A watch is number 1 to 8.');
      watches = [...watches.filter((x) => x.slot !== w.slot), w].sort((a, b) => a.slot - b.slot);
      return logWatches();
    },
    telemetry_log_watch_remove: ({ req }) => {
      watches = watches.filter((x) => x.slot !== req.slot);
      return logWatches();
    },
    telemetry_log_watch_test: ({ req }) => {
      const bad = patternProblem(req.pattern, logWatches());
      if (bad) ctx.fail('invalid', bad);
      const parts = req.pattern.trim().split('*').filter(Boolean);
      const hits = MOCK_LOG.filter((l) => {
        let at = 0;
        return parts.every((p) => {
          const i = l.indexOf(p, at);
          at = i + p.length;
          return i >= 0;
        });
      });
      const t = (i: number) => Date.now() - (hits.length - i) * 60_000;
      return { found: true, matched: hits.length, first_ms: hits.length ? t(0) : null, last_ms: hits.length ? t(hits.length - 1) : null, lines: hits.map((text, i) => ({ t_ms: t(i), text })).reverse().slice(0, 5) };
    },
    telemetry_gamelog: () => gamelogView(),
    telemetry_sessions: () => clone(sessions),
    telemetry_usage: () => clone(usage),
    telemetry_sessions_clear: () => {
      sessions = { ...sessions, items: [], revision: sessions.revision + 1 };
      // The long-term totals go with it and count again from now.
      usage = { ...usage, usage: emptyUsage(Date.now()), revision: usage.revision + 1 };
      ctx.log('Live telemetry: session history cleared', null);
      return clone(sessions);
    },
    telemetry_missions: () => missionsView(),
    telemetry_mission_history: () => {
      missionsView();
      return clone(missionHistory);
    },
    telemetry_mission_history_clear: () => {
      missionHistory = { ...missionHistory, items: [], revision: missionHistory.revision + 1, cleared_ms: Date.now() };
      ctx.log('Live telemetry: mission history cleared', null);
      return clone(missionHistory);
    },
    telemetry_mission_cooldowns: () => {
      if (!missionsView()) return null;
      const v = clone(data.missionCooldowns ?? { items: [], gamedata_timers: 0, config_timers: 0, observed_min_samples: 3, farm: { session: null, rows: [], quiet: false } });
      const m = (x: number | null) => (x === null ? null : x + missionsShift);
      for (const c of v.items) {
        c.last_end_ms += missionsShift;
        c.earliest_ms = m(c.earliest_ms);
        c.latest_ms = m(c.latest_ms);
      }
      const f = v.farm;
      if (f.session) f.session.start_ms += missionsShift;
      for (const r of f.rows) {
        r.running_since_ms = m(r.running_since_ms);
        r.last_end_ms = m(r.last_end_ms);
        r.earliest_ms = m(r.earliest_ms);
        r.latest_ms = m(r.latest_ms);
        for (const x of r.last_runs) x.ended_ms += missionsShift;
      }
      // Only rows whose run is still in the history (a Clear empties the list and the farm too).
      const kept = new Set(missionHistory.items.map((r) => r.key));
      v.items = v.items.filter((c) => kept.has(c.key));
      if (kept.size === 0 || missionsDemo === 'empty') v.farm = { session: null, rows: [], quiet: f.quiet };
      if (missionsDemo === 'quiet') v.farm.quiet = true;
      return v;
    },
    telemetry_people_clear: () => {
      if (!gamelogView()) return null;
      peopleCleared = true;
      return gamelogView();
    },
    // The bus's values while the mock streams (mock-signals.ts); NO DATA otherwise.
    telemetry_signals: () => {
      const t = streamT0 === null ? 0 : (Date.now() - streamT0) / 1000;
      const step = data.contextDemo ? contextStepAt(data.contextDemo, t).step : 'ship';
      signalSeq += 1;
      return mockSignals({ streaming: streaming !== null || replay !== null, replay: replay !== null, t, step, lights: st.lights, gear: st.gear, shields: st.shields, sent, now: Date.now(), seq: signalSeq, watches: watches.map((w) => w.slot), guns: data.gunsDemo, position: data.position, seat: data.seatDemo ?? undefined });
    },
    telemetry_control_states: () => {
      const base = data.controlStates;
      const LIVE: Record<string, [keyof MockState, string, string]> = { lights: ['lights', 'ON', 'OFF'], gear: ['gear', 'DOWN', 'UP'], power_shields: ['shields', 'ON', 'OFF'] };
      const pressed = (c: L.TelemetryControlState): L.TelemetryControlState => {
        const l = LIVE[c.group];
        if (!l || c.on === null) return c;
        const on = st[l[0]];
        // The sample tells an off-action (lit while off) from a toggle or on-action (lit while on).
        const offAction = c.lit !== c.on;
        const lit = offAction ? !on : on;
        const caution = c.group === 'gear' ? on : c.group === 'power_shields' ? !on : false;
        return { ...c, on, text: on ? l[1] : l[2], lit, caution, tone: caution ? 'caution' : lit ? 'lit' : 'muted' };
      };
      if (!base) return { controls: [], groups: [], frame_age_s: null, stale: true, caps_known: false };
      // A replay's frame never goes stale while it runs (paused or ended too): age 0, as the host.
      if (replay !== null) return { ...clone(base), frame_age_s: 0, stale: false };
      // Lights, gear and shields follow the mock's own presses (TOGGLES), so a press shows its
      // state change and the buttons learn both labels; the rest stays the sample's.
      // On foot (the context demo): the ship's switches read NO SHIP, as the game says them.
      const onFoot = !!data.contextDemo && streamT0 !== null && contextStepAt(data.contextDemo, (Date.now() - streamT0) / 1000).step === 'foot';
      const noShip = (c: L.TelemetryControlState): L.TelemetryControlState =>
        c.group === 'operator' || c.group === 'operator_guns' ? c : { ...c, text: 'NO SHIP', tone: 'na', on: null, lit: false, caution: false, available: false, reason: 'no ship' };
      if (streaming !== null) return { ...clone(base), controls: base.controls.map(pressed).map((c) => (onFoot ? noShip(c) : c)), frame_age_s: 0.4, stale: false };
      const noData = (c: L.TelemetryControlState): L.TelemetryControlState => ({
        ...c, text: 'NO DATA', tone: 'na', on: null, lit: false, caution: false, available: false, reason: 'no data',
      });
      return { ...clone(base), controls: base.controls.map(noData), frame_age_s: null, stale: true, caps_known: false };
    },
  };

  return {
    handlers,
    onTelemetry(cb: (e: L.TelemetryEvent) => void): () => void {
      listeners.add(cb);
      return () => listeners.delete(cb);
    },
    onDisplay(cb: (e: L.DisplayStatus) => void): () => void {
      displayListeners.add(cb);
      return () => displayListeners.delete(cb);
    },
  };
}
