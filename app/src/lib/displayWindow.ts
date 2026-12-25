/**
 * The telemetry display window's own controls (mode, fullscreen, close, drag, resize) and its
 * remembered geometry and frame, over Tauri's window API in the app and the browser's
 * Fullscreen API in the mock preview. The capability `telemetry-display.json` allows exactly
 * these: start dragging, start resize dragging, set fullscreen, close (the getters and events
 * are in `core:default`). The frame (title bar or none) is changed by Rust
 * (`telemetry_display_mode`), which may reopen the window under Wayland.
 *
 * Each display (slot) remembers its own; `slot` left out means this window's (the main window
 * always names one).
 */
import { inTauri } from '@/lib/contract/client';
import { telemetryApi, type DisplayOpenRequest, type DisplayStatus } from '@/lib/contract/telemetry';
import { displayKeys, displaySlot, frameFor, openFrame, parseFrame, parseGeometry, parsePage, placeOnMonitor, writePage, type DisplayFrame, type DisplayGeometry, type DisplayMode, type DisplayPage, type DisplaySlot, type MonitorInfo, type ResizeDir } from '@/lib/display';

type TauriWindow = import('@tauri-apps/api/window').Window;

/** The display this page is (1 in the main window). */
export const mySlot = (): DisplaySlot => (typeof window === 'undefined' ? 1 : displaySlot(window.location.search));

let current: Promise<TauriWindow> | null = null;
function win(): Promise<TauriWindow> {
  current ??= import('@tauri-apps/api/window').then((m) => m.getCurrentWindow());
  return current;
}

/** The browser preview's fullscreen where the Fullscreen API refuses (headless renders): shown, not real. */
let previewFullscreen = false;

export async function isFullscreen(): Promise<boolean> {
  if (inTauri()) return (await win()).isFullscreen();
  return typeof document !== 'undefined' && (!!document.fullscreenElement || previewFullscreen);
}

export async function setFullscreen(on: boolean): Promise<void> {
  if (inTauri()) return (await win()).setFullscreen(on);
  previewFullscreen = on;
  try {
    if (on && !document.fullscreenElement) await document.documentElement.requestFullscreen?.();
    else if (!on && document.fullscreenElement) await document.exitFullscreen?.();
  } catch {
    /* no Fullscreen API here (headless): the preview shows the mode only */
  }
}

/** The saved frame, or the one a display opens with ([`frameFor`]: a first open windowed, an old display borderless). */
export function savedFrame(slot: DisplaySlot = mySlot()): DisplayFrame {
  try {
    const k = displayKeys(slot);
    return frameFor(parseFrame(localStorage.getItem(k.frame)), parseGeometry(localStorage.getItem(k.window)));
  } catch {
    return 'windowed';
  }
}

/** Remember the frame for the next open (both windows read it). */
export function saveFrame(f: DisplayFrame, slot: DisplaySlot = mySlot()): void {
  try {
    localStorage.setItem(displayKeys(slot).frame, f);
  } catch {
    /* storage blocked: this open only */
  }
}

/**
 * The request `telemetry_display_open` takes: the saved geometry and frame. The frame is saved
 * here the first time ([`openFrame`]), so a first open's windowed frame outlives the size that
 * open saves.
 */
export function openRequest(slot: DisplaySlot = mySlot()): DisplayOpenRequest {
  let g: DisplayGeometry | null = null;
  let frame: DisplayFrame;
  try {
    g = parseGeometry(localStorage.getItem(displayKeys(slot).window));
    frame = openFrame(localStorage, slot);
  } catch {
    /* storage blocked: the default size, the frame for this open only */
    frame = savedFrame(slot);
  }
  return { width: g?.width ?? null, height: g?.height ?? null, x: g?.x ?? null, y: g?.y ?? null, fullscreen: g?.fullscreen ?? false, monitor: g?.monitor ?? null, frame };
}

/** This window's frame now: decorated or not in the app; the saved one in the preview. */
export async function currentFrame(): Promise<DisplayFrame> {
  if (inTauri()) return (await win()).isDecorated().then((d) => (d ? 'windowed' : 'borderless'));
  return savedFrame();
}

/**
 * Switch the open display to `mode` (from either window): Rust changes the frame and
 * fullscreen, live or by reopening the window (Wayland), and tells both windows. The frame is
 * remembered for the next open. In the preview there is no frame: only fullscreen and the
 * remembered frame change.
 */
export async function setMode(mode: DisplayMode): Promise<void> {
  if (!inTauri()) {
    if (mode !== 'fullscreen') saveFrame(mode);
    await setFullscreen(mode === 'fullscreen');
    return;
  }
  await setDisplayMode(mode);
}

/**
 * The same from any window (Settings in the main window): remember the frame, and switch the
 * display if it is open (closed: Rust does nothing, the next open uses the frame).
 */
export async function setDisplayMode(mode: DisplayMode, slot: DisplaySlot = mySlot()): Promise<DisplayStatus> {
  if (mode !== 'fullscreen') saveFrame(mode, slot);
  return telemetryApi.displayMode({ mode, saved: openRequest(slot) }, slot);
}

/** Resize the borderless window from an edge or corner with the pointer; nothing in the browser. */
export async function startResizing(dir: ResizeDir): Promise<void> {
  if (inTauri()) await (await win()).startResizeDragging(dir);
}

/** Close this window (Rust then releases its hold on the stream). */
export async function closeWindow(): Promise<void> {
  if (inTauri()) return (await win()).close();
  window.close();
}

/** Move the window with the pointer (the borderless window's handle); nothing in the browser. */
export async function startDragging(): Promise<void> {
  if (inTauri()) await (await win()).startDragging();
}

/** This window's geometry now: logical size, physical position, fullscreen, monitor name. */
async function readGeometry(): Promise<DisplayGeometry & { fullscreenNow: boolean }> {
  if (!inTauri()) {
    const fs = !!document.fullscreenElement;
    return { width: window.innerWidth, height: window.innerHeight, x: window.screenX, y: window.screenY, fullscreen: fs, monitor: null, fullscreenNow: fs };
  }
  const w = await win();
  const { currentMonitor } = await import('@tauri-apps/api/window');
  const [size, sf, pos, fs, mon] = await Promise.all([w.innerSize(), w.scaleFactor(), w.outerPosition().catch(() => null), w.isFullscreen(), currentMonitor().catch(() => null)]);
  return {
    width: Math.round(size.width / (sf || 1)),
    height: Math.round(size.height / (sf || 1)),
    x: pos ? pos.x : null,
    y: pos ? pos.y : null,
    fullscreen: fs,
    monitor: mon?.name ?? null,
    fullscreenNow: fs,
  };
}

/** The remembered geometry (size, place, fullscreen, monitor), or null. */
export function readSaved(slot: DisplaySlot = mySlot()): DisplayGeometry | null {
  try {
    return parseGeometry(localStorage.getItem(displayKeys(slot).window));
  } catch {
    return null;
  }
}

/**
 * Change the remembered geometry from the main window (Cockpits > Display settings), for the next
 * open: `f` gets the saved one (or null) and returns the new one, or null to forget the place.
 * The frame is written down first ([`openFrame`]), so a saved size never turns a first-ever
 * display borderless. False when storage is blocked.
 */
function editSaved(slot: DisplaySlot, f: (g: DisplayGeometry | null) => DisplayGeometry | null): boolean {
  try {
    openFrame(localStorage, slot);
    const next = f(readSaved(slot));
    if (next) localStorage.setItem(displayKeys(slot).window, JSON.stringify(next));
    return true;
  } catch {
    return false;
  }
}

/** Open on monitor `m` next time (centred, at the saved size); null lets the desktop place it. */
export function chooseMonitor(slot: DisplaySlot, m: MonitorInfo | null): boolean {
  return editSaved(slot, (g) => (m ? placeOnMonitor(g, m) : g && { ...g, x: null, y: null, monitor: null, fullscreen: false }));
}

/** Open fullscreen on the chosen monitor next time (Rust does it only where it can place the window). */
export function setOpenFullscreen(slot: DisplaySlot, on: boolean): boolean {
  return editSaved(slot, (g) => g && { ...g, fullscreen: on });
}

/** What a display set opens a display with (displaySets.ts `placeEntry`): remembered as its own from now on. */
export function savePlaced(slot: DisplaySlot, g: DisplayGeometry | null, frame: DisplayFrame): void {
  try {
    localStorage.setItem(displayKeys(slot).frame, frame);
    if (g) localStorage.setItem(displayKeys(slot).window, JSON.stringify(g));
  } catch {
    /* storage blocked: this open only */
  }
}

/** The page the display shows first (its last one; the open display follows a change through the `storage` event). */
export function savedPage(slot: DisplaySlot = mySlot()): DisplayPage {
  try {
    return parsePage(localStorage.getItem(displayKeys(slot).page));
  } catch {
    return 'cockpit';
  }
}

/** Save the page picked in the main window; the open display switches to it (`writePage`). */
export function savePage(slot: DisplaySlot, p: DisplayPage): void {
  try {
    writePage(localStorage, p, slot);
  } catch {
    /* storage blocked: the display keeps its own */
  }
}

/** The page the open display shows now (following included); null before it has said. */
export function shownPage(slot: DisplaySlot = mySlot()): DisplayPage | null {
  try {
    const v = localStorage.getItem(displayKeys(slot).shown);
    return v ? parsePage(v) : null;
  } catch {
    return null;
  }
}

/** The display says what it shows now, for Cockpits > Display settings in the main window. */
export function publishShown(p: DisplayPage): void {
  try {
    localStorage.setItem(displayKeys(mySlot()).shown, p);
  } catch {
    /* storage blocked: the main window shows the saved page */
  }
}

/**
 * Save the geometry now. While fullscreen the window's size is the monitor's: the windowed size
 * and place saved before are kept, only the fullscreen flag and the monitor change.
 */
export async function saveGeometry(): Promise<void> {
  try {
    const g = await readGeometry();
    const prev = readSaved();
    const keep = g.fullscreenNow && prev;
    const next: DisplayGeometry = keep
      ? { width: prev.width, height: prev.height, x: prev.x, y: prev.y, fullscreen: true, monitor: g.monitor ?? prev.monitor }
      : { width: g.width, height: g.height, x: g.x, y: g.y, fullscreen: g.fullscreen, monitor: g.monitor };
    localStorage.setItem(displayKeys(mySlot()).window, JSON.stringify(next));
  } catch {
    /* storage blocked or the window is going: nothing remembered this time */
  }
}

/** Save the geometry 500 ms after the window last moved, resized or changed fullscreen; returns the stop. */
export async function watchGeometry(onChange: () => void): Promise<() => void> {
  let timer: ReturnType<typeof setTimeout> | null = null;
  const later = () => {
    if (timer) clearTimeout(timer);
    timer = setTimeout(() => {
      timer = null;
      void saveGeometry();
    }, 500);
    onChange();
  };
  const stops: (() => void)[] = [];
  if (inTauri()) {
    const w = await win();
    stops.push(await w.onResized(later), await w.onMoved(later));
  } else {
    window.addEventListener('resize', later);
    document.addEventListener('fullscreenchange', later);
    stops.push(() => window.removeEventListener('resize', later), () => document.removeEventListener('fullscreenchange', later));
  }
  // A window that goes fullscreen before it was ever moved has no size to come back to yet, and
  // the screen's would be kept as its own.
  if (!readSaved()) void saveGeometry();
  return () => {
    if (timer) clearTimeout(timer);
    for (const s of stops) s();
  };
}
