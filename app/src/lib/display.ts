/**
 * The telemetry display window (docs/plans/specs/telemetry-display-window.md): a second window
 * for a touch panel such as the Corsair Xeneon Edge (2560x720, or 720x2560 upright). Pure
 * helpers, unit-tested in tests/display.test.ts.
 */

/** The first display's label (display.rs `DISPLAY_LABEL`, slot 1). */
export const DISPLAY_LABEL = 'telemetry-display';
/** The displays there can be (display.rs `Slot::COUNT`; a test there holds this line to it). Everything else follows this list. */
export const DISPLAY_SLOTS = [1, 2, 3, 4, 5, 6] as const;
export type DisplaySlot = (typeof DISPLAY_SLOTS)[number];
/** One value for each display. */
export const perSlot = <T>(f: (slot: DisplaySlot) => T): Record<DisplaySlot, T> => Object.fromEntries(DISPLAY_SLOTS.map((s) => [s, f(s)])) as Record<DisplaySlot, T>;
/** A display's window label (display.rs `DISPLAY_LABELS`). */
export const labelOf = (slot: DisplaySlot): string => (slot === 1 ? DISPLAY_LABEL : `${DISPLAY_LABEL}-${slot}`);
/** The display a window label names, exactly; null for any other window (display.rs `slot_of`). */
export const slotOf = (label: string): DisplaySlot | null => DISPLAY_SLOTS.find((s) => labelOf(s) === label) ?? null;
/** The lowest open display: the one that plays alert sounds; null with none open. */
export const lowestSlot = (open: readonly DisplaySlot[]): DisplaySlot | null => DISPLAY_SLOTS.find((s) => open.includes(s)) ?? null;
/** "Display 2". */
export const displayName = (slot: DisplaySlot): string => `Display ${slot}`;
/** The main window's label (tauri.conf.json). */
export const MAIN_LABEL = 'main';
/** Event name of the display opening or closing (display.rs `DISPLAY_EVENT`). */
export const DISPLAY_EVENT = 'telemetry-display';

/** The display's telemetry pages, in order: always there (the LAN view's paired page has these). */
export const DISPLAY_PAGES = ['cockpit', 'missions', 'session'] as const;
/**
 * Every page the display window can show: the telemetry pages, then Actions (big buttons that
 * press game actions, ActionsPad.svelte), shown while "Actions page" is on ([`actionsPageOn`]).
 */
export const ALL_DISPLAY_PAGES = [...DISPLAY_PAGES, 'actions'] as const;
export type DisplayPage = (typeof ALL_DISPLAY_PAGES)[number];
export const DISPLAY_PAGE_LABELS: Record<DisplayPage, string> = { cockpit: 'Cockpit', missions: 'Missions', session: 'Session', actions: 'Actions' };

/** The display window's pages in order: the telemetry pages, and Actions while it is shown. */
export function pagesFor(actions: boolean): readonly DisplayPage[] {
  return actions ? ALL_DISPLAY_PAGES : DISPLAY_PAGES;
}

/**
 * "Actions page" on Cockpits > Display settings (localStorage, '1' shown, '0' not; both windows).
 * Shown by default: see [`actionsPageOn`].
 */
export const DISPLAY_ACTIONS_KEY = 'starorg.telemetry.display.actionsPage';

/** The last page shown (localStorage). */
export const DISPLAY_PAGE_KEY = 'starorg.telemetry.display.page';
/**
 * The page the open display shows right now (localStorage, written by the display only), which
 * following can make differ from [`DISPLAY_PAGE_KEY`] (it does not save). Cockpits > Display
 * settings reads it while the display is open.
 */
export const DISPLAY_SHOWN_KEY = 'starorg.telemetry.display.shown';
/** The window's last size, position, fullscreen and monitor (localStorage, shared by both windows). */
export const DISPLAY_GEOMETRY_KEY = 'starorg.telemetry.display.window';

/** The window's frame when not fullscreen (localStorage, shared by both windows; display.rs `DisplayFrame`). */
export const DISPLAY_FRAME_KEY = 'starorg.telemetry.display.frame';

/**
 * Whether the display window's audio runs (localStorage, '1' runs, '0' not; written by the
 * display only, at open, on every change and '0' as it closes when its `pagehide` runs; a crash
 * leaves the last value, and a closed display never owns the sound anyway). The main window reads it when an
 * alert comes, so it plays while the display owns sound but cannot (soundPlan.ts `soundOwner`).
 */
export const DISPLAY_AUDIO_KEY = 'starorg.telemetry.display.audio';

/** What each display keeps for itself (localStorage). */
export interface DisplayKeys {
  /** Size, place, fullscreen and monitor. */
  window: string;
  frame: string;
  page: string;
  shown: string;
  audio: string;
}

/** A display's own keys: slot 1 has the names from when there was one display, so nothing saved is lost. */
export function displayKeys(slot: DisplaySlot): DisplayKeys {
  if (slot === 1) return { window: DISPLAY_GEOMETRY_KEY, frame: DISPLAY_FRAME_KEY, page: DISPLAY_PAGE_KEY, shown: DISPLAY_SHOWN_KEY, audio: DISPLAY_AUDIO_KEY };
  const k = `starorg.telemetry.display.${slot}`;
  return { window: `${k}.window`, frame: `${k}.frame`, page: `${k}.page`, shown: `${k}.shown`, audio: `${k}.audio` };
}

/** A display's audio as it last said: true runs, false not, null never said (storage blocked too). */
export function readDisplayAudio(store: Pick<Storage, 'getItem'> | null | undefined, slot: DisplaySlot = 1): boolean | null {
  try {
    const v = store?.getItem(displayKeys(slot).audio);
    return v === '1' ? true : v === '0' ? false : null;
  } catch {
    return null;
  }
}

/** The display says whether its audio runs. */
export function writeDisplayAudio(store: Pick<Storage, 'setItem'> | null | undefined, running: boolean, slot: DisplaySlot = 1): void {
  try {
    store?.setItem(displayKeys(slot).audio, running ? '1' : '0');
  } catch {
    /* storage blocked: the main window keeps the display as the owner (as before) */
  }
}

/** The frame: the OS title bar and edges, or none (display.rs `DisplayFrame`). */
export type DisplayFrame = 'windowed' | 'borderless';
/** What the window shows: its frame, or fullscreen (display.rs `DisplayMode`). */
export type DisplayMode = DisplayFrame | 'fullscreen';
export const DISPLAY_MODES = ['windowed', 'borderless', 'fullscreen'] as const satisfies readonly DisplayMode[];
export const DISPLAY_MODE_LABELS: Record<DisplayMode, string> = { windowed: 'Windowed', borderless: 'Borderless', fullscreen: 'Fullscreen' };

/** A saved frame, or null. */
export function parseFrame(v: string | null | undefined): DisplayFrame | null {
  return v === 'windowed' || v === 'borderless' ? v : null;
}

/**
 * The frame the display opens with (display.rs `frame_for`): the one saved; none saved but a
 * saved size (a display used before modes existed, which was borderless) borderless; nothing
 * saved (a first-ever open) windowed, so it can be sized with the OS's own edges first.
 */
export function frameFor(saved: DisplayFrame | null, geometry: DisplayGeometry | null): DisplayFrame {
  return saved ?? (geometry ? 'borderless' : 'windowed');
}

/**
 * The frame an open uses, written down the first time (`store` is localStorage): with nothing
 * saved yet the frame `frameFor` picks is saved too, so a first-ever user stays windowed after
 * the geometry of that first open is saved (`frameFor` would read a saved size with no frame as
 * a display from before modes existed, and turn it borderless).
 */
export function openFrame(store: Pick<Storage, 'getItem' | 'setItem'>, slot: DisplaySlot = 1): DisplayFrame {
  const k = displayKeys(slot);
  const saved = parseFrame(store.getItem(k.frame));
  const frame = frameFor(saved, parseGeometry(store.getItem(k.window)));
  if (!saved) store.setItem(k.frame, frame);
  return frame;
}

/** The mode of a window with this frame, fullscreen or not. */
export function modeOf(frame: DisplayFrame, fullscreen: boolean): DisplayMode {
  return fullscreen ? 'fullscreen' : frame;
}

/** The frame a mode keeps for when fullscreen is left (fullscreen keeps the current one). */
export function frameOf(mode: DisplayMode, current: DisplayFrame): DisplayFrame {
  return mode === 'fullscreen' ? current : mode;
}

/**
 * What the bar shows in a mode: the drag handle and Close only where the OS gives none
 * (borderless; fullscreen has no title bar either, so Close stays), the resize edges only
 * borderless.
 */
export function barFor(mode: DisplayMode): { drag: boolean; close: boolean; edges: boolean } {
  return { drag: mode === 'borderless', close: mode !== 'windowed', edges: mode === 'borderless' };
}

/** The display's resize edges and corners (Tauri's `ResizeDirection`) and their cursors. */
export const RESIZE_EDGES = [
  { dir: 'North', cursor: 'ns-resize' },
  { dir: 'South', cursor: 'ns-resize' },
  { dir: 'East', cursor: 'ew-resize' },
  { dir: 'West', cursor: 'ew-resize' },
  { dir: 'NorthEast', cursor: 'nesw-resize' },
  { dir: 'SouthWest', cursor: 'nesw-resize' },
  { dir: 'NorthWest', cursor: 'nwse-resize' },
  { dir: 'SouthEast', cursor: 'nwse-resize' },
] as const;
export type ResizeDir = (typeof RESIZE_EDGES)[number]['dir'];
/** The edges' thickness (CSS px). */
export const RESIZE_EDGE_PX = 6;
/**
 * The corners' size along each side (CSS px): no more than the bar's padding (`px-2`, 8 px), so
 * the top-right corner never covers the bar's Close button.
 */
export const RESIZE_CORNER_PX = 8;

/**
 * The resize edge or corner under a point of a `width` x `height` window, or null. A corner is
 * within `RESIZE_CORNER_PX` of two sides, an edge within `RESIZE_EDGE_PX` of one.
 */
export function edgeAt(x: number, y: number, width: number, height: number): ResizeDir | null {
  const C = RESIZE_CORNER_PX;
  const E = RESIZE_EDGE_PX;
  const n = y < C, s = y >= height - C, w = x < C, e = x >= width - C;
  if (n && w) return 'NorthWest';
  if (n && e) return 'NorthEast';
  if (s && w) return 'SouthWest';
  if (s && e) return 'SouthEast';
  if (y < E) return 'North';
  if (y >= height - E) return 'South';
  if (x < E) return 'West';
  if (x >= width - E) return 'East';
  return null;
}

/** A press on a resize edge starts a resize: a mouse's main button or a pen, never a touch (a touch screen scrolls and taps as before). */
export function resizeStarts(pointerType: string, button: number): boolean {
  if (pointerType === 'touch') return false;
  return pointerType !== 'mouse' || button === 0;
}

/** Size limits of the display window (logical px), as display.rs clamps them. */
export const DISPLAY_MIN = { width: 640, height: 240 } as const;
export const DISPLAY_MAX = { width: 7680, height: 4320 } as const;

/** This page is the telemetry display window (`?window=display`). */
export function isDisplayWindow(search: string): boolean {
  try {
    return new URLSearchParams(search).get('window') === 'display';
  } catch {
    return false;
  }
}

/** The display this page is, from its URL (`&slot=2`; display.rs `Slot::url`); 1 without one. */
export function displaySlot(search: string): DisplaySlot {
  try {
    const v = new URLSearchParams(search).get('slot');
    return DISPLAY_SLOTS.find((s) => String(s) === v) ?? 1;
  } catch {
    return 1;
  }
}

/** The label of the window this page runs in, from its URL (the mock has no Tauri window). */
export function windowLabel(search: string): string {
  return isDisplayWindow(search) ? labelOf(displaySlot(search)) : MAIN_LABEL;
}

/** A remembered page, or the first one; `pages`: the pages shown now (Actions may be hidden). */
export function parsePage(v: string | null | undefined, pages: readonly DisplayPage[] = ALL_DISPLAY_PAGES): DisplayPage {
  return (pages as readonly string[]).includes(v ?? '') ? (v as DisplayPage) : 'cockpit';
}

/**
 * Whether the display shows its Actions page (`store` is localStorage). Saved: as saved. Nothing
 * saved: on, for everyone (the owner's call: the display should have its actions without a
 * switch to find first; presses still need "Allow game actions" and a running game). Only the
 * switch in Cockpits > Display settings writes the key.
 */
export function actionsPageOn(store: Pick<Storage, 'getItem'>): boolean {
  return store.getItem(DISPLAY_ACTIONS_KEY) !== '0';
}

/**
 * The page the display shows once "Actions page" changes: Actions turned off while shown goes
 * back to the Cockpit; every other page stays. The saved page is not touched, so a saved Actions
 * page opens again once Actions is back on.
 */
export const pageWithActions = (page: DisplayPage, actionsOn: boolean): DisplayPage => parsePage(page, pagesFor(actionsOn));

/** A saved "Actions page" choice, or null when none is saved yet (the `storage` event's value). */
export const parseActionsPage = (v: string | null | undefined): boolean | null => (v === '1' ? true : v === '0' ? false : null);

/**
 * "Cockpit buttons" on Cockpits > Display settings (localStorage, '1' on, '0' off): the cockpit's
 * lamps, gauges and pills press their game actions (docs/plans/specs/telemetry-interactive-cockpit.md,
 * stage 1.5). One switch for both PC windows (the display's Cockpit page and the Live telemetry
 * page); a paired device follows its own "Allow actions". See [`cockpitButtonsOn`].
 */
export const DISPLAY_COCKPIT_BUTTONS_KEY = 'starorg.telemetry.display.cockpitButtons';

/**
 * Whether the cockpit's elements are buttons (`store` is localStorage). Nothing saved: on (the
 * owner's call; presses still need "Allow game actions" and a running game). Only the switch in
 * Cockpits > Display settings writes the key.
 */
export function cockpitButtonsOn(store: Pick<Storage, 'getItem'>): boolean {
  return store.getItem(DISPLAY_COCKPIT_BUTTONS_KEY) !== '0';
}

/** A saved "Cockpit buttons" choice, or null when none is saved yet (the `storage` event's value). */
export const parseCockpitButtons = (v: string | null | undefined): boolean | null => (v === '1' ? true : v === '0' ? false : null);

/**
 * Cockpits > Display settings's "Page it shows": what the open display shows (following included),
 * else the saved page it opens on.
 */
export const pageShownOf = (open: boolean, shown: DisplayPage | null, saved: DisplayPage): DisplayPage => (open && shown ? shown : saved);

/**
 * Save a page picked in the main window so the open display switches to it. The display follows
 * the `storage` event, which does not fire for an unchanged value: when the saved page is already
 * `p` (following moved the display elsewhere without saving) it is cleared first, so the display
 * still hears of the pick. Throws when storage is blocked.
 */
export function writePage(store: Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>, p: DisplayPage, slot: DisplaySlot = 1): void {
  const k = displayKeys(slot).page;
  if (store.getItem(k) === p) store.removeItem(k);
  store.setItem(k, p);
}

/**
 * The page `step` away from `page` among `pages` (the ones shown), clamped to the ends
 * (Left/Right on the tabs, no wrap past Home/End).
 */
export function stepPage(page: DisplayPage, step: number, pages: readonly DisplayPage[] = DISPLAY_PAGES): DisplayPage {
  const i = Math.max(0, pages.indexOf(page));
  const n = Math.min(pages.length - 1, Math.max(0, i + Math.trunc(step)));
  return pages[n]!;
}

/** The page whose slot is nearest to a horizontal scroll position (the swipe strip of `pages`). */
export function pageAt(scrollLeft: number, pageWidth: number, pages: readonly DisplayPage[] = DISPLAY_PAGES): DisplayPage {
  if (!(pageWidth > 0) || !Number.isFinite(scrollLeft)) return 'cockpit';
  const i = Math.round(scrollLeft / pageWidth);
  return pages[Math.min(pages.length - 1, Math.max(0, i))]!;
}

/** What the bar's Start / Stop telemetry button does now (the display window only). */
export type TelemetryToggle = { kind: 'start' | 'stop'; label: string; busy: boolean; disabled: boolean } | null;

/**
 * The bar's Start / Stop telemetry, the same choice as the cockpit's: Start (the cockpit's own
 * Start, `startFresh`) whenever the cockpit offers it (`offersStart`: no stream, or a stream that
 * is set but not reading, such as a build it cannot read; a stream set is stopped first), and
 * disabled with a reason while no 5.0 channel is there to start; Stop (for both windows, like
 * the main window's Stop) while a stream is set and the cockpit offers no Start (reading,
 * connecting, retrying); nothing while a replay plays (the main window controls it) or while
 * Live telemetry is off.
 */
export function telemetryToggle(o: { enabled: boolean; streaming: boolean; replay: boolean; starting: boolean; canStart: boolean; offersStart?: boolean }): TelemetryToggle {
  if (!o.enabled || o.replay) return null;
  if (o.streaming && !o.offersStart && !o.starting) return { kind: 'stop', label: 'Stop telemetry', busy: false, disabled: false };
  if (o.starting) return { kind: 'start', label: 'Starting…', busy: true, disabled: true };
  return { kind: 'start', label: 'Start telemetry', busy: false, disabled: !o.canStart };
}

/** Why the bar's Start is disabled (shown and read out with it), or null. */
export const toggleReason = (t: TelemetryToggle): string | null => (t && t.kind === 'start' && t.disabled && !t.busy ? 'No 5.0 channel to start' : null);

/** The display window's remembered geometry: size in logical px, `x`/`y` (outer position) in physical px, null when unknown (Wayland). */
export interface DisplayGeometry {
  width: number;
  height: number;
  x: number | null;
  y: number | null;
  fullscreen: boolean;
  /** The monitor's name as the OS reports it; fullscreen is restored only on that monitor. */
  monitor: string | null;
}

const finite = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v);

/** Read the remembered geometry: finite numbers within the size limits, else null (never throws). */
export function parseGeometry(json: string | null | undefined): DisplayGeometry | null {
  if (!json) return null;
  let o: unknown;
  try {
    o = JSON.parse(json);
  } catch {
    return null;
  }
  if (!o || typeof o !== 'object') return null;
  const g = o as Record<string, unknown>;
  if (!finite(g.width) || !finite(g.height)) return null;
  if (g.width < DISPLAY_MIN.width || g.width > DISPLAY_MAX.width || g.height < DISPLAY_MIN.height || g.height > DISPLAY_MAX.height) return null;
  const pos = finite(g.x) && finite(g.y);
  return {
    width: Math.round(g.width),
    height: Math.round(g.height),
    x: pos ? Math.round(g.x as number) : null,
    y: pos ? Math.round(g.y as number) : null,
    fullscreen: g.fullscreen === true,
    monitor: typeof g.monitor === 'string' && g.monitor.length > 0 && g.monitor.length <= 256 ? g.monitor : null,
  };
}

/** Landscape (wider than tall, the Edge lying down) or portrait (upright). */
export function orientationOf(width: number, height: number): 'landscape' | 'portrait' {
  return width >= height ? 'landscape' : 'portrait';
}

/**
 * The webview zoom display.rs sets for a window of this logical size: the short side over 480,
 * from 1 to 3, in steps of 0.05 (2560x720 and 720x2560 give 1.5). Mirrors `display::zoom_for`.
 */
export function zoomFor(width: number, height: number): number {
  const short = Math.min(width, height);
  if (!(short > 0)) return 1;
  const z = Math.min(3, Math.max(1, short / 480));
  return Math.round(z * 20) / 20;
}

/** A channel as the stream names it (`ChannelRef`). */
export interface StreamRef {
  install: string;
  channel: string;
}

/**
 * The display joins the stream the main window runs, and the channel it switches to, once per
 * channel: `joined` is the channel key it last joined ('' for none). No stream (a Stop, a replay)
 * forgets it and never starts one; the same channel again is not joined twice.
 */
export function joinStep(joined: string, streaming: StreamRef | null | undefined): { joined: string; join: StreamRef | null } {
  if (!streaming) return { joined: '', join: null };
  const key = `${streaming.install}/${streaming.channel}`;
  if (key === joined) return { joined, join: null };
  return { joined: key, join: { install: streaming.install, channel: streaming.channel } };
}

/**
 * Whether the display window starts the stream itself (docs/plans/specs/telemetry-display-window.md,
 * "Shared stream"): opened alone (the main window on another page, or hidden to the tray) it
 * starts the chosen channel and holds it, as the Live screen does when it opens. Once per channel:
 * `started` is the channel key it last started or found streaming ('' for none), so a Stop in
 * either window (no stream, the same channel) never starts it again. Never on a paired device
 * (`canStart` false), never while a replay plays (the replay's window owns it; a display opened
 * during a replay starts once it ends), never with telemetry off or no channel offered. A
 * stream already running is joined (`joinStep`), not restarted.
 */
export function displayStartStep(o: { canStart: boolean; enabled: boolean; target: string; streaming: string; replay: boolean; started: string }): { started: string; start: boolean } {
  if (!o.canStart || !o.enabled || !o.target || o.replay) return { started: o.started, start: false };
  if (o.streaming) return { started: o.streaming, start: false };
  if (o.started === o.target) return { started: o.started, start: false };
  return { started: o.target, start: true };
}

// ---- The monitor choice (Cockpits > Display settings; docs/plans/specs/cockpit-group.md) ---------

/** One monitor as `telemetry_display_monitors` lists it (physical px; contract/telemetry.ts `DisplayMonitor`). */
export interface MonitorInfo {
  /** What saved places are matched by; on Windows a device path, so never shown ([`monitorName`]). */
  name: string | null;
  /** What the player reads (monitor_models.rs); null when nothing names it. */
  model?: string | null;
  x: number;
  y: number;
  width: number;
  height: number;
  scale: number;
  primary: boolean;
  /** Its real pixels, for the player to read; absent: `width` and `height`. */
  pixel_width?: number;
  pixel_height?: number;
}

/** The size a window never moved opens at (display.rs `DEFAULT_SIZE`), logical px. */
export const DISPLAY_DEFAULT = { width: 1920, height: 540 } as const;

/** What the monitor really has: under Wayland `width` and `height` are by a scale rounded up. */
export const monitorPixels = (m: MonitorInfo): { w: number; h: number } => ({ w: Math.round(m.pixel_width ?? m.width), h: Math.round(m.pixel_height ?? m.height) });

/** "2560 x 720". */
export const monitorSize = (m: MonitorInfo): string => `${monitorPixels(m).w} x ${monitorPixels(m).h}`;

/**
 * What a monitor is called, for the player: its model; else its name, unless that is a Windows
 * device path (`\\.\DISPLAY4`), which is never shown; else "Monitor 4", by that path's number or by
 * `i`, its place in the list (null: not in it, "A monitor").
 */
export function monitorName(m: Pick<MonitorInfo, 'name' | 'model'>, i: number | null = null): string {
  if (m.model) return m.model;
  const plain = (m.name ?? '').replace(/[\s\p{C}]+/gu, ' ').trim().slice(0, 64);
  if (plain && !plain.startsWith('\\\\')) return plain;
  const n = /^\\\\\.\\DISPLAY(\d{1,3})$/i.exec(plain)?.[1] ?? (i === null ? null : i + 1);
  return n === null ? 'A monitor' : `Monitor ${n}`;
}

/**
 * Where each monitor sits: "main monitor", "below the main monitor", "above left of the main
 * monitor". Two that would read the same (one model, one size, one side) are counted outwards from
 * the main one: "2nd, right of the main monitor". `canPlace` false (Wayland): the rectangles are
 * each monitor's logical ones times its own scale, so they are brought back to one measure first.
 */
export function monitorPlaces(list: readonly MonitorInfo[], canPlace = true): string[] {
  const at = list.map((m) => {
    const k = !canPlace && m.scale > 0 ? 1 / m.scale : 1;
    return { l: m.x * k, t: m.y * k, r: (m.x + m.width) * k, b: (m.y + m.height) * k };
  });
  const main = Math.max(0, list.findIndex((m) => m.primary));
  const o = at[main];
  if (!o) return [];
  const side = at.map((a, i) => {
    if (i === main) return 'main monitor';
    const across = a.r <= o.l + 1 ? 'left' : a.l >= o.r - 1 ? 'right' : '';
    const up = a.b <= o.t + 1 ? 'above' : a.t >= o.b - 1 ? 'below' : '';
    if (up) return `${up}${across ? ` ${across} of` : ''} the main monitor`;
    return across ? `${across} of the main monitor` : 'over the main monitor';
  });
  const far = at.map((a) => Math.hypot(a.l + a.r - o.l - o.r, a.t + a.b - o.t - o.b));
  const reads = list.map((m, i) => `${monitorName(m, i)}|${monitorSize(m)}|${side[i]}`);
  return side.map((s, i) => {
    const same = reads.flatMap((r, j) => (r === reads[i] ? [j] : []));
    if (same.length < 2) return s;
    const n = same.sort((a, b) => far[a]! - far[b]! || a - b).indexOf(i) + 1;
    return `${n}${['st', 'nd', 'rd'][n - 1] ?? 'th'}, ${s}`;
  });
}

/**
 * "XENEON EDGE, 2560 x 720 (main)": its name, its size in pixels, primary. `among`: the list it is
 * picked from, which adds where the others sit ("..., below the main monitor").
 */
export function monitorLabel(m: MonitorInfo, i: number, among?: readonly MonitorInfo[], canPlace = true): string {
  const where = m.primary ? ' (main)' : among && among.length > 1 ? `, ${monitorPlaces(among, canPlace)[i]}` : '';
  return `${monitorName(m, i)}, ${monitorSize(m)}${where}`;
}

/**
 * The monitor the saved geometry opens on: the one holding its position, else the only one with
 * its name; null for none (never moved, or that monitor is gone: the desktop decides).
 */
export function monitorOf(g: DisplayGeometry | null, list: readonly MonitorInfo[]): number | null {
  if (!g || !Array.isArray(list)) return null;
  if (g.x !== null && g.y !== null) {
    const at = list.findIndex((m) => g.x! >= m.x && g.y! >= m.y && g.x! < m.x + m.width && g.y! < m.y + m.height);
    if (at >= 0) return at;
  }
  if (g.monitor === null) return null;
  const named = list.flatMap((m, i) => (m.name === g.monitor ? [i] : []));
  return named.length === 1 ? named[0]! : null;
}

/**
 * The saved geometry moved onto monitor `m`: the saved size (or the default), no larger than the
 * monitor, centred on it (position in physical px, as Rust keeps it); fullscreen as saved, on `m`.
 */
export function placeOnMonitor(g: DisplayGeometry | null, m: MonitorInfo): DisplayGeometry {
  const scale = Number.isFinite(m.scale) && m.scale > 0 ? m.scale : 1;
  const fit = (want: number, room: number, min: number) => Math.max(min, Math.min(want, Math.floor(room / scale)));
  const width = fit(g?.width ?? DISPLAY_DEFAULT.width, m.width, DISPLAY_MIN.width);
  const height = fit(g?.height ?? DISPLAY_DEFAULT.height, m.height, DISPLAY_MIN.height);
  return {
    width,
    height,
    x: Math.round(m.x + Math.max(0, (m.width - width * scale) / 2)),
    y: Math.round(m.y + Math.max(0, (m.height - height * scale) / 2)),
    fullscreen: g?.fullscreen ?? false,
    monitor: m.name,
  };
}
