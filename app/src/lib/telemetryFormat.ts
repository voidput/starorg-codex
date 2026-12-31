/**
 * Numbers and times in words, apart from telemetry.ts: what the panel drawing and the overlay pages
 * need of it. Pure; node tests (tests/telemetry.test.ts).
 */
/** Below the threshold (at it is not low); false without a value. */
export function isLow(value: number | null | undefined, low: number): boolean {
  return value !== null && value !== undefined && Number.isFinite(value) && value < low;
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

/** `95_000` as `1:35`, `3_725_000` as `1:02:05`. */
export function clockText(ms: number | null | undefined): string {
  if (ms === null || ms === undefined || !Number.isFinite(ms) || ms < 0) return '—';
  const s = Math.floor(ms / 1000);
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const ss = String(s % 60).padStart(2, '0');
  return h > 0 ? `${h}:${String(m).padStart(2, '0')}:${ss}` : `${m}:${ss}`;
}

/** 3725 as `1h 02m`, 754 as `12m 34s`, 45 as `45s`; `—` without one. */
export function durationText(s: number | null | undefined): string {
  if (s === null || s === undefined || !Number.isFinite(s) || s < 0) return '—';
  const n = Math.floor(s);
  const h = Math.floor(n / 3600);
  const m = Math.floor((n % 3600) / 60);
  const p = (x: number) => String(x).padStart(2, '0');
  return h > 0 ? `${h}h ${p(m)}m` : m > 0 ? `${m}m ${p(n % 60)}s` : `${n % 60}s`;
}

/** `14:03:27` (local time, or `tz`) for a log time; `—` without one. */
export function clock(ms: number | null, tz?: string): string {
  if (ms === null) return '—';
  return new Date(ms).toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit', second: '2-digit', hour12: false, timeZone: tz });
}
