/**
 * The telemetry display window (docs/plans/specs/telemetry-display-window.md): a second window
 * for a touch panel such as the Corsair Xeneon Edge (2560x720, or 720x2560 upright). Pure
 * helpers, unit-tested in tests/display.test.ts.
 */

/** The window's label (display.rs `DISPLAY_LABEL`). */
export const DISPLAY_LABEL = 'telemetry-display';
/** The main window's label (tauri.conf.json). */
export const MAIN_LABEL = 'main';
/** Event name of the display opening or closing (display.rs `DISPLAY_EVENT`). */
export const DISPLAY_EVENT = 'telemetry-display';

/** The display's pages, in order. */
export const DISPLAY_PAGES = ['cockpit', 'missions', 'session'] as const;
export type DisplayPage = (typeof DISPLAY_PAGES)[number];
export const DISPLAY_PAGE_LABELS: Record<DisplayPage, string> = { cockpit: 'Cockpit', missions: 'Missions', session: 'Session' };

/** The last page shown (localStorage). */
export const DISPLAY_PAGE_KEY = 'starorg.telemetry.display.page';
/** The window's last size, position, fullscreen and monitor (localStorage, shared by both windows). */
export const DISPLAY_GEOMETRY_KEY = 'starorg.telemetry.display.window';

/** The window's frame when not fullscreen (localStorage, shared by both windows; display.rs `DisplayFrame`). */
export const DISPLAY_FRAME_KEY = 'starorg.telemetry.display.frame';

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
/** The edges' thickness (CSS px); corners are twice that along each side. */
export const RESIZE_EDGE_PX = 6;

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

/** The label of the window this page runs in, from its URL (the mock has no Tauri window). */
export function windowLabel(search: string): string {
  return isDisplayWindow(search) ? DISPLAY_LABEL : MAIN_LABEL;
}

/** A remembered page, or the first one. */
export function parsePage(v: string | null | undefined): DisplayPage {
  return (DISPLAY_PAGES as readonly string[]).includes(v ?? '') ? (v as DisplayPage) : 'cockpit';
}

/** The page `step` away from `page`, clamped to the ends (Left/Right on the tabs, no wrap past Home/End). */
export function stepPage(page: DisplayPage, step: number): DisplayPage {
  const i = DISPLAY_PAGES.indexOf(page);
  const n = Math.min(DISPLAY_PAGES.length - 1, Math.max(0, i + Math.trunc(step)));
  return DISPLAY_PAGES[n]!;
}

/** The page whose slot is nearest to a horizontal scroll position (the swipe strip). */
export function pageAt(scrollLeft: number, pageWidth: number): DisplayPage {
  if (!(pageWidth > 0) || !Number.isFinite(scrollLeft)) return 'cockpit';
  const i = Math.round(scrollLeft / pageWidth);
  return DISPLAY_PAGES[Math.min(DISPLAY_PAGES.length - 1, Math.max(0, i))]!;
}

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
