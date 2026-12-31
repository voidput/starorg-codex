/**
 * The header row above every page of a cockpit (docs/plans/specs/cockpit-controls.md, 2): an
 * ordinary panel one row high, the same on every page and design. One for all displays; a display
 * may have its own, or none. Kept in the layouts file as `headers: { default?, by_window? }`; with
 * nothing there no display has one. Pure; node tests (tests/headers.test.ts).
 */
import type { CockpitObject } from '../contract/cockpit.ts';
import { isPcOnly, pressesOf, type AppSwitchEl, type ClockEl, type Element, type Panel, type Rect } from './panel.ts';
import { panelFor } from './viewer.ts';

export const HEADER_ID = 'builtin-header';

const obj = (v: unknown): Record<string, unknown> | null => (v && typeof v === 'object' && !Array.isArray(v) ? (v as Record<string, unknown>) : null);
const own = (o: Record<string, unknown> | null, k: string): unknown => (o && Object.hasOwn(o, k) ? o[k] : undefined);
const ref = (v: unknown): string | null => (typeof v === 'string' && v !== '' ? v : null);

/** The header for all displays; null: none. */
export const defaultHeader = (h: CockpitObject | null): string | null => ref(own(obj(h), 'default'));
/** A window's own choice: a panel's id, null for "no header here", undefined for the one of all displays. */
export function ownHeader(h: CockpitObject | null, win: string): string | null | undefined {
  const v = own(obj(own(obj(h), 'by_window')), win);
  return v === undefined ? undefined : ref(v);
}
/** The panel a window's header names. */
export function headerRef(h: CockpitObject | null, win: string): string | null {
  const mine = ownHeader(h, win);
  return mine === undefined ? defaultHeader(h) : mine;
}
/** The header a window draws. A panel that was deleted is no header: nothing takes its place, nothing says so. */
export function headerFor(h: CockpitObject | null, win: string, user: Readonly<Record<string, { panel: Panel }>>): Panel | null {
  const id = headerRef(h, win);
  return id === null ? null : panelFor(id, user);
}

/** The choice with one place changed (`win` null: all displays; `to` undefined: as all displays). What a later version keeps there stays. Null once nothing is left. */
export function withHeader(h: CockpitObject | null, win: string | null, to: string | null | undefined): CockpitObject | null {
  const out: Record<string, unknown> = { ...obj(h) };
  if (win === null) {
    if (to) out.default = to;
    else delete out.default;
  } else {
    const by = { ...obj(out.by_window) };
    if (to === undefined) delete by[win];
    else by[win] = to;
    if (Object.keys(by).length) out.by_window = by;
    else delete out.by_window;
  }
  return Object.keys(out).length ? (out as CockpitObject) : null;
}

/** Whether a panel can be a header: it may be one row high. */
export const isRow = (p: Panel): boolean => (p.size.min?.[1] ?? p.size.default[1]) === 1;

/** The header with these parts only, the row filled again. Null when none is left: no header, and no room taken. */
function withParts(p: Panel, kept: readonly Element[]): Panel | null {
  if (!kept.length) return null;
  const columns = columnsOf(kept);
  return spread({ ...p, elements: [...kept] }, columns, columns.map((c) => c.to - c.x));
}

/** A header without the parts that show only where the player is and other values of this PC: for a window that hides them. */
export function withoutPlace(p: Panel): Panel | null {
  const kept = p.elements.filter((e) => !isPcOnly({ ...p, elements: [e], shapes: undefined }));
  return kept.length === p.elements.length ? p : withParts(p, kept);
}

/** An element without the app switches in it; null: nothing else was there. */
function withoutSwitch(e: Element): Element | null {
  if (e.kind === 'app_switch') return null;
  if (e.kind !== 'stack') return e;
  const strip = (els: readonly Element[]) => els.flatMap((x) => withoutSwitch(x) ?? []);
  const out = { ...e, cases: e.cases.map((c) => ({ ...c, elements: strip(c.elements) })), ...(e.else ? { else: strip(e.else) } : {}) };
  return [...out.cases.map((c) => c.elements), out.else ?? []].some((els) => els.length) ? out : null;
}

/** The header of a paired device: without what it is never sent, and without app switches, which only the PC has. */
export function forDevice(p: Panel): Panel | null {
  const q = withoutPlace(p);
  if (!q || !JSON.stringify(q).includes('"app_switch"')) return q;
  const kept = q.elements.flatMap((e) => withoutSwitch(e) ?? []);
  // The time alone is on every phone already: no row for it.
  if (kept.every((e) => e.kind === 'clock' && e.zone !== 'session')) return null;
  return kept.length === q.elements.length ? { ...q, elements: kept, shapes: undefined } : withParts(q, kept);
}

export type MicroPart = AppSwitchEl | ClockEl;
/** A header of nothing but app switches and clocks: small keys at the end of the page tabs, no row. Null: it is a row. In the panel's own order, most important first. */
export function microParts(p: Panel): MicroPart[] | null {
  const parts = p.elements.filter((e): e is MicroPart => e.kind === 'app_switch' || (e.kind === 'clock' && e.zone !== 'session'));
  return parts.length === p.elements.length && parts.some((e) => e.kind === 'app_switch') ? parts : null;
}
/** Those that take at most two fifths of a bar `width` px wide, from left to right as in the panel; the last listed go first. One always stays. */
export function fitMicro(parts: readonly MicroPart[], width: number, key: number): MicroPart[] {
  let left = width * 0.4;
  const kept: MicroPart[] = [];
  for (const e of parts) {
    left -= e.kind === 'clock' ? 60 : key + 2;
    if (left < 0 && kept.length) break;
    kept.push(e);
  }
  return kept.sort((a, b) => a.at[0] - b.at[0]);
}

/** Least width of a part, CSS px: a key's name and state beside its icon still read; never under a finger's 44. */
export const PART_PX = 106;
const PRESSED: ReadonlySet<string> = new Set(['button', 'toggle', 'selector', 'stepper', 'page', 'pages', 'sounds', 'app_switch', 'map', 'emotes', 'wheel']);

type Column = { x: number; to: number; first: number; els: { e: Element; i: number }[] };
/** The parts from left to right; parts over each other are one column. */
function columnsOf(elements: readonly Element[]): Column[] {
  const columns: Column[] = [];
  for (const { e, i } of elements.map((e, i) => ({ e, i })).sort((a, b) => a.e.at[0] - b.e.at[0])) {
    const last = columns.at(-1);
    if (last && e.at[0] < last.to) {
      last.els.push({ e, i });
      last.to = Math.max(last.to, e.at[0] + e.at[2]);
      last.first = Math.min(last.first, i);
    } else columns.push({ x: e.at[0], to: e.at[0] + e.at[2], first: i, els: [{ e, i }] });
  }
  return columns;
}
/** These columns over the whole row, each as wide as its share of `px`, on whole cells. */
function spread(panel: Panel, columns: readonly Column[], px: readonly number[]): Panel {
  const all = px.reduce((a, b) => a + b, 0);
  let sum = 0;
  const edge = [0, ...px.map((p) => Math.round(((sum += p) / all) * 24))];
  const elements = columns.flatMap((c, k) => {
    const [x, w] = [edge[k]!, Math.max(1, edge[k + 1]! - edge[k]!)];
    const by = w / (c.to - c.x);
    return c.els.map(({ e, i }) => {
      const from = x + Math.round((e.at[0] - c.x) * by);
      const to = x + Math.round((e.at[0] + e.at[2] - c.x) * by);
      return { i, e: { ...e, at: [from, e.at[1], Math.max(1, to - from), e.at[3]] as Rect } as Element };
    });
  });
  return { ...panel, elements: elements.sort((a, b) => a.i - b.i).map((x) => x.e), shapes: undefined };
}

/**
 * A header's parts for a row `width` px wide. Where they would be narrower than a finger needs, the
 * least important go: parts are listed most important first, so the last listed goes first. Parts
 * over each other in the row stand and fall together. The rest share the row in their places.
 */
export function fitHeader(panel: Panel, width: number): Panel {
  if (!(width > 0) || !panel.elements.length) return panel;
  const columns = columnsOf(panel.elements);
  const least = (c: Column): number => Math.max(...c.els.map(({ e }) => ((PRESSED.has(e.kind) || pressesOf(e).length ? PART_PX : PART_PX / 2) * (c.to - c.x)) / e.at[2]));
  const fits = (cs: readonly Column[], px: number): boolean => cs.every((c) => (c.to - c.x) * px >= least(c));
  // As it was made, when it fits so and nothing was taken out of its end.
  if (columns.at(-1)!.to >= 23 && fits(columns, width / 24)) return panel;
  let kept = columns;
  while (kept.length > 1 && kept.reduce((n, c) => n + least(c), 0) > width) {
    const out = Math.max(...kept.map((c) => c.first));
    kept = kept.filter((c) => c.first !== out);
  }
  // Each its least, and the room left by the width it was given; on whole cells, the row filled.
  const need = kept.map(least);
  const spare = Math.max(0, width - need.reduce((a, b) => a + b, 0));
  const asked = kept.reduce((n, c) => n + c.to - c.x, 0);
  const px = kept.map((c, k) => need[k]! + (spare * (c.to - c.x)) / asked);
  return spread(panel, kept, px);
}
