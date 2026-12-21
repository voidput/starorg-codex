/**
 * The telemetry display window's own controls (mode, fullscreen, close, drag, resize) and its
 * remembered geometry and frame, over Tauri's window API in the app and the browser's
 * Fullscreen API in the mock preview. The capability `telemetry-display.json` allows exactly
 * these: start dragging, start resize dragging, set fullscreen, close (the getters and events
 * are in `core:default`). The frame (title bar or none) is changed by Rust
 * (`telemetry_display_mode`), which may reopen the window under Wayland.
 */
import { inTauri } from '@/lib/contract/client';
import { telemetryApi, type DisplayOpenRequest, type DisplayStatus } from '@/lib/contract/telemetry';
import { DISPLAY_FRAME_KEY, DISPLAY_GEOMETRY_KEY, frameFor, parseFrame, parseGeometry, type DisplayFrame, type DisplayGeometry, type DisplayMode, type ResizeDir } from '@/lib/display';

type TauriWindow = import('@tauri-apps/api/window').Window;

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
export function savedFrame(): DisplayFrame {
  try {
    return frameFor(parseFrame(localStorage.getItem(DISPLAY_FRAME_KEY)), parseGeometry(localStorage.getItem(DISPLAY_GEOMETRY_KEY)));
  } catch {
    return 'windowed';
  }
}

/** Remember the frame for the next open (both windows read it). */
export function saveFrame(f: DisplayFrame): void {
  try {
    localStorage.setItem(DISPLAY_FRAME_KEY, f);
  } catch {
    /* storage blocked: this open only */
  }
}

/** The request `telemetry_display_open` takes: the saved geometry and frame. */
export function openRequest(): DisplayOpenRequest {
  let g: DisplayGeometry | null = null;
  try {
    g = parseGeometry(localStorage.getItem(DISPLAY_GEOMETRY_KEY));
  } catch {
    /* storage blocked: the default size */
  }
  return { width: g?.width ?? null, height: g?.height ?? null, x: g?.x ?? null, y: g?.y ?? null, fullscreen: g?.fullscreen ?? false, monitor: g?.monitor ?? null, frame: savedFrame() };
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
export async function setDisplayMode(mode: DisplayMode): Promise<DisplayStatus> {
  if (mode !== 'fullscreen') saveFrame(mode);
  return telemetryApi.displayMode({ mode, saved: openRequest() });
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

function readSaved(): DisplayGeometry | null {
  try {
    return parseGeometry(localStorage.getItem(DISPLAY_GEOMETRY_KEY));
  } catch {
    return null;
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
    localStorage.setItem(DISPLAY_GEOMETRY_KEY, JSON.stringify(next));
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
  return () => {
    if (timer) clearTimeout(timer);
    for (const s of stops) s();
  };
}
