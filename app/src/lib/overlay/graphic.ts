/**
 * The graphic look's pure parts (docs/plans/specs/obs-overlay.md, "Graphic style"): shield face
 * arcs, tones, segment fills, the hit flash, the relative speed scale, the system chips, the
 * quantum ring and the ship maker's frame. No DOM; the components draw what these return. Reads
 * only the projected values.
 */
import { darkAccent, keepMaker, lightAccent } from '../makerTheme.ts';
import { MAKER_STYLES, isMakerId, type MakerBorder, type MakerSeen } from '../makerStyles.ts';
import { clockText, pct, pctDownValue } from '../telemetryFormat.ts';
import type { BarData, Corner, LampWord, OverlayTheme, SystemKey } from './types';
import { type Tone, clamp01, HIT_DROP } from './arcs.ts';
export { type Tone, levelTone, type FaceArc, faceArcs, polar, arcPath, dash, dashMid, HIT_DROP } from './arcs.ts';

export { clamp01 };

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
