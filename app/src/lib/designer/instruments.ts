/**
 * The instruments' arithmetic (docs/plans/specs/v2-panel-designer.md, step U7): scales and ticks,
 * which layout fits a cell, shares of a goal, the banner's message, the clock. Pure; node tests
 * (tests/designerinstruments.test.ts).
 */
import type { BannerEl, BannerItem, Mark, ToneRule, Tone } from './panel.ts';
import { evalRule, ruleSignals, type Rule, type RuleValues } from './rules.ts';
import { defOf } from './pluginValues.ts';
import type { SignalDef } from './signals.ts';
import { unreadable } from './keyState.ts';
import { textWidth } from './fit.ts';
import { readSignal, type MissingReading, type Reading } from './values.ts';
import type { TelemetrySignals } from '../contract/telemetry.ts';

const clamp = (x: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, x));

// ---- Scales -------------------------------------------------------------------------------------

/** The usual ends of a scale by unit, where the signal has none of its own. */
const USUAL: Readonly<Record<string, [number, number]>> = { 'm/s': [0, 1200], m: [0, 5000], G: [-2, 10], bpm: [40, 200], '\u00b0C': [-100, 100], s: [0, 600], ms: [0, 200], fps: [0, 120], 'kg/m\u00b3': [0, 1.5] };

export function scaleOf(def: SignalDef | undefined, min?: number, max?: number): [number, number] {
  const k = def?.kind.t === 'number' ? def.kind : null;
  const usual = def?.id === 'ship.vertical_speed' ? [-200, 200] : k ? (USUAL[k.unit] ?? [0, 100]) : [0, 100];
  const lo = min ?? k?.min ?? Math.min(usual[0]!, max === undefined ? Infinity : max - 1);
  const hi = max ?? k?.max ?? Math.max(usual[1]!, lo + 1);
  return hi > lo ? [lo, hi] : [lo, lo + 1];
}

/** Round steps over `[lo, hi]`, at most `most` of them, and the small ones between. */
export function ticksOf(lo: number, hi: number, most: number): { major: number[]; minor: number[]; step: number } {
  const raw = (hi - lo) / Math.max(1, most);
  const p = 10 ** Math.floor(Math.log10(raw));
  const f = raw / p;
  const step = (f <= 1 ? 1 : f <= 2 ? 2 : f <= 2.5 ? 2.5 : f <= 5 ? 5 : 10) * p;
  const at = (s: number) => {
    const out: number[] = [];
    for (let i = Math.ceil(lo / s - 1e-9); i * s <= hi + s * 1e-6 && out.length < 200; i++) out.push(Number((i * s).toPrecision(10)));
    return out;
  };
  const major = at(step);
  const small = at(step / (f > 2 && f <= 2.5 ? 5 : 4));
  return { major, minor: small.filter((m) => !major.some((x) => Math.abs(x - m) < step * 1e-6)), step };
}

/** The dial's sweep in degrees, from its lower left to its lower right (0 is up). */
export const DIAL_SWEEP = 270;
export const dialAngle = (v: number, lo: number, hi: number): number => (clamp((v - lo) / (hi - lo), 0, 1) - 0.5) * DIAL_SWEEP;

/** The parts of a scale the tone rules colour: `[from, to, tone]`, first rule that covers a part wins. */
export function toneBands(tones: readonly ToneRule[] | undefined, lo: number, hi: number): { from: number; to: number; tone: Tone }[] {
  const cuts = new Set([lo, hi]);
  for (const t of tones ?? []) {
    if ('above' in t) cuts.add(clamp(t.above, lo, hi));
    if ('below' in t) cuts.add(clamp(t.below, lo, hi));
    if ('between' in t) t.between.forEach((x) => cuts.add(clamp(x, lo, hi)));
  }
  const c = [...cuts].sort((a, b) => a - b);
  const out: { from: number; to: number; tone: Tone }[] = [];
  for (let i = 0; i + 1 < c.length; i++) {
    const mid = (c[i]! + c[i + 1]!) / 2;
    const t = (tones ?? []).find((x) => ('above' in x && mid > x.above) || ('below' in x && mid < x.below) || ('between' in x && mid >= x.between[0] && mid <= x.between[1]));
    if (t && t.tone !== 'dim') out.push({ from: c[i]!, to: c[i + 1]!, tone: t.tone });
  }
  return out;
}

/** Limits on the scale, those outside it left out. */
export const marksOn = (marks: readonly Mark[] | undefined, lo: number, hi: number): Mark[] => (marks ?? []).filter((m) => m.at >= lo && m.at <= hi);

// ---- Levels ----------------------------------------------------------------------------------------

export type LevelsLayout =
  | { mode: 'nested'; d: number; stroke: number; gap: number; px: number }
  | { mode: 'legend'; d: number; stroke: number; gap: number; px: number; side: boolean }
  | { mode: 'row'; cols: number; rows: number }
  | { mode: 'columns'; px: number }
  | { mode: 'list'; px: number; bars: boolean };

/**
 * How two to six levels draw in `w` by `h`: nested rings with each name at its own ring's start, or
 * with a list beside or under them; rings side by side; upright bars; and rows of name and value
 * where the cell is too small for any of them, so no level is ever without its name. With room for it
 * each row has its bar under it; the type gives way, so the last row is never cut.
 */
export function levelsLayout(i: { style: 'nested' | 'row' | 'columns'; w: number; h: number; n: number; name: number; value: number; px: number; wide?: number }): LevelsLayout {
  const { n } = i;
  const [w, h] = [i.w / (i.wide ?? 1), i.h];
  // What a list takes, in em of its type (instruments.css): a line of 1.15, a bar of 0.9 and 4 px
  // over it, 0.28 between two rows.
  const gaps = 0.28 * (n - 1);
  const bars = h / n >= 28;
  const rowPx = Math.min(i.px * 1.25, bars ? (h - 4 * n) / (2.05 * n + gaps) : h / (1.15 * n + gaps));
  const listPx = Math.max(9, Math.min(rowPx, w / textWidth(i.name + i.value + 1, 1, true)));
  const list: LevelsLayout = { mode: 'list', px: Math.floor(listPx * 10) / 10, bars };
  if (i.style === 'columns') {
    const cw = w / n - 6;
    const px = Math.min(i.px, cw / textWidth(Math.max(i.name, i.value), 1, true));
    return px >= 10.5 && h >= px * 2.6 + 34 ? { mode: 'columns', px: Math.round(px * 10) / 10 } : list;
  }
  if (i.style === 'row') {
    let best = { cols: 1, rows: n, d: 0 };
    for (let cols = 1; cols <= n; cols++) {
      const rows = Math.ceil(n / cols);
      const d = Math.min(w / cols, h / rows);
      if (d > best.d + 0.5) best = { cols, rows, d };
    }
    return best.d >= Math.max(58, textWidth(i.name, 11, true) / 0.58) ? { mode: 'row', cols: best.cols, rows: best.rows } : list;
  }
  const ring = (d: number) => {
    const r = d / 2;
    const band = (r * 0.74) / n;
    const gap = clamp(band * 0.22, 1.5, 6);
    return { d, stroke: band - gap, gap };
  };
  // Names at the rings' own starts, in the open quarter.
  const d = Math.min(i.w, h);
  const a = ring(d);
  const px = Math.min(i.px * 1.4, (a.stroke + a.gap) * 0.78, (d / 2 - 8) / (i.wide ?? 1) / textWidth(i.name + i.value + 1, 1, true));
  if (px >= 11) return { mode: 'nested', ...a, px: Math.round(px * 10) / 10 };
  const side = i.w > h * 1.15;
  const s = side ? Math.min(h, i.w * 0.5) : Math.min(i.w, h * 0.6);
  const room = side ? { w: w - s / (i.wide ?? 1) - 14, h } : { w, h: h - s - 8 };
  const lp = Math.min(i.px * 1.4, room.h / n / 1.3, room.w / textWidth(i.name + i.value + 3, 1, true));
  const b = ring(s);
  return lp >= 11 && b.stroke >= 3 ? { mode: 'legend', ...b, px: Math.round(lp * 10) / 10, side } : list;
}

// ---- Steps -----------------------------------------------------------------------------------------

export interface StepsLayout {
  dir: 'row' | 'column' | 'pips';
  px: number;
}

/** Phases in a row, under each other, or as pips with the current one in words. */
export function stepsLayout(i: { w: number; h: number; n: number; longest: number; px: number; wide?: number }): StepsLayout {
  const w = i.w / (i.wide ?? 1);
  const px = (cw: number, ch: number) => Math.min(i.px * 1.5, (cw - 14) / textWidth(i.longest, 1, true), ch * 0.5);
  const row = px(w / i.n, Math.min(i.h, 200));
  const col = px(w, i.h / i.n);
  const r = (x: number) => Math.round(x * 10) / 10;
  if (row >= 11 && (row >= col * 0.8 || i.h / i.n < 24)) return { dir: 'row', px: r(row) };
  if (col >= 11) return { dir: 'column', px: r(col) };
  if (row >= 11) return { dir: 'row', px: r(row) };
  return { dir: 'pips', px: r(Math.max(11, Math.min(i.px * 1.6, i.h * 0.45, w / textWidth(i.longest, 1, true)))) };
}

// ---- Progress --------------------------------------------------------------------------------------

export interface ProgressView {
  /** 0..1; null: no share can be said. */
  share: number | null;
  done: boolean;
  /** Seconds left; null for none. */
  left: number | null;
  /** The goal in the signal's own unit; null when the value has its own range. */
  goal: number | null;
}

export function progressOf(i: { r: Reading; def: SignalDef | undefined; goal?: number; goalReading?: Reading | null; time?: Reading | null; timeDef?: SignalDef; now: number }): ProgressView {
  const v = i.r.t === 'number' ? i.r.v : null;
  const k = i.def?.kind;
  const from = i.goalReading?.t === 'number' ? i.goalReading.v : i.goalReading ? null : (i.goal ?? null);
  const range = from === null && !i.goalReading && k?.t === 'number' && k.max !== null ? k.max - (k.min ?? 0) : null;
  const of = from ?? range;
  const share = v !== null && of !== null && of > 0 ? clamp((v - (from === null && k?.t === 'number' ? (k.min ?? 0) : 0)) / of, 0, 1) : null;
  const t = i.time?.t === 'number' ? (i.timeDef?.kind.t === 'time_ms' ? (i.time.v - i.now) / 1000 : i.time.v) : null;
  return { share, done: share !== null && share >= 1, left: t !== null && t > 0 ? Math.round(t) : null, goal: from };
}

// ---- Banner ----------------------------------------------------------------------------------------

export type BannerView = { t: 'on'; item: BannerItem; index: number } | { t: 'calm' } | { t: 'partly' } | { t: 'missing'; r: MissingReading };

/** In place of the calm words when nobody watches for the worst of the list. */
export const PARTLY_WORDS = 'Some alerts are off';
const WEIGHT: Readonly<Record<Tone, number>> = { danger: 3, warn: 2, ok: 1, dim: 0 };
const readsOff = (rule: Rule, sig: TelemetrySignals | null): boolean => ruleSignals(rule).some((id) => readSignal(sig, id).t === 'alert_off');

/**
 * The message to show: the first rule that holds. Nothing known at all is not "calm", and neither is
 * a list where the user switched off an alert that one of its most serious messages waits for
 * (`partly`): "All clear" would be a promise nobody keeps.
 */
export function bannerOf(items: readonly BannerItem[], rule: RuleValues, sig: TelemetrySignals | null): BannerView {
  const i = items.findIndex((x) => evalRule(x.when, rule));
  if (i >= 0) return { t: 'on', item: items[i]!, index: i };
  const r = unreadable(items.map((x) => x.when), sig);
  if (r) return { t: 'missing', r };
  const weight = (x: BannerItem) => WEIGHT[x.tone ?? 'warn'];
  const most = Math.max(...items.map(weight));
  return items.some((x) => weight(x) === most && readsOff(x.when, sig)) ? { t: 'partly' } : { t: 'calm' };
}

/** A message with nothing to say and no calm words: it draws nothing, and a panel of such messages alone takes no plate and no title. */
export function bannerSilent(el: Pick<BannerEl, 'items' | 'calm'>, rule: RuleValues, sig: TelemetrySignals | null): boolean {
  return !el.calm && bannerOf(el.items, rule, sig).t === 'calm';
}

/** The size a message fills its cell at, on one or two lines; `line`:
 * a long low cell, one line. Capitals are only about 0.73 em high, so there they may be set larger
 * than the cell is high (0.86 of it is ink), up to `goal`; small letters hang lower and stay inside it. */
export function bannerFit(i: { w: number; h: number; text: string; note: boolean; wide?: number; line?: { goal: number; caps: boolean } }): { px: number; note: number } {
  const w = i.w / (i.wide ?? 1);
  const note = i.note && i.h >= 58 ? clamp(i.h * 0.2, 11, 34) : 0;
  const h = i.h - (note ? note * 1.4 : 0);
  const words = i.text.split(' ');
  const len = (parts: string[]) => Math.max(...parts.map((p) => p.length));
  const one = Math.min(i.line ? Math.min(h * (i.line.caps ? 1.17 : 0.9), Math.max(h * 0.86, i.line.goal)) : h * 0.72, w / textWidth(i.text.length, 1, true));
  let two = 0;
  if (!i.line) for (let k = 1; k < words.length; k++) two = Math.max(two, Math.min((h / 2) * 0.82, w / textWidth(len([words.slice(0, k).join(' '), words.slice(k).join(' ')]), 1, true)));
  return { px: Math.round(clamp(Math.max(one, two), 11, 120) * 10) / 10, note: Math.round(note * 10) / 10 };
}

// ---- Clock -----------------------------------------------------------------------------------------

export { clockText } from './values.ts';

/** The largest size `chars` figures fit `w` by `h` at. */
export const figurePx = (chars: number, w: number, h: number, wide = 1): number => Math.round(clamp(Math.min(h * 0.86, w / wide / textWidth(Math.max(1, chars), 1) / 1.06), 11, 220) * 10) / 10;

// ---- Chart ----------------------------------------------------------------------------------------

/** Samples over time for a chart: one time list, one value list per signal. */
export interface ChartHistory {
  t_ms: readonly number[];
  series: Readonly<Record<string, readonly (number | null)[]>>;
  /** Two samples further apart than this are not joined. */
  gap_ms: number;
}

/** A made-up past that ends at the value shown, for the designer's sample data and the sheets. */
export function sampleHistory(ids: readonly string[], now: number, valueOf: (id: string) => number | null): ChartHistory {
  const n = 301;
  const t_ms = Array.from({ length: n }, (_, i) => now - (n - 1 - i) * 1000);
  const series: Record<string, (number | null)[]> = {};
  for (const [k, id] of ids.entries()) {
    const v = valueOf(id);
    const def = defOf(id);
    const [lo, hi] = def?.kind.t === 'number' && def.kind.min !== null && def.kind.max !== null ? [def.kind.min, def.kind.max] : [-Infinity, Infinity];
    const wave = (i: number) => Math.sin(i / 23 + k * 1.7) * 0.5 + Math.sin(i / 7.3 + k) * 0.16 + Math.sin(i / 61 + k * 0.6) * 0.34;
    const size = hi === Infinity ? Math.max(1, Math.abs(v ?? 0) * 0.45) : (hi - lo) * 0.16;
    series[id] = t_ms.map((_, i) => (v === null ? null : clamp(v + (wave(i) - wave(n - 1)) * size, lo, hi)));
  }
  return { t_ms, series, gap_ms: 3000 };
}

/** History samples are kept 0..100 for health; the signal is 0..1. */
export const CHART_SCALE: Readonly<Record<string, number>> = { 'actor.health': 0.01 };

/** The ends of a chart's scale: the signal's range, else the values with a little air, limits included. */
export function chartRange(values: readonly (number | null)[], def: SignalDef | undefined, limits: readonly Mark[] | undefined): [number, number] {
  const k = def?.kind.t === 'number' ? def.kind : null;
  if (k && k.min !== null && k.max !== null) return [k.min, k.max];
  const all = [...values.filter((v): v is number => v !== null && Number.isFinite(v)), ...(limits ?? []).map((l) => l.at)];
  if (!all.length) return [0, 1];
  let [lo, hi] = [Math.min(...all), Math.max(...all)];
  if (lo >= 0 && k?.unit !== '\u00b0C' && k?.unit !== 'bpm') lo = 0;
  const pad = (hi - lo) * 0.08 || Math.max(1, Math.abs(hi) * 0.1);
  return [lo === 0 ? 0 : lo - pad, hi + pad];
}

/** "-5 min", "-30 s", "now". */
export function agoText(s: number): string {
  if (s <= 0) return 'now';
  return s >= 60 ? `\u2212${Number((s / 60).toFixed(1))} min` : `\u2212${Math.round(s)} s`;
}
