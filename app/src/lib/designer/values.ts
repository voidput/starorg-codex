/**
 * Signal values for drawing a panel (docs/plans/specs/v2-panel-designer.md 3.1, 4): the
 * `telemetry_signals` answer (contract/signals.rs encoding) read into one `Reading` per signal,
 * the adapter into the `RuleValues` shape rules.ts and panel.ts `elementsFor` read, tones and
 * number formats. Pure; node tests only (tests/designervalues.test.ts).
 *
 * Every special case has its own reading, so each element draws it on purpose:
 * `no_data` (null), `no_ship`, `na`, `unknown_signal` (an id this build lacks), `identity`
 * (never served to a panel), `no_watch` (a Game.log watch that is not set up on this PC),
 * `alert_off` (an alert the user switched off), `hidden` (`nav.*`: where the player is, in an answer
 * only where the player shows it), `needs_log` and `needs_missions` (values of a switch
 * that is off: "Read Game.log events", "Missions"), `bad` (a value of a shape the encoding does not have),
 * for a plugin's live value (pluginValues.ts) `no_plugin` (no installed plugin declares it), for one
 * and for this PC's own (`pc.*`, pcValues.ts) `not_here` (an answer that is not for this PC's own
 * windows; for the server the player is on, not for their own screens, serverValues.ts), and for the latter `hidden_here` (this window's switch hides them).
 */
import type { SignalWire, TelemetrySignals } from '../contract/telemetry';
import type { RuleValues } from './rules.ts';
import { isPcHidden, isPcId } from './pcValues.ts';
import { isSentId, sentWords } from './sent.ts';
import { isServerId } from './serverValues.ts';
import { defOf, isPluginId, pluginSourcesKnown } from './pluginValues.ts';
import { signalDef, type SignalDef } from './signals.ts';
import type { Format, Tone, ToneRule } from './panel.ts';

export type Reading =
  | { t: 'no_data' }
  | { t: 'no_ship' }
  | { t: 'na' }
  | { t: 'unknown_signal' }
  | { t: 'no_watch' }
  | { t: 'alert_off' }
  | { t: 'needs_log' }
  | { t: 'needs_missions' }
  | { t: 'identity' }
  | { t: 'hidden' }
  | { t: 'bad' }
  | { t: 'no_plugin' }
  /** A plugin that is installed and does not run; a value it did not set again in time. */
  | { t: 'plugin_off' }
  | { t: 'plugin_old' }
  | { t: 'not_here' }
  | { t: 'hidden_here' }
  | { t: 'bool'; v: boolean }
  /** `approx`: worked out since the last reading of the position, drawn with "≈". */
  | { t: 'number'; v: number; approx?: true }
  | { t: 'text'; v: string }
  | { t: 'state'; key: string; on: boolean | null; pending: boolean; caution: boolean }
  | { t: 'ratios'; v: number[] }
  | { t: 'alert'; active: boolean; value: number | null }
  | { t: 'pulse'; count: number };

/** The readings with no value to draw. */
export type MissingReading = Extract<Reading, { t: 'no_data' | 'no_ship' | 'na' | 'unknown_signal' | 'no_watch' | 'alert_off' | 'needs_log' | 'needs_missions' | 'identity' | 'hidden' | 'bad' | 'no_plugin' | 'plugin_off' | 'plugin_old' | 'not_here' | 'hidden_here' }>;

export function isMissing(r: Reading): r is MissingReading {
  return Object.prototype.hasOwnProperty.call(MISSING_WORD, r.t);
}

/** The words each missing reading is drawn with. */
export const MISSING_WORD: Readonly<Record<MissingReading['t'], string>> = {
  no_data: 'NO DATA',
  no_ship: 'NO SHIP',
  na: 'N/A',
  unknown_signal: 'Needs a newer version',
  no_watch: 'Needs a log watch',
  alert_off: 'Alert switched off',
  needs_log: 'Turn on Read Game.log events',
  needs_missions: 'Turn on Missions in Settings',
  identity: 'Not shown here',
  hidden: 'Position is hidden',
  bad: 'N/A',
  no_plugin: 'Plugin not installed',
  plugin_off: 'Plugin is off',
  plugin_old: 'Value is too old',
  not_here: 'Not shown here',
  hidden_here: 'Hidden on this window',
};

const SHIPS_OWN = /^(ship|control)\./;
const NO_PLUGIN_DATA = 'No data from the plugin';
/**
 * Why there is nothing to read, in a line for a panel, a banner or a key. "Not on this ship" is for
 * the ship's own values alone (`id`: the signal read, when there is one).
 */
export function whyMissing(r: MissingReading, id?: string): string {
  switch (r.t) {
    case 'no_data':
      return id !== undefined && isPluginId(id) ? NO_PLUGIN_DATA : 'No data from the game';
    case 'no_ship':
      return 'Not in a ship';
    case 'na':
      return id === undefined || SHIPS_OWN.test(id) ? 'Not on this ship' : 'Not available now';
    default:
      return MISSING_WORD[r.t];
  }
}

/** A key's state word has room for one short word; the reason beside it says the rest. */
export const keyWord = (r: MissingReading): string => (r.t === 'alert_off' || /plugin/.test(r.t) || r.t === 'not_here' || r.t === 'hidden_here' ? MISSING_WORD.na : r.t === 'needs_log' || r.t === 'needs_missions' ? MISSING_WORD.no_data : MISSING_WORD[r.t]);

/** Where the player is (`nav.*`, crates/starorg-signals): identity class, yet a panel may show it. */
export const isPositionSignal = (id: string): boolean => id.startsWith('nav.');
/** Names, the wallet, the account: no panel ever reads these. */
export const neverShown = (d: SignalDef): boolean => d.identity && !isPositionSignal(d.id);
/** The figures of `nav.*` that move on by themselves between two readings of the position. */
const ESTIMATED = /^nav\.(distance|bearing|turn|eta|altitude_diff|near\d\.(distance|bearing))$/;
/** `id` may be an estimate: it is marked "≈" by `nav.quality`, which a panel then reads too. */
export const isEstimated = (id: string): boolean => ESTIMATED.test(id);

const own = (o: object, k: string) => Object.prototype.hasOwnProperty.call(o, k);
const fin = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v);

/** One wire value as a reading (never trusts its shape). */
export function decodeWire(w: SignalWire | undefined): Reading {
  if (w === null || w === undefined) return { t: 'no_data' };
  if (typeof w === 'boolean') return { t: 'bool', v: w };
  if (typeof w === 'number') return fin(w) ? { t: 'number', v: w } : { t: 'na' };
  if (typeof w === 'string') return { t: 'text', v: w };
  if (Array.isArray(w)) return w.every(fin) ? { t: 'ratios', v: w.slice(0, 8) } : { t: 'bad' };
  if (typeof w !== 'object') return { t: 'bad' };
  const o = w as Record<string, unknown>;
  if (own(o, 'special')) return o.special === 'no_ship' ? { t: 'no_ship' } : o.special === 'needs_log' ? { t: 'needs_log' } : { t: 'na' };
  if (own(o, 'key') && typeof o.key === 'string') {
    return { t: 'state', key: o.key, on: typeof o.on === 'boolean' ? o.on : null, pending: o.pending === true, caution: o.caution === true };
  }
  if (own(o, 'active') && typeof o.active === 'boolean') return { t: 'alert', active: o.active, value: fin(o.value) ? o.value : null };
  if (own(o, 'count') && fin(o.count)) return { t: 'pulse', count: o.count };
  return { t: 'bad' };
}

/**
 * A plugin's live value: only an answer for this PC's own windows has the block at all. In it
 * `null` is not set yet and `stale` not set again in time; an id that is not in it belongs to a
 * plugin that is off, stopped, blocked or failed. A value that is not what the plugin declared is never drawn.
 */
function readPluginValue(sig: TelemetrySignals | null, id: string): Reading {
  if (!sig) return { t: 'no_data' };
  const block = sig.plugin_values;
  if (!block || typeof block !== 'object') return { t: 'not_here' };
  const kind = defOf(id)?.kind;
  if (!kind) return { t: pluginSourcesKnown() ? 'no_plugin' : 'no_data' };
  if (!own(block, id)) return { t: 'plugin_off' };
  const w = block[id];
  if (w && typeof w === 'object' && own(w, 'special') && (w as { special: unknown }).special === 'stale') return { t: 'plugin_old' };
  const r = decodeWire(w);
  if (isMissing(r)) return r.t === 'no_data' ? r : { t: 'na' };
  const fits =
    kind.t === 'number' ? r.t === 'number' && r.v >= kind.min! && r.v <= kind.max! : kind.t === 'count' ? r.t === 'number' : kind.t === 'state' ? r.t === 'state' && kind.keys.includes(r.key) : r.t === kind.t;
  return fits ? r : { t: 'na' };
}

/** One of this PC's own values: `null` is no data; a value of another kind than its own is never drawn. */
function readPcValue(sig: TelemetrySignals | null, id: string): Reading {
  if (!sig) return { t: 'no_data' };
  const kind = defOf(id)?.kind;
  if (!kind) return { t: 'unknown_signal' };
  const block = sig.pc_values;
  if (!block || typeof block !== 'object') return { t: 'not_here' };
  if (isPcHidden(block)) return { t: 'hidden_here' };
  const r = decodeWire(own(block, id) ? block[id] : undefined);
  if (isMissing(r)) return r.t === 'no_data' ? r : { t: 'na' };
  const fits = r.t === kind.t && (r.t !== 'number' || r.v >= 0) && (r.t !== 'text' || (kind.t === 'text' && r.v.length <= kind.maxChars));
  return fits ? r : { t: 'na' };
}

/** The server the player is on: only the answers for their own screens on this PC have the block. */
function readServerValue(sig: TelemetrySignals | null, id: string): Reading {
  if (!sig) return { t: 'no_data' };
  const block = sig.server_values;
  if (!block || typeof block !== 'object') return { t: 'not_here' };
  const r = decodeWire(own(block, id) ? block[id] : undefined);
  if (r.t === 'no_data' || r.t === 'needs_log') return r;
  const kind = defOf(id)!.kind;
  if (r.t === 'number') return kind.t === 'number' && r.v >= 0 ? r : { t: 'na' };
  return r.t === 'text' && kind.t === 'text' && r.v.length <= kind.maxChars ? r : { t: 'na' };
}

/** The reading of `id` in an answer (null answer: nothing read yet, NO DATA). */
export function readSignal(sig: TelemetrySignals | null, id: string): Reading {
  if (isPluginId(id)) return readPluginValue(sig, id);
  if (isServerId(id)) return readServerValue(sig, id);
  if (isPcId(id)) return readPcValue(sig, id);
  const def = signalDef(id);
  if (!def) return { t: 'unknown_signal' };
  if (neverShown(def)) return { t: 'identity' };
  if (!sig || !sig.values || typeof sig.values !== 'object' || !own(sig.values, id)) return { t: sig && isPositionSignal(id) ? 'hidden' : 'no_data' };
  // A watch that is not set up reads N/A in its count (publish.rs `LogSignals`).
  const watch = /^game\.log\.watch[1-8](?=\.|$)/.exec(id)?.[0];
  if (watch && decodeWire(sig.values[`${watch}.count`]).t === 'na') return { t: 'no_watch' };
  const r = decodeWire(sig.values[id]);
  if (r.t === 'number' && isEstimated(id)) {
    const q = decodeWire(sig.values['nav.quality']);
    return q.t === 'state' && (q.key === 'estimate' || q.key === 'poor') ? { ...r, approx: true } : r;
  }
  // A counter is never N/A for a rule that is off, only in a recording, which has no Game.log.
  if (r.t === 'na' && def.family === 'alert' && def.kind.t !== 'alert_pulse' && def.kind.t !== 'pulse') return { t: 'alert_off' };
  if (r.t === 'no_data') return switchOf(id, sig) ?? r;
  return r;
}

/**
 * Why a panel can say nothing, for the line beside its title; null while it can. `ids`: every signal
 * it reads; `drawn`: those it shows, where a switch that is off is said also when only some wait for it.
 */
export function whySilent(ids: readonly string[], drawn: readonly string[], sig: TelemetrySignals | null): string | null {
  for (const id of drawn) {
    const r = readSignal(sig, id);
    if (r.t === 'needs_log' || r.t === 'needs_missions' || r.t === 'hidden_here') return whyMissing(r);
  }
  const gone: { id: string; r: MissingReading }[] = [];
  for (const id of ids) {
    const r = readSignal(sig, id);
    if (!isMissing(r)) return null;
    gone.push({ id, r });
  }
  if (!gone.length) return null;
  if (gone.every((g) => g.r.t === 'alert_off') || gone.every((g) => g.r.t === 'hidden')) return whyMissing(gone[0]!.r);
  if (gone.every((g) => g.r.t === 'na' || g.r.t === 'alert_off')) {
    const other = gone.find((g) => g.r.t === 'na' && !SHIPS_OWN.test(g.id)) ?? gone.find((g) => g.r.t === 'na')!;
    return whyMissing(other.r, other.id);
  }
  if (gone.some((g) => g.r.t === 'no_ship')) return whyMissing({ t: 'no_ship' });
  // The game's own silence first: a plugin's is said only where nothing else is waited for.
  const quiet = gone.filter((g) => g.r.t === 'no_data');
  const first = quiet.find((g) => !isPluginId(g.id)) ?? quiet[0];
  return first ? whyMissing(first.r, first.id) : null;
}

/** {@link whySilent}'s lines where the title leaves little room. */
export const SILENT_SHORT: Readonly<Record<string, string>> = {
  'No data from the game': 'No data',
  [NO_PLUGIN_DATA]: 'No data',
  'Not on this ship': 'Not on here',
  'Not available now': 'Not now',
  [MISSING_WORD.alert_off]: 'Alert off',
  [MISSING_WORD.hidden]: 'Hidden',
  [MISSING_WORD.hidden_here]: 'Hidden here',
  [MISSING_WORD.needs_log]: 'Game.log is off',
  [MISSING_WORD.needs_missions]: 'Missions is off',
};

/** Alerts that only a line of Game.log raises; `contract_ready` comes from the missions kept from it. */
const LOG_ALERTS = /^alert\.(leaving_armistice|session_\w+|qt_arrived|corpse|refinery_done|injury_\w+)$/;
/**
 * The switch a value waits for. Nothing publishes `game.log.*` and `mission.*` while theirs is off,
 * so with frames coming in (`game.link`) "no data from the game" would send the player looking in
 * the wrong place. Off is how both start.
 */
function switchOf(id: string, sig: TelemetrySignals): MissingReading | null {
  const link = decodeWire(sig.values['game.link']);
  if (link.t !== 'state' || link.key !== 'streaming') return null;
  if (id.startsWith('mission.') || id === 'alert.contract_ready') return { t: 'needs_missions' };
  return id.startsWith('game.log.') || LOG_ALERTS.test(id) ? { t: 'needs_log' } : null;
}

/**
 * The rule view of an answer: a number, a word (a state's key, a text) or true/false (a bool, an
 * alert level's `active`), a pulse its count. Missing values and ratio lists are left out, so a
 * rule on them never holds (rules.ts). Identity signals are never in an answer, so never here;
 * `nav.*` is where the player shows it. Nor is a plugin's live value ever here, nor one of this PC's own: they are in no rule.
 */
export function toRuleValues(sig: TelemetrySignals | null): RuleValues {
  const out: Record<string, string | number | boolean> = Object.create(null);
  if (!sig || !sig.values || typeof sig.values !== 'object') return out;
  for (const id of Object.keys(sig.values)) {
    const def = signalDef(id);
    if (!def || neverShown(def)) continue;
    const v = ruleValue(sig.values[id]);
    if (v !== undefined) out[id] = v;
  }
  return out;
}

/** One wire value as a rule reads it; undefined: missing, or a ratio list. */
export function ruleValue(w: SignalWire | undefined): string | number | boolean | undefined {
  return scalar(decodeWire(w)) ?? undefined;
}

/** Whether two answers' values of one signal are the same (its little objects compared by content). */
export function sameWire(a: SignalWire | undefined, b: SignalWire | undefined): boolean {
  if (Object.is(a, b)) return true;
  return typeof a === 'object' && typeof b === 'object' && a !== null && b !== null && JSON.stringify(a) === JSON.stringify(b);
}

/** No good answer for this long: the panel dims (it never freezes silently). */
export const STALE_MS = 2000;

/** Whether what is drawn is stale: the last good read is old, or the link itself says stale. */
export function isStale(sig: TelemetrySignals | null, lastOkMs: number | null, now: number): boolean {
  if (lastOkMs === null) return false;
  if (now - lastOkMs > STALE_MS) return true;
  const l = sig ? decodeWire(sig.values?.['game.link']) : null;
  return !!l && l.t === 'state' && l.key === 'stale';
}

// ---- Tones ------------------------------------------------------------------------------------

/** The scalar a tone rule compares (a state's key, a number, a bool). */
function scalar(r: Reading): string | number | boolean | null {
  switch (r.t) {
    case 'bool':
    case 'number':
    case 'text':
      return r.v;
    case 'state':
      return r.key;
    case 'alert':
      return r.active;
    case 'pulse':
      return r.count;
    default:
      return null;
  }
}

/** A signal's own default tone (no `tones` on the element): caution amber, major red, an active alert by its severity. */
const MODES: readonly string[] = ['control.master_mode', 'control.operator_mode', 'control.ifcs.decoupled', 'control.weapons.gimbals', 'control.weapons.pip_lag', 'control.weapons.pip_single'];
export function defaultTone(r: Reading, def: SignalDef | undefined): Tone | null {
  if (r.t === 'state') {
    if (r.key === 'major' || r.key === 'MAJOR' || r.key === 'critical') return 'danger';
    // A mode is a choice: which one is never a caution.
    if (r.caution && def && MODES.includes(def.id)) return null;
    if (r.key === 'minor' || r.key === 'MINOR' || r.key === 'warn' || r.caution) return 'warn';
    return null;
  }
  if (r.t === 'alert' && r.active && def && def.kind.t === 'alert_level') return def.kind.severity === 'critical' ? 'danger' : def.kind.severity === 'warn' ? 'warn' : 'ok';
  return null;
}

/** The first tone rule that holds, else the signal's default; null for none. */
export function toneFor(r: Reading, tones: readonly ToneRule[] | undefined, def: SignalDef | undefined): Tone | null {
  if (Array.isArray(tones) && tones.length) {
    const v = scalar(r);
    if (v === null) return null;
    for (const t of tones) {
      if ('is' in t && v === t.is) return t.tone;
      if (typeof v !== 'number') continue;
      if ('above' in t && v > t.above) return t.tone;
      if ('below' in t && v < t.below) return t.tone;
      if ('between' in t && v >= t.between[0] && v <= t.between[1]) return t.tone;
    }
    return null;
  }
  return defaultTone(r, def);
}

/** The word that goes with a tone, so a tone is never colour alone. */
export const TONE_WORD: Readonly<Record<Tone, string>> = { ok: 'OK', warn: 'CAUTION', danger: 'WARNING', dim: '' };

// ---- Formats ----------------------------------------------------------------------------------

/** A level in 0..1 for bars and gauges (a ratio as is; another number by its catalogue range); null when it has none. */
export function levelOf(r: Reading, def: SignalDef | undefined): number | null {
  if (r.t !== 'number' || !def || def.kind.t !== 'number') return null;
  const { min, max } = def.kind;
  if (min === null || max === null || max <= min) return null;
  return Math.max(0, Math.min(1, (r.v - min) / (max - min)));
}

const pad2 = (n: number) => String(n).padStart(2, '0');

const UNITS_OF_LENGTH: readonly [number, string][] = [[1e9, 'Gm'], [1e6, 'Mm'], [1e3, 'km']];
/** Three figures: 1.23, 12.3, 123. */
const three = (x: number) => (Math.abs(x) >= 99.95 ? x.toFixed(0) : Math.abs(x) >= 9.995 ? x.toFixed(1) : x.toFixed(2));

/**
 * Metres as people read them: whole metres to 10 km, then km, Mm (a thousand km) or Gm (a million
 * km) with three figures. Rounded first, then the unit: 999.7 km is "1.00 Mm", never "1000 km".
 */
export function distanceText(m: number): string {
  const a = Math.abs(m);
  if (Math.round(a) < 10_000) return `${Math.round(m).toLocaleString('en-US')} m`;
  // An orbit stays in km: Mm from 10,000 km on.
  if (a < 9.9995e6) return a < 999_500 ? `${three(m / 1000)} km` : `${Math.round(m / 1000).toLocaleString('en-US')} km`;
  const [size, unit] = UNITS_OF_LENGTH.find(([s]) => Number((a / s).toPrecision(3)) >= 1)!;
  return `${three(m / size)} ${unit}`;
}

/** A whole number; from ten million on with three figures and M, B or T: a panel has no room for more. */
function wholeText(v: number): string {
  const a = Math.abs(v);
  if (a < 1e7) return Math.round(v).toLocaleString('en-US');
  const [size, unit] = ([[1e12, 'T'], [1e9, 'B'], [1e6, 'M']] as const).find(([s]) => Number((a / s).toPrecision(3)) >= 1)!;
  return a >= 1e15 ? v.toExponential(2) : `${three(v / size)}${unit}`;
}

/** A moment as hours and minutes, in this PC's zone or in UTC. */
export function clockText(now: number, zone: 'local' | 'utc', seconds: boolean): string {
  const d = new Date(now);
  if (!Number.isFinite(d.getTime())) return 'N/A';
  const [h, m, s] = zone === 'utc' ? [d.getUTCHours(), d.getUTCMinutes(), d.getUTCSeconds()] : [d.getHours(), d.getMinutes(), d.getSeconds()];
  return `${pad2(h)}:${pad2(m)}${seconds ? `:${pad2(s)}` : ''}`;
}

/** A number in a fixed format; `unit` is the catalogue's unless the element names one. `utc`: a time of day in UTC, not in this PC's zone. */
export function formatNumber(v: number, def: SignalDef | undefined, format: Format | undefined, now = Date.now(), utc = false): string {
  const unit = def && def.kind.t === 'number' ? def.kind.unit : '';
  const f = format ?? (unit === 'ratio' ? 'percent' : unit === 'deg' ? 'heading' : def?.kind.t === 'time_ms' ? 'clock' : unit === 's' ? 'duration' : unit === 'm' ? 'distance' : Number.isInteger(v) ? 'int' : '1dp');
  switch (f) {
    case 'int':
      return wholeText(v);
    case '1dp':
      return Math.abs(v) >= 1e5 ? wholeText(v) : v.toFixed(1);
    case 'percent':
      return `${Math.round(unit === 'ratio' || (v >= 0 && v <= 1 && unit !== '%') ? v * 100 : v)}%`;
    case 'distance':
      return distanceText(v);
    case 'speed':
      return `${Math.round(v)} m/s`;
    case 'heading':
      return `${String(((Math.round(v) % 360) + 360) % 360).padStart(3, '0')}°`;
    case 'duration': {
      // Seconds; a time (Unix ms) as the time left until it.
      const s = Math.max(0, Math.round(def?.kind.t === 'time_ms' ? (v - now) / 1000 : v));
      const h = Math.floor(s / 3600);
      return h ? `${h}:${pad2(Math.floor((s % 3600) / 60))}:${pad2(s % 60)}` : `${Math.floor(s / 60)}:${pad2(s % 60)}`;
    }
    case 'clock': {
      return clockText(v, utc ? 'utc' : 'local', false);
    }
    case 'credits_delta':
      return `${v > 0 ? '+' : v < 0 ? '−' : ''}${Math.abs(Math.round(v)).toLocaleString('en-US')}`;
    case 'text':
      return String(v);
  }
}

/** The catalogue unit shown after a number (none for those the format already says). */
export function unitOf(def: SignalDef | undefined, format: Format | undefined): string {
  if (!def || def.kind.t !== 'number') return '';
  const u = def.kind.unit;
  if (u === 'ratio' || u === '%' || u === 'deg' || (u === 'm' && !format)) return '';
  if (format === 'speed' || format === 'distance' || format === 'duration' || format === 'clock' || format === 'percent') return '';
  return u === 'credits' ? '' : u;
}

/** Units a formatted figure can end with ("81%", "1,900 m", "12.3 km"); a degree stays on its figure. */
const TRAILING_UNIT = /^(.*\d)\s?(%|m|km|Mm|Gm|m\/s|km\/s|G|bpm|°C|K|fps|ms|SCU)$/;

/**
 * A figure and its unit apart, so the unit is drawn smaller after it (`.cp-unit`, half the
 * figure's size): the element's own unit when it has one, else one the format wrote on the end.
 */
export function splitUnit(text: string, unit = ''): { figure: string; unit: string } {
  if (unit) return { figure: text, unit };
  const m = TRAILING_UNIT.exec(text);
  return m ? { figure: m[1]!, unit: m[2]! } : { figure: text, unit: '' };
}

/** A reading as words: the number formatted, a state's key through `map`, missing ones their word. */
export function readingText(r: Reading, def: SignalDef | undefined, opts: { format?: Format; map?: Record<string, string>; now?: number; utc?: boolean } = {}): string {
  const mapped = (k: string) => (opts.map && Object.prototype.hasOwnProperty.call(opts.map, k) ? opts.map[k]! : k);
  switch (r.t) {
    case 'number':
      return `${r.approx ? '≈' : ''}${formatNumber(r.v, def, opts.format, opts.now, opts.utc)}`;
    case 'bool':
      return mapped(r.v ? 'true' : 'false') === (r.v ? 'true' : 'false') ? (r.v ? 'YES' : 'NO') : mapped(r.v ? 'true' : 'false');
    case 'text':
      return r.v;
    case 'state':
      return def && isSentId(def.id) ? sentWords(mapped(r.key)) : mapped(r.key);
    case 'alert':
      return mapped(r.active ? 'active' : 'clear') === (r.active ? 'active' : 'clear') ? (r.active ? 'ACTIVE' : 'CLEAR') : mapped(r.active ? 'active' : 'clear');
    case 'pulse':
      return String(r.count);
    case 'ratios':
      return r.v.length ? `${Math.round((r.v.reduce((a, b) => a + b, 0) / r.v.length) * 100)}%` : 'N/A';
    default:
      return MISSING_WORD[r.t];
  }
}
