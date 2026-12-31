/**
 * Setup's "Screens and MFDs" step: one line for each screen, made into a display set. Pure
 * (tests/featureflow.test.ts); the set is saved by `displays.saveSet` when setup applies.
 *
 * - A new set, or one the player picked to change. A picked set keeps what this step does not show:
 *   its phones and tablets, a line on a monitor that is not connected or on none, and a second
 *   line on the same screen. A line that stays keeps its place, so the display keeps its number.
 */
import { monitorName, type DisplayMode, type MonitorInfo } from '../../lib/display.ts';
import { MAX_SET_NAME, MAX_SET_WINDOWS, devicesOf, findMonitor, refOf, screenOf, windowsOf, type DisplaySet, type MonitorRef, type SetEntry, type WindowEntry } from '../../lib/displaySets.ts';
import { mainOf, screenOrder, shortScreen } from './monitorMap.ts';
import { screenSuggestions, type Activity } from './suggest.ts';

export interface ScreenLine {
  monitor: MonitorRef;
  use: boolean;
  screen: string;
  screen_name: string | null;
  mode: DisplayMode;
}

const same = (a: MonitorRef, b: MonitorRef): boolean => a.name === b.name && a.x === b.x && a.y === b.y;

/** The set's window line that is on each screen (its index); the first one counts. */
function onScreen(set: DisplaySet | null, monitors: readonly MonitorInfo[]): Map<MonitorInfo, number> {
  const out = new Map<MonitorInfo, number>();
  for (const [i, e] of windowsOf(set ?? { entries: [] }).entries()) {
    const m = e.monitor ? findMonitor(e.monitor, monitors) : null;
    if (m && !out.has(m)) out.set(m, i);
  }
  return out;
}

/**
 * The lines to show, one for each screen there is, main first: what the player set (`kept`), else
 * the set being changed, else the suggestion.
 */
export function screenLines(monitors: readonly MonitorInfo[], a: Activity, set: DisplaySet | null, kept: readonly ScreenLine[] | null, nameOf: (id: string) => string | null): ScreenLine[] {
  const suggested = screenSuggestions(monitors, a);
  const there = onScreen(set, monitors);
  return screenOrder(monitors).map((m) => {
    const ref = refOf(m);
    const mine = kept?.find((l) => same(l.monitor, ref));
    if (mine) return mine;
    const e = there.has(m) ? windowsOf(set!)[there.get(m)!] : undefined;
    if (e) return { monitor: ref, use: true, screen: screenOf(e).id, screen_name: screenOf(e).name, mode: e.mode };
    const s = suggested.find((x) => x.monitor === m);
    const screen = s?.screen ?? 'builtin-design-dashboard';
    return { monitor: ref, use: !set && !!s?.use, screen, screen_name: nameOf(screen), mode: 'fullscreen' };
  });
}

/** Lines of the set this step does not show, so they stay. */
export function hiddenWindows(set: DisplaySet | null, monitors: readonly MonitorInfo[]): WindowEntry[] {
  const shown = new Set(onScreen(set, monitors).values());
  return windowsOf(set ?? { entries: [] }).filter((_, i) => !shown.has(i));
}

/** Room for another ticked screen. */
export const roomLeft = (set: DisplaySet | null, monitors: readonly MonitorInfo[], lines: readonly ScreenLine[]): boolean => hiddenWindows(set, monitors).length + lines.filter((l) => l.use).length < MAX_SET_WINDOWS;

export function entriesFrom(set: DisplaySet | null, monitors: readonly MonitorInfo[], lines: readonly ScreenLine[]): SetEntry[] {
  const at = new Map([...onScreen(set, monitors)].map(([m, i]) => [i, m]));
  const lineOf = (m: MonitorInfo) => lines.find((l) => same(l.monitor, refOf(m)));
  const entry = (l: ScreenLine, was?: WindowEntry): WindowEntry => ({ ...(was ?? { kind: 'window' }), kind: 'window', screen: l.screen, screen_name: l.screen_name, monitor: l.monitor, mode: l.mode });
  const placed = new Set<ScreenLine>();
  const kept = windowsOf(set ?? { entries: [] }).flatMap((e, i) => {
    const m = at.get(i);
    if (!m) return [e];
    const l = lineOf(m);
    if (!l) return [e];
    placed.add(l);
    return l.use ? [entry(l, e)] : [];
  });
  const fresh = lines.filter((l) => l.use && !placed.has(l)).map((l) => entry(l));
  return [...[...kept, ...fresh].slice(0, MAX_SET_WINDOWS), ...devicesOf(set ?? { entries: [] })];
}

type NameOf = (id: string) => string | null;
const cockpit = (e: WindowEntry, nameOf: NameOf): string => nameOf(screenOf(e).id) ?? screenOf(e).name ?? 'a cockpit';
const whereOf = (e: WindowEntry, monitors: readonly MonitorInfo[]): string => {
  const m = e.monitor ? findMonitor(e.monitor, monitors) : null;
  return m ? shortScreen(monitors, m) : (e.monitor ? monitorName(e.monitor) : 'any screen');
};
/** "Pocket on screen 3", for each display of a set. */
export const windowWords = (entries: readonly SetEntry[], monitors: readonly MonitorInfo[], nameOf: NameOf): string[] => windowsOf({ entries }).map((e) => `${cockpit(e, nameOf)} on ${whereOf(e, monitors)}`);

/** Exactly what changes in a saved set, one line each; empty: nothing. */
export function setChanges(was: DisplaySet, next: readonly SetEntry[], monitors: readonly MonitorInfo[], nameOf: NameOf): string[] {
  const out: string[] = [];
  const [a, b] = [windowsOf(was), windowsOf({ entries: next })];
  const key = (e: WindowEntry) => JSON.stringify([whereOf(e, monitors), e.monitor?.x ?? null, e.monitor?.y ?? null]);
  const find = (list: WindowEntry[], e: WindowEntry) => {
    const m = e.monitor ? findMonitor(e.monitor, monitors) : null;
    return list.find((x) => (m && x.monitor ? findMonitor(x.monitor, monitors) === m : key(x) === key(e)));
  };
  for (const e of a) if (!find(b, e)) out.push(`Takes ${cockpit(e, nameOf)} off ${whereOf(e, monitors)}.`);
  for (const e of b) {
    const old = find(a, e);
    const [where, mode] = [whereOf(e, monitors), e.mode];
    if (!old) out.push(`Adds ${cockpit(e, nameOf)} on ${where}, ${mode}.`);
    else {
      if (screenOf(old).id !== screenOf(e).id) out.push(`${where[0]!.toUpperCase()}${where.slice(1)}: ${cockpit(e, nameOf)} in place of ${cockpit(old, nameOf)}.`);
      if (old.mode !== mode) out.push(`${where[0]!.toUpperCase()}${where.slice(1)}: ${mode}, not ${old.mode}.`);
    }
  }
  return out;
}

/** "My screens", or "My screens 2" where that is taken. */
export function freeSetName(sets: readonly DisplaySet[], base = 'My screens'): string {
  const taken = new Set(sets.map((s) => s.name.toLowerCase()));
  for (let n = 1; ; n++) {
    const tail = n === 1 ? '' : ` ${n}`;
    const name = `${base.slice(0, MAX_SET_NAME - tail.length)}${tail}`;
    if (!taken.has(name.toLowerCase())) return name;
  }
}

/** The game's own screen: setup never ticks it by itself. */
export const isMain = (l: ScreenLine, monitors: readonly MonitorInfo[]): boolean => {
  const main = mainOf(monitors);
  return !!main && same(l.monitor, refOf(main));
};
