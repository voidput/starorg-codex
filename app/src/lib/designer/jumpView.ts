/**
 * The jump view (`jump_view`, docs/plans/specs/v2-panel-designer.md): one quantum trip as a picture.
 * Before the jump a portal's outline is drawn as the drive calibrates (the spool fills its faint
 * track first); full, it closes and flares once; on engage two dots meet in the middle, a spark
 * throws the portal open and it rushes past; in the jump a tunnel of the same shapes comes toward
 * the viewer, the time left under it; in the last seconds a marker for the destination grows in
 * the middle; in the cooldown the view settles and dims.
 *
 * Its source is fixed (`JUMP_SIGNALS`): the drive's own figures and nothing about where the player
 * is by name. `ship.quantum.destination_kind` says what sort of place the jump ends at (a world, a
 * station, the ground, rocks); with no reading, or none of these, it is the plain marker.
 *
 * The portal's shape is the ship maker's of a maker look (a line drawing of our own per maker,
 * `PORTALS`), and a neutral ring for every other look; the element's `style` picks one instead.
 * Colours are the look's (jumpView.css). Pure: the phase, the shapes, the tunnel and the timeline of
 * the engage are worked out here, JumpViewElement.svelte only draws; tests/designerjumpview.test.ts.
 */
import type { TelemetryQuantumState, TelemetrySignals } from '../contract/telemetry.ts';
import { QtSpeedMeter, qtSpeedText, type QtSpeed } from '../cockpit/qtSpeed.ts';
import type { Look } from './look.ts';
import { FORMER_COLOURS, LOOK_MAKERS, LOOK_MAKER_IDS, type LookMakerId } from './makers.ts';
import { distanceText, isMissing, readSignal, type MissingReading } from './values.ts';

/** What the jump view reads: the drive's state and figures. Distance and progress are not sent by every build. */
export const JUMP_SIGNALS = ['ship.quantum.state', 'ship.quantum.spool', 'ship.quantum.calibration', 'ship.quantum.eta', 'ship.quantum.distance', 'ship.quantum.progress', 'ship.quantum.destination_kind'] as const;

/** A portal's shape: a maker's, or the neutral ring. */
export type Portal = 'ring' | LookMakerId;
/** The element's `style`: `auto` (the look's maker, else the ring) or one portal. */
export type JumpStyle = 'auto' | Portal;
export const JUMP_STYLES: readonly JumpStyle[] = ['auto', 'ring', ...LOOK_MAKER_IDS];

/** Full, as the game's own bar shows it (builtins/_panels.ts `SPOOLED`, `CALIBRATED`). */
export const FULL = 0.985;
/** Begun (`SPOOLING`). */
export const BEGUN = 0.005;
/** The last seconds of a jump: the destination grows in the middle. */
export const ARRIVE_S = 12;

// ---- The phase

export type JumpPhase =
  | { t: 'missing'; r: MissingReading }
  | { t: 'off' }
  | { t: 'idle' }
  | { t: 'spooling'; spool: number }
  | { t: 'calibrating'; spool: number; cal: number }
  | { t: 'ready' }
  /** `near`: 0 in the jump, rising to 1 as it ends (the last `ARRIVE_S` seconds, or the last 5 % without a time). */
  | { t: 'traveling'; eta: number | null; distance: number | null; progress: number | null; near: number }
  | { t: 'cooldown' };
export type PhaseName = JumpPhase['t'];

const num = (values: TelemetrySignals | null, id: string): number | null => {
  const r = readSignal(values, id);
  return r.t === 'number' && Number.isFinite(r.v) ? r.v : null;
};
const clamp01 = (v: number) => Math.min(1, Math.max(0, v));

/**
 * The phase from the drive's signals. Before a jump the game keeps the drive `idle` through the
 * spool on some builds and `aligning` on others: the spool and the calibration say how far along.
 */
export function phaseOf(values: TelemetrySignals | null): JumpPhase {
  const r = readSignal(values, 'ship.quantum.state');
  if (isMissing(r)) return { t: 'missing', r };
  if (r.t !== 'state') return { t: 'missing', r: { t: 'bad' } };
  switch (r.key) {
    case 'off':
      return { t: 'off' };
    case 'cooldown':
      return { t: 'cooldown' };
    case 'traveling': {
      const eta = num(values, 'ship.quantum.eta');
      const progress = num(values, 'ship.quantum.progress');
      const e = eta !== null && eta >= 0 ? eta : null;
      const p = progress !== null && progress >= 0 ? clamp01(progress) : null;
      const near = e !== null ? (e <= ARRIVE_S ? clamp01(1 - e / ARRIVE_S) : 0) : p !== null && p >= 0.95 ? clamp01((p - 0.95) / 0.05) : 0;
      const d = num(values, 'ship.quantum.distance');
      return { t: 'traveling', eta: e, distance: d !== null && d >= 0 ? d : null, progress: p, near: Math.round(near * 1000) / 1000 };
    }
    case 'idle':
    case 'aligning': {
      const spool = clamp01(num(values, 'ship.quantum.spool') ?? 0);
      const cal = clamp01(num(values, 'ship.quantum.calibration') ?? 0);
      if (spool > FULL && cal > FULL) return { t: 'ready' };
      // A drive at rest that has not begun to spool is idle, whatever calibration reading is left over
      // from a target still selected: the same rule as the Idle step of the phase row (JUMP_STEPS).
      if (r.key === 'idle' && spool < BEGUN) return { t: 'idle' };
      if (cal > BEGUN) return { t: 'calibrating', spool, cal };
      if (spool > BEGUN) return { t: 'spooling', spool };
      return { t: 'idle' };
    }
    default:
      return { t: 'missing', r: { t: 'bad' } };
  }
}

/** Arriving: the last seconds of a jump. */
export const arriving = (p: JumpPhase): boolean => p.t === 'traveling' && p.near > 0;

/** The phases that move while they last (with motion on): calibrating, in quantum, arriving. */
export function moves(p: JumpPhase): boolean {
  return p.t === 'calibrating' || p.t === 'traveling';
}

/** Seconds in words: "1 h 4 min", "1 min 12 s", "40 s". */
export function spokenDuration(s: number): string {
  const v = Math.max(0, Math.round(s));
  const h = Math.floor(v / 3600);
  const m = Math.floor((v % 3600) / 60);
  const r = v % 60;
  if (h) return m ? `${h} h ${m} min` : `${h} h`;
  if (m) return r ? `${m} min ${r} s` : `${m} min`;
  return `${r} s`;
}
/** Seconds as the panels' timers show them: "1:12", "1:04:09". */
export function clockDuration(s: number): string {
  const v = Math.max(0, Math.round(s));
  const h = Math.floor(v / 3600);
  const pad = (n: number) => String(n).padStart(2, '0');
  return h ? `${h}:${pad(Math.floor((v % 3600) / 60))}:${pad(v % 60)}` : `${Math.floor(v / 60)}:${pad(v % 60)}`;
}
const pct = (v: number) => `${Math.round(v * 100)} %`;
/** As the panels' bars write it. */
const pc = (v: number) => `${Math.round(v * 100)}%`;

/** The sentence a screen reader says for the picture. */
export function spokenJump(p: JumpPhase): string {
  switch (p.t) {
    case 'missing':
      return 'Quantum drive: no reading';
    case 'off':
      return 'Quantum drive off';
    case 'idle':
      return 'Quantum drive idle';
    case 'spooling':
      return `Spooling, ${pct(p.spool)}`;
    case 'calibrating':
      return `Calibrating, ${pct(p.cal)}`;
    case 'ready':
      return 'Ready to jump';
    case 'traveling': {
      if (p.near > 0) return p.eta !== null ? `Arriving, ${spokenDuration(p.eta)} left` : 'Arriving';
      const parts = [p.eta !== null ? `In quantum, ${spokenDuration(p.eta)} left` : 'In quantum'];
      if (p.distance !== null) parts.push(`${distanceText(p.distance)} to go`);
      if (p.progress !== null) parts.push(`${pct(p.progress)} of the jump done`);
      return parts.join(', ');
    }
    case 'cooldown':
      return 'Drive cooling down';
  }
}

/** The words under the picture: a large one (`head`) and a line under it; `tone` for the large one. */
/** Readings with no new distance count again after this: the speed of a trip that stands still fades out. */
const SAME_MS = 900;

/** The jump's speed from the panel's signals: the cockpit's own meter (qtSpeed.ts), fed the fall of the distance. */
export class JumpSpeed {
  private meter = new QtSpeedMeter();
  private seq = 0;
  private prev: { d: number | null; at: number } | null = null;
  private clock: () => number;
  constructor(clock: () => number = Date.now) {
    this.clock = clock;
  }

  push(values: TelemetrySignals | null): QtSpeed | null {
    const p = phaseOf(values);
    const at = this.clock();
    const d = p.t === 'traveling' ? p.distance : null;
    if (p.t !== 'traveling') this.prev = null;
    else if (!this.prev || d !== this.prev.d || at - this.prev.at >= SAME_MS) {
      this.seq++;
      this.prev = { d, at };
    }
    const kind = readSignal(values, 'ship.quantum.destination_kind');
    // The bus has the state `traveling` only for a jump under way: nothing else has a speed.
    const state: TelemetryQuantumState | null = p.t === 'traveling' ? 'traveling' : null;
    const v = this.meter.push({ t_ms: at, seq: this.seq, state, distance_m: d, eta_s: p.t === 'traveling' ? p.eta : null, destination: kind.t === 'state' ? kind.key : null, speed: null });
    return v && v.mps >= 1 ? v : null;
  }
}

/** "212K km/s est."; '' without one. */
export function jumpSpeedText(v: QtSpeed | null): string {
  if (!v) return '';
  const t = qtSpeedText(v.mps);
  return `${t.value} ${t.unit}${v.est ? ' est.' : ''}`;
}

/** The line under the time left with the speed first: the longest of these that has room (`max` characters), so the speed takes the place of a figure and never cuts one. */
export function jumpNote(note: string, speed: string, max: number): string {
  if (!speed) return note;
  const parts = note ? note.split(' · ') : [];
  const lines = [[speed, ...parts], [speed, ...parts.slice(0, 1)], [speed]].map((x) => x.join(' · '));
  return lines.find((x) => x.length <= max) ?? note;
}

export interface JumpWords {
  head: string;
  /** What the large word is, for a time ("Arrival in"). */
  label?: string;
  note: string;
  tone?: 'ok' | 'dim';
}
export function jumpWords(p: JumpPhase): JumpWords {
  switch (p.t) {
    case 'missing':
      return { head: 'No reading', note: '', tone: 'dim' };
    case 'off':
      return { head: 'Drive off', note: '', tone: 'dim' };
    case 'idle':
      return { head: 'Idle', note: 'Drive at rest', tone: 'dim' };
    case 'spooling':
      return { head: 'Spooling', note: `Spool ${pc(p.spool)}` };
    case 'calibrating':
      return { head: 'Calibrating', note: p.spool > FULL ? `Calibration ${pc(p.cal)}` : `Spool ${pc(p.spool)} · Calibration ${pc(p.cal)}` };
    case 'ready':
      return { head: 'Ready', note: 'to jump', tone: 'ok' };
    case 'traveling': {
      const figures = [p.distance !== null ? distanceText(p.distance) : null, p.progress !== null ? `${pc(p.progress)} done` : null].filter((x): x is string => x !== null).join(' · ');
      if (p.near > 0) return { head: 'Arriving', note: p.eta !== null ? `${clockDuration(p.eta)} left` : figures, tone: 'ok' };
      if (p.eta !== null) return { head: clockDuration(p.eta), label: 'Arrival in', note: figures };
      return { head: 'In quantum', note: figures || 'No arrival time from the game' };
    }
    case 'cooldown':
      return { head: 'Cooling down', note: 'Drive recharging', tone: 'dim' };
  }
}

// ---- Which portal

/**
 * The portal a look gets: a maker look's (its name, or its accent the maker's colour, so an edited
 * copy keeps it), the ring for any other. `style` other than `auto` wins.
 */
export function portalOf(style: JumpStyle | undefined, look: Pick<Look, 'name' | 'colour'> | null | undefined): Portal {
  if (style && style !== 'auto') return style;
  if (!look) return 'ring';
  const name = look.name?.trim().toLowerCase();
  const accent = look.colour?.accent?.slice(0, 7).toLowerCase();
  for (const id of LOOK_MAKER_IDS) if (LOOK_MAKERS[id].name.toLowerCase() === name) return id;
  for (const id of LOOK_MAKER_IDS) if (LOOK_MAKERS[id].color.toLowerCase() === accent) return id;
  return (accent && Object.hasOwn(FORMER_COLOURS, accent) && FORMER_COLOURS[accent]) || 'ring';
}

// ---- The shapes, on a 100 by 100 grid round (0, 0)

export type Pt = readonly [number, number];
/** A line drawing: open runs of points (a closed one repeats its first point). */
export type Runs = readonly (readonly Pt[])[];

export interface PortalShape {
  /** The outline the dot traces, in the order it is drawn. */
  line: Runs;
  /** How heavy the outline is drawn. */
  weight: 'thin' | 'bold';
  /** Heavy parts drawn with it (rails, bars, brackets). */
  heavy: Runs;
  /** Fine marks (ticks, rules). */
  fine: Runs;
  /** Small round marks: x, y, radius. */
  dots: readonly (readonly [number, number, number])[];
  /** A second outline the tunnel takes turns with (Gatac). */
  alt?: Runs;
  tunnel: {
    /** Rings passed a second. */
    speed: number;
    /** Streak length, a share of the radius; 0: none. */
    streak: number;
    /** Square ends, wide: short blunt streaks. */
    blunt?: boolean;
    /** Degrees a second the shapes turn. */
    spin?: number;
    /** Degrees each ring is turned from the one before. */
    twist?: number;
    /** The outline's two halves close in as they pass. */
    claws?: boolean;
    /** Chunky steps, no smooth slide, scan lines. */
    pixel?: boolean;
  };
}

const D2R = Math.PI / 180;
const r2 = (v: number) => Math.round(v * 100) / 100 || 0;
/** An arc of radius `r` (`ry` down) from `a0` to `a1` degrees (0 right, 90 down), at most 5 degrees a step. */
function arc(r: number, a0: number, a1: number, ry = r, cx = 0, cy = 0): Pt[] {
  const n = Math.max(2, Math.ceil(Math.abs(a1 - a0) / 5));
  return Array.from({ length: n + 1 }, (_, i) => {
    const a = (a0 + ((a1 - a0) * i) / n) * D2R;
    return [r2(cx + r * Math.cos(a)), r2(cy + ry * Math.sin(a))] as const;
  });
}
/** A whole circle from the top, clockwise. */
const circle = (r: number): Pt[] => arc(r, -90, 270);
const at = (r: number, deg: number): Pt => [r2(r * Math.cos(deg * D2R)), r2(r * Math.sin(deg * D2R))];
/** A short line out from the centre at `deg`, from radius `r0` to `r1`. */
const tick = (deg: number, r0: number, r1: number): Pt[] => [at(r0, deg), at(r1, deg)];
/** A closed polygon from the top centre. */
const closed = (pts: Pt[]): Pt[] => [...pts, pts[0]!];

/** A square of half side `s`, corners rounded by `k`, from the top centre, clockwise. */
function softSquare(s: number, k: number, sy = s): Pt[] {
  const e = s - k;
  const ey = sy - k;
  return [[0, -sy], [e, -sy], ...arc(k, -90, 0, k, e, -ey), [s, ey], ...arc(k, 0, 90, k, e, ey), [-e, sy], ...arc(k, 90, 180, k, -e, ey), [-s, -ey], ...arc(k, 180, 270, k, -e, -ey), [0, -sy]];
}

/** The lens of Mirai: a ring drawn out to a point each side. */
function lens(a: number, h: number): Pt[] {
  const n = 24;
  const top = (x: number): Pt => [r2(x), r2(-h * (1 - (x / a) ** 2))];
  const bot = (x: number): Pt => [r2(x), r2(h * (1 - (x / a) ** 2))];
  const xs = (from: number, to: number) => Array.from({ length: n + 1 }, (_, i) => from + ((to - from) * i) / n);
  return [...xs(0, a).map(top), ...xs(a, -a).slice(1).map(bot), ...xs(-a, 0).slice(1).map(top)];
}

/** Banu: three lobes. */
function trefoil(r: number, depth: number): Pt[] {
  return Array.from({ length: 121 }, (_, i) => {
    const deg = -90 + i * 3;
    const rr = r + depth * Math.cos(3 * (deg + 90) * D2R);
    return at(rr, deg);
  });
}

/** Ticks along the edges of a square of half side `s`, `n` to an edge, `len` long, outward. */
function edgeTicks(s: number, n: number, len: number, gap = 2): Pt[][] {
  const out: Pt[][] = [];
  for (let i = 0; i < n; i++) {
    const u = -s * 0.55 + (s * 1.1 * i) / (n - 1);
    const o = s + gap;
    out.push([[r2(u), -o], [r2(u), -o - len]], [[o, r2(u)], [o + len, r2(u)]], [[r2(u), o], [r2(u), o + len]], [[-o, r2(u)], [-o - len, r2(u)]]);
  }
  return out;
}

/** A blade of AopoA: an arc band from `a0` to `a1`, its ends cut on the slant. */
function blade(a0: number, a1: number): Pt[] {
  const outer = arc(38, a0, a1);
  const inner = arc(32, a1 - 10, a0 + 10);
  return [...outer, ...inner, outer[0]!];
}

/** A claw of Esperia: an arc with both ends hooked inward. */
function claw(a0: number, a1: number): Pt[] {
  return [at(27, a0 + 10), ...arc(35, a0, a1), at(27, a1 - 10)];
}

const RING: PortalShape = { line: [circle(34)], weight: 'thin', heavy: [], fine: [], dots: [], tunnel: { speed: 0.38, streak: 0.45 } };

/** Each maker's portal: simple line drawings of our own, after a few words about each maker's lines. */
export const PORTALS: Readonly<Record<Portal, PortalShape>> = {
  ring: RING,
  // Rings left open at the top, a heavy rail bent round the bottom.
  aegis: { line: [arc(34, -60, 240)], weight: 'thin', heavy: [arc(40, 28, 152)], fine: [tick(-60, 30, 38), tick(240, 30, 38)], dots: [], tunnel: { speed: 0.4, streak: 0.5 } },
  // One unbroken thin ring with four ticks.
  anvil: { line: [circle(34)], weight: 'thin', heavy: [], fine: [tick(-90, 38, 45), tick(0, 38, 45), tick(90, 38, 45), tick(180, 38, 45)], dots: [], tunnel: { speed: 0.4, streak: 0.45 } },
  // Blades curved round the sides, ends cut on the slant, small ticks between.
  aopoa: { line: [blade(-55, 55), blade(125, 235)], weight: 'thin', heavy: [], fine: [tick(-100, 33, 39), tick(-90, 33, 41), tick(-80, 33, 39), tick(80, 33, 39), tick(90, 33, 41), tick(100, 33, 39)], dots: [], tunnel: { speed: 0.45, streak: 0.6 } },
  // Chunky squares with four small even corner cuts, a rule underneath.
  argo: {
    line: [closed([[0, -31], [25, -31], [31, -25], [31, 25], [25, 31], [-25, 31], [-31, 25], [-31, -25], [-25, -31]])],
    weight: 'bold',
    heavy: [[[-20, 41], [20, 41]]],
    fine: [],
    dots: [],
    tunnel: { speed: 0.36, streak: 0.4 },
  },
  // Three lobes, slowly turning, with sparks.
  banu: { line: [trefoil(31, 6)], weight: 'thin', heavy: [], fine: [], dots: [[0, -43, 1.6], [37.24, 21.5, 1.6], [-37.24, 21.5, 1.6]], tunnel: { speed: 0.3, streak: 0.35, spin: 9 } },
  // Plain circles, each with a cap bar floating on top.
  consolidated: { line: [circle(32)], weight: 'thin', heavy: [[[-13, -41], [13, -41]]], fine: [], dots: [], tunnel: { speed: 0.38, streak: 0.45 } },
  // Clean circles with bright side bars bent into arcs; long smooth streaks.
  crusader: { line: [circle(33)], weight: 'thin', heavy: [arc(39, -26, 26), arc(39, 154, 206)], fine: [], dots: [], tunnel: { speed: 0.42, streak: 1 } },
  // Heavy square brackets with corner dots; short blunt streaks.
  drake: {
    line: [
      [[-33, -19], [-33, -33], [-19, -33]],
      [[19, -33], [33, -33], [33, -19]],
      [[33, 19], [33, 33], [19, 33]],
      [[-19, 33], [-33, 33], [-33, 19]],
    ],
    weight: 'bold',
    heavy: [],
    fine: [],
    dots: [[-25, -25, 1.8], [25, -25, 1.8], [25, 25, 1.8], [-25, 25, 1.8]],
    tunnel: { speed: 0.45, streak: 0.22, blunt: true },
  },
  // Pairs of claws closing in as they pass.
  esperia: { line: [claw(-62, 62), claw(118, 242)], weight: 'thin', heavy: [], fine: [], dots: [], tunnel: { speed: 0.42, streak: 0.5, claws: true } },
  // Hexagons and circles taking turns.
  gatac: { line: [closed([at(36, -90), at(36, -30), at(36, 30), at(36, 90), at(36, 150), at(36, 210)])], weight: 'thin', heavy: [], fine: [], dots: [], alt: [circle(30)], tunnel: { speed: 0.4, streak: 0.45 } },
  // Not described in the hand-over: our own pick, a ring held by two square clamps.
  greycat: { line: [circle(33)], weight: 'thin', heavy: [[[-40, -9], [-40, 9]], [[40, -9], [40, 9]]], fine: [tick(-90, 37, 41), tick(90, 37, 41)], dots: [], tunnel: { speed: 0.38, streak: 0.4 } },
  // An old tube: chunky pixels and scan lines.
  greys: { line: [softSquare(37, 13, 29)], weight: 'bold', heavy: [], fine: [], dots: [], tunnel: { speed: 0.34, streak: 0, pixel: true } },
  // Soft squares with fine machined ticks along the edges.
  kruger: { line: [softSquare(31, 9)], weight: 'thin', heavy: [], fine: edgeTicks(31, 5, 3), dots: [], tunnel: { speed: 0.4, streak: 0.45 } },
  // Rings drawn out to a point each side; the fastest.
  mirai: { line: [lens(45, 20)], weight: 'thin', heavy: [], fine: [], dots: [], tunnel: { speed: 0.7, streak: 0.85 } },
  // Thick round brackets with a thin ring inside.
  misc: { line: [circle(29)], weight: 'thin', heavy: [arc(38, 138, 222), arc(38, -42, 42)], fine: [], dots: [], tunnel: { speed: 0.4, streak: 0.45 } },
  // Thin orbits, each with one bright arc; the quietest.
  origin: { line: [circle(35)], weight: 'thin', heavy: [arc(35, -75, -25)], fine: [], dots: [], tunnel: { speed: 0.22, streak: 0.2, twist: 34 } },
  // Fine rings with a broad bright top edge bent round them.
  rsi: { line: [circle(33)], weight: 'thin', heavy: [arc(38.5, -142, -38)], fine: [], dots: [], tunnel: { speed: 0.4, streak: 0.45 } },
};

/** Runs as an SVG path. */
export function pathOf(runs: Runs): string {
  return runs.map((run) => run.map(([x, y], i) => `${i ? 'L' : 'M'}${x} ${y}`).join('')).join('');
}

/** Each run's length. */
function lengths(runs: Runs): number[] {
  return runs.map((run) => run.reduce((s, p, i) => (i ? s + Math.hypot(p[0] - run[i - 1]![0], p[1] - run[i - 1]![1]) : 0), 0));
}

/** How much of each run is drawn when `f` (0 to 1) of all of them is, drawn one after the other. */
export function shares(runs: Runs, f: number): number[] {
  const lens = lengths(runs);
  const total = lens.reduce((a, b) => a + b, 0);
  let left = clamp01(f) * total;
  return lens.map((l) => {
    const s = l > 0 ? clamp01(left / l) : left > 0 ? 1 : 0;
    left = Math.max(0, left - l);
    return Math.round(s * 1000) / 1000;
  });
}

/** The hot stretch just behind the dot (`hotShare`), on the run the dot is on: its index and from, to on it (0 to 1). */
export function hotRun(runs: Runs, f: number): { run: number; from: number; to: number } | null {
  const hot = hotShare(f);
  if (!(hot > 0)) return null;
  const lens = lengths(runs);
  const total = lens.reduce((a, b) => a + b, 0);
  const s = shares(runs, f);
  let k = s.findIndex((x) => x < 1);
  if (k < 0) k = runs.length - 1;
  if (k > 0 && s[k] === 0) k--;
  const to = s[k]!;
  const from = Math.max(0, to - (hot * total) / (lens[k]! || 1));
  return to > from ? { run: k, from: Math.round(from * 1000) / 1000, to } : null;
}

/** The point `f` (0 to 1) of the way along runs drawn one after the other. */
export function pointAt(runs: Runs, f: number): Pt {
  const lens = lengths(runs);
  const total = lens.reduce((a, b) => a + b, 0);
  let left = clamp01(f) * total;
  for (let r = 0; r < runs.length; r++) {
    const run = runs[r]!;
    if (left > lens[r]! && r < runs.length - 1) {
      left -= lens[r]!;
      continue;
    }
    for (let i = 1; i < run.length; i++) {
      const a = run[i - 1]!;
      const b = run[i]!;
      const d = Math.hypot(b[0] - a[0], b[1] - a[1]);
      if (left <= d || i === run.length - 1) {
        const u = d > 0 ? Math.min(1, left / d) : 0;
        return [r2(a[0] + (b[0] - a[0]) * u), r2(a[1] + (b[1] - a[1]) * u)];
      }
      left -= d;
    }
  }
  return runs[0]?.[0] ?? [0, 0];
}

/** The scan lines of an old tube: across the outline, every 4 units. */
export function scanLines(shape: PortalShape): Runs {
  const ys = shape.line.flat().map((p) => p[1]);
  const top = Math.min(...ys);
  const bottom = Math.max(...ys);
  const xs = shape.line.flat().map((p) => p[0]);
  const half = Math.max(...xs) - 8;
  const out: Pt[][] = [];
  for (let y = top + 5; y < bottom - 3; y += 4) out.push([[-half, r2(y)], [half, r2(y)]]);
  return out;
}

// ---- The tunnel

export interface TunnelRing {
  /** How large, the portal itself being 1. */
  scale: number;
  opacity: number;
  /** Degrees turned. */
  turn: number;
  /** The other outline (Gatac's circle). */
  alt: boolean;
  /** How far the halves closed in, 0 to 1 (Esperia). */
  close: number;
}
export const TUNNEL_RINGS = 6;
const FAR = 0.07;
const NEAR = 1.9;

/**
 * The rings of the tunnel after `run` (seconds at the shape's speed, the arrival's slowing already
 * in it): each comes from the middle and grows past the edge, fading in and out. `run` 0 is the
 * still picture: the rings evenly spread.
 */
export function tunnelRings(shape: PortalShape, run: number): TunnelRing[] {
  const tn = shape.tunnel;
  const steps = tn.pixel ? TUNNEL_RINGS * 3 : 0;
  const out: TunnelRing[] = [];
  for (let i = 0; i < TUNNEL_RINGS; i++) {
    const g = (i + 0.5) / TUNNEL_RINGS + run * tn.speed;
    let u = g - Math.floor(g);
    if (steps) u = Math.floor(u * steps) / steps;
    const scale = FAR * (NEAR / FAR) ** u;
    const opacity = u < 0.2 ? u / 0.2 : u > 0.75 ? Math.max(0, (1 - u) / 0.25) : 1;
    // Each ring that comes out of the middle is a new one: its number in the line keeps its turn while it passes.
    const n = i - TUNNEL_RINGS * Math.floor(g);
    out.push({ scale: Math.round(scale * 1000) / 1000, opacity: r2(opacity), turn: r2((tn.spin ?? 0) * run + (tn.twist ?? 0) * n), alt: !!shape.alt && i % 2 === 1, close: tn.claws ? r2(u) : 0 });
  }
  return out.sort((a, b) => a.scale - b.scale);
}

export interface Streak {
  x1: number;
  y1: number;
  x2: number;
  y2: number;
  opacity: number;
}
const STREAKS = 10;
/** The streaks along the tunnel's walls, rushing outward; none for a shape without them. */
export function streaksOf(shape: PortalShape, run: number): Streak[] {
  const len = shape.tunnel.streak;
  if (!(len > 0)) return [];
  const out: Streak[] = [];
  for (let k = 0; k < STREAKS; k++) {
    const deg = k * (360 / STREAKS) + 17 + (k % 3) * 7;
    const u = ((k * 0.37 + run * shape.tunnel.speed * 1.6) % 1 + 1) % 1;
    const r0 = 10 + u * 46;
    const r1 = r0 + 4 + len * 16 * u;
    const [x1, y1] = at(r0, deg);
    const [x2, y2] = at(r1, deg);
    out.push({ x1, y1, x2, y2, opacity: r2(Math.sin(Math.PI * u) * 0.7) });
  }
  return out;
}

// ---- Time: the engage, the flare, the trace

/** How long the drop into quantum is drawn, and the flare when ready (customPanel.css `--panel-flash`). */
export const ENGAGE_MS = 1300;
export const FLARE_MS = 700;
/** About 30 frames a second, no more. */
export const FRAME_MS = 1000 / 30;

export interface EngageFrame {
  /** The two dots, how far from the edge to the middle (0 to 1); null once they met. */
  dots: number | null;
  /** The spark where they meet, 0 to 1; 0: none. */
  spark: number;
  /** The closed portal rushing past: its scale and how much of it shows. */
  rush: number;
  rushOpacity: number;
  /** How much of the tunnel shows. */
  tunnel: number;
}
const easeIn = (u: number) => u * u;
const easeOut = (u: number) => 1 - (1 - u) * (1 - u);
/** The drop into quantum, `ms` after the drive engaged. */
export function engageFrame(ms: number): EngageFrame {
  const t = Math.max(0, ms);
  const dots = t < 420 ? easeIn(t / 420) : null;
  const spark = t >= 380 && t < 720 ? 1 - (t - 380) / 340 : 0;
  const k = clamp01((t - 450) / 850);
  return { dots, spark: r2(spark), rush: r2(1 + 2.4 * easeIn(k)), rushOpacity: r2(t < 450 ? 1 : 1 - easeOut(k)), tunnel: r2(clamp01((t - 520) / 700)) };
}

/** The drawn share of the outline following the calibration: eased, never past it, about 150 ms behind. */
export function follow(from: number, to: number, dtMs: number): number {
  if (!Number.isFinite(from)) return to;
  const k = 1 - Math.exp(-Math.max(0, dtMs) / 150);
  const v = from + (to - from) * k;
  return Math.abs(to - v) < 0.002 ? to : v;
}

/** The share just behind the dot that is still hot; it cools as the drawing nears its end. */
export function hotShare(f: number): number {
  return f >= 0.97 ? 0 : r2(Math.min(0.1, f, 0.1 * clamp01((0.97 - f) / 0.12)));
}

/**
 * The moments a phase change sets off: `engage` when the drive goes into travel from before a jump
 * (not when a panel opens mid-jump), `ready` when the calibration closes the outline.
 */
export class JumpClock {
  #last: PhaseName | null = null;
  note(t: PhaseName): 'engage' | 'ready' | null {
    const before = this.#last;
    this.#last = t;
    if (before === null || before === t) return null;
    const pre = before === 'idle' || before === 'spooling' || before === 'calibrating' || before === 'ready';
    if (t === 'traveling' && pre) return 'engage';
    if (t === 'ready' && (before === 'calibrating' || before === 'spooling')) return 'ready';
    return null;
  }
}

/** What sort of place a jump ends at (Rust `destination::KINDS`). */
export type DestinationKind = 'marker' | 'world' | 'station' | 'surface' | 'rocks';
/** The kind the drive reports; null: no reading. */
export function destinationOf(values: TelemetrySignals | null): DestinationKind | null {
  const r = readSignal(values, 'ship.quantum.destination_kind');
  return r.t === 'state' && Object.hasOwn(DESTINATIONS, r.key) ? (r.key as DestinationKind) : null;
}

/** A destination's drawing: its outline, its fine marks, and the radius of the dot in its middle (0: none). */
export interface DestinationShape {
  mark: Runs;
  fine: Runs;
  dot: number;
}
/** The destination marker: a diamond with a dot in it and four ticks round it (on the 100 grid, size 1). */
export const MARKER: DestinationShape = {
  mark: [closed([[0, -10], [10, 0], [0, 10], [-10, 0]])],
  fine: [[[0, -14], [0, -19]], [[14, 0], [19, 0]], [[0, 14], [0, 19]], [[-14, 0], [-19, 0]]],
  dot: 2.2,
};

/** Our own line drawings, each inside the marker's reach (19 on the 100 grid). */
export const DESTINATIONS: Readonly<Record<DestinationKind, DestinationShape>> = {
  marker: MARKER,
  // A globe: two parallels and the edge of its night side.
  world: {
    mark: [circle(14)],
    fine: [arc(13, 10, 170, 4, 0, -5), arc(13, 10, 170, 4, 0, 4), arc(6, -90, 90, 14)],
    dot: 0,
  },
  // A ring station: hub, four spokes, two docking arms.
  station: {
    mark: [circle(12), circle(4)],
    fine: [...[45, 135, 225, 315].map((a) => tick(a, 4, 12)), tick(0, 12, 19), tick(180, 12, 19)],
    dot: 1.6,
  },
  // A place on the ground: the horizon, buildings on it.
  surface: {
    mark: [arc(30, -118, -62, 30, 0, 34), [[-9, 5.4], [-9, -2], [-3, -2], [-3, 4.1]], [[1, 4], [1, -12], [6, -12], [6, 4.6]]],
    fine: [[[3.5, -12], [3.5, -18]], [[10, 5.7], [10, 1], [14, 1], [14, 7.4]]],
    dot: 0,
  },
  // Three rocks, none alike.
  rocks: {
    mark: [
      closed([[-4, -13], [5, -11], [9, -3], [3, 4], [-7, 2], [-10, -6]]),
      closed([[-13, 6], [-7, 8], [-6, 14], [-13, 16], [-17, 11]]),
      closed([[8, 8], [14, 7], [17, 12], [11, 16], [6, 13]]),
    ],
    fine: [[[-4, -13], [-1, -5], [9, -3]], [[-1, -5], [-7, 2]]],
    dot: 0,
  },
};
