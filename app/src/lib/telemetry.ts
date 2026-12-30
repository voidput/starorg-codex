/**
 * Live telemetry screen logic (experimental; docs/plans/specs/live-telemetry.md), kept out of
 * the components so node can test it. The panels follow sc-telemetry's dashboard
 * (`sctelemetry/static/index.html`, same owner, MIT) in this app's own style: status, pilot
 * vitals, ship, shields, systems and annunciators, actions, raw frame.
 *
 * Frames come at most 10 a second. Everything here is a cheap pure function over one frame,
 * so a panel re-renders only the numbers that changed.
 */
import type { ContextMode, CvarState, GameLogEvent, GameLogEventKind, GameLogPerson, GameLogView, LeftReason, LinkStatus, PersonRelation, TelemetryActor, TelemetryCountermeasures, TelemetryHistory, TelemetryContext, TelemetryJson, TelemetryLamp, TelemetryLampLevel, TelemetryPerf, TelemetryPlace, TelemetryQuantum, TelemetryQuantumState, TelemetryRecording, TelemetrySeriesKey, TelemetrySnapshot, TelemetryShip, TelemetryStint, TriggerableAction } from './contract/telemetry';
import type { StatusTone } from './format';
import type { TelemetryControlGroup, TelemetryControlState, TelemetryControlStates, TelemetryControlTone, TelemetryDiscovery, TelemetryPassphraseMemory, TelemetryPortNotice } from './contract/telemetry';

/** The Live telemetry screen's and its Settings section's privacy line (docs/privacy.md). */
export const TELEMETRY_LOCAL = "Live data comes from your own game on this PC, through the game's local telemetry API new in 5.0. Nothing leaves this PC.";
/** The matching line of the Game.log panels (Events, People, Sessions, the shard history). */
export const GAMELOG_LOCAL = "Read from the game's own log file on this PC. Nothing leaves this PC.";
/** [`TELEMETRY_LOCAL`] while LAN view listens (`lanSharing`, lib/lanView.ts): paired devices see the data too. */
export const TELEMETRY_LAN = "Live data comes from your own game on this PC, through the game's local telemetry API new in 5.0. LAN view is on: paired devices on your network can view the live data, and nothing else leaves this PC.";
/** [`GAMELOG_LOCAL`] while LAN view listens, for what a paired device is served (Game.log events, missions, the shard history; never People). */
export const GAMELOG_LAN = "Read from the game's own log file on this PC. LAN view is on: paired devices on your network can view it, and nothing else leaves this PC.";

/** The privacy line of a Game.log part that LAN view serves (Game.log events, missions, the shard history; People are withheld and keep [`GAMELOG_LOCAL`]). */
export const gamelogNote = (lanOn: boolean): string => (lanOn ? GAMELOG_LAN : GAMELOG_LOCAL);

/**
 * The Live telemetry page's privacy note: where the live data goes. `relay`: `sharingNote`
 * (lib/relay.ts; `local` in a build without the relay); `lanOn`: LAN view listens
 * (`lanSharing`, lib/lanView.ts). Never says "nothing leaves" of data that does.
 */
export function liveNote(relay: 'local' | 'sharing' | 'nothing_chosen', relayHost: string | null, lanOn: boolean): string {
  const lan = 'LAN view is on: paired devices on your network can view the live data';
  if (relay === 'sharing') {
    const head = `Live data comes from your own game on this PC. Relay sharing is on: the kinds of data you chose under Relay settings go to ${relayHost || 'your relay'}`;
    return lanOn ? `${head}. ${lan}. Nothing else leaves this PC.` : `${head}, and nothing else leaves this PC.`;
  }
  if (relay === 'nothing_chosen') {
    const head = 'Live data comes from your own game on this PC. Relay sharing is on, but no kind of data is chosen yet';
    return lanOn ? `${head}. ${lan}, and nothing else leaves this PC.` : `${head}, so nothing leaves this PC.`;
  }
  return lanOn ? TELEMETRY_LAN : TELEMETRY_LOCAL;
}

type Obj = { [k: string]: TelemetryJson };

/** The value at a dotted path (`vehicle.state.lights_enabled`), or undefined. */
export function at(raw: TelemetryJson | undefined, path: string): TelemetryJson | undefined {
  let v: TelemetryJson | undefined = raw;
  for (const k of path.split('.')) {
    if (v === null || typeof v !== 'object' || Array.isArray(v)) return undefined;
    v = (v as Obj)[k];
  }
  return v;
}

/** server.py `_num`: a finite number, not the FLT_MAX "no body" sentinel, 4 decimals. */
function numAt(raw: TelemetryJson | undefined, path: string): number | null {
  const v = path ? at(raw, path) : raw;
  if (typeof v !== 'number' || !Number.isFinite(v) || Math.abs(v) > 1e30) return null;
  return Math.round(v * 10_000) / 10_000;
}

function textAt(raw: TelemetryJson | undefined, path: string): string | null {
  const v = at(raw, path);
  return typeof v === 'string' && v !== '' ? v : null;
}

function enumAt(raw: TelemetryJson | undefined, path: string, prefix: string): string | null {
  const s = textAt(raw, path);
  return s === null ? null : s.startsWith(prefix) ? s.slice(prefix.length) : s;
}

/** Rust's `f64::round` (half away from zero). */
const roundAway = (x: number) => Math.sign(x) * Math.round(Math.abs(x));
const roundTo = (x: number, digits: number) => roundAway(x * 10 ** digits) / 10 ** digits;

function isObj(v: TelemetryJson | undefined): v is Obj {
  return v !== null && v !== undefined && typeof v === 'object' && !Array.isArray(v);
}

/** The enum name after `prefix`, or '' (the Rust `tail`). */
function tailAt(raw: TelemetryJson | undefined, path: string, prefix: string): string {
  const v = at(raw, path);
  return typeof v === 'string' && v.startsWith(prefix) ? v.slice(prefix.length) : '';
}

function boolAt(raw: TelemetryJson | undefined, path: string): boolean | null {
  const v = at(raw, path);
  return typeof v === 'boolean' ? v : null;
}

/** Whitespace folded to single spaces, at most `max` characters; null when empty. */
function foldedAt(raw: TelemetryJson | undefined, path: string, max: number): string | null {
  const v = at(raw, path);
  if (typeof v !== 'string') return null;
  const s = Array.from(v.split(/\s+/).filter(Boolean).join(' ')).slice(0, max).join('');
  return s === '' ? null : s;
}

/** A count: a finite number at or above 0, rounded (the Rust `count`). */
function countAt(raw: TelemetryJson | undefined, path: string): number | null {
  const v = at(raw, path);
  return typeof v === 'number' && Number.isFinite(v) && v >= 0 && v <= 4_294_967_295 ? Math.round(v) : null;
}

/** `current / max` clamped 0..1, 3 decimals; max missing or 0 is null. */
function gaugeAt(raw: TelemetryJson | undefined, path: string): number | null {
  const g = at(raw, path);
  const cur = numAt(g, 'current');
  const max = numAt(g, 'max');
  if (cur === null || max === null || max === 0) return null;
  return Math.round(Math.min(1, Math.max(0, cur / max)) * 1000) / 1000;
}

/** The annunciator keys, in cockpit order (Rust `LAMP_KEYS`). */
export const LAMP_KEYS = ['pwr', 'wpn', 'thr', 'shld', 'cool', 'qdrv', 'radr', 'prox', 'hit', 'misl'] as const;
/** The power switches, in order (Rust `POWER_KEYS`). */
export const POWER_KEYS = ['powerplants', 'engines', 'weapons', 'coolers', 'life_support', 'sensors', 'shield_generators', 'shield_emitters', 'gravity_generators'] as const;

/** An annunciator enum name as a level and whether it flashes (Rust `lamp_level`). */
export function lampLevel(raw: string): { level: TelemetryLampLevel; flashing: boolean } {
  const v = raw.startsWith('ANNUNCIATOR_STATE_') ? raw.slice('ANNUNCIATOR_STATE_'.length) : '';
  const level: TelemetryLampLevel = v === 'OFF' ? 'off' : v === 'NOMINAL' ? 'nominal' : v === 'MINOR_ON' || v === 'MINOR_FLASHING' ? 'minor' : v === 'MAJOR_ON' || v === 'MAJOR_FLASHING' ? 'major' : 'unknown';
  return { level, flashing: v.endsWith('_FLASHING') };
}

/** `TEST_Ship_100000000001` as `TEST_Ship` (the Rust `strip_entity_id`). */
function stripEntityId(s: string): string {
  const i = s.lastIndexOf('_');
  return i >= 0 && /^\d{6,}$/.test(s.slice(i + 1)) ? s.slice(0, i) : s;
}

/** The seat's name without the ship prefix, entity id and the word "Seat" (the Rust `seat_label`). */
export function seatLabel(raw: string, cls: string | null): string | null {
  let name = stripEntityId(raw);
  if (cls && name.length >= cls.length && name.slice(0, cls.length).toLowerCase() === cls.toLowerCase()) name = name.slice(cls.length);
  const s = Array.from(name.split('_').filter((w) => w !== '' && w.toLowerCase() !== 'seat').join(' ')).slice(0, 40).join('');
  return s === '' ? null : s;
}

const OPERATOR: Record<string, string> = { FLIGHT: 'flight', COMBAT: 'guns', QUANTUM_NAVIGATION: 'quantum', SCANNING: 'scan', MINING: 'mining', SALVAGE: 'salvage', REFUEL: 'refuel', MISSILE: 'missile', TURRET: 'turret', INACTIVE: 'inactive' };
const QT_STATE: Record<string, TelemetryQuantumState> = { OFF: 'off', IDLE: 'idle', ALIGNING: 'aligning', TRAVELING: 'traveling', COOLDOWN: 'cooldown' };
const VEHICLE_TYPE: Record<string, string> = { SPACESHIP: 'ship', GROUND: 'ground', GRAVLEV: 'gravlev', BOAT: 'boat' };

function actorOf(raw: Obj): TelemetryActor {
  const cls = at(raw, 'vehicle.state.class_name');
  const seat = textAt(raw, 'actor.state.seat_name');
  const loco = tailAt(raw, 'actor.state.locomotion', 'ACTOR_LOCOMOTION_STATE_');
  return {
    seat: seat === null ? null : seatLabel(seat, typeof cls === 'string' && cls !== '' ? cls : null),
    operator_mode: OPERATOR[tailAt(raw, 'actor.state.operator_mode', 'ACTOR_OPERATOR_MODE_')] ?? null,
    locomotion: loco !== '' && loco !== 'UNSPECIFIED' ? loco.toLowerCase() : null,
    crime_stat: countAt(raw, 'actor.state.crime_stat'),
  };
}

function placeOf(raw: Obj): TelemetryPlace | null {
  const loc = at(raw, 'actor.state.location');
  if (!isObj(loc)) return null;
  const h = loc.hierarchy;
  const path = Array.isArray(h) ? h.slice(0, 8).map((x) => foldedAt(x, 'display_name', 48)).filter((x): x is string => x !== null) : [];
  return { path, name: path.at(-1) ?? null, jurisdiction: foldedAt(loc, 'jurisdiction.display_name', 48), armistice: boolAt(loc, 'armistice_zone') };
}

function lampsOf(vs: Obj): TelemetryLamp[] {
  const ann = vs.annunciators;
  if (!isObj(ann)) return [];
  return LAMP_KEYS.filter((k) => k in ann).map((k) => {
    const v = ann[k];
    return { key: k, ...lampLevel(typeof v === 'string' ? v : '') };
  });
}

function countermeasuresOf(raw: Obj): TelemetryCountermeasures | null {
  const out: TelemetryCountermeasures = { decoy: null, noise: null };
  const list = at(raw, 'weapons.countermeasures');
  for (const c of Array.isArray(list) ? list : []) {
    const n = at(c, 'amount');
    if (typeof n !== 'number' || !Number.isFinite(n) || n < 0 || !Number.isInteger(n) || n > 4_294_967_295) continue;
    const kind = tailAt(c, 'type', 'COUNTERMEASURE_TYPE_');
    if (kind === 'DECOY') out.decoy = n;
    else if (kind === 'NOISE') out.noise = n;
  }
  return out.decoy !== null || out.noise !== null ? out : null;
}

function quantumOf(vs: Obj): TelemetryQuantum | null {
  const q = vs.quantum_travel;
  if (!isObj(q)) return null;
  const state = QT_STATE[tailAt(q, 'state', 'QUANTUM_TRAVEL_STATE_')];
  if (!state) return null;
  const ratio = (k: string) => Math.min(1, Math.max(0, numAt(q, k) ?? 0));
  const eta = numAt(q, 'eta_seconds');
  const dist = numAt(q, 'remaining_distance_m');
  return {
    state,
    spool: ratio('spool_ratio'),
    calibration: ratio('calibration_ratio'),
    destination: foldedAt(q, 'destination.display_name', 48),
    eta_s: eta === null || eta < 0 || eta > 4_294_967_295 ? null : roundAway(eta),
    distance_m: dist === null || dist < 0 ? null : roundAway(dist),
  };
}

/** `ptu_use1b_13248297_020` as `USE1B · 020` (the Rust `parse_shard`'s short form). */
export function shardShort(shard: string): string {
  const parts = shard.split('_');
  if (parts.length < 2) return shard.toUpperCase();
  const code = parts[1]!.toUpperCase();
  return parts.length >= 3 ? `${code} · ${parts.at(-1)}` : code;
}

/** `game.debug` (the Rust `ClientPerf::of`): null without the block; 0 or less is no value. Not yet seen in a real frame. */
function perfOf(raw: Obj): TelemetryPerf | null {
  const d = at(raw, 'game.debug');
  if (!isObj(d)) return null;
  const pos = (k: string) => {
    const v = numAt(d, k);
    return v === null || roundTo(v, 1) <= 0 ? null : roundTo(v, 1);
  };
  const shard = foldedAt(d, 'shard_id', 64);
  return { fps: pos('fps'), frame_time_ms: pos('frame_time_ms'), gpu_ms: pos('gpu_ms'), shard_id: shard, shard_short: shard === null ? null : shardShort(shard) };
}

/** The snapshot of a raw frame: the same rules as the Rust `Snapshot::from_json` (tests compare them on the samples). */
export function snapshotFromRaw(raw: Obj): TelemetrySnapshot {
  const vitals = {
    health: numAt(raw, 'actor.vitals.health.current'),
    oxygen: numAt(raw, 'actor.vitals.oxygen.current'),
    heart_rate: numAt(raw, 'actor.vitals.heart_rate'),
    body_temperature: numAt(raw, 'actor.vitals.body_temperature.current'),
    gravity: numAt(raw, 'actor.vitals.gravity'),
    hunger: gaugeAt(raw, 'actor.vitals.hunger'),
    thirst: gaugeAt(raw, 'actor.vitals.thirst'),
  };
  const actor = actorOf(raw);
  const place = placeOf(raw);
  const perf = perfOf(raw);
  const vs = at(raw, 'vehicle.state');
  if (!isObj(vs)) return { vitals, ship: null, actor, place, perf };
  const faces = at(vs, 'shields.faces');
  const lights = at(vs, 'lights_enabled');
  const altitude = numAt(vs, 'flight.instruments.altitude') ?? numAt(vs, 'flight.instruments.radar_altitude');
  const h = at(vs, 'flight.instruments.heading');
  const heading = typeof h === 'number' && Number.isFinite(h) && Math.abs(h) <= 1e30 && !(altitude === null && h === 0) ? ((roundAway(h) % 360) + 360) % 360 : null;
  const power = vs.power;
  const powerFlag = (k: string) => (isObj(power) && typeof power[k] === 'boolean' ? (power[k] as boolean) : null);
  const gPeak = numAt(vs, 'flight.instruments.g_meter.max');
  const ship: TelemetryShip = {
    name: textAt(vs, 'name'),
    class_name: textAt(vs, 'class_name'),
    speed: numAt(vs, 'flight.instruments.speed'),
    hydrogen_fuel: numAt(vs, 'flight.instruments.hydrogen_fuel'),
    quantum_fuel: numAt(vs, 'flight.instruments.quantum_fuel'),
    hull: numAt(vs, 'health'),
    shield: numAt(vs, 'shields.level'),
    shield_faces: Array.isArray(faces) ? faces.map((x) => numAt(x, '')).filter((x): x is number => x !== null) : [],
    g: numAt(vs, 'flight.instruments.g_meter.current'),
    boost: numAt(vs, 'flight.instruments.boost.reserves'),
    vsi: numAt(vs, 'flight.instruments.vertical_speed_indicator'),
    master_mode: enumAt(vs, 'master_mode.mode', 'VEHICLE_MASTER_MODE_'),
    gear: enumAt(vs, 'flight.state.gear', 'VEHICLE_COMPONENT_DEPLOYMENT_STATE_'),
    lights: typeof lights === 'boolean' ? lights : null,
    heading,
    altitude: altitude === null ? null : roundAway(altitude),
    g_peak: gPeak === null ? null : roundTo(gPeak, 1),
    g_safe: boolAt(vs, 'flight.settings.ifcs_g_safe.active'),
    vehicle_type: VEHICLE_TYPE[tailAt(vs, 'type', 'VEHICLE_TYPE_')] ?? null,
    lamps: lampsOf(vs),
    power_off: POWER_KEYS.filter((k) => powerFlag(k) === false),
    power_known: POWER_KEYS.some((k) => powerFlag(k) !== null),
    countermeasures: countermeasuresOf(raw),
    quantum: quantumOf(vs),
  };
  return { vitals, ship, actor, place, perf };
}

/** The connection as a badge: tone, short label and the sentence under it. */
export function linkView(l: LinkStatus, streaming: boolean): { tone: StatusTone; label: string; detail: string } {
  switch (l.state) {
    case 'connected':
      return { tone: 'success', label: 'Connected', detail: 'Reading the game. Frames start once you have spawned.' };
    case 'connecting':
      return { tone: 'info', label: 'Connecting', detail: 'Looking for the game on this computer…' };
    case 'game_not_running':
      return { tone: 'muted', label: 'Game not running', detail: "Nothing answers on the game's telemetry port yet. Start the game with the USER.cfg line set; this retries by itself." };
    case 'passphrase_refused':
      return { tone: 'warning', label: 'Passphrase refused', detail: passphraseHelp(l.tried) };
    case 'no_passphrase_yet':
      return { tone: 'warning', label: 'No passphrase yet', detail: NO_PASSPHRASE_YET };
    case 'unreachable':
      return { tone: 'warning', label: 'Unreachable', detail: `${l.reason}. Retrying.` };
    case 'no_schema':
      return { tone: 'destructive', label: 'No schema', detail: l.reason };
    default:
      return streaming ? { tone: 'muted', label: 'Stopped', detail: '' } : { tone: 'muted', label: 'Stopped', detail: 'Not reading the game.' };
  }
}

/** Short words for the game context ([`contextWord`]). */
const CONTEXT_WORD: Record<TelemetryContext['mode'], string> = {
  offline: 'Offline',
  loading: 'Loading',
  menu: 'Menu',
  onfoot: 'On foot',
  eva: 'EVA',
  pilot: 'Pilot',
  gunner: 'Gunner',
  crew: 'Crew',
};
const MASTER_WORD: Record<string, string> = { nav: 'NAV', scm: 'SCM', stealth: 'Stealth' };

/**
 * The game context as one short word for the status strip, with a longer hint (seat, ship
 * class, master mode). None without a context, or while the link is not connected (the link
 * badge says it then).
 */
export function contextWord(c: TelemetryContext | null, connected: boolean): { word: string; hint: string } | null {
  if (!c || !connected) return null;
  const word = CONTEXT_WORD[c.mode] ?? c.mode;
  const where = [c.ship ? shipLabel(c.ship) : null, c.master ? (MASTER_WORD[c.master] ?? c.master) : null].filter(Boolean).join(', ');
  return { word, hint: where ? `${word}: ${where}` : word };
}

// ---- Page layout: phase, status hero, warnings, cards or rows ------------------------------

/** What the Live screen shows as a whole, from the link and the frame. */
export type PagePhase = 'starting' | 'stopped' | 'waiting' | 'connecting' | 'refused' | 'no_passphrase' | 'unreachable' | 'no_schema' | 'no_frames' | 'replay_loading' | 'on_foot' | 'in_ship';

/** The game runs but has made no passphrase yet (first start). Never shows a value. */
export const NO_PASSPHRASE_YET =
  'The game is running but has not made its telemetry passphrase yet. Open Options > Comms in the game (it makes one there), or wait; this page retries by itself.';

/**
 * What to do when the game refuses the passphrase: the sources tried by name only (never a
 * value, a length or a fragment), where the player finds it in the game, and the manual entry.
 */
export function passphraseHelp(tried: readonly string[] | null | undefined): string {
  const names = Array.isArray(tried) ? tried.filter(Boolean) : [];
  const what = names.length ? `Tried: ${names.join(', ')}.` : 'No passphrase was found in USER.cfg or the game profile.';
  return `The game is running and refused the telemetry passphrase. ${what} The game shows it under Options > Comms: type it below (kept in memory until you stop, unless you turn on Remember passphrase on this PC). Restarting the game also saves it to the game profile, which this page reads by itself.`;
}

/** The small waiting diagnostics: where the page dials and why, the launcher variable, what Game.log says. Text only; never a passphrase. */
export function dialLines(d: TelemetryDiscovery | null | undefined): string[] {
  if (!d) return [];
  const out: string[] = [];
  if (d.dialling) out.push(`Dialling ${d.dialling}${d.dialling_from ? ` (${d.dialling_from})` : ''}.`);
  if (d.worked_with) out.push(`Passphrase that worked: ${d.worked_with}.`);
  if (d.launcher_var) out.push(d.launcher_var);
  for (const n of Array.isArray(d.notes) ? d.notes : []) out.push(n);
  for (const u of Array.isArray(d.unusable) ? d.unusable : []) out.push(`Passphrase in ${u}`);
  return out;
}

/** The port notice's words: the game's log names one port, Settings another (owner decision 2026-12-20). */
export function portNoticeText(n: TelemetryPortNotice): { title: string; detail: string; use: string; keep: string } {
  return {
    title: `Game is listening on port ${n.log_port} (from its log). Settings says ${n.settings_port}.`,
    detail: `This page uses ${n.log_port} until you choose. Use ${n.log_port} saves it in Settings and reconnects; Keep ${n.settings_port} dials ${n.settings_port} even while the game's log names ${n.log_port} (you are asked again if the game moves to another port).`,
    use: `Use ${n.log_port}`,
    keep: `Keep ${n.settings_port}`,
  };
}

/** Where a remembered passphrase is kept, in plain words (never a value). */
export function passphraseMemoryText(m: TelemetryPassphraseMemory | null | undefined): string {
  if (!m?.remember) return 'Off: a typed passphrase is kept in memory until you stop.';
  if (!m.saved) return 'On: the next passphrase you type is remembered on this PC once the game accepts it.';
  return m.store === 'file' ? 'Remembered in a private file in the app folder: this system has no keyring the app can use.' : 'Remembered in the system keyring.';
}

/**
 * The page phase: a frame wins while it is live (a replay, or the link connected), then replay,
 * then a first start, then the link. The store keeps the last frame when the link drops, so a
 * frame under any other link state is stale: the link's hero replaces it.
 */
export function pagePhase(s: { link: LinkStatus; running: boolean; starting: boolean; replay: boolean; hasFrame: boolean; inShip: boolean }): PagePhase {
  if (s.hasFrame && (s.replay || s.link.state === 'connected')) return s.inShip ? 'in_ship' : 'on_foot';
  if (s.replay) return 'replay_loading';
  if (s.starting && !s.running) return 'starting';
  switch (s.link.state) {
    case 'connected':
      return 'no_frames';
    case 'connecting':
      return 'connecting';
    case 'game_not_running':
      return 'waiting';
    case 'passphrase_refused':
      return 'refused';
    case 'no_passphrase_yet':
      return 'no_passphrase';
    case 'unreachable':
      return 'unreachable';
    case 'no_schema':
      return 'no_schema';
    default:
      return 'stopped';
  }
}

/** One row of the hero's setup list. Its state is also told by icon and text, never by colour alone. */
export interface HeroStep {
  id: 'line' | 'game' | 'spawn';
  label: string;
  text: string;
  state: 'done' | 'now' | 'todo' | 'problem';
}

/** The hero's titles for the two passphrase answers (the display window names them too, display.ts `displayWhy`). */
export const PASSPHRASE_REFUSED = 'The game refused the passphrase';
export const PASSPHRASE_NONE = 'The game has no passphrase yet';

/** The cockpit hero while there is no frame: tone, title, one sentence, at most one button, the steps. */
export interface StatusHero {
  tone: StatusTone;
  title: string;
  detail: string;
  action: 'start' | 'settings' | null;
  steps: HeroStep[];
}

/**
 * The hero for a phase without a frame (null for `on_foot` / `in_ship`). `lineState` is the
 * channel's USER.cfg telemetry line (null: not known); `reason` the link's, when it has one.
 * Once connected the line evidently works, so it shows done whatever the file says.
 */
/**
 * The hero for the page phase. `displayinfo`: the optional displayinfo line's state; while
 * waiting for the game with the telemetry line set, a missing one (not the user's own other
 * value) is named with the Settings button, before the game starts and reads USER.cfg.
 */
export function statusHero(phase: PagePhase, lineState: CvarState | null, reason?: string, displayinfo?: CvarState | null, gameProcess?: boolean): StatusHero | null {
  if (phase === 'on_foot' || phase === 'in_ship') return null;
  if (phase === 'replay_loading') return { tone: 'info', title: 'Loading the recording', detail: '', action: null, steps: [] };
  const connected = phase === 'no_frames';
  // A refusal is an answer: the game runs and read the USER.cfg line.
  const answered = connected || phase === 'refused' || phase === 'no_passphrase';
  // The app sees the game's process, but its telemetry service does not answer (yet).
  const silent = !answered && !!gameProcess && (phase === 'waiting' || phase === 'connecting' || phase === 'unreachable');
  const lineMissing = lineState !== null && lineState !== 'set';
  const line: HeroStep = answered
    ? { id: 'line', label: 'USER.cfg line', text: lineState === 'set' ? 'set' : 'working', state: 'done' }
    : lineState === null
      ? { id: 'line', label: 'USER.cfg line', text: 'not known', state: 'todo' }
      : lineState === 'set'
        ? { id: 'line', label: 'USER.cfg line', text: 'set', state: 'done' }
        : { id: 'line', label: 'USER.cfg line', text: 'missing', state: 'problem' };
  const gameNow = phase === 'connecting' || phase === 'unreachable' || (phase === 'waiting' && !lineMissing);
  const game: HeroStep = answered || silent
    ? { id: 'game', label: 'Game running', text: 'running', state: 'done' }
    : { id: 'game', label: 'Game running', text: 'not yet', state: gameNow ? 'now' : 'todo' };
  const spawn: HeroStep = { id: 'spawn', label: 'Spawned', text: 'not yet', state: connected ? 'now' : 'todo' };
  const steps = [line, game, spawn];
  const why = reason ?? '';
  if (silent && !lineMissing)
    return {
      tone: 'warning',
      title: 'The game runs but its telemetry service does not answer',
      detail: `${why ? `${why}. ` : ''}It can take until the main menu. If it stays, see the notes below; this page retries by itself.`,
      action: null,
      steps,
    };
  switch (phase) {
    case 'starting':
      return { tone: 'info', title: "Reading the game's schema", detail: 'The first start of a build takes a few seconds.', action: null, steps };
    case 'waiting':
      if (lineMissing) return { tone: 'warning', title: 'One line is missing in USER.cfg', detail: 'Add the telemetry line in Settings, then start the game.', action: 'settings', steps };
      if (displayinfo === 'missing' || displayinfo === 'no-file')
        return { tone: 'muted', title: 'Waiting for the game', detail: 'Start Star Citizen. Optional first: add the displayinfo line in Settings for your fps and frame time (the game reads USER.cfg at start).', action: 'settings', steps };
      return { tone: 'muted', title: 'Waiting for the game', detail: 'Start Star Citizen. This page connects by itself.', action: null, steps };
    case 'connecting':
      return { tone: 'info', title: 'Looking for the game', detail: 'On this computer only.', action: null, steps };
    case 'refused':
      return { tone: 'warning', title: PASSPHRASE_REFUSED, detail: why, action: null, steps };
    case 'no_passphrase':
      return { tone: 'warning', title: PASSPHRASE_NONE, detail: NO_PASSPHRASE_YET, action: null, steps };
    case 'unreachable':
      return { tone: 'warning', title: 'Cannot reach the game', detail: why ? `${why}. Retrying.` : 'Retrying.', action: null, steps };
    case 'no_schema':
      return { tone: 'destructive', title: 'Cannot read this build', detail: why, action: 'start', steps };
    case 'no_frames':
      return { tone: 'success', title: 'Connected', detail: 'Frames start once you have spawned.', action: null, steps };
    default:
      return { tone: 'muted', title: 'Stopped', detail: 'Not reading the game.', action: 'start', steps };
  }
}

/** Warnings with the destructive ones first; the order is kept otherwise. */
export function sortWarnings(list: readonly Annunciator[]): Annunciator[] {
  if (!Array.isArray(list)) return [];
  return [...list.filter((a) => a.tone === 'destructive'), ...list.filter((a) => a.tone !== 'destructive')];
}

/** Below the threshold (at it is not low); false without a value. */
export function isLow(value: number | null | undefined, low: number): boolean {
  return value !== null && value !== undefined && Number.isFinite(value) && value < low;
}

/**
 * A ship's name or class name without the trailing entity id the game appends
 * (`ANVL_Arrow_9876543210` as `ANVL_Arrow`): an underscore and 6 or more digits. Null stays null.
 */
export function shipLabel(name: string | null | undefined): string | null {
  if (name === null || name === undefined) return null;
  const s = name.replace(/_\d{6,}$/, '');
  return s === '' ? name : s;
}

/** The screen's sections that are either a card or one row of the "Not active" list. */
export type SectionId = 'alerts' | 'actions' | 'history' | 'gamelog' | 'missions' | 'recordings' | 'raw';

/** A row of the "Not active" list; `settings`: it gets a button to the Settings screen. */
export interface InactiveRow {
  id: SectionId;
  label: string;
  text: string;
  settings: boolean;
}

const INACTIVE: Record<SectionId, Omit<InactiveRow, 'id'>> = {
  alerts: { label: 'Alerts', text: 'Notifications are off.', settings: true },
  actions: { label: 'Actions', text: 'Listed once the game is read.', settings: false },
  history: { label: 'History', text: 'Fills in once frames arrive.', settings: false },
  gamelog: { label: 'Game.log events', text: 'Off. Where you are, shard, deaths and respawns.', settings: true },
  missions: { label: 'Missions', text: 'Off. Open contracts, cooldowns, the session summary, earnings and server health from Game.log.', settings: true },
  recordings: { label: 'Recordings', text: 'Record sessions is off.', settings: true },
  raw: { label: 'Raw frame', text: 'No frame yet.', settings: false },
};

const SECTION_ORDER: readonly SectionId[] = ['alerts', 'actions', 'history', 'gamelog', 'missions', 'recordings', 'raw'];

/** Which sections are cards and which are rows of the "Not active" list (each in exactly one, in screen order). */
export function sectionPlan(s: {
  alertsOn: boolean;
  alertCount: number;
  connected: boolean;
  replay: boolean;
  hasFrame: boolean;
  historySamples: number;
  gamelogOn: boolean;
  /** "Missions" on (with Game.log events). */
  missionsOn?: boolean;
  recordOn: boolean;
  recordingCount: number;
  recordingNow: boolean;
  recordError: boolean;
}): { cards: SectionId[]; rows: InactiveRow[] } {
  const active: Record<SectionId, boolean> = {
    alerts: s.alertsOn || s.alertCount > 0,
    actions: s.connected || s.replay || s.hasFrame,
    history: s.hasFrame || s.historySamples > 0,
    gamelog: s.gamelogOn,
    missions: s.gamelogOn && !!s.missionsOn,
    recordings: s.recordOn || s.recordingCount > 0 || s.recordingNow || s.recordError || s.replay,
    raw: s.hasFrame,
  };
  return {
    cards: SECTION_ORDER.filter((id) => active[id]),
    rows: SECTION_ORDER.filter((id) => !active[id]).map((id) => ({ id, ...INACTIVE[id] })),
  };
}

/** `0.8234` as `82%`; null as an em dash. */
export function pct(v: number | null | undefined): string {
  return v === null || v === undefined ? '—' : `${Math.round(v * 100)}%`;
}

/**
 * A progress fraction as whole percent, cut rather than rounded and kept within 0..100, so a
 * bar never reads 100 before it is done (`0.996` is 99, `1` is 100). The tiny epsilon keeps a
 * fraction such as `0.29` at 29 (it is 28.999... in floating point). Null when not a number.
 */
export function pctDownValue(v: number | null | undefined): number | null {
  if (v === null || v === undefined || !Number.isFinite(v)) return null;
  return Math.min(100, Math.max(0, Math.floor(v * 100 + 1e-9)));
}

/** Progress (quantum spool, calibration) as `99%`, never rounded up (`pctDownValue`); null as an em dash. */
export function pctDown(v: number | null | undefined): string {
  const n = pctDownValue(v);
  return n === null ? '—' : `${n}%`;
}

/** A number with fixed decimals and an optional unit; null as an em dash. */
export function fixed(v: number | null | undefined, digits = 0, unit = ''): string {
  if (v === null || v === undefined) return '—';
  const s = v.toLocaleString('en-US', { minimumFractionDigits: digits, maximumFractionDigits: digits });
  return unit ? `${s} ${unit}` : s;
}

/** 0..1 to a bar width, clamped. */
export function barWidth(v: number | null | undefined): string {
  if (v === null || v === undefined) return '0%';
  return `${Math.max(0, Math.min(100, v * 100)).toFixed(1)}%`;
}

/** The same fill as `scaleX()` (0..1): a bar that follows a live value moves by transform, so a
 *  new reading never lays the page out again (spec 3.4). */
export function barScale(v: number | null | undefined): number {
  if (v === null || v === undefined || !Number.isFinite(v)) return 0;
  return Math.round(Math.max(0, Math.min(1, v)) * 1000) / 1000;
}

/**
 * Shield face labels by count, in the order the game sends them. 1 is a bubble. 4 are front, back,
 * left, right: the third was seen to be the left one (one face tuned high, 2026-11-21), and the
 * publisher's own field catalogue names all four in this order. Other counts have not been seen
 * or checked, so F1..Fn.
 */
export function faceLabels(n: number): string[] {
  if (n === 1) return ['ALL'];
  if (n === 4) return ['Front', 'Back', 'Left', 'Right'];
  return Array.from({ length: n }, (_, i) => `F${i + 1}`);
}

export interface Indicator {
  id: string;
  label: string;
  /** null = the build does not send it. */
  on: boolean | null;
  /** Shown instead of ON/OFF (gear: UP, DOWN, DEPLOYING). */
  text?: string;
}

const GEAR: Record<string, string> = { RETRACTED: 'UP', DEPLOYING: 'DEPLOYING', DEPLOYED: 'DOWN', RETRACTING: 'RETRACTING' };

const flag = (raw: Obj, path: string): boolean | null => {
  const v = at(raw, path);
  return typeof v === 'boolean' ? v : null;
};

/** The Systems row: switches the frame reports, in a fixed order. Power switches are the "Off:" list ([`powerOffText`]). */
export function systems(raw: Obj): Indicator[] {
  const gear = enumAt(raw, 'vehicle.state.flight.state.gear', 'VEHICLE_COMPONENT_DEPLOYMENT_STATE_');
  return [
    { id: 'lights', label: 'Lights', on: flag(raw, 'vehicle.state.lights_enabled') },
    { id: 'gear', label: 'Landing gear', on: gear === null ? null : gear === 'DEPLOYED' || gear === 'DEPLOYING', ...(gear ? { text: GEAR[gear] ?? gear } : {}) },
    { id: 'landed', label: 'Landed', on: flag(raw, 'vehicle.state.flight.state.is_landed') },
    { id: 'spooled', label: 'Quantum spooled', on: flag(raw, 'vehicle.state.master_mode.spooled') },
    { id: 'boost', label: 'Boost engaged', on: flag(raw, 'vehicle.state.flight.instruments.boost.engaged') },
  ];
}

export interface Annunciator {
  id: string;
  label: string;
  tone: 'warning' | 'destructive';
}

/** The cockpit lamps' names (BR `missions.py` `LIGHTS`). */
export const LAMP_LABEL: Record<string, string> = {
  pwr: 'Power',
  wpn: 'Weapons',
  thr: 'Thrusters',
  shld: 'Shields',
  cool: 'Coolers',
  qdrv: 'Quantum drive',
  radr: 'Radar',
  prox: 'Proximity',
  hit: 'Hit',
  misl: 'Missile',
};

const lit = (l: Pick<TelemetryLamp, 'level'>) => l.level === 'minor' || l.level === 'major';

/**
 * Warnings worth a glance, from two sources: first the game's own cockpit lamps at minor
 * (warning) or major (destructive), then the app's thresholds (as sc-telemetry's default
 * alerts, simplified). A threshold that a lit lamp already says is dropped (shields off or down
 * while the `shld` lamp is lit). `mode` is the context's: G-safe off is a warning in the pilot seat only.
 */
export function annunciators(s: TelemetrySnapshot, raw: Obj, mode: ContextMode | null = null): Annunciator[] {
  const out: Annunciator[] = [];
  const lamps = Array.isArray(s.ship?.lamps) ? s.ship.lamps : [];
  for (const l of lamps) {
    if (!lit(l)) continue;
    const name = LAMP_LABEL[l.key] ?? l.key;
    const stage = l.key === 'misl' ? missileStage(l) : null;
    const label = stage ? MISSILE_STAGE[stage].label : l.flashing ? `${name} (flashing)` : name;
    out.push({ id: `lamp-${l.key}`, label, tone: l.level === 'major' ? 'destructive' : 'warning' });
  }
  const shieldLamp = lamps.some((l) => l.key === 'shld' && lit(l));
  const v = s.vitals;
  if (v.health !== null && v.health < 30) out.push({ id: 'health', label: 'Health low', tone: 'destructive' });
  if (v.oxygen !== null && v.oxygen < 0.2) out.push({ id: 'oxygen', label: 'Oxygen low', tone: 'destructive' });
  const sh = s.ship;
  if (sh) {
    if (sh.hull !== null && sh.hull < 0.3) out.push({ id: 'hull', label: 'Hull critical', tone: 'destructive' });
    // A blind seat reads 0 fuel: unknown, not low.
    const seen = seatView(s, mode);
    if (seen.hydrogen_fuel !== null && seen.hydrogen_fuel < 0.15) out.push({ id: 'fuel', label: 'Hydrogen low', tone: 'warning' });
    if (seen.quantum_fuel !== null && seen.quantum_fuel < 0.15) out.push({ id: 'qfuel', label: 'Quantum fuel low', tone: 'warning' });
    if (shieldLamp) {
      // the lamp already says it
    } else if (flag(raw, 'vehicle.state.power.shield_generators') === false) out.push({ id: 'shields-off', label: 'Shields off', tone: 'warning' });
    else if (sh.shield !== null && sh.shield < 0.1) out.push({ id: 'shields-down', label: 'Shields down', tone: 'warning' });
    if (sh.g !== null && Math.abs(sh.g) > 6) out.push({ id: 'g', label: 'High G', tone: 'warning' });
    if (sh.g_safe === false && mode === 'pilot') out.push({ id: 'gsafe-off', label: 'G-safe off', tone: 'warning' });
  }
  return out;
}

/** A lamp as the lamp strip shows it: name, state word (never colour alone) and tone. */
export interface LampView {
  key: string;
  label: string;
  word: string;
  tone: 'muted' | 'success' | 'warning' | 'destructive';
  flashing: boolean;
}

const LAMP_WORD: Record<TelemetryLampLevel, { word: string; tone: LampView['tone'] }> = {
  off: { word: 'OFF', tone: 'muted' },
  nominal: { word: 'OK', tone: 'success' },
  minor: { word: 'CAUTION', tone: 'warning' },
  major: { word: 'WARNING', tone: 'destructive' },
  unknown: { word: 'UNKNOWN', tone: 'muted' },
};

/**
 * The missile lamp's three stages (the alert rules `missile_lock`, `missile_locked`,
 * `missile_incoming`): MINOR = being locked (a guess: never seen in a recording), MAJOR steady =
 * locked with a missile, MAJOR flashing = missile fired. The two combat recordings go
 * NOMINAL -> MAJOR_ON -> MAJOR_FLASHING; what each state means is inferred from that order.
 */
export type MissileStage = 'lock' | 'locked' | 'inbound';

export const MISSILE_STAGE: Record<MissileStage, { word: string; label: string }> = {
  lock: { word: 'LOCK', label: 'Lock warning' },
  locked: { word: 'LOCKED', label: 'Missile locked' },
  inbound: { word: 'INBOUND', label: 'Missile inbound' },
};

/** The missile stage a lit MISL lamp shows, or null (off, nominal, unknown). */
export function missileStage(l: Pick<TelemetryLamp, 'level' | 'flashing'>): MissileStage | null {
  if (l.level === 'minor') return 'lock';
  if (l.level === 'major') return l.flashing ? 'inbound' : 'locked';
  return null;
}

/** The lamps the frame has, in cockpit order, with their words (MISL: its missile stage). */
export function lampViews(lamps: readonly TelemetryLamp[] | null | undefined): LampView[] {
  if (!Array.isArray(lamps)) return [];
  return (lamps as readonly TelemetryLamp[]).map((l) => {
    const base = LAMP_WORD[l.level] ?? LAMP_WORD.unknown;
    const stage = l.key === 'misl' ? missileStage(l) : null;
    return { key: l.key, label: LAMP_LABEL[l.key] ?? l.key, ...base, ...(stage ? { word: MISSILE_STAGE[stage].word } : {}), flashing: l.flashing };
  });
}

/** The power switches' names, for the "Off:" list. */
export const POWER_LABEL: Record<string, string> = {
  powerplants: 'Power plants',
  engines: 'Engines',
  weapons: 'Weapons',
  coolers: 'Coolers',
  life_support: 'Life support',
  sensors: 'Sensors',
  shield_generators: 'Shield generators',
  shield_emitters: 'Shield emitters',
  gravity_generators: 'Gravity generators',
};

/** "Engines, Gravity generators" for the switches that read off; null when the frame reports none, "None" when all are on. */
export function powerOffText(ship: Pick<TelemetryShip, 'power_off' | 'power_known'> | null | undefined): string | null {
  if (!ship || !ship.power_known) return null;
  const off = Array.isArray(ship.power_off) ? ship.power_off : [];
  return off.length ? off.map((k) => POWER_LABEL[k] ?? humanName(k)).join(', ') : 'None';
}

/** The flight values as a seat reads them ([`seatView`]). */
export interface SeatValues {
  blind: boolean;
  hydrogen_fuel: number | null;
  quantum_fuel: number | null;
  speed: number | null;
  heading: number | null;
  vsi: number | null;
  g: number | null;
}

/**
 * The flight values as a seat can read them (BR `ship_view`): outside the pilot seat the game
 * reads 0 for the pilot's instruments, so when hydrogen and quantum fuel both read 0 (or
 * nothing) the seat is blind and both fuels are unknown, not empty. Speed and heading are
 * unknown there only when both read 0 too (as the reference does: a real speed in another seat
 * stays); vertical speed and G follow the same pair rule (not in the reference; the same 0
 * reading). Without a context (a replay) the values are taken as they are.
 */
export function seatView(snap: Pick<TelemetrySnapshot, 'ship'> | null | undefined, mode: ContextMode | null | undefined): SeatValues {
  const sh = snap?.ship ?? null;
  const values = { hydrogen_fuel: sh?.hydrogen_fuel ?? null, quantum_fuel: sh?.quantum_fuel ?? null, speed: sh?.speed ?? null, heading: sh?.heading ?? null, vsi: sh?.vsi ?? null, g: sh?.g ?? null };
  const blind = !!sh && !!mode && mode !== 'pilot' && !values.hydrogen_fuel && !values.quantum_fuel;
  if (!blind) return { blind, ...values };
  const still = !values.speed && !values.heading;
  const level = !values.vsi && !values.g;
  return { blind, hydrogen_fuel: null, quantum_fuel: null, speed: still ? null : values.speed, heading: still ? null : values.heading, vsi: level ? null : values.vsi, g: level ? null : values.g };
}

/**
 * Shields as shown (OXE `shields_of`): with the emitters reported off the level reads "Off" and
 * the faces are dashes. A face at full charge shows its share of the tuning, so a face is not
 * called low from its value alone while the level is above 0.9.
 */
export function shieldView(ship: Pick<TelemetryShip, 'shield' | 'shield_faces' | 'power_off'> | null | undefined): { off: boolean; level: number | null; faces: (number | null)[]; faceLow: boolean[] } {
  if (!ship) return { off: false, level: null, faces: [], faceLow: [] };
  const faces = Array.isArray(ship.shield_faces) ? ship.shield_faces : [];
  const off = Array.isArray(ship.power_off) && ship.power_off.includes('shield_emitters');
  if (off) return { off, level: null, faces: faces.map(() => null), faceLow: faces.map(() => false) };
  const full = ship.shield !== null && ship.shield > 0.9;
  return { off, level: ship.shield, faces, faceLow: faces.map((v) => !full && isLow(v, 0.1)) };
}

/** `1 234 m`; "No ground below" for a ship without altitude (deep space); null (left out) for other vehicles without one. */
export function altitudeText(ship: Pick<TelemetryShip, 'altitude' | 'vehicle_type'> | null | undefined): string | null {
  if (!ship) return null;
  if (ship.altitude === null || ship.altitude === undefined) return ship.vehicle_type === 'ship' ? 'No ground below' : null;
  return fixed(ship.altitude, 0, 'm');
}

/** `271°`; an em dash without a heading. */
export function headingText(h: number | null | undefined): string {
  return h === null || h === undefined ? '—' : `${h}°`;
}

/** Remaining distance: km under 1 000 000 km, else Gm with one decimal. */
export function distanceText(m: number | null | undefined): string | null {
  if (m === null || m === undefined || !Number.isFinite(m) || m < 0) return null;
  const km = m / 1000;
  return km < 1_000_000 ? `${Math.round(km).toLocaleString('en-US')} km` : `${(m / 1e9).toFixed(1)} Gm`;
}

const QT_WORD: Record<TelemetryQuantumState, string> = { off: 'Off', idle: 'Spooling', aligning: 'Aligning', traveling: 'Traveling', cooldown: 'Cooling down' };

/** The quantum strip: shown while aligning, traveling or cooling down, or while the drive spools; null otherwise. */
export function quantumStrip(q: TelemetryQuantum | null | undefined): { state: string; spool: number; calibration: number; destination: string | null; eta: string | null; distance: string | null } | null {
  if (!q) return null;
  const show = q.state === 'aligning' || q.state === 'traveling' || q.state === 'cooldown' || q.spool > 0;
  if (!show) return null;
  return {
    state: QT_WORD[q.state] ?? q.state,
    spool: q.spool,
    calibration: q.calibration,
    destination: q.destination,
    eta: q.eta_s === null ? null : clockText(q.eta_s * 1000),
    distance: distanceText(q.distance_m),
  };
}

/** The where line from the frame's place: the path joined with " · " (only the inner two in `short`), then the jurisdiction. Null without a place (the Game.log line is used then). */
export function placeText(place: TelemetryPlace | null | undefined): { full: string; short: string } | null {
  if (!place) return null;
  const path = Array.isArray(place.path) ? place.path : [];
  if (path.length === 0 && !place.jurisdiction) return null;
  const tail = place.jurisdiction ? [place.jurisdiction] : [];
  return { full: [...path, ...tail].join(' · '), short: [...path.slice(-2), ...tail].join(' · ') };
}

const OPERATOR_WORD: Record<string, string> = { flight: 'Flight', guns: 'Guns', quantum: 'Quantum', scan: 'Scanning', mining: 'Mining', salvage: 'Salvage', refuel: 'Refuel', missile: 'Missiles', turret: 'Turret', inactive: 'Inactive' };
const VEHICLE_WORD: Record<string, string> = { ship: 'Spaceship', ground: 'Ground vehicle', gravlev: 'Gravlev', boat: 'Boat' };

/** "Pilot · Guns": the seat (or the role) and the operator mode; "Spaceship" and "since 14:03" when known. */
export function seatLine(c: TelemetryContext | null | undefined, actor: TelemetryActor | null | undefined, tz?: string): { seat: string | null; vehicle: string | null; since: string | null } {
  const role = c && (c.mode === 'pilot' || c.mode === 'gunner' || c.mode === 'crew') ? CONTEXT_WORD[c.mode] : null;
  const op = actor?.operator_mode ? (OPERATOR_WORD[actor.operator_mode] ?? actor.operator_mode) : null;
  const seat = [actor?.seat ?? role, op].filter(Boolean).join(' · ') || null;
  const vehicle = c?.vehicle_type ? (VEHICLE_WORD[c.vehicle_type] ?? c.vehicle_type) : null;
  const since = c?.since === null || c?.since === undefined ? null : `since ${clock(c.since * 1000, tz).slice(0, 5)}`;
  return { seat, vehicle, since };
}

/** Actions by category (sorted), for the Actions panel. */
export function groupActions(actions: readonly TriggerableAction[]): { category: string; actions: TriggerableAction[] }[] {
  const by = new Map<string, TriggerableAction[]>();
  for (const a of actions) by.set(a.category, [...(by.get(a.category) ?? []), a]);
  return [...by.entries()].sort(([a], [b]) => a.localeCompare(b)).map(([category, list]) => ({ category, actions: [...list].sort((x, y) => x.action_name.localeCompare(y.action_name)) }));
}

/**
 * Readable names for the game's actions and categories whose raw name reads badly (a camelCase
 * identifier, a run-together word, a prefix, an acronym). Every other name goes through the
 * fallback in `humanName`. Emotes are "Emote: At ease" here; the Actions page's Emotes group
 * shows them without the prefix (`emoteWord`).
 */
const NAME: Readonly<Record<string, string>> = {
  // Categories (the Actions page's and tab's group headings).
  lights_controller: 'Lights', player: 'On foot', player_choice: 'Inventory', player_emotes: 'Emotes',
  player_input_optical_tracking: 'Head tracking and VR', seat_general: 'Seat, doors and modes', spaceship_docking: 'Docking',
  spaceship_general: 'Ship', spaceship_mining: 'Mining', spaceship_movement: 'Flight', spaceship_power: 'Power',
  spaceship_quantum: 'Quantum', spaceship_radar: 'Radar', spaceship_salvage: 'Salvage', spaceship_scanning: 'Scanning',
  spaceship_target_hailing: 'Hailing', spaceship_weapons: 'Weapons', spaceship_hud: 'HUD', spaceship_operator_modes: 'Operator modes',
  // On foot.
  mobiglas: 'Mobiglas', toggleEquipHelmet: 'Helmet on / off', toggle_flashlight: 'Flashlight', v_starmap: 'Starmap',
  visor_wipe: 'Visor wipe', pc_pit_inventory: 'Inventory',
  // Head tracking and VR.
  foip_cyclechannel: 'FOIP: cycle channel', foip_viewownplayer: 'FOIP: view own face', headtrack_enabled: 'Head tracking on / off',
  headtrack_recenter_device: 'Recenter head tracking', hmd_recenter: 'Recenter VR headset', hmd_theater_mode_toggle: 'VR theater mode',
  hmd_toggle: 'VR headset on / off',
  // Run-together words.
  v_flightready: 'Flight ready', v_ifcs_reset_gmeter_max: 'Reset peak G',
  // Ship actions, in the words of their button (`ACTION_WORDS` names the cockpit's own first):
  // what a press does, never "toggle" or "set" from the identifier; on, off and on / off.
  v_close_all_doors: 'Close doors', v_open_all_doors: 'Open doors', v_toggle_all_doors: 'Doors open / close',
  v_lock_all_doors: 'Lock doors', v_unlock_all_doors: 'Unlock doors', v_toggle_all_doorlocks: 'Doors lock / unlock',
  v_lock_all_ports: 'Lock ports', v_unlock_all_ports: 'Unlock ports', v_toggle_all_portlocks: 'Ports lock / unlock',
  v_light_amplification_on: 'Light amp on', v_light_amplification_off: 'Light amp off', v_light_amplification_toggle: 'Light amp on / off',
  v_operator_mode_cycle_back: 'Previous operator mode', v_operator_mode_cycle_forward: 'Next operator mode',
  v_toggle_docking_request: 'Docking request', v_toggle_mining_laser_type: 'Mining laser type',
  v_mining_use_consumable1: 'Mining consumable 1', v_mining_use_consumable2: 'Mining consumable 2', v_mining_use_consumable3: 'Mining consumable 3',
  v_mining_use_permanent_modifier: 'Mining modifier',
  v_flight_advanced_hud_on: 'Adv. HUD on', v_flight_advanced_hud_off: 'Adv. HUD off', v_flight_advanced_hud_toggle: 'Adv. HUD on / off',
  v_ifcs_command_on: 'Command on', v_ifcs_command_off: 'Command off', v_ifcs_command_toggle: 'Command on / off',
  v_ifcs_core_on: 'IFCS on', v_ifcs_core_off: 'IFCS off', v_ifcs_core_toggle: 'IFCS on / off',
  v_ifcs_gravity_compensation_on: 'Gravity comp on', v_ifcs_gravity_compensation_off: 'Gravity comp off', v_ifcs_gravity_compensation_toggle: 'Gravity comp on / off',
  v_ifcs_speed_limiter_on: 'Speed limiter on', v_ifcs_speed_limiter_off: 'Speed limiter off', v_ifcs_speed_limiter_toggle: 'Speed limiter on / off',
  v_ifcs_speed_limiter_up: 'Speed limit up', v_ifcs_speed_limiter_down: 'Speed limit down',
  v_ifcs_stability_on: 'Stability on', v_ifcs_stability_off: 'Stability off', v_ifcs_stability_toggle: 'Stability on / off',
  v_ifcs_toggle_esp: 'ESP on / off',
  v_ifcs_vector_decoupling_on: 'Decoupled on', v_ifcs_vector_decoupling_off: 'Decoupled off', v_ifcs_vector_decoupling_toggle: 'Decoupled on / off',
  v_ifcs_wind_compensation_on: 'Wind comp on', v_ifcs_wind_compensation_off: 'Wind comp off', v_ifcs_wind_compensation_toggle: 'Wind comp on / off',
  v_ifcs_throttle_swap_mode: 'Throttle mode swap', v_ifcs_throttle_set_sticky: 'Sticky throttle', v_ifcs_throttle_set_normal: 'Normal throttle',
  v_master_mode_cycle: 'Cycle mode', v_transform_cycle: 'Cycle transform', v_transform_deploy: 'Transform deploy', v_transform_retract: 'Transform retract',
  v_vtol_on: 'VTOL on', v_vtol_off: 'VTOL off', v_vtol_toggle: 'VTOL on / off',
  v_salvage_toggle_gimbal_mode: 'Salvage gimbal mode', v_salvage_toggle_beam_spacing_axis: 'Beam spacing axis',
  tractor_beam_vehicle_increase_distance: 'Tractor beam farther', tractor_beam_vehicle_decrease_distance: 'Tractor beam closer',
  v_scanning_trigger_scan: 'Scan', v_inc_scan_focus_level: 'Scan focus +', v_dec_scan_focus_level: 'Scan focus -', v_target_hail: 'Hail target',
  v_weapon_gimbals_state_set_locked: 'Gimbals locked', v_weapon_gimbals_state_set_unlocked: 'Gimbals unlocked', v_weapon_gimbals_state_toggle: 'Gimbals lock / unlock',
  v_weapon_pip_combination_type_set_combined_weapon_group: 'Pips combined', v_weapon_pip_combination_type_set_single: 'Pips single', v_weapon_pip_combination_type_toggle: 'Pip grouping',
  v_weapon_pip_fade_on: 'Pip fade on', v_weapon_pip_fade_off: 'Pip fade off', v_weapon_pip_fade_toggle: 'Pip fade on / off',
  v_weapon_pip_prec_line_on: 'Precision lines on', v_weapon_pip_prec_line_off: 'Precision lines off', v_weapon_pip_prec_line_toggle: 'Precision lines on / off',
  v_weapon_pip_set_lead: 'Pip lead', v_weapon_pip_set_lag: 'Pip lag', v_weapon_pip_toggle_lead_lag: 'Pip lead / lag',
  v_weapon_staggered_fire_on: 'Stagger on', v_weapon_staggered_fire_off: 'Stagger off', v_weapon_staggered_fire_toggle: 'Stagger on / off',
  v_weapon_ui_scale_on: 'Magnify on', v_weapon_ui_scale_off: 'Magnify off', v_weapon_ui_scale_toggle: 'Magnify on / off',
};
/** The fallback's words in their usual spelling. */
const WORD: Readonly<Record<string, string>> = {
  ifcs: 'IFCS', atc: 'ATC', esp: 'ESP', hud: 'HUD', vtol: 'VTOL', ui: 'UI', hmd: 'VR headset', foip: 'FOIP', qdrive: 'quantum drive',
  gmeter: 'G-meter', gforce: 'G-force', gsafe: 'G-safe', doorlocks: 'door locks', portlocks: 'port locks', atease: 'at ease',
  consumable1: 'consumable 1', consumable2: 'consumable 2', consumable3: 'consumable 3', scm: 'SCM', nav: 'NAV', pip: 'pip',
  inc: 'increase', dec: 'decrease', prec: 'precision',
};

/**
 * A game identifier in words, never the raw identifier: a cockpit action's plain words
 * (`ACTION_WORDS`), a known name (`NAME`), else the words
 * split at underscores and camelCase, a leading `v_` dropped, acronyms spelled (`WORD`), the first
 * letter capital. `spaceship_power` "Power", `v_power_toggle_shields` "Shields",
 * `toggleEquipHelmet` "Helmet on / off", `emote_atease` "Emote: At ease".
 */
export function humanName(id: string): string {
  // Own keys only: `constructor` or `__proto__` (valid action names) are not table entries.
  const known = (Object.hasOwn(ACTION_WORDS, id) ? ACTION_WORDS[id] : undefined) ?? (Object.hasOwn(NAME, id) ? NAME[id] : undefined);
  if (known) return known;
  if (/^emote_/.test(id)) return `Emote: ${emoteWord(id)}`;
  return words(id.replace(/^v_/, '')) || id;
}

/** An emote without its prefix, for the Emotes group: `emote_atease` "At ease". */
export function emoteWord(id: string): string {
  return words(id.replace(/^emote_/, '')) || id;
}

function words(raw: string): string {
  const parts = raw
    .replace(/([a-z0-9])([A-Z])/g, '$1 $2')
    .split(/[_\s]+/)
    .filter(Boolean)
    .map((w) => (Object.hasOwn(WORD, w.toLowerCase()) ? WORD[w.toLowerCase()] : undefined) ?? w.toLowerCase());
  const s = parts.join(' ').trim();
  return s ? s[0]!.toUpperCase() + s.slice(1) : '';
}

/**
 * The cockpit's actions in plain words, what a press does (the status line's "Thrusters off:
 * sent."), and the dangerous ones' dialog question; other actions keep their `humanName`.
 */
export const ACTION_WORDS: Readonly<Record<string, string>> = {
  v_lights: 'Lights', v_lights_on: 'Lights on', v_lights_off: 'Lights off',
  v_toggle_landing_system: 'Gear', v_deploy_landing_system: 'Gear down', v_retract_landing_system: 'Gear up',
  v_master_mode_set_nav: 'NAV mode', v_master_mode_set_scm: 'SCM mode',
  v_power_toggle_shields: 'Shields', v_power_set_shields_on: 'Shields on', v_power_set_shields_off: 'Shields off',
  v_power_toggle_weapons: 'Weapons', v_power_set_weapons_on: 'Weapons on', v_power_set_weapons_off: 'Weapons off',
  v_power_toggle_thrusters: 'Thrusters on or off', v_power_set_thrusters_on: 'Thrusters on', v_power_set_thrusters_off: 'Thrusters off',
  v_power_toggle: 'Power on or off', v_power_set_on: 'Power on', v_power_set_off: 'Power off',
  v_ifcs_toggle_gforce_safety: 'G-safe', v_ifcs_gsafe_on: 'G-safe on', v_ifcs_gsafe_off: 'G-safe off',
  v_ifcs_reset_gmeter_max: 'Peak G reset',
  v_ifcs_proximity_assist_toggle: 'Prox assist', v_ifcs_proximity_assist_on: 'Prox assist on', v_ifcs_proximity_assist_off: 'Prox assist off',
  v_invoke_ping: 'Radar ping', v_toggle_qdrive_engagement: 'Quantum drive',
};
const ACTION_ASK: Readonly<Record<string, string>> = {
  v_power_set_off: 'Switch power off?',
  v_power_toggle: 'Switch power on or off?',
  v_power_set_thrusters_off: 'Switch thrusters off?',
  v_power_toggle_thrusters: 'Switch thrusters on or off?',
  v_toggle_qdrive_engagement: 'Engage the quantum drive?',
};

/** An action in words for the status line: the plain words of a cockpit action, else its name. */
export function actionWords(action: string): string {
  return ACTION_WORDS[action] ?? humanName(action);
}

/** Short names of the action-state map's groups, so a button reads "Gear · DOWN". */
export const CONTROL_GROUP_LABEL: Record<string, string> = {
  lights: 'Lights', gear: 'Gear', vtol: 'VTOL', transform: 'Transform', gsafe: 'G-safe', esp: 'ESP',
  prox: 'Prox assist', decoupled: 'Coupling', speed_limiter: 'Speed limiter', gravity_comp: 'Gravity comp',
  stability: 'Stability', ifcs_core: 'IFCS', wind_comp: 'Wind comp', command: 'Command', master: 'Mode',
  power: 'Power', power_shields: 'Shields', power_thrusters: 'Thrusters', power_weapons: 'Weapons',
  light_amp: 'Light amp', adv_hud: 'Adv. HUD', doors: 'Doors', door_locks: 'Door locks', gmeter: 'G-meter',
  qdrive: 'Quantum', radar: 'Radar', gimbals: 'Gimbals', magnified_ui: 'Magnify', stagger: 'Stagger',
  pip_fade: 'Pip fade', prec_lines: 'Precision lines', pip_lag: 'Pips', pip_single: 'Pip grouping',
  operator: 'Operator', operator_guns: 'Guns',
};

/** The control states by action name and the map's groups by id. */
export function controlIndex(cs: TelemetryControlStates | null): {
  byAction: Map<string, TelemetryControlState>;
  groups: Map<string, TelemetryControlGroup>;
} {
  const byAction = new Map<string, TelemetryControlState>();
  const groups = new Map<string, TelemetryControlGroup>();
  if (cs && Array.isArray(cs.controls)) for (const c of cs.controls) byAction.set(c.action_name, c);
  if (cs && Array.isArray(cs.groups)) for (const g of cs.groups) groups.set(g.id, g);
  return { byAction, groups };
}

/** What an action's state chip shows. */
export interface ControlChip {
  /** "Gear · DOWN", "Operator · NO MINING", "Doors · N/A". */
  text: string;
  tone: TelemetryControlTone;
  /** The group's field was never seen changing in game: its state is not shown (the button says why in its title). */
  unverified: boolean;
  /** Game data says the ship lacks this mode (the button still sends it). */
  gated: boolean;
  /** Notes for the line under the action (known issues, capability, the map's note). */
  note: string | null;
}

/** The capability a `no <cap>` reason names (not "no data" / "no ship"). */
function gatedCap(reason: string | null): string | null {
  if (!reason || !reason.startsWith('no ') || reason === 'no data' || reason === 'no ship') return null;
  return reason.slice(3);
}

/**
 * The chip of one action, or null when the action has no state (the map lists it stateless or
 * not at all). `parked`: the game answered FAILED to this known-issue group on this ship, so it
 * reads N/A until Refresh. An unknown state reads N/A in a neutral tone, never as a warning.
 */
export function controlChip(c: TelemetryControlState | undefined, g: TelemetryControlGroup | undefined, parked = false): ControlChip | null {
  if (!c) return null;
  const cap = gatedCap(c.reason);
  const label = CONTROL_GROUP_LABEL[c.group] ?? (c.group ? humanName(c.group) : '');
  const state = parked ? 'N/A' : c.text;
  const notes = [
    cap ? `Game data lists no ${cap} on this ship; the button still sends the action.` : null,
    parked ? 'The game answered FAILED here; shown as N/A for this ship until Refresh.' : null,
    g?.known_issue ?? null,
    g?.note ?? null,
  ].filter((x): x is string => !!x);
  return {
    text: label ? `${label} · ${state}` : state,
    tone: parked ? 'na' : c.tone,
    unverified: !c.verified,
    gated: !!cap,
    note: notes.length ? notes.join(' ') : null,
  };
}

/** The word a button shows for 1.5 s after a press. A FAILED on a group with a known issue reads UNSUPPORTED. */
export function pressWord(r: { outcome: { status: string } | null; refused: unknown; error: string | null }, knownIssue: boolean): { text: string; ok: boolean } {
  if (r.refused) return { text: 'REFUSED', ok: false };
  if (r.error || !r.outcome) return { text: 'NO ANSWER', ok: false };
  const s = r.outcome.status;
  if (s === 'OK') return { text: 'SENT', ok: true };
  if (s === 'FAILED' && knownIssue) return { text: 'UNSUPPORTED', ok: false };
  if (s === 'RATE_LIMITED') return { text: 'TOO SOON', ok: false };
  return { text: s.replaceAll('_', ' '), ok: false };
}

/**
 * Whether a press must ask first: only the dangerous actions (self destruct, eject, power
 * off...), every time. Every other action is sent at once. `_confirmedThisSession` is no
 * longer read (the first press of a session used to ask).
 */
export function needsConfirm(action: string, dangerous: readonly string[], _confirmedThisSession = false): boolean {
  return dangerous.includes(action);
}

/**
 * The confirmation a dangerous action asks for, every time: the Live telemetry screen's Actions
 * tab and the display window's Actions page show the same dialog.
 */
export function dangerConfirm(action: string, holdMs: number | null = null): { title: string; description: string; confirmLabel: string } {
  const name = humanName(action);
  return { title: ACTION_ASK[action] ?? `${name}?`, description: `This presses ${name} in your game now. It cannot be undone there.`, confirmLabel: holdMs ? `Hold ${holdMs} ms` : 'Press' };
}

/** A trigger answer in words. */
export function triggerText(r: { outcome: { status: string; message: string } | null; refused: { message: string } | null; error: string | null }): { ok: boolean; text: string } {
  if (r.refused) return { ok: false, text: `Not sent: ${r.refused.message}.` };
  if (r.error) return { ok: false, text: r.error };
  if (!r.outcome) return { ok: false, text: 'No answer.' };
  const ok = r.outcome.status === 'OK';
  const why: Record<string, string> = {
    UNKNOWN_ACTION: 'the game does not know this action',
    MAP_INACTIVE: 'not available where you are now',
    RATE_LIMITED: 'pressed too soon; try again in a moment',
    HOLD_NOT_ALLOWED: 'this action cannot be held',
    FILTERED: 'the game filtered it out',
    FAILED: 'the game could not do it',
  };
  return { ok, text: ok ? 'Done.' : `${why[r.outcome.status] ?? r.outcome.status}${r.outcome.message ? ` (${r.outcome.message})` : ''}.` };
}

/** The raw frame as indented JSON for the inspector, cut after `maxLines` lines. */
export function inspectorText(raw: Obj, maxLines = 400): { text: string; cut: boolean } {
  const lines = JSON.stringify(raw, null, 2).split('\n');
  return lines.length <= maxLines ? { text: lines.join('\n'), cut: false } : { text: lines.slice(0, maxLines).join('\n'), cut: true };
}

/** At most one call per `ms` (the inspector follows the stream at 1 Hz, not 10). */
export function gate(ms: number, now: () => number = Date.now): () => boolean {
  let last = -Infinity;
  return () => {
    const t = now();
    if (t - last < ms) return false;
    last = t;
    return true;
  };
}

/**
 * What an event of stream `event` means for a store on stream `current`: `stale` (an older
 * stream, dropped), `same`, or `new` (a newer stream: the old stream's frame and count go
 * before anything of the new one is shown).
 */
export function sessionStep(current: number, event: number): 'stale' | 'same' | 'new' {
  return event < current ? 'stale' : event > current ? 'new' : 'same';
}

/**
 * The channel to pin when a status arrives. A stream that ended (stopped here or in another
 * window, e.g. the display's Stop) pins the channel that was streaming while none is picked, so
 * [`telemetryTarget`] does not fall back to another channel that the Live screen would then
 * start. That pin (`auto`) is let go when a stream starts on another channel (started from
 * another window), so the target follows it again; a channel picked by hand is never changed.
 */
export function pinStep(
  s: { picked: string | null; auto: string | null },
  was: { install: string; channel: string } | null | undefined,
  now: { install: string; channel: string } | null | undefined,
): { picked: string | null; auto: string | null } {
  const key = (c: { install: string; channel: string }) => `${c.install}/${c.channel}`;
  // A pin made here earlier and not changed since.
  const auto = s.auto !== null && s.picked === s.auto ? s.auto : null;
  if (!s.picked && was && !now) return { picked: key(was), auto: key(was) };
  if (auto && now && key(now) !== auto) return { picked: null, auto: null };
  return { picked: s.picked, auto };
}

/**
 * The channel live telemetry is for: the one picked, else the streaming one, else the one
 * whose USER.cfg has the telemetry line (only one channel carries it), else the app's
 * channel, else the first offered. `offered` holds offered channels only.
 */
export function telemetryTarget<C extends { install: string; channel: string; telemetry_line: { state: string } }>(
  offered: readonly C[],
  picked: string | null,
  streaming: { install: string; channel: string } | null,
  appKey: string | null,
): C | null {
  const key = (c: { install: string; channel: string }) => `${c.install}/${c.channel}`;
  const byKey = (k: string | null) => (k ? (offered.find((c) => key(c) === k) ?? null) : null);
  return byKey(picked) ?? (streaming ? byKey(key(streaming)) : null) ?? offered.find((c) => c.telemetry_line.state === 'set') ?? byKey(appKey) ?? offered[0] ?? null;
}

/** Numbers async answers so only the latest one is used (`const n = next(); ...; if (latest(n))`). */
export function sequencer(): { next: () => number; latest: (n: number) => boolean } {
  let seq = 0;
  return { next: () => ++seq, latest: (n) => n === seq };
}

// ---- History graphs (sc-telemetry `/api/history` sparklines) --------------------------------

/** One graph: its series, label, how its values read and its fixed range (null: from the data). */
export interface SeriesSpec {
  key: TelemetrySeriesKey;
  label: string;
  /** Fixed range, else fitted to the visible values. */
  min: number | null;
  max: number | null;
  /** Below this the line is drawn as a warning (fractions and health only). */
  low: number | null;
  text: (v: number | null) => string;
}

const health = (v: number | null) => (v === null ? '—' : `${Math.round(v)}%`);

/** The graphs, in screen order: flight, then ship, then pilot. */
export const SERIES: readonly SeriesSpec[] = [
  { key: 'speed', label: 'Speed', min: 0, max: null, low: null, text: (v) => fixed(v, 0, 'm/s') },
  { key: 'g', label: 'G', min: null, max: null, low: null, text: (v) => fixed(v, 2) },
  { key: 'hydrogen_fuel', label: 'Hydrogen fuel', min: 0, max: 1, low: 0.15, text: pct },
  { key: 'quantum_fuel', label: 'Quantum fuel', min: 0, max: 1, low: 0.15, text: pct },
  { key: 'hull', label: 'Hull', min: 0, max: 1, low: 0.3, text: pct },
  { key: 'shield', label: 'Shields', min: 0, max: 1, low: 0.1, text: pct },
  { key: 'health', label: 'Health', min: 0, max: 100, low: 30, text: health },
  { key: 'oxygen', label: 'Oxygen', min: 0, max: 1, low: 0.2, text: pct },
  { key: 'heart_rate', label: 'Heart rate', min: null, max: null, low: null, text: (v) => fixed(v, 0, 'bpm') },
  { key: 'body_temperature', label: 'Body temp', min: null, max: null, low: null, text: (v) => fixed(v, 1, '°C') },
  { key: 'boost', label: 'Boost', min: 0, max: 1, low: null, text: pct },
  { key: 'vsi', label: 'Vertical speed', min: null, max: null, low: null, text: (v) => fixed(v, 1, 'm/s') },
];

/** The History card's three groups of four graphs. */
export type HistoryGroup = 'flight' | 'ship' | 'pilot';
export const HISTORY_GROUPS: readonly { id: HistoryGroup; label: string; keys: readonly TelemetrySeriesKey[] }[] = [
  { id: 'flight', label: 'Flight', keys: ['speed', 'vsi', 'g', 'boost'] },
  { id: 'ship', label: 'Ship', keys: ['hull', 'shield', 'hydrogen_fuel', 'quantum_fuel'] },
  { id: 'pilot', label: 'Pilot', keys: ['health', 'oxygen', 'heart_rate', 'body_temperature'] },
];
/** localStorage key of the History card's group choice. */
export const HISTORY_GROUP_KEY = 'starorg.telemetry.history_group';

/** The group to show: the stored choice, else by context (the pilot seat: Flight; another seat: Ship; on foot or no context: Pilot). */
export function historyGroup(stored: string | null | undefined, mode: ContextMode | null | undefined): HistoryGroup {
  if (HISTORY_GROUPS.some((g) => g.id === stored)) return stored as HistoryGroup;
  if (mode === 'pilot') return 'flight';
  if (mode === 'gunner' || mode === 'crew') return 'ship';
  return 'pilot';
}

/** The windows a graph can show. */
export const WINDOWS = [
  { id: '60', label: '1 min', ms: 60_000 },
  { id: '300', label: '5 min', ms: 300_000 },
  { id: '600', label: '10 min', ms: 600_000 },
] as const;

const SERIES_KEYS: readonly TelemetrySeriesKey[] = ['speed', 'g', 'hydrogen_fuel', 'quantum_fuel', 'hull', 'shield', 'health', 'oxygen', 'heart_rate', 'body_temperature', 'boost', 'vsi'];

/**
 * The client's history after an answer of `telemetry_history`: the answer itself on a reset
 * (or with nothing before), else the old samples and the new ones, the oldest cut so at most
 * `capacity` stay. Never mutates `prev`.
 */
export function mergeHistory(prev: TelemetryHistory | null, next: TelemetryHistory): TelemetryHistory {
  if (!prev || next.reset || next.epoch !== prev.epoch) return next;
  if (next.t_ms.length === 0) return prev;
  const last = prev.t_ms.at(-1) ?? -Infinity;
  // Only what is newer than the newest kept (an answer may overlap a slow earlier one).
  const from = next.t_ms.findIndex((t) => t > last);
  if (from === -1) return prev;
  const cap = Math.max(1, next.capacity);
  const join = <X>(a: X[], b: X[]) => [...a, ...b.slice(from)].slice(-cap);
  const series = {} as TelemetryHistory['series'];
  for (const k of SERIES_KEYS) series[k] = join(prev.series[k], next.series[k]);
  return { ...next, reset: false, t_ms: join(prev.t_ms, next.t_ms), series };
}

/**
 * Only the newest request's answer counts: `next()` numbers a request (and makes every earlier
 * one stale), `current(n)` says whether the answer of request `n` may still be used. A slow
 * answer landing after a newer request (a Clear, a reset) is dropped instead of shown.
 */
export class Latest {
  private n = 0;
  next(): number {
    return ++this.n;
  }
  current(n: number): boolean {
    return n === this.n;
  }
}

/**
 * When to read the join history again for a revision `rev` of the Game.log view (`null`: no
 * view yet): `skip` when what is held already is that revision (or, without a view, when a list
 * is held or on its way); `now` when the last read is at least `everyMs` ago; else `later` with
 * the wait, so a backfill that moves the revision many times in a row reads it once a second.
 */
export function sessionsReload(rev: number | null, held: number | null, loading: boolean, sinceLastMs: number, everyMs: number): { at: 'skip' } | { at: 'now' } | { at: 'later'; waitMs: number } {
  if (rev === null ? held !== null || loading : held === rev) return { at: 'skip' };
  if (sinceLastMs >= everyMs) return { at: 'now' };
  return { at: 'later', waitMs: everyMs - sinceLastMs };
}

/** The range a graph spans: the spec's fixed ends, else the visible values with a little room (never empty). */
export function seriesRange(values: readonly (number | null)[], spec: Pick<SeriesSpec, 'min' | 'max'>): { min: number; max: number } {
  let lo = Infinity;
  let hi = -Infinity;
  for (const v of values) {
    if (v === null) continue;
    if (v < lo) lo = v;
    if (v > hi) hi = v;
  }
  if (lo === Infinity) {
    lo = spec.min ?? 0;
    hi = spec.max ?? 1;
  }
  let min = spec.min ?? lo;
  let max = spec.max ?? hi;
  if (spec.min === null || spec.max === null) {
    const pad = (max - min) * 0.08 || Math.max(Math.abs(max), 1) * 0.1;
    if (spec.min === null) min -= pad;
    if (spec.max === null) max += pad;
  }
  if (max <= min) max = min + 1;
  return { min, max };
}

/**
 * An SVG path for one series over `[end - span, end]` in a `w` x `h` box (y up): `M`/`L`
 * runs, broken where a value is missing or two samples are more than `gapMs` apart.
 * Samples before the window are left out. Coordinates rounded to 0.1.
 */
export function sparkPath(t: readonly number[], v: readonly (number | null)[], o: { w: number; h: number; end: number; span: number; min: number; max: number; gapMs: number }): string {
  const start = o.end - o.span;
  const r = (x: number) => Math.round(x * 10) / 10;
  const sy = o.h / (o.max - o.min);
  const sx = o.w / o.span;
  let d = '';
  let prevT = -Infinity;
  let open = false;
  for (let i = 0; i < t.length; i++) {
    const ti = t[i]!;
    const vi = v[i];
    if (ti < start || vi === null || vi === undefined) {
      open = false;
      prevT = ti;
      continue;
    }
    const x = r((ti - start) * sx);
    const y = r(o.h - (Math.min(o.max, Math.max(o.min, vi)) - o.min) * sy);
    d += `${open && ti - prevT <= o.gapMs ? 'L' : 'M'}${x} ${y}`;
    open = true;
    prevT = ti;
  }
  return d;
}

/** The newest value of a series that is not missing. */
export function latestValue(v: readonly (number | null)[]): number | null {
  for (let i = v.length - 1; i >= 0; i--) if (v[i] !== null && v[i] !== undefined) return v[i]!;
  return null;
}

/** Lowest and highest value inside the window (null without any). */
export function windowStats(t: readonly number[], v: readonly (number | null)[], start: number): { min: number; max: number } | null {
  let min = Infinity;
  let max = -Infinity;
  for (let i = 0; i < t.length; i++) {
    const x = v[i];
    if (t[i]! < start || x === null || x === undefined) continue;
    min = Math.min(min, x);
    max = Math.max(max, x);
  }
  return min === Infinity ? null : { min, max };
}

// ---- Recordings and replay ---------------------------------------------------------------

/** `95_000` as `1:35`, `3_725_000` as `1:02:05`. */
export function clockText(ms: number | null | undefined): string {
  if (ms === null || ms === undefined || !Number.isFinite(ms) || ms < 0) return '—';
  const s = Math.floor(ms / 1000);
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const ss = String(s % 60).padStart(2, '0');
  return h > 0 ? `${h}:${String(m).padStart(2, '0')}:${ss}` : `${m}:${ss}`;
}

/** A recording's line in the list: when (local time), channel and length. */
export function recordingText(r: TelemetryRecording, locale?: string): string {
  const when = r.started_ms === null ? r.name : new Date(r.started_ms).toLocaleString(locale, { dateStyle: 'medium', timeStyle: 'short' });
  return [when, r.channel, r.duration_ms === null ? null : clockText(r.duration_ms)].filter(Boolean).join(' · ');
}

/** Replay speeds offered. */
export const SPEEDS = [0.25, 0.5, 1, 2, 4, 8, 16] as const;

export function speedText(s: number): string {
  return `${s}×`;
}

// ---- Game.log events and people (the Events and People panels) ------------------------------

const EVENT_TONE: Partial<Record<GameLogEventKind, StatusTone>> = {
  session_dropped: 'destructive',
  session_hub_down: 'warning',
  vehicle_destroyed: 'warning',
  corpse_items: 'warning',
  respawned: 'warning',
  session_join: 'success',
  session_hub_up: 'success',
  qt_arrived: 'info',
  qt_route: 'info',
  zone: 'info',
  refinery_done: 'success',
  injury: 'warning',
};

/** The tone of an event's badge. */
export function eventTone(kind: GameLogEventKind): StatusTone {
  return EVENT_TONE[kind] ?? 'muted';
}

const EVENT_LABEL: Record<GameLogEventKind, string> = {
  log_started: 'Game',
  session_join: 'Joined',
  session_shard_change: 'Shard',
  session_leave: 'Left',
  session_system: 'System',
  session_queue: 'Queue',
  session_hub_down: 'Hub',
  session_hub_up: 'Hub',
  session_disconnect: 'Disconnect',
  session_dropped: 'Dropped',
  nearby_ship: 'Nearby',
  qt_route: 'Route',
  qt_arrived: 'Quantum',
  zone: 'Zone',
  vehicle_released: 'Seat',
  vehicle_destroyed: 'Destroyed',
  corpse_items: 'Corpse',
  spawned: 'Spawn',
  respawned: 'Respawn',
  refinery_done: 'Refinery',
  injury: 'Injury',
};

export function eventLabel(kind: GameLogEventKind): string {
  return EVENT_LABEL[kind] ?? kind;
}

/** `14:03:27` (local time, or `tz`) for a log time; `—` without one. */
export function clock(ms: number | null, tz?: string): string {
  if (ms === null) return '—';
  return new Date(ms).toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit', second: '2-digit', hour12: false, timeZone: tz });
}

/** Newest first, at most `max` (the panel's list). */
export function recentEvents(v: GameLogView | null, max = 100): GameLogEvent[] {
  if (!v || !Array.isArray(v.events)) return [];
  return v.events.slice(-max).reverse();
}

export const RELATION_ORDER: readonly PersonRelation[] = ['crew', 'party', 'party_likely', 'nearby'];
export const RELATION_TITLE: Record<PersonRelation, string> = { crew: 'Crew', party: 'Party', party_likely: 'Party?', nearby: 'Nearby' };

/** People by their strongest relation, in panel order; empty groups left out. */
export function groupPeople(people: readonly GameLogPerson[] | null | undefined): { relation: PersonRelation; title: string; people: GameLogPerson[] }[] {
  if (!Array.isArray(people)) return [];
  return RELATION_ORDER.map((r) => ({ relation: r, title: RELATION_TITLE[r], people: people.filter((p) => p.relation === r) })).filter((g) => g.people.length > 0);
}

/** One line on where you are: system, the route's start location, the ATC you last hailed (labelled as from the log), zone. */
export function whereText(v: GameLogView): string {
  const s = v.signals;
  const parts: string[] = [];
  if (v.session.system) parts.push(v.session.system);
  if (s.location && s.location !== v.session.system) parts.push(s.location);
  if (s.atc?.name) parts.push(`near ${s.atc.name} (ATC, from Game.log)`);
  if (s.zone) parts.push(s.zone.text);
  else if (s.armistice) parts.push('Armistice zone');
  return parts.length ? parts.join(' · ') : 'Not known yet';
}

// ---- Sessions: the server and shard join history (the Sessions panel) ---------------------

export const LEFT_REASON: Record<LeftReason, { label: string; tone: StatusTone; hint: string }> = {
  leave: { label: 'Left', tone: 'muted', hint: 'Back at the main menu, or joined another shard' },
  shard_change: { label: 'Shard change', tone: 'info', hint: 'The game moved you to another shard' },
  disconnect: { label: 'Quit', tone: 'muted', hint: 'You disconnected (quit, exit to menu)' },
  dropped: { label: 'Dropped', tone: 'destructive', hint: 'The connection dropped (kicked, timed out, server gone)' },
  log_end: { label: 'Log ended', tone: 'muted', hint: 'The game closed (or the log ended) while on the shard' },
};

/** 3725 as `1h 02m`, 754 as `12m 34s`, 45 as `45s`; `—` without one. */
export function durationText(s: number | null | undefined): string {
  if (s === null || s === undefined || !Number.isFinite(s) || s < 0) return '—';
  const n = Math.floor(s);
  const h = Math.floor(n / 3600);
  const m = Math.floor((n % 3600) / 60);
  const p = (x: number) => String(x).padStart(2, '0');
  return h > 0 ? `${h}h ${p(m)}m` : m > 0 ? `${m}m ${p(n % 60)}s` : `${n % 60}s`;
}

/** A row's region name for the filter (`Unknown` without one). */
export function regionOf(s: Pick<TelemetryStint, 'region' | 'region_code'>): string {
  return s.region ?? s.region_code?.toUpperCase() ?? 'Unknown';
}

export interface SessionRow {
  stint: TelemetryStint;
  key: string;
  /** The stint before it on the same channel was on this shard too. */
  sameShard: boolean;
}

/**
 * The panel's rows: `items` newest first, filtered by channel and region (`all` for any). The
 * same-shard marker compares with the previous stint of the same channel in the whole list,
 * so a filter does not change it.
 */
export function sessionRows(items: readonly TelemetryStint[] | null | undefined, channel = 'all', region = 'all'): SessionRow[] {
  if (!Array.isArray(items)) return [];
  // Oldest to newest: the last shard seen per channel.
  const last = new Map<string, string>();
  const same: boolean[] = new Array<boolean>(items.length).fill(false);
  for (let i = items.length - 1; i >= 0; i--) {
    const s = items[i]!;
    const ch = s.channel ?? '?';
    same[i] = last.get(ch) === s.shard;
    last.set(ch, s.shard);
  }
  const rows: SessionRow[] = items.map((s, i) => ({ stint: s, key: `${s.log_started ?? ''}|${s.joined_ms}|${s.shard}`, sameShard: same[i]! }));
  return rows.filter((r) => (channel === 'all' || (r.stint.channel ?? '?') === channel) && (region === 'all' || regionOf(r.stint) === region));
}

/** The channels and regions present, for the filters (sorted). */
export function sessionFilters(items: readonly TelemetryStint[] | null | undefined): { channels: string[]; regions: string[] } {
  if (!Array.isArray(items)) return { channels: [], regions: [] };
  const channels = [...new Set(items.map((s) => s.channel ?? '?'))].sort();
  const regions = [...new Set(items.map(regionOf))].sort();
  return { channels, regions };
}

/** `Mon 23 Nov, 14:03` (local time, or `tz`). */
export function whenText(ms: number, tz?: string): string {
  return new Date(ms).toLocaleString('en-GB', { weekday: 'short', day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit', hour12: false, timeZone: tz });
}

// ---- Tabs (Now, Actions, Missions, Session, Stats, Recordings) ------------------------------

/** The Live telemetry screen's tabs, in order. The Session tab keeps the id `events` (and its saved value). */
export type TelemetryTab = 'now' | 'actions' | 'missions' | 'events' | 'stats' | 'recordings';

export const TELEMETRY_TABS: readonly { id: TelemetryTab; label: string; hint: string }[] = [
  { id: 'now', label: 'Now', hint: 'Cockpit, alerts and history' },
  { id: 'actions', label: 'Actions', hint: 'Game actions and their states' },
  { id: 'missions', label: 'Missions', hint: 'Open contracts, cooldowns and earnings' },
  { id: 'events', label: 'Session', hint: 'This session, the server, events and people' },
  { id: 'stats', label: 'Stats', hint: 'Mission and shard history' },
  { id: 'recordings', label: 'Recordings', hint: 'Recorded sessions and the raw frame' },
];

/** localStorage key of the last tab (remembered across app starts). */
export const TELEMETRY_TAB_KEY = 'starorg.telemetry.tab';

/** A stored tab id, or `now` for anything else. */
export function parseTab(v: string | null | undefined): TelemetryTab {
  return TELEMETRY_TABS.some((t) => t.id === v) ? (v as TelemetryTab) : 'now';
}

/** The tab after `dir` steps among `tabs` (wraps), for the arrow keys of the tab list. */
export function stepTab(tab: TelemetryTab, dir: number, tabs: readonly TelemetryTab[] = TELEMETRY_TABS.map((t) => t.id)): TelemetryTab {
  const i = tabs.indexOf(tab);
  const n = tabs.length;
  return tabs[(((i < 0 ? 0 : i) + dir) % n + n) % n]!;
}

/**
 * The two sidebar pages the tabs live on (docs/plans/specs/cockpit-group.md): Live telemetry
 * (Now, Actions) and Missions & stats (Missions, Session, Stats, Recordings). One screen
 * (TelemetryScreen.svelte), one view state; each page remembers its own tab.
 */
export type TelemetryPage = 'live' | 'missions';
export const PAGE_TABS: Record<TelemetryPage, readonly TelemetryTab[]> = {
  live: ['now', 'actions'],
  missions: ['missions', 'events', 'stats', 'recordings'],
};
/** The sidebar screen of each page (nav.ts). */
export const PAGE_SCREEN = { live: 'telemetry', missions: 'tele-missions' } as const satisfies Record<TelemetryPage, string>;
/** The tab list's accessible name on each page. */
export const PAGE_TABS_LABEL: Record<TelemetryPage, string> = { live: 'Live telemetry sections', missions: 'Missions and stats sections' };
/** localStorage key of each page's last tab. Live keeps the old key (it held any of the six tabs before the split). */
export const TELEMETRY_TAB_KEYS: Record<TelemetryPage, string> = { live: TELEMETRY_TAB_KEY, missions: 'starorg.telemetry.missions.tab' };

/** The page a tab lives on. */
export const pageOfTab = (t: TelemetryTab): TelemetryPage => (PAGE_TABS.live.includes(t) ? 'live' : 'missions');

/** A page's tabs, in order, with labels and hints. */
export const tabsOf = (page: TelemetryPage) => TELEMETRY_TABS.filter((t) => PAGE_TABS[page].includes(t.id));

/** A stored tab of `page`, or the page's first tab for anything else. */
export function parsePageTab(v: string | null | undefined, page: TelemetryPage): TelemetryTab {
  const t = parseTab(v);
  return t === v && pageOfTab(t) === page ? t : PAGE_TABS[page][0]!;
}

/**
 * Both pages' remembered tabs, from what is stored. The Live key held any of the six tabs before
 * the split: one of the moved tabs (Missions, Session, Stats, Recordings) goes to Missions &
 * stats (unless that page already remembers one) and Live starts on Now. `migrated`: what to
 * write back (null: nothing changed).
 */
export function readPageTabs(live: string | null | undefined, missions: string | null | undefined): { live: TelemetryTab; missions: TelemetryTab; migrated: { live: TelemetryTab; missions: TelemetryTab } | null } {
  const old = parseTab(live);
  const moved = old === live && pageOfTab(old) === 'missions';
  const m = parsePageTab(missions, 'missions');
  const keptMissions = m === missions;
  const out = { live: parsePageTab(live, 'live'), missions: moved && !keptMissions ? old : m };
  return { ...out, migrated: moved ? out : null };
}

/** Read both pages' tabs from `store` (localStorage), migrating an old Live value once. */
export function loadPageTabs(store: Pick<Storage, 'getItem' | 'setItem'>): Record<TelemetryPage, TelemetryTab> {
  const r = readPageTabs(store.getItem(TELEMETRY_TAB_KEYS.live), store.getItem(TELEMETRY_TAB_KEYS.missions));
  if (r.migrated) {
    store.setItem(TELEMETRY_TAB_KEYS.live, r.migrated.live);
    store.setItem(TELEMETRY_TAB_KEYS.missions, r.migrated.missions);
  }
  return { live: r.live, missions: r.missions };
}

/** Which tab each section of [`sectionPlan`] lives on. */
export const SECTION_TAB: Record<SectionId, TelemetryTab> = {
  alerts: 'now',
  history: 'now',
  actions: 'actions',
  missions: 'missions',
  gamelog: 'events',
  recordings: 'recordings',
  raw: 'recordings',
};

/** The "Not active" rows of one tab. The Session tab also lists Missions when Game.log events are on (its session and server cards need it). */
export function rowsForTab(rows: readonly InactiveRow[] | null | undefined, tab: TelemetryTab): InactiveRow[] {
  if (!Array.isArray(rows)) return [];
  const list = rows as readonly InactiveRow[];
  const gamelogOff = list.some((r) => r.id === 'gamelog');
  return list.filter((r) => SECTION_TAB[r.id] === tab || (tab === 'events' && r.id === 'missions' && !gamelogOff));
}

export interface TabBadge {
  /** A short count beside the label ("13", "1 open"); null for none. */
  count: string | null;
  /** The count says something is going on (primary colour). */
  hot: boolean;
  /** A dot: something new or alerting there since you last looked; null for none. */
  dot: StatusTone | null;
  /** What the count and the dot mean, in one sentence (title and screen reader text). */
  hint: string | null;
}

const NO_BADGE: TabBadge = { count: null, hot: false, dot: null, hint: null };
const TONE_RANK: Record<StatusTone, number> = { muted: 0, success: 1, info: 2, warning: 3, destructive: 4 };

/** The highest seq of a Game.log view's events (null without any). */
export function lastEventSeq(events: readonly Pick<GameLogEvent, 'seq'>[] | null | undefined): number | null {
  if (!Array.isArray(events) || events.length === 0) return null;
  let m = events[0]!.seq;
  for (const e of events) if (e.seq > m) m = e.seq;
  return m;
}

/**
 * The badge of each tab. A dot shows only on a tab you are not looking at: a cockpit warning
 * (Now), events newer than the last one you saw (Events; the worst tone among them), more open
 * contracts than when you last looked (Missions), a recording running or failing (Recordings).
 */
export function tabBadges(s: {
  tab: TelemetryTab;
  /** Cockpit warnings (annunciators) in the latest frame. */
  warnings: number;
  /** null while Game.log events are off. */
  events: readonly Pick<GameLogEvent, 'seq' | 'kind'>[] | null;
  /** The last event seq seen on the Session tab (id `events`) (null: none yet). */
  eventsSeen: number | null;
  /** Open contracts now; null while Missions is off or not read yet. */
  openContracts: number | null;
  /** Open contracts when the Missions tab was last shown. */
  openSeen: number;
  recordings: number;
  recordingNow: boolean;
  recordError: boolean;
}): Record<TelemetryTab, TabBadge> {
  const away = (t: TelemetryTab) => s.tab !== t;

  const now: TabBadge = s.warnings > 0 && away('now') ? { ...NO_BADGE, dot: 'destructive', hint: `${s.warnings} ${s.warnings === 1 ? 'warning' : 'warnings'} in the cockpit` } : NO_BADGE;

  let events: TabBadge = NO_BADGE;
  if (Array.isArray(s.events)) {
    const fresh = s.eventsSeen === null ? [] : s.events.filter((e) => e.seq > s.eventsSeen!);
    let tone: StatusTone = 'info';
    for (const e of fresh) {
      const t = eventTone(e.kind);
      if (TONE_RANK[t] > TONE_RANK[tone]) tone = t;
    }
    const n = s.events.length;
    const dot = fresh.length > 0 && away('events') ? tone : null;
    events = { count: n ? String(n) : null, hot: false, dot, hint: dot ? `${fresh.length} new since you last looked` : n ? `${n} events this session` : null };
  }

  let missions: TabBadge = NO_BADGE;
  if (s.openContracts !== null) {
    const n = s.openContracts;
    const dot = n > s.openSeen && away('missions') ? 'info' : null;
    missions = { count: n ? `${n} open` : null, hot: n > 0, dot, hint: n ? `${n} open ${n === 1 ? 'contract' : 'contracts'}${dot ? ', new since you last looked' : ''}` : null };
  }

  let recordings: TabBadge = { ...NO_BADGE, count: s.recordings ? String(s.recordings) : null, hint: s.recordings ? `${s.recordings} ${s.recordings === 1 ? 'recording' : 'recordings'}` : null };
  if (s.recordError) recordings = { ...recordings, dot: 'destructive', hint: 'Recording stopped with an error' };
  else if (s.recordingNow) recordings = { ...recordings, dot: 'destructive', hint: 'Recording this session' };

  return { now, actions: NO_BADGE, missions, events, stats: NO_BADGE, recordings };
}

/** Each page's name, as in the sidebar (nav.ts LIVE_GROUP). */
export const PAGE_LABEL: Record<TelemetryPage, string> = { live: 'Live telemetry', missions: 'Missions & stats' };

/** The other page's tabs with a dot, folded into one: the strongest dot and every hint. */
export interface OtherPageBadge {
  page: TelemetryPage;
  label: string;
  dot: StatusTone;
  hint: string;
}

/**
 * What happened on the other page (its tabs' dots from [`tabBadges`]), so the tab list can say
 * so beside its own tabs: new Session events or more open contracts seen from Live telemetry,
 * cockpit warnings from Missions & stats. Null when none of its tabs has a dot.
 */
export function otherPageBadge(page: TelemetryPage, badges: Record<TelemetryTab, TabBadge>): OtherPageBadge | null {
  const other: TelemetryPage = page === 'live' ? 'missions' : 'live';
  let dot: StatusTone | null = null;
  const hints: string[] = [];
  for (const t of PAGE_TABS[other]) {
    const b = badges[t];
    if (!b.dot) continue;
    if (dot === null || TONE_RANK[b.dot] > TONE_RANK[dot]) dot = b.dot;
    if (b.hint) hints.push(`${TELEMETRY_TABS.find((x) => x.id === t)?.label ?? t}: ${b.hint}`);
  }
  return dot === null ? null : { page: other, label: PAGE_LABEL[other], dot, hint: hints.join('; ') };
}

/** One line of the glance bar shown above the other tabs: the cockpit's key numbers. */
export interface GlanceItem {
  id: string;
  label: string;
  text: string;
  /** 0..1 for a small bar; null for none. */
  bar: number | null;
  low: boolean;
  /** Dropped first when the bar is narrow (under 1000px). */
  optional: boolean;
  /** Dropped too when the bar is very narrow (under 760px). */
  narrow?: boolean;
}

/**
 * The glance bar (same low marks as the cockpit): in a ship speed, hull, shields, health,
 * quantum fuel, oxygen; on foot health and oxygen. Also the innermost place name (`place`), a
 * quantum item only while traveling ("Quantum 0:42" to arrival) and the CrimeStat only at 1 or more.
 * `mode`: the live context's, so a blind seat reads "unknown" as on the cockpit ([`seatView`]).
 */
export function glanceItems(snap: Pick<TelemetrySnapshot, 'ship' | 'vitals'> & Partial<Pick<TelemetrySnapshot, 'actor' | 'place'>> | null | undefined, mode: ContextMode | null = null): { title: string | null; place: string | null; crimeStat: number | null; items: GlanceItem[] } {
  if (!snap) return { title: null, place: null, crimeStat: null, items: [] };
  const ship = snap.ship;
  const place = snap.place?.name ?? null;
  const cs = snap.actor?.crime_stat ?? null;
  const crimeStat = cs !== null && cs >= 1 ? cs : null;
  const health = snap.vitals.health === null || snap.vitals.health === undefined ? null : snap.vitals.health / 100;
  const oxygen = snap.vitals.oxygen ?? null;
  const item = (id: string, label: string, v: number | null, low: number, optional = false): GlanceItem => ({ id, label, text: pct(v), bar: v, low: isLow(v, low), optional });
  if (!ship) return { title: 'On foot', place, crimeStat, items: [item('health', 'Health', health, 0.3), item('oxygen', 'Oxygen', oxygen, 0.2)] };
  const seen = seatView(snap, mode);
  const unknown = (id: string, label: string, optional = false): GlanceItem => ({ id, label, text: 'unknown', bar: null, low: false, optional });
  const q = ship.quantum ?? null;
  const travel: GlanceItem[] = q && q.state === 'traveling' ? [{ id: 'qt', label: 'Quantum', text: q.eta_s === null ? 'traveling' : clockText(q.eta_s * 1000), bar: null, low: false, optional: false, narrow: true }] : [];
  return {
    title: shipLabel(ship.name) ?? 'In a ship',
    place,
    crimeStat,
    items: [
      seen.blind && seen.speed === null ? unknown('speed', 'Speed') : { id: 'speed', label: 'Speed', text: fixed(seen.speed, 0, 'm/s'), bar: null, low: false, optional: false },
      ...travel,
      item('hull', 'Hull', ship.hull ?? null, 0.3),
      item('shields', 'Shields', ship.shield ?? null, 0.1),
      item('health', 'Health', health, 0.3),
      seen.blind ? unknown('qfuel', 'Quantum fuel', true) : item('qfuel', 'Quantum fuel', seen.quantum_fuel, 0.15, true),
      item('oxygen', 'Oxygen', oxygen, 0.2, true),
    ],
  };
}
