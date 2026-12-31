/**
 * The round drawing the preset overlay and the panels share: arcs, their fill, and a gauge's tone.
 * No DOM. Pure.
 */
import { faceLabels } from '../telemetryFormat.ts';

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

export const clamp01 = (v: number | null | undefined) => (v === null || v === undefined || !Number.isFinite(v) ? 0 : Math.max(0, Math.min(1, v)));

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

/** A face dropped enough since the last bar to flash (a hit). */
export const HIT_DROP = 0.03;
