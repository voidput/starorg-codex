/**
 * Display sets (docs/plans/specs/telemetry-interactive-cockpit.md section 7): a named list of up
 * to three displays, each with the cockpit screen it shows, the monitor it goes to and its mode,
 * so one click opens a whole multi-monitor setup. Pure rules, unit-tested in
 * tests/displaysets.test.ts; lib/stores/displays.svelte.ts carries them out.
 *
 * - Kept in this PC's localStorage ([`DISPLAY_SETS_KEY`]), never in the cockpit layouts file that
 *   can be exported: a monitor's name and place are this PC's.
 * - Read as untrusted: a damaged value is no sets, a damaged set or line is left out, everything
 *   has a limit. A value written by a newer app is shown as such and never written over.
 * - A line has a `kind`. Today only `window`, a display window on this PC; another kind (a paired
 *   phone or tablet) is left out by this version, not guessed at.
 * - Line n of a set is display n: its size is the display's own last one, no larger than the
 *   monitor. A monitor that is not there: that display opens windowed, where the desktop puts it.
 */
import type { DisplayOpenRequest, DisplayWindow } from './contract/telemetry';
import { DISPLAY_MODES, DISPLAY_SLOTS, placeOnMonitor, type DisplayFrame, type DisplayGeometry, type DisplayMode, type DisplaySlot, type MonitorInfo } from './display.ts';

export const DISPLAY_SETS_KEY = 'starorg.telemetry.displaySets';
export const MAX_SETS = 12;
export const MAX_SET_NAME = 40;
/** One line per display window. */
export const MAX_SET_WINDOWS = DISPLAY_SLOTS.length;
const MAX_JSON = 64 * 1024;
const MAX_REF = 200;

/** A monitor by name and place (physical px): two of one model differ by their place. */
export interface MonitorRef {
  /** On Linux the model; null when it has none. */
  name: string | null;
  x: number;
  y: number;
  width: number;
  height: number;
}

/** A display window on this PC. */
export interface WindowEntry {
  kind: 'window';
  /** A screen design: yours, a ready-made one or a pack's; null for the classic pages. */
  screen: string | null;
  /** Its name when it was picked: what is missing once it is gone. */
  screen_name: string | null;
  /** Null: where the desktop puts it. */
  monitor: MonitorRef | null;
  /** Fullscreen only with a monitor. */
  mode: DisplayMode;
}
/** One line of a set. A paired device becomes a second member of this union. */
export type SetEntry = WindowEntry;

export interface DisplaySet {
  id: string;
  name: string;
  entries: SetEntry[];
}

/** `newer`: written by a newer app; read-only here. */
export interface DisplaySets {
  state: 'ok' | 'newer';
  sets: DisplaySet[];
}

export const newEntry = (): WindowEntry => ({ kind: 'window', screen: null, screen_name: null, monitor: null, mode: 'windowed' });

type Obj = Record<string, unknown>;
const obj = (v: unknown): Obj | null => (v && typeof v === 'object' && !Array.isArray(v) ? (v as Obj) : null);
/** One line of plain text, no control or direction characters, at most `max` characters; '' for anything else. */
function text(v: unknown, max: number): string {
  if (typeof v !== 'string') return '';
  return [...v.slice(0, max * 4).replace(/[\s\p{C}]+/gu, ' ').trim()].slice(0, max).join('').trim();
}
export const cleanName = (v: unknown): string => text(v, MAX_SET_NAME);

function parseMonitor(v: unknown): MonitorRef | null {
  const o = obj(v);
  if (!o) return null;
  const n = [o.x, o.y, o.width, o.height].map((x) => (typeof x === 'number' && Number.isFinite(x) && Math.abs(x) <= 1_000_000 ? x : null));
  if (n.some((x) => x === null) || n[2]! <= 0 || n[3]! <= 0) return null;
  // As the system gives it (it is compared, not shown as markup); only its length is bounded.
  const name = typeof o.name === 'string' && o.name.length > 0 && o.name.length <= 256 ? o.name : null;
  return { name, x: n[0]!, y: n[1]!, width: n[2]!, height: n[3]! };
}

function parseEntry(v: unknown): SetEntry | null {
  const o = obj(v);
  if (o?.kind !== 'window') return null;
  const screen = typeof o.screen === 'string' && o.screen.length > 0 && o.screen.length <= MAX_REF ? o.screen : null;
  const monitor = parseMonitor(o.monitor);
  const mode = DISPLAY_MODES.find((m) => m === o.mode) ?? 'windowed';
  return { kind: 'window', screen, screen_name: screen ? text(o.screen_name, 120) || null : null, monitor, mode: mode === 'fullscreen' && !monitor ? 'windowed' : mode };
}

/** Read the saved sets (never throws). */
export function parseSets(json: string | null | undefined): DisplaySets {
  const none: DisplaySets = { state: 'ok', sets: [] };
  if (!json || json.length > MAX_JSON) return none;
  let o: Obj | null;
  try {
    o = obj(JSON.parse(json));
  } catch {
    return none;
  }
  if (!o) return none;
  if (typeof o.v === 'number' && o.v > 1) return { state: 'newer', sets: [] };
  if (o.v !== 1 || !Array.isArray(o.sets)) return none;
  const sets: DisplaySet[] = [];
  const ids = new Set<string>();
  for (const raw of o.sets) {
    if (sets.length >= MAX_SETS) break;
    const s = obj(raw);
    const id = typeof s?.id === 'string' && /^[a-z0-9-]{1,40}$/.test(s.id) ? s.id : null;
    const name = cleanName(s?.name);
    if (!s || !id || ids.has(id) || !name || !Array.isArray(s.entries)) continue;
    const entries = s.entries
      .slice(0, 32)
      .flatMap((e) => parseEntry(e) ?? [])
      .slice(0, MAX_SET_WINDOWS);
    if (!entries.length) continue;
    ids.add(id);
    sets.push({ id, name, entries });
  }
  return { state: 'ok', sets };
}

export const setsJson = (sets: readonly DisplaySet[]): string => JSON.stringify({ v: 1, sets });

export function freshSetId(sets: readonly DisplaySet[]): string {
  for (let n = 1; ; n++) if (!sets.some((s) => s.id === `set-${n}`)) return `set-${n}`;
}

/** Why the set cannot be saved, or null. */
export function setProblem(set: DisplaySet, sets: readonly DisplaySet[]): string | null {
  const name = cleanName(set.name);
  if (!name) return 'Give it a name.';
  if (sets.some((s) => s.id !== set.id && s.name.toLowerCase() === name.toLowerCase())) return 'Another set has this name.';
  if (!set.entries.length) return 'Add at least one display.';
  if (!sets.some((s) => s.id === set.id) && sets.length >= MAX_SETS) return `At most ${MAX_SETS} sets. Delete one first.`;
  return null;
}

/** The sets with `set` saved: in its place, or at the end. */
export function putSet(sets: readonly DisplaySet[], set: DisplaySet): DisplaySet[] {
  const s = { ...set, name: cleanName(set.name) };
  return sets.some((x) => x.id === s.id) ? sets.map((x) => (x.id === s.id ? s : x)) : [...sets, s];
}

export const refOf = (m: MonitorInfo): MonitorRef => ({ name: m.name, x: m.x, y: m.y, width: m.width, height: m.height });

/**
 * The monitor a line means, among the ones there are now (display.rs `named_monitor`): its name at
 * its place, else the only one with its name; null when it is not there, or two share the name and
 * neither is at its place.
 */
export function findMonitor(ref: MonitorRef, list: readonly MonitorInfo[]): MonitorInfo | null {
  const at = list.find((m) => m.name === ref.name && Math.abs(m.x - ref.x) < 1 && Math.abs(m.y - ref.y) < 1);
  if (at) return at;
  if (!ref.name) return null;
  const named = list.filter((m) => m.name === ref.name);
  return named.length === 1 ? named[0]! : null;
}

/** How a line opens its display now. */
export interface Placed {
  req: DisplayOpenRequest;
  /** What the display remembers as its own; null with no size known yet. */
  geometry: DisplayGeometry | null;
  frame: DisplayFrame;
  mode: DisplayMode;
  /** The monitor it goes to; null: where the desktop puts it. */
  on: MonitorInfo | null;
  /** The line names a monitor that is not there. */
  gone: boolean;
}

/** `saved`, `frame`: the display's own last state (its size, and the frame fullscreen is left to). */
export function placeEntry(e: WindowEntry, saved: DisplayGeometry | null, frame: DisplayFrame, monitors: readonly MonitorInfo[]): Placed {
  const on = e.monitor ? findMonitor(e.monitor, monitors) : null;
  const gone = !!e.monitor && !on;
  const mode: DisplayMode = gone || (e.mode === 'fullscreen' && !on) ? 'windowed' : e.mode;
  const fullscreen = mode === 'fullscreen';
  const keep: DisplayFrame = mode === 'fullscreen' ? frame : mode;
  const geometry = on ? { ...placeOnMonitor(saved, on), fullscreen } : saved && { ...saved, x: null, y: null, monitor: null, fullscreen: false };
  return {
    req: {
      width: geometry?.width ?? null,
      height: geometry?.height ?? null,
      x: geometry?.x ?? null,
      y: geometry?.y ?? null,
      fullscreen,
      monitor: geometry?.monitor ?? null,
      frame: keep,
      on: on && { name: on.name, x: on.x, y: on.y },
    },
    geometry,
    frame: keep,
    mode,
    on,
    gone,
  };
}

/**
 * Whether an open display is already as the line wants it, so it stays as it is and only its
 * screen changes. `canPlace` false (Wayland): where a window that is not fullscreen sits is the
 * desktop's.
 */
export function staysPut(w: Pick<DisplayWindow, 'mode' | 'monitor'>, p: Placed, canPlace: boolean): boolean {
  if (w.mode !== p.mode) return false;
  if (!p.on || (!canPlace && p.mode !== 'fullscreen')) return true;
  return !!w.monitor && w.monitor.name === p.on.name && w.monitor.x === p.on.x && w.monitor.y === p.on.y;
}

/** "Save what is open now as a set": the open displays in order, with what each shows. */
export function entriesFromOpen(open: readonly DisplayWindow[], shows: (slot: DisplaySlot) => { id: string; name: string } | null): SetEntry[] {
  return [...open]
    .sort((a, b) => a.slot - b.slot)
    .slice(0, MAX_SET_WINDOWS)
    .map((w) => {
      const s = shows(w.slot);
      const monitor = w.monitor ? refOf(w.monitor) : null;
      return { kind: 'window', screen: s?.id ?? null, screen_name: s?.name ?? null, monitor, mode: w.mode === 'fullscreen' && !monitor ? 'windowed' : w.mode };
    });
}

// ---- The "Open telemetry display" button --------------------------------------------------------

/** What was opened last (localStorage): a display, or a set. */
export const DISPLAY_LAST_KEY = 'starorg.telemetry.display.last';
export type LastOpened = { slot: DisplaySlot } | { set: string };

export function parseLast(v: string | null | undefined): LastOpened {
  const slot = DISPLAY_SLOTS.find((s) => v === `slot:${s}`);
  if (slot) return { slot };
  const set = /^set:([a-z0-9-]{1,40})$/.exec(v ?? '')?.[1];
  return set ? { set } : { slot: 1 };
}
export const lastValue = (l: LastOpened): string => ('set' in l ? `set:${l.set}` : `slot:${l.slot}`);

/** What a click on the button does. */
export type ButtonDoes = { kind: 'open'; slot: DisplaySlot; label: string } | { kind: 'open-set'; set: DisplaySet; label: string } | { kind: 'close'; slots: DisplaySlot[]; label: string };

/**
 * With displays open it closes: all of them when a set was opened last, else the last one used (or
 * the highest open one). With none open it opens what was used last; a set since deleted: display 1.
 */
export function buttonDoes(last: LastOpened, open: readonly DisplaySlot[], sets: readonly DisplaySet[]): ButtonDoes {
  const n = (slot: DisplaySlot, always: boolean) => (always || slot > 1 ? ` ${slot}` : '');
  if (open.length) {
    if ('set' in last) return { kind: 'close', slots: [...open], label: open.length > 1 ? 'Close telemetry displays' : 'Close telemetry display' };
    const slot = open.includes(last.slot) ? last.slot : ([...open].sort((a, b) => b - a)[0] as DisplaySlot);
    return { kind: 'close', slots: [slot], label: `Close telemetry display${n(slot, open.length > 1)}` };
  }
  const set = 'set' in last ? sets.find((s) => s.id === last.set) : undefined;
  if (set) return { kind: 'open-set', set, label: `Open displays: ${set.name}` };
  const slot = 'slot' in last ? last.slot : 1;
  return { kind: 'open', slot, label: `Open telemetry display${n(slot, false)}` };
}

/** The display a new screen opens in: the lowest closed one; null with all of them open. */
export const freeSlot = (open: readonly DisplaySlot[]): DisplaySlot | null => DISPLAY_SLOTS.find((s) => !open.includes(s)) ?? null;
