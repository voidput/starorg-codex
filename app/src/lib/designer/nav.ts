/**
 * What the two navigation parts draw (`nav_strip`, `nav_radar`; docs/plans/specs/nav-game-overlay.md):
 * the way to the destination and the places around the pilot, from `nav.*`. Where the player is, is
 * private: an answer holds `nav.*` only where the player shows it (this PC's cockpit, paired devices,
 * over the game: a switch each), and no stream ever does (src-tauri/src/designer/panel_overlay.rs
 * drops both parts there and keeps them only for the game overlay). Pure; tests/designernav.test.ts.
 */
import type { TelemetrySignals } from '../contract/telemetry.ts';
import { distanceText, isMissing, readSignal, whyMissing, type MissingReading, type Reading } from './values.ts';

/** Places around the pilot with signals of their own (`NEAR`, crates/starorg-nav/src/live.rs). */
export const NEAR_SLOTS = 6;
export const STRIP_SIGNALS: readonly string[] = ['nav.step', 'nav.quality', 'nav.dest', 'nav.dest.body', 'nav.distance', 'nav.bearing', 'nav.turn', 'nav.eta', 'nav.altitude_diff', 'nav.heading'];
export const RADAR_SIGNALS: readonly string[] = ['nav.step', 'nav.quality', 'nav.dest', 'nav.dest.body', 'nav.distance', 'nav.bearing', 'nav.heading', ...Array.from({ length: NEAR_SLOTS }, (_, i) => ['name', 'distance', 'bearing'].map((f) => `nav.near${i + 1}.${f}`)).flat()];

export type NavStepKey = 'pick' | 'locate' | 'travel' | 'fly' | 'again' | 'arrived';

export interface StepWords {
  head: string;
  note: string;
}

/**
 * Where a part is drawn, for the switch that hides the position there: `game` over the game (the
 * overlay or its Preview: one switch of its own), `own` the cockpit, the display window, a paired
 * device or the designer (a switch each; the part cannot tell which).
 */
export type NavWhere = 'game' | 'own';
/** Where Navigation's switches are. */
export const NAV_SETTINGS = 'Settings > Add-ons > Plugins > Navigation';
export const NAV_GAME_SWITCH = 'Show my position over the game';

/** What a part says while it can read nothing; the place of the switch only when that is the reason. */
export function missingWords(r: MissingReading, where: NavWhere = 'own'): StepWords {
  if (r.t !== 'hidden') return { head: whyMissing(r), note: '' };
  return { head: whyMissing(r), note: where === 'game' ? `${NAV_SETTINGS}: ${NAV_GAME_SWITCH}` : NAV_SETTINGS };
}

/**
 * Over the live game (not its Preview, nor anywhere else) a part draws nothing while it has nothing
 * to guide by, as an empty team part does there (team.ts `teamHidden`): no words over the game for a
 * switch left off or a way nobody asked for. The heading strip (and "Way to a place") goes while no
 * destination is picked; with one and no fix yet it stays, for "No fix yet" says what to do. The
 * radar needs no destination: it goes while there is no fix at all. A hidden position has neither.
 */
export function navGone(kind: 'nav_strip' | 'nav_radar', values: TelemetrySignals | null, live: boolean): boolean {
  if (!live) return false;
  if (kind === 'nav_strip') return readSignal(values, 'nav.dest').t !== 'text';
  const q = readSignal(values, 'nav.quality');
  return q.t !== 'state' || q.key === 'none';
}

/** The ready-made Navigation panels' titles (builtins/panels/nav.ts): not a title the player gave. */
export const READY_NAV_TITLES: readonly string[] = ['Way to go', 'Around you'];
/** A part's title the player gave it: kept, with its plate, over the game when the part draws nothing. */
export const ownNavTitle = (title: string | undefined): boolean => !!title && !READY_NAV_TITLES.includes(title);

/** What to do now, in words; null while there is a way to follow. */
export function stepWords(step: string, dest: string | null, body: string | null): StepWords | null {
  switch (step) {
    case 'pick':
      return { head: 'Pick a destination', note: 'On the Navigation page of the app' };
    case 'locate':
      return { head: 'Type /showlocation', note: 'No fix yet: type it in the game’s chat' };
    case 'travel':
      return { head: `Go to ${body ?? 'the planet'}`, note: `Then type /showlocation${dest ? `. For ${dest}` : ''}` };
    case 'again':
      return { head: 'Type /showlocation again', note: 'The estimate is too old to follow' };
    case 'arrived':
      return { head: 'You are there', note: dest ?? '' };
    default:
      return null;
  }
}

/** Within this many degrees the way is ahead. */
const AHEAD_DEG = 3;
export function turnText(turn: number, approx = false): string {
  const d = Math.round(Math.abs(turn));
  if (d <= AHEAD_DEG) return 'Straight ahead';
  return `Turn ${turn < 0 ? 'left' : 'right'} ${approx ? '≈' : ''}${d}°`;
}

/** "40 s", "4 min", "1 h 5 min": to the minute from one minute on, for it is never better than that. */
export function etaText(s: number): string {
  if (s < 60) return `${Math.max(0, Math.round(s))} s`;
  const min = Math.round(s / 60);
  return min < 60 ? `${min} min` : `${Math.floor(min / 60)} h ${min % 60 ? `${min % 60} min` : ''}`.trim();
}

/** The destination over or under you: "420 m higher"; under 10 m it is level. */
export function climbText(m: number): string {
  return Math.abs(m) < 10 ? 'Same height' : `${distanceText(Math.abs(m))} ${m > 0 ? 'higher' : 'lower'}`;
}

const POINTS = ['north', 'north-east', 'east', 'south-east', 'south', 'south-west', 'west', 'north-west'];
/** "074° (east)". */
export const bearingWords = (deg: number): string => `${String(((Math.round(deg) % 360) + 360) % 360).padStart(3, '0')}° (${POINTS[Math.round((((deg % 360) + 360) % 360) / 45) % 8]})`;

export type StripView =
  | { t: 'missing'; r: MissingReading }
  | { t: 'words'; head: string; note: string; tone?: 'ok' | 'warn' }
  | { t: 'way'; dest: string; head: string; turn: number | null; heading: number | null; distance: string; eta: string | null; climb: string | null; approx: boolean };

const num = (r: Reading): number | null => (r.t === 'number' ? r.v : null);
const word = (r: Reading): string | null => (r.t === 'text' ? r.v : r.t === 'state' ? r.key : null);

/** Quality and step as read, and the marks that go with them. */
function base(values: TelemetrySignals | null) {
  const step = readSignal(values, 'nav.step');
  const quality = word(readSignal(values, 'nav.quality')) ?? 'none';
  return { step, quality, approx: quality === 'estimate' || quality === 'poor', dest: word(readSignal(values, 'nav.dest')), body: word(readSignal(values, 'nav.dest.body')) };
}

export function stripOf(values: TelemetrySignals | null): StripView {
  const b = base(values);
  if (isMissing(b.step)) return { t: 'missing', r: b.step };
  const n = (id: string) => num(readSignal(values, id));
  const step = word(b.step) ?? '';
  const distance = n('nav.distance');
  const about = b.approx ? '≈' : '';
  const words = stepWords(step, b.dest, b.body);
  if (words) {
    // How far it was by the old reading still helps while a new one is typed.
    const note = step === 'again' && b.dest && distance !== null ? `${b.dest}, ≈${distanceText(distance)}` : words.note;
    return { t: 'words', head: words.head, note, ...(step === 'arrived' ? { tone: 'ok' as const } : step === 'again' ? { tone: 'warn' as const } : {}) };
  }
  if (distance === null) return { t: 'missing', r: { t: 'no_data' } };
  const [turn, bearing, eta, climb] = [n('nav.turn'), n('nav.bearing'), n('nav.eta'), n('nav.altitude_diff')];
  return {
    t: 'way',
    dest: b.dest ?? 'Destination',
    // Without Live telemetry there is no heading to turn from: the compass bearing alone.
    head: turn !== null ? turnText(turn, b.approx) : bearing !== null ? `Fly ${about}${bearingWords(bearing)}` : 'Overhead',
    turn,
    heading: n('nav.heading'),
    distance: `${about}${distanceText(distance)}`,
    eta: eta === null ? null : `${about}${etaText(eta)}`,
    climb: climb === null ? null : Math.abs(climb) < 10 ? climbText(climb) : `${about}${climbText(climb)}`,
    approx: b.approx,
  };
}

/** Half the width of the heading scale, degrees. */
export const STRIP_HALF = 60;
/** Where a direction `off` degrees to the right is on the scale, 0 to 1; `end` when it is past the end. */
export function stripPlace(off: number): { at: number; end: 'left' | 'right' | null } {
  const at = 0.5 + off / (2 * STRIP_HALF);
  return at < 0.03 ? { at: 0.03, end: 'left' } : at > 0.97 ? { at: 0.97, end: 'right' } : { at, end: null };
}

const CARDINAL: Readonly<Record<number, string>> = { 0: 'N', 45: 'NE', 90: 'E', 135: 'SE', 180: 'S', 225: 'SW', 270: 'W', 315: 'NW' };
/** The marks of the scale in view, every 15 degrees; the eight points of the compass carry their letters. */
export function stripTicks(heading: number): { deg: number; at: number; label: string | null }[] {
  const out: { deg: number; at: number; label: string | null }[] = [];
  for (let d = Math.ceil((heading - STRIP_HALF) / 15) * 15; d <= heading + STRIP_HALF; d += 15) {
    const deg = ((d % 360) + 360) % 360;
    out.push({ deg, at: 0.5 + (d - heading) / (2 * STRIP_HALF), label: CARDINAL[deg] ?? null });
  }
  return out;
}

export interface RadarSpot {
  /** `dest` is the destination, the rest are places. */
  dest: boolean;
  name: string;
  distance: number;
  text: string;
  /** Clockwise from the top of the drawing, degrees. */
  angle: number;
  /** Share of the outer ring, 0 to 1. */
  r: number;
  /** Farther than the outer ring: drawn on it as an arrow. */
  beyond: boolean;
}
export type RadarView =
  | { t: 'missing'; r: MissingReading }
  | { t: 'words'; head: string; note: string }
  | { t: 'radar'; /** Clockwise from the top. */ north: number; headingUp: boolean; rings: { r: number; text: string }[]; spots: RadarSpot[]; approx: boolean; note: string | null };

const RANGES = [1, 2, 5].flatMap((n) => [1e3, 1e4, 1e5, 1e6].map((k) => n * k)).sort((a, b) => a - b);
/** The first round range that holds `m`. */
export const radarRange = (m: number): number => RANGES.find((r) => r >= m) ?? RANGES.at(-1)!;

export function radarOf(values: TelemetrySignals | null): RadarView {
  const b = base(values);
  if (isMissing(b.step)) return { t: 'missing', r: b.step };
  const n = (id: string) => num(readSignal(values, id));
  const step = word(b.step) ?? '';
  if (b.quality === 'none') {
    const w = stepWords(step, b.dest, b.body) ?? { head: 'Type /showlocation', note: '' };
    // Places around you need no destination, only a reading.
    return { t: 'words', ...(step === 'pick' ? { head: 'Type /showlocation', note: 'In the game’s chat, to see what is around you' } : w) };
  }
  const heading = n('nav.heading');
  const up = heading ?? 0;
  const about = b.approx ? '≈' : '';
  const raw: { dest: boolean; name: string; distance: number; bearing: number }[] = [];
  for (let i = 1; i <= NEAR_SLOTS; i++) {
    const [name, distance, bearing] = [word(readSignal(values, `nav.near${i}.name`)), n(`nav.near${i}.distance`), n(`nav.near${i}.bearing`)];
    if (name !== null && distance !== null && bearing !== null) raw.push({ dest: false, name, distance, bearing });
  }
  const far = Math.max(1000, ...raw.map((x) => x.distance));
  const [dd, db] = [n('nav.distance'), n('nav.bearing')];
  if (dd !== null && db !== null) raw.unshift({ dest: true, name: b.dest ?? 'Destination', distance: dd, bearing: db });
  // The destination sets the range while that still leaves the places apart; farther, it is an arrow.
  const range = radarRange(dd !== null && dd <= far * 4 ? Math.max(far, dd) : far);
  const spots = raw.map((x): RadarSpot => ({
    dest: x.dest,
    name: x.name,
    distance: x.distance,
    text: `${about}${distanceText(x.distance)}`,
    angle: (((x.bearing - up) % 360) + 360) % 360,
    r: Math.min(1, x.distance / range),
    beyond: x.distance > range,
  }));
  const words = step === 'again' ? 'Type /showlocation again' : step === 'travel' ? `Destination on ${b.body ?? 'another planet'}` : null;
  return { t: 'radar', north: (360 - up) % 360, headingUp: heading !== null, rings: [0.5, 1].map((r) => ({ r, text: distanceText(range * r) })), spots, approx: b.approx, note: words };
}

/** Below this height a radar has no room for its note. */
export const RADAR_NOTE_MIN_H = 120;
/**
 * The radar as a part `h` px high draws it: where its note (type /showlocation again, the destination
 * on another body) has no room, the note alone in words, as the strip says it; an old estimate never
 * looks like a fresh one.
 */
export function radarAt(v: RadarView, h: number): RadarView {
  return v.t === 'radar' && v.note && h < RADAR_NOTE_MIN_H ? { t: 'words', head: v.note, note: '' } : v;
}

/** The width of a name, em. */
const EM = 0.6;
/** Names beside the marks, the destination's first, each where it is clear of those before it, of you and of the rings' words. */
export function radarLabels(spots: readonly RadarSpot[], d: number, px: number): { i: number; x: number; y: number; text: string; side: 'start' | 'end' }[] {
  type Box = [number, number, number, number];
  const out: { i: number; x: number; y: number; text: string; side: 'start' | 'end' }[] = [];
  const R = radarRadius(d, px);
  const taken: Box[] = [[d / 2 - px * 0.6, d / 2 - px * 0.9, d / 2 + px * 0.6, d / 2 + px * 0.7]];
  for (const r of [0.5, 1]) taken.push([d / 2 - px * 2.2, d / 2 + R * r - px * 1.3, d / 2 + px * 2.2, d / 2 + R * r]);
  spots.forEach((s, i) => {
    const a = (s.angle * Math.PI) / 180;
    const [mx, my] = [d / 2 + Math.sin(a) * R * s.r, d / 2 - Math.cos(a) * R * s.r];
    for (const side of mx > d / 2 ? (['end', 'start'] as const) : (['start', 'end'] as const)) {
      const room = side === 'start' ? d - mx - px * 1.1 : mx - px * 1.1;
      const max = Math.floor(room / (px * EM));
      if (max < 5) continue;
      const text = s.name.length > max ? `${s.name.slice(0, max - 1).trimEnd()}…` : s.name;
      const w = text.length * px * EM;
      const x = side === 'start' ? mx + px : mx - px;
      const box: Box = [side === 'start' ? x : x - w, my - px * 0.6, side === 'start' ? x + w : x, my + px * 0.6];
      if (taken.some((o) => box[0] < o[2] && box[2] > o[0] && box[1] < o[3] && box[3] > o[1])) continue;
      taken.push(box);
      out.push({ i, x, y: my, text, side });
      break;
    }
  });
  return out;
}
/** The outer ring's radius in a square of `d` px, with room for the north mark round it. */
export const radarRadius = (d: number, px: number): number => Math.max(4, d / 2 - px * 0.9);

/** The whole of either part in one sentence for a screen reader. */
export function spokenStrip(v: StripView): string {
  if (v.t === 'missing') return '';
  if (v.t === 'words') return `${v.head}. ${v.note}`;
  return [v.dest, v.head, v.distance, v.eta && `${v.eta} to go`, v.climb].filter(Boolean).join(', ').replaceAll('≈', 'about ');
}
export function spokenRadar(v: RadarView): string {
  if (v.t !== 'radar') return v.t === 'words' ? `${v.head}. ${v.note}` : '';
  const at = (s: RadarSpot) => `${s.name} ${s.text}, ${v.headingUp ? turnText(s.angle > 180 ? s.angle - 360 : s.angle).toLowerCase().replace(/^turn /, '') : bearingWords(s.angle)}`;
  return [v.note, ...v.spots.map(at)].filter(Boolean).join('; ').replaceAll('≈', 'about ');
}
