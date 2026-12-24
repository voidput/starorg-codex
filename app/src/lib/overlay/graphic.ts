/**
 * The graphic look's pure parts (docs/plans/specs/obs-overlay.md, "Graphic style"): shield face
 * arcs, tones, segment fills, the hit flash, the relative speed scale, the system chips, the
 * quantum ring and the ship maker's frame. No DOM; the components draw what these return. Reads
 * only the projected values.
 */
import { darkAccent, keepMaker, lightAccent, MAKER_STYLES, isMakerId, type MakerBorder, type MakerSeen } from '../makerTheme.ts';
import { clockText, faceLabels, pct, pctDownValue } from '../telemetry.ts';
import type { BarData, Corner, LampWord, OverlayTheme, SystemKey } from './types';

export type Tone = 'ok' | 'warn' | 'danger' | 'off';

/**
 * A gauge's tone: under its low mark `danger`, under half `warn` (when `mid`), else `ok`; unknown
 * or switched off reads `off` (never a colour that claims a state).
 */
export function levelTone(v: number | null | undefined, low: number, mid = true): Tone {
  if (v === null || v === undefined || !Number.isFinite(v)) return 'off';
  if (v < low) return 'danger';
  if (mid && v < 0.5) return 'warn';
  return 'ok';
}

const clamp01 = (v: number | null | undefined) => (v === null || v === undefined || !Number.isFinite(v) ? 0 : Math.max(0, Math.min(1, v)));
export { clamp01 };

/** One shield face's arc: degrees clockwise from the top (the front), and its label. */
export interface FaceArc {
  start: number;
  end: number;
  /** Middle of the arc, for its label. */
  mid: number;
  label: string;
}

/**
 * The arcs of `n` shield faces around the ship: one ring for a bubble (1 face), else `n` equal
 * arcs with a small gap between them. Four faces sit on their own side of the ship (`faceLabels`:
 * front, back, left, right); of any other count the order is not known, so those go F1..Fn
 * clockwise from the top and none is called front or rear.
 */
export function faceArcs(n: number): FaceArc[] {
  if (n <= 0) return [];
  if (n === 1) return [{ start: 0, end: 360, mid: 0, label: 'ALL' }];
  const span = 360 / n;
  const gap = Math.min(10, span * 0.12);
  const labels = faceLabels(n);
  return Array.from({ length: n }, (_, i) => {
    const mid = n === 4 ? [0, 180, 270, 90][i]! : i * span;
    return { start: mid - span / 2 + gap / 2, end: mid + span / 2 - gap / 2, mid, label: labels[i]! };
  });
}

/** A point on a circle, `deg` clockwise from the top. */
export function polar(cx: number, cy: number, r: number, deg: number): [number, number] {
  const a = ((deg - 90) * Math.PI) / 180;
  return [Math.round((cx + r * Math.cos(a)) * 100) / 100, Math.round((cy + r * Math.sin(a)) * 100) / 100];
}

/** An SVG arc path from `start` to `end` degrees (clockwise from the top); a full ring for 360. */
export function arcPath(cx: number, cy: number, r: number, start: number, end: number): string {
  if (end - start >= 359.99) {
    const [x0, y0] = polar(cx, cy, r, 0);
    const [x1, y1] = polar(cx, cy, r, 180);
    return `M${x0} ${y0}A${r} ${r} 0 1 1 ${x1} ${y1}A${r} ${r} 0 1 1 ${x0} ${y0}`;
  }
  const [x0, y0] = polar(cx, cy, r, start);
  const [x1, y1] = polar(cx, cy, r, end);
  const large = end - start > 180 ? 1 : 0;
  return `M${x0} ${y0}A${r} ${r} 0 ${large} 1 ${x1} ${y1}`;
}

/** `stroke-dasharray` for a path with `pathLength="100"` filled to `v` (0..1). */
export const dash = (v: number | null | undefined) => `${(clamp01(v) * 100).toFixed(1)} 100`;

/**
 * `stroke-dasharray` for a face arc (`pathLength="100"`) filled to `v` from its middle outwards,
 * so a weak face shrinks towards its centre and points at its own side of the ship (a face at
 * 5% is a short stroke in the middle of its arc, not a tick at one end).
 */
export const dashMid = (v: number | null | undefined) => {
  const f = clamp01(v) * 100;
  return `0 ${((100 - f) / 2).toFixed(1)} ${f.toFixed(1)} 100`;
};

/** Shields as the diagram draws them: one value per face (the total as a bubble when no face is sent). */
export function shieldFaces(b: Pick<BarData, 'shield' | 'shield_faces' | 'shield_off'> | null): { faces: (number | null)[]; total: number | null; off: boolean } {
  if (!b) return { faces: [], total: null, off: false };
  const raw = Array.isArray(b.shield_faces) ? b.shield_faces.filter((x) => typeof x === 'number' && Number.isFinite(x)).slice(0, 8) : [];
  const off = b.shield_off === true;
  const faces = raw.length ? raw : [b.shield ?? null];
  return { faces: off ? faces.map(() => null) : faces, total: off ? null : b.shield ?? null, off };
}

/**
 * The hull's low-mark notch shows only when the hull is near it (within 20 points above, or
 * under): on a healthy hull a red mark inside the bar reads as damage at that spot.
 */
export const LOW_MARK_NEAR = 0.2;
export function showLowMark(v: number | null | undefined, low: number): boolean {
  return v !== null && v !== undefined && Number.isFinite(v) && v < low + LOW_MARK_NEAR;
}

/** A face dropped enough since the last bar to flash (a hit). */
export const HIT_DROP = 0.03;

/** Per face: whether it dropped by at least {@link HIT_DROP} since `prev` (same face count only). */
export function faceHits(prev: readonly (number | null)[], next: readonly (number | null)[]): boolean[] {
  if (prev.length !== next.length) return next.map(() => false);
  return next.map((v, i) => {
    const p = prev[i];
    return v !== null && v !== undefined && p !== null && p !== undefined && p - v >= HIT_DROP;
  });
}

/**
 * The speed gauge's full scale: the projection has no ship maximum, so the highest speed seen (at
 * least 300 m/s), rounded up to 100. The big gauge prints it at the arc's end (a relative scale
 * must say what full means); the small dial in the ship bar has no room for it and draws no fill.
 */
export const SPEED_FLOOR = 300;
export function speedFull(peak: number): number {
  return Math.max(SPEED_FLOOR, Math.ceil(Math.max(0, peak) / 100) * 100);
}
/**
 * Whether a bar starts a new ship for the speed scale: the class changed (whole ship bar), or
 * the player boarded (`mode` back to `ship`; the element presets get no class).
 */
export function newShip(prev: Pick<BarData, 'mode' | 'class'> | null, next: Pick<BarData, 'mode' | 'class'>): boolean {
  if (!prev) return true;
  return prev.class !== next.class || (next.mode === 'ship' && prev.mode !== 'ship');
}
/** The new peak after a bar (speed magnitude; unknown keeps it). */
export function nextPeak(peak: number, speed: number | null | undefined): number {
  return speed === null || speed === undefined || !Number.isFinite(speed) ? peak : Math.max(peak, Math.abs(speed));
}

/** The G meter's full scale (G felt, magnitude). */
export const G_FULL = 9;
/** Over this many G the meter turns to its warning tone (the glance bar's High G). */
export const G_WARN = 6;

/**
 * The quantum ring: shown while spooling, aligning or travelling. The app already serves
 * `qt_spool` cut to whole percent (`project::progress` in Rust: 0.996 arrives as 0.99), and the
 * fill is cut again here (`pctDownValue`), so the ring is never drawn full before the spool is
 * done.
 */
export function qtRing(b: Pick<BarData, 'qt_state' | 'qt_spool' | 'qt_eta_s'> | null): { fill: number; word: string; eta: string | null } | null {
  if (!b) return null;
  const spool = (pctDownValue(clamp01(b.qt_spool)) ?? 0) / 100;
  if (b.qt_state === 'traveling') return { fill: 1, word: 'QT', eta: b.qt_eta_s === null || b.qt_eta_s === undefined ? null : clockText(b.qt_eta_s * 1000) };
  if (b.qt_state === 'aligning') return { fill: spool, word: 'ALIGN', eta: null };
  if (b.qt_state === 'idle' && spool > 0) return { fill: spool, word: 'SPOOL', eta: null };
  return null;
}

/** The system chips in cockpit order, with names for the page's labels. */
export const SYSTEMS: { key: SystemKey; label: string }[] = [
  { key: 'pwr', label: 'Power' },
  { key: 'wpn', label: 'Weapons' },
  { key: 'thr', label: 'Thrusters' },
  { key: 'shld', label: 'Shields' },
  { key: 'cool', label: 'Coolers' },
  { key: 'qdrv', label: 'Quantum drive' },
];

const LAMP_TONE: Record<LampWord, Tone> = { nominal: 'ok', minor: 'warn', major: 'danger', off: 'off', unknown: 'off' };

/** The chips the bar has lamps for (none: no chips row). */
export function systemChips(b: Pick<BarData, 'systems'> | null): { key: SystemKey; label: string; tone: Tone }[] {
  const s = b?.systems;
  if (!s || typeof s !== 'object') return [];
  return SYSTEMS.filter((x) => typeof s[x.key] === 'string').map((x) => ({ ...x, tone: LAMP_TONE[s[x.key]!] ?? 'off' }));
}

/** `82%`, `unknown` off the pilot seat. */
export const pctText = (v: number | null | undefined, known = true) => (known ? pct(v ?? null) : 'unknown');

/** Where a frame sits, for the maker shapes drawn by position (Aegis rail, Mirai slant). */
export function framePos(c: Corner): 'left' | 'center' | 'right' {
  if (c === 'tl' || c === 'bl' || c === 'left') return 'left';
  if (c === 'tr' || c === 'br' || c === 'right') return 'right';
  return 'center';
}

/**
 * The page's kept maker: the served word replaces it when it names a ship (a maker or `other`);
 * no ship (`null`) keeps the last one, so frames do not flash on every exit; not served at all
 * (`undefined`: the accent is not the maker's) forgets it.
 */
export function nextMaker(kept: MakerSeen | null, served: string | null | undefined): MakerSeen | null {
  if (served === undefined) return null;
  const seen: MakerSeen | null = served === 'other' || isMakerId(served) ? served : null;
  return keepMaker(kept, seen);
}

/** The maker's frame on the overlay: border shape, line colour for the theme, weight and Drake's glass. Null: the overlay's own. */
export function makerFrame(kept: MakerSeen | null, theme: OverlayTheme): { id: string; border: MakerBorder; line: string; weight: string; glass: string | null } | null {
  if (!kept || kept === 'other') return null;
  const s = MAKER_STYLES[kept];
  const line = theme === 'light' ? lightAccent(s.color) : theme === 'dark' ? darkAccent(s.color) : s.color;
  const glass = s.glass ? `${s.glass}${Math.round(s.glassAlpha * 255).toString(16).padStart(2, '0')}` : null;
  return { id: s.id, border: s.border, line, weight: `${s.weight}px`, glass };
}
