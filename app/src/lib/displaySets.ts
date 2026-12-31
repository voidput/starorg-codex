/**
 * Display sets (docs/plans/specs/telemetry-interactive-cockpit.md section 7): a named list of
 * displays (up to `DISPLAY_SLOTS`), each with the cockpit screen it shows, the monitor it goes to and its mode,
 * and of up to eight paired phones and tablets, each with its screen, so one click opens a whole
 * setup. Pure rules, unit-tested in
 * tests/displaysets.test.ts; lib/stores/displays.svelte.ts carries them out.
 *
 * - Kept in this PC's localStorage ([`DISPLAY_SETS_KEY`]), never in the cockpit layouts file that
 *   can be exported: a monitor's name and place are this PC's.
 * - Read as untrusted: a damaged value is no sets, a damaged set or line is left out, everything
 *   has a limit. A value written by a newer app is shown as such and never written over.
 * - A line has a `kind`: `window`, a display window on this PC, or `device`, a phone or tablet
 *   paired with LAN view (one line each). Another kind is left out, not guessed at. A build
 *   without LAN view keeps the device lines and says they are not available.
 * - Windows come first, then devices. Window line n of a set is display n: its size is the display's own last one, no larger than the
 *   monitor. A monitor that is not there: that display opens windowed, where the desktop puts it.
 */
import type { LanDevice, LanStatus } from './contract/lan';
import type { DisplayOpenRequest, DisplayWindow } from './contract/telemetry';
import { DISPLAY_MODES, DISPLAY_SLOTS, displayKeys, monitorName, monitorOf, placeOnMonitor, type DisplayFrame, type DisplayGeometry, type DisplayMode, type DisplaySlot, type MonitorInfo } from './display.ts';
import { lanStateText } from './lanView.ts';

export const DISPLAY_SETS_KEY = 'starorg.telemetry.displaySets';
export const MAX_SETS = 12;
export const MAX_SET_NAME = 40;
/** One line per display window. */
export const MAX_SET_WINDOWS = DISPLAY_SLOTS.length;
/** One line per paired device (`lan/devices.rs` `MAX_DEVICES`). */
export const MAX_SET_DEVICES = 8;
const MAX_JSON = 128 * 1024;
const MAX_REF = 200;

/** A monitor by name and place (physical px): two of one model differ by their place. */
export interface MonitorRef {
  /** As the system names it (display.ts `MonitorInfo`); null when it has none. */
  name: string | null;
  /** Its model where the name does not say it (Windows): what is said once it is not connected. */
  model?: string;
  x: number;
  y: number;
  width: number;
  height: number;
}

/** A display window on this PC. */
export interface WindowEntry {
  kind: 'window';
  /** A screen design: yours, a ready-made one or a pack's. Null in a set saved before 2.3 with the display's own pages: read as Full dashboard (`screenOf`), stored so until the set is saved again. */
  screen: string | null;
  /** Its name when it was picked: what is missing once it is gone. */
  screen_name: string | null;
  /** Null: where the desktop puts it. */
  monitor: MonitorRef | null;
  /** Fullscreen only with a monitor. */
  mode: DisplayMode;
  /** The theme it is drawn in (designer/viewer.ts `pageLook`); null: the cockpit's own look; absent (a set from before themes): the display keeps the one it has. */
  theme?: string | null;
}
/** A paired phone or tablet: the screen it is asked to open (`lan_device_screen`). */
export interface DeviceEntry {
  kind: 'device';
  /** The paired device's id (`LanDevice.id`); paired again it has another one. */
  device: string;
  /** Its name when it was picked: what is said once it is no longer paired. */
  device_name: string | null;
  /** A ready-made screen or one of yours; a device cannot open a pack's. */
  screen: string;
  screen_name: string | null;
}
/** One line of a set. */
export type SetEntry = WindowEntry | DeviceEntry;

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

/** What a display with no screen picked opens with (lib/designer/builtins/designs/dashboard.ts). */
export const FIRST_SCREEN = { id: 'builtin-design-dashboard', name: 'Full dashboard' } as const;

/** The cockpit a window line opens: its own, or Full dashboard for a line saved with none. */
export const screenOf = (e: Pick<WindowEntry, 'screen' | 'screen_name'>): { id: string; name: string | null } => (e.screen ? { id: e.screen, name: e.screen_name } : { ...FIRST_SCREEN });

export const newEntry = (): WindowEntry => ({ kind: 'window', screen: FIRST_SCREEN.id, screen_name: FIRST_SCREEN.name, monitor: null, mode: 'windowed' });

type Lines = { entries: readonly SetEntry[] };
/** The display windows of a set, in order: the n-th is display n. */
export const windowsOf = (s: Lines): WindowEntry[] => s.entries.filter((e) => e.kind === 'window');
export const devicesOf = (s: Lines): DeviceEntry[] => s.entries.filter((e) => e.kind === 'device');
/** "2 displays, 1 device". */
export function countText(s: Lines): string {
  const n = (k: number, one: string) => (k ? [`${k} ${one}${k === 1 ? '' : 's'}`] : []);
  return [...n(windowsOf(s).length, 'display'), ...n(devicesOf(s).length, 'device')].join(', ');
}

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
  const model = text(o.model, 64);
  return { name, ...(model ? { model } : {}), x: n[0]!, y: n[1]!, width: n[2]!, height: n[3]! };
}

/** An id as LAN view takes them (`lan/screens.rs` `valid_ref`). */
const idOf = (v: unknown): string | null => (typeof v === 'string' && /^[A-Za-z0-9_-]{1,64}$/.test(v) ? v : null);

function parseEntry(v: unknown): SetEntry | null {
  const o = obj(v);
  if (o?.kind === 'device') {
    const device = idOf(o.device);
    const screen = idOf(o.screen);
    return device && screen ? { kind: 'device', device, device_name: text(o.device_name, 64) || null, screen, screen_name: text(o.screen_name, 120) || null } : null;
  }
  if (o?.kind !== 'window') return null;
  const screen = typeof o.screen === 'string' && o.screen.length > 0 && o.screen.length <= MAX_REF ? o.screen : null;
  const monitor = parseMonitor(o.monitor);
  const mode = DISPLAY_MODES.find((m) => m === o.mode) ?? 'windowed';
  return { kind: 'window', screen, screen_name: screen ? text(o.screen_name, 120) || null : null, monitor, mode: mode === 'fullscreen' && !monitor ? 'windowed' : mode, ...('theme' in o ? { theme: typeof o.theme === 'string' && o.theme.length > 0 && o.theme.length <= MAX_REF ? o.theme : null } : {}) };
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
    const lines = { entries: s.entries.slice(0, 32).flatMap((e) => parseEntry(e) ?? []) };
    // The first line of each device counts.
    const devices = [...new Map(devicesOf(lines).reverse().map((e) => [e.device, e])).values()].reverse();
    const entries: SetEntry[] = [...windowsOf(lines).slice(0, MAX_SET_WINDOWS), ...devices.slice(0, MAX_SET_DEVICES)];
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
  const s = { ...set, name: cleanName(set.name), entries: [...windowsOf(set), ...devicesOf(set)] };
  return sets.some((x) => x.id === s.id) ? sets.map((x) => (x.id === s.id ? s : x)) : [...sets, s];
}

export const refOf = (m: MonitorInfo): MonitorRef => ({ name: m.name, ...(m.model && m.model !== m.name ? { model: m.model } : {}), x: m.x, y: m.y, width: m.width, height: m.height });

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
export function entriesFromOpen(open: readonly DisplayWindow[], shows: (slot: DisplaySlot) => { id: string; name: string }, themeOf?: (slot: DisplaySlot) => string | null): WindowEntry[] {
  return [...open]
    .sort((a, b) => a.slot - b.slot)
    .slice(0, MAX_SET_WINDOWS)
    .map((w) => {
      const s = shows(w.slot);
      const monitor = w.monitor ? refOf(w.monitor) : null;
      return { kind: 'window', screen: s.id, screen_name: s.name, monitor, mode: w.mode === 'fullscreen' && !monitor ? 'windowed' : w.mode, ...(themeOf ? { theme: themeOf(w.slot) } : {}) };
    });
}

// ---- Paired phones and tablets ------------------------------------------------------------------

type LanNow = Pick<LanStatus, 'available' | 'settings' | 'state' | 'telemetry_on' | 'devices'>;
/** What the Designer has: `read` false while (or when) that is not known, so nothing is called missing. */
export interface ScreensNow {
  read: boolean;
  /** One of yours or a ready-made one. */
  has: (id: string) => boolean;
  fromPack: (id: string) => boolean;
}

/** Why a device line cannot be carried out now. `lan`: LAN view's settings are where to change it. */
export interface DeviceStop {
  why: 'no-lan' | 'lan-off' | 'unpaired' | 'screens-off' | 'pack' | 'missing';
  text: string;
  lan: boolean;
}

export const pairedDevice = (e: DeviceEntry, lan: Pick<LanStatus, 'devices'> | null): LanDevice | null => (Array.isArray(lan?.devices) ? lan.devices.find((d) => d.id === e.device) : undefined) ?? null;

/** The device's name now, else as it was picked. */
export const deviceName = (e: DeviceEntry, lan: Pick<LanStatus, 'devices'> | null): string => pairedDevice(e, lan)?.name ?? e.device_name ?? 'A phone or tablet';

export function deviceStop(e: DeviceEntry, lan: LanNow, screens: ScreensNow): DeviceStop | null {
  if (!lan.available) return { why: 'no-lan', text: 'Not available: this build has no LAN view.', lan: false };
  const d = pairedDevice(e, lan);
  if (!d) return { why: 'unpaired', text: 'It is no longer paired. Pair it again, then pick it in the set.', lan: true };
  if (!lan.settings.enabled || lan.state === 'off') return { why: 'lan-off', text: 'LAN view is off.', lan: true };
  // Waiting for the live data is no fault: the device opens the screen when it comes back.
  if (lan.state !== 'listening' && lan.state !== 'waiting_for_telemetry') return { why: 'lan-off', text: lanStateText(lan), lan: true };
  if (!d.screens) return { why: 'screens-off', text: '"Screens on this device" is off.', lan: true };
  if (!screens.read || screens.has(e.screen)) return null;
  const name = e.screen_name ? `"${e.screen_name}"` : 'The screen';
  if (screens.fromPack(e.screen)) return { why: 'pack', text: `${name} is from a pack. Duplicate it in the Designer first, then pick the copy.`, lan: false };
  return { why: 'missing', text: `${name} is missing.`, lan: false };
}

/** What sending a set's device lines came to. */
export interface DevicesSent {
  /** One line per device. */
  notes: string[];
  failed: number;
  /** LAN view's settings are where a line that failed is put right. */
  lan: boolean;
}

/**
 * The device lines of a set, one after the other; one that cannot be carried out never stops the
 * next. `lan` null: it could not be read. `send` gives why it was refused, or whether the device is
 * connected now.
 */
export async function sendDevices(entries: readonly DeviceEntry[], lan: LanNow | null, screens: ScreensNow, nameOf: (id: string) => string | null, send: (e: DeviceEntry) => Promise<{ refused: string } | { connected: boolean }>): Promise<DevicesSent> {
  const out: DevicesSent = { notes: [], failed: 0, lan: false };
  for (const e of entries) {
    const name = deviceName(e, lan);
    const stop = lan ? deviceStop(e, lan, screens) : { text: 'LAN view could not be read.', lan: false };
    const r = stop ? { refused: stop.text } : await send(e);
    if ('refused' in r) {
      out.failed++;
      out.lan ||= !!stop?.lan;
      out.notes.push(`${name}: ${r.refused}`);
    } else out.notes.push(`${name}: ${nameOf(e.screen) ?? e.screen_name ?? 'its screen'} opens ${r.connected ? 'now' : 'when it comes back'}.`);
  }
  return out;
}

/** "Save what is open now as a set": the devices whose screen was set on this PC. */
export function entriesFromDevices(lan: Pick<LanStatus, 'available' | 'devices'> | null, nameOf: (id: string) => string | null): DeviceEntry[] {
  if (!lan?.available || !Array.isArray(lan.devices)) return [];
  return lan.devices.flatMap((d): DeviceEntry[] => (d.screens && d.screen ? [{ kind: 'device', device: d.id, device_name: d.name, screen: d.screen, screen_name: nameOf(d.screen) }] : [])).slice(0, MAX_SET_DEVICES);
}

// ---- The "Open cockpit" button --------------------------------------------------------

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

/**
 * What opening a display does about its screen. A stored screen is kept. None: Full dashboard,
 * once ('new'), and said ('upgrade') when that display was used before 2.2 or was told to show its
 * own pages ("Classic pages"), which are gone (2.3). A choice that cannot be stored: the display
 * shows Full dashboard all the same, from memory (DisplayApp.svelte).
 */
export const firstOpen = (d: { screen: string | null; chosen: boolean; used: boolean }): 'keep' | 'new' | 'upgrade' => (d.screen !== null ? 'keep' : d.used || d.chosen ? 'upgrade' : 'new');

/**
 * The display was open before: it says so as it opens (before 2.3 with the page it showed), and nothing but an
 * open display writes that (its place and frame are written by the settings too). Every version
 * with the display did, from 1.12, for display 1.
 */
export const usedBefore = (store: Pick<Storage, 'getItem'>, slot: DisplaySlot): boolean => store.getItem(displayKeys(slot).shown) !== null;

/** What a click on the button does. */
export type ButtonDoes = { kind: 'open'; slot: DisplaySlot; label: string } | { kind: 'open-set'; set: DisplaySet; label: string } | { kind: 'close'; slots: DisplaySlot[]; label: string };

/**
 * With displays open it closes: all of them when a set was opened last, else the last one used (or
 * the highest open one). With none open it opens what was used last; a set since deleted: display 1.
 * A set of devices only opens nothing here that could be closed: a click sends it again.
 */
export function buttonDoes(last: LastOpened, open: readonly DisplaySlot[], sets: readonly DisplaySet[]): ButtonDoes {
  const set = 'set' in last ? sets.find((s) => s.id === last.set) : undefined;
  if (open.length && !(set && !windowsOf(set).length)) {
    if ('set' in last) return { kind: 'close', slots: [...open], label: open.length > 1 ? 'Close cockpits' : 'Close cockpit' };
    const slot = open.includes(last.slot) ? last.slot : ([...open].sort((a, b) => b - a)[0] as DisplaySlot);
    return { kind: 'close', slots: [slot], label: open.length > 1 ? `Close cockpit on display ${slot}` : 'Close cockpit' };
  }
  if (set) return { kind: 'open-set', set, label: `Open ${set.name}` };
  return { kind: 'open', slot: 'slot' in last ? last.slot : 1, label: 'Open cockpit' };
}

/** The paired phones and tablets a cockpit can be sent to now: LAN view on, "Screens on this device" on, and not a pack's. */
export const devicesFor = (id: string, lan: LanNow | null, screens: ScreensNow): LanDevice[] =>
  lan && Array.isArray(lan.devices) ? lan.devices.filter((d) => !deviceStop({ kind: 'device', device: d.id, device_name: d.name, screen: id, screen_name: null }, lan, screens)) : [];

/** The display a new screen opens in: the lowest closed one; null with all of them open. */
export const freeSlot = (open: readonly DisplaySlot[]): DisplaySlot | null => DISPLAY_SLOTS.find((s) => !open.includes(s)) ?? null;

// ---- "Open on…": which monitor -------------------------------------------------------------------

/** One line of the menu. */
export interface OpenTarget {
  /** The monitor it opens on, by its place in the list; null: a further window, or a display whose monitor is not known. */
  monitor: number | null;
  /** The display used; null: every one is open and none is there. */
  slot: DisplaySlot | null;
  /**
   * `opens`: a closed display opens there. `moves`: the same, and it had its own place on another
   * monitor, which it gives up. `shows`: the display there has this cockpit already. `replaces`: it
   * has another one, which goes. `full`: nothing can open there.
   */
  does: 'opens' | 'moves' | 'shows' | 'replaces' | 'full';
}

/** The remembered monitor of a display. Wayland tells no place, only which monitor it was. */
const homeOf = (g: DisplayGeometry | null, list: readonly MonitorInfo[], canPlace: boolean): number | null => monitorOf(g && !canPlace ? { ...g, x: null, y: null } : g, list);

/**
 * The menu's lines: for each monitor (the main one first) the displays open there, else the closed
 * display that would open there; then the open displays whose monitor is not known; then a further
 * window, where that is not what the lines above give already. A closed display is picked so that
 * the others keep their places: the one that was last on that monitor, else one that never had a
 * place, else the first closed one. An open display is only ever used on the monitor it is on.
 */
export function openTargets(o: { monitors: readonly MonitorInfo[]; windows: readonly Pick<DisplayWindow, 'slot' | 'monitor'>[]; open: readonly DisplaySlot[]; saved: (slot: DisplaySlot) => DisplayGeometry | null; canPlace: boolean; shows: (slot: DisplaySlot) => boolean }): OpenTarget[] {
  const closed = DISPLAY_SLOTS.filter((s) => !o.open.includes(s));
  const home = new Map(closed.map((s) => [s, homeOf(o.saved(s), o.monitors, o.canPlace)]));
  const placed = (s: DisplaySlot) => {
    const g = o.saved(s);
    return !!g && (g.monitor !== null || (o.canPlace && g.x !== null));
  };
  const on = new Map(o.open.map((s) => {
    const m = o.windows.find((w) => w.slot === s)?.monitor;
    const i = m ? o.monitors.findIndex((x) => x.name === m.name && x.x === m.x && x.y === m.y) : -1;
    return [s, i < 0 ? null : i];
  }));
  const used = (monitor: number | null): OpenTarget[] => o.open.filter((s) => on.get(s) === monitor).map((slot) => ({ monitor, slot, does: o.shows(slot) ? 'shows' : 'replaces' }));
  const order = o.monitors.map((_, i) => i).sort((a, b) => Number(o.monitors[b]!.primary) - Number(o.monitors[a]!.primary) || a - b);
  const lines = order.flatMap((monitor): OpenTarget[] => {
    const there = used(monitor);
    if (there.length) return there;
    const own = closed.find((s) => home.get(s) === monitor);
    const slot = own ?? closed.find((s) => !placed(s)) ?? closed[0] ?? null;
    return [{ monitor, slot, does: slot === null ? 'full' : own === undefined && placed(slot) ? 'moves' : 'opens' }];
  });
  const further = closed[0] !== undefined && (o.open.length > 0 || !o.canPlace || !o.monitors.length);
  return [...lines, ...used(null), ...(further ? [{ monitor: null, slot: closed[0]!, does: 'opens' } as const] : [])];
}

/**
 * How a closed display opens on the monitor picked for it: at its own last place if that is there,
 * else centred, at its last size and in its last mode. Where the app cannot place windows (Wayland)
 * only fullscreen can name its monitor, so it opens fullscreen.
 */
export function placeOnPick(m: MonitorInfo, saved: DisplayGeometry | null, frame: DisplayFrame, list: readonly MonitorInfo[], canPlace: boolean): Placed {
  const p = placeEntry({ ...newEntry(), monitor: refOf(m), mode: !canPlace || saved?.fullscreen ? 'fullscreen' : frame }, saved, frame, list);
  if (!canPlace || !saved || saved.x === null || saved.y === null || list[monitorOf(saved, list) ?? -1] !== m) return p;
  const { width, height, x, y } = saved;
  return { ...p, geometry: { ...saved, monitor: m.name }, req: { ...p.req, width, height, x, y } };
}

/** What a line of the menu does, in words. `shown`: the cockpit that display has now. `home`: where a further window goes, if that is known. */
export function targetText(t: OpenTarget, o: { shown: string; canPlace: boolean; home?: string | null }): string {
  if (t.slot === null) return `All ${DISPLAY_SLOTS.length} displays are open: close one first`;
  const d = `Display ${t.slot}`;
  if (t.does === 'shows') return `Shows it now, on ${d}`;
  if (t.does === 'replaces') return `Replaces ${o.shown} on ${d}`;
  if (t.monitor === null) return o.home ? `Opens as ${d} where that was last: ${o.home}` : `Opens as ${d}, where the desktop puts it`;
  return `Opens here as ${d}${o.canPlace ? '' : ', fullscreen'}${t.does === 'moves' ? ', which forgets its old place' : ''}`;
}

/** The displays Display settings lists: three, more with more monitors, and every one that is or was in use. */
export const slotsShown = (monitors: number, used: readonly DisplaySlot[]): DisplaySlot[] => DISPLAY_SLOTS.filter((s) => s <= Math.max(3, monitors, ...used));
