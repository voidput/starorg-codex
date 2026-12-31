/**
 * Tabs in one place (docs/plans/specs/cockpit-controls.md): a place on a page holds several panels
 * and shows one of them, with a strip of tabs over it.
 *
 * - `addTab`, `dropTab`, `shiftTab`: the editor's changes. A place takes the sizes all its panels
 *   can take (designs.ts `rangesFor`), so a panel that shares no size with them is refused.
 * - `tabAlarm`: whether a tab that is not open has something to say. It gets a mark; nothing ever
 *   opens a tab but a press.
 *
 * Pure; node tests (tests/placetabs.test.ts).
 */
import { MAX_TABS, customiseShape, panelsIn, placeOf, rangesFor, stretchPanel, type Design, type DesignPanel } from './designs.ts';
import { bannerOf } from './instruments.ts';
import { elementsFor, type Panel, type PanelSize } from './panel.ts';
import type { RuleValues } from './rules.ts';
import { outsideOf, type SeatNow } from './seat.ts';
import { SHAPES, type Shape } from './shapes.ts';
import { readSignal, toneFor } from './values.ts';
import { defOf } from './pluginValues.ts';
import type { TelemetrySignals } from '../contract/telemetry.ts';
import type { FollowPage } from '../followPage.ts';

type SizeOf = (ref: string) => PanelSize | null;
type Change = { ok: true; design: Design } | { ok: false; why: string };
const no = (why: string): Change => ({ ok: false, why });

function withPlace(d: Design, pi: number, id: string, fn: (x: DesignPanel) => DesignPanel): Design {
  return { ...d, pages: d.pages.map((p, k) => (k === pi ? { ...p, panels: p.panels.map((x) => (x.id === id ? fn(x) : x)) } : p)) };
}

/** Whether panels of these sizes have one in common. */
export function shareSize(sizes: readonly PanelSize[]): boolean {
  return ([0, 1] as const).every((k) => Math.max(...sizes.map((s) => s.min[k])) <= Math.min(...sizes.map((s) => s.max[k])));
}

/** The place in one arrangement brought to a size it can take, its neighbours making room; null: no room. */
function sized(d: Design, pi: number, shape: Shape, id: string, sizeOf: SizeOf): Design | null {
  const p = d.pages[pi]!;
  const ranges = rangesFor(p, sizeOf);
  const [it, r] = [p.forms[shape]?.find((x) => x.p === id), ranges[id]];
  if (!it || !r) return d;
  const want = (now: number, k: 0 | 1) => Math.max(r.min[k], Math.min(r.max[k], now)) - now;
  const [dw, dh] = [want(it.w, 0), want(it.h, 1)];
  if (!dw && !dh) return d;
  // To the right and down, else to the left or up.
  for (const [x, y] of [[1, 1], [-1, 1], [1, -1], [-1, -1]] as const) {
    const next = stretchPanel(d, pi, shape, id, { x: dw ? x : 0, y: dh ? y : 0 }, dw * x, dh * y, ranges);
    const now = next?.pages[pi]?.forms[shape]?.find((i) => i.p === id);
    if (now && now.w === it.w + dw && now.h === it.h + dh) return next;
  }
  return null;
}

/** `ref` as the last tab of the place. The other shapes' places are made to fit where there is room. */
export function addTab(d: Design, pi: number, shape: Shape, id: string, ref: string, sizeOf: SizeOf, nameOf: (ref: string) => string): Change {
  const place = d.pages[pi]?.panels.find((x) => x.id === id);
  if (!place) return no('Select a panel on the page first.');
  const refs = panelsIn(place);
  if (refs.includes(ref)) return no(`${nameOf(ref)} is in this place already.`);
  if (refs.length >= MAX_TABS) return no(`One place holds ${MAX_TABS} panels at most.`);
  const all = [...refs, ref];
  if (!shareSize(all.flatMap((r) => sizeOf(r) ?? []))) return no(`${nameOf(ref)} has no size in common with what is in this place.`);
  const added = withPlace(d, pi, id, (x) => placeOf(x.id, all));
  // Only a shape that shows what the place holds now must take it.
  const mine = customiseShape(added, pi, shape, rangesFor(d.pages[pi]!, sizeOf));
  const fits = sized(mine, pi, shape, id, sizeOf);
  if (!fits) return no(`No room for ${nameOf(ref)} here: make this place larger first.`);
  let out = fits === mine ? added : fits;
  for (const s of SHAPES) if (s !== shape && out.pages[pi]!.forms[s]) out = sized(out, pi, s, id, sizeOf) ?? out;
  return { ok: true, design: out };
}

/** A panel taken out of the place; the last one stays. */
export function dropTab(d: Design, pi: number, id: string, ref: string): Design {
  return withPlace(d, pi, id, (x) => {
    const left = panelsIn(x).filter((r) => r !== ref);
    return left.length ? placeOf(x.id, left) : x;
  });
}

/** A tab one place earlier (-1) or later (1). */
export function shiftTab(d: Design, pi: number, id: string, ref: string, by: -1 | 1): Design {
  return withPlace(d, pi, id, (x) => {
    const refs = panelsIn(x);
    const [i, j] = [refs.indexOf(ref), refs.indexOf(ref) + by];
    if (i < 0 || j < 0 || j >= refs.length) return x;
    [refs[i], refs[j]] = [refs[j]!, refs[i]!];
    return placeOf(x.id, refs);
  });
}

export type Alarm = 'danger' | 'warn';

/**
 * The most serious thing the panel shows now, in its own tones: a caution or a warning, else null.
 * What cannot be read is none: a tab never asks for a look at a part without data. Nor does one
 * that says "Not now" when it is opened (its activity or seat is not the player's).
 */
export function tabAlarm(panel: Panel, values: TelemetrySignals | null, rule: RuleValues, context: FollowPage | null = null, seat: SeatNow = null): Alarm | null {
  if (outsideOf(panel.needs, context, seat) !== null) return null;
  let out: Alarm | null = null;
  const add = (t: unknown) => {
    if (t === 'danger') out = 'danger';
    else if (t === 'warn') out ??= 'warn';
  };
  for (const e of elementsFor(panel, rule)) {
    if (e.kind === 'banner') {
      const b = bannerOf(e.items, rule, values);
      if (b.t === 'on') add(b.item.tone ?? 'warn');
    } else if (e.kind === 'lamps' || e.kind === 'levels') e.items.forEach((i) => add(toneFor(readSignal(values, i.signal), 'tones' in i ? i.tones : undefined, defOf(i.signal))));
    else if (e.kind === 'ship') {
      // As ShipElement draws them: a mark that is on without a tone of its own is a caution.
      for (const m of e.marks ?? []) {
        const x = readSignal(values, m.signal);
        const on = (x.t === 'alert' && x.active) || (x.t === 'bool' && x.v);
        add(toneFor(x, undefined, defOf(m.signal)) ?? (on ? 'warn' : null));
      }
    } else if ('signal' in e && e.signal && e.kind !== 'spark' && e.kind !== 'stepper') add(toneFor(readSignal(values, e.signal), 'tones' in e ? e.tones : undefined, defOf(e.signal)));
  }
  return out;
}

// ---- The open tab -----------------------------------------------------------------------------------

/** The tab to show of a place: the one opened before while it is there, else the first. */
export const openTab = (refs: readonly string[], kept: string | undefined): string => (kept !== undefined && refs.includes(kept) ? kept : refs[0]!);

/** How high the strip of tabs is (PlaceTabs.svelte), CSS px. */
export const TAB_STRIP_PX = { touch: 44, pointer: 26 } as const;
