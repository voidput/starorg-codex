/**
 * The telemetry display window's own controls (fullscreen, close, drag) and its remembered
 * geometry, over Tauri's window API in the app and the browser's Fullscreen API in the mock
 * preview. The capability `telemetry-display.json` allows exactly these: start dragging, set
 * fullscreen, close (the getters and events are in `core:default`).
 */
import { inTauri } from '@/lib/contract/client';
import { DISPLAY_GEOMETRY_KEY, type DisplayGeometry } from '@/lib/display';

type TauriWindow = import('@tauri-apps/api/window').Window;

let current: Promise<TauriWindow> | null = null;
function win(): Promise<TauriWindow> {
  current ??= import('@tauri-apps/api/window').then((m) => m.getCurrentWindow());
  return current;
}

export async function isFullscreen(): Promise<boolean> {
  if (inTauri()) return (await win()).isFullscreen();
  return typeof document !== 'undefined' && !!document.fullscreenElement;
}

export async function setFullscreen(on: boolean): Promise<void> {
  if (inTauri()) return (await win()).setFullscreen(on);
  if (on && !document.fullscreenElement) await document.documentElement.requestFullscreen?.();
  else if (!on && document.fullscreenElement) await document.exitFullscreen?.();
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
    const s = localStorage.getItem(DISPLAY_GEOMETRY_KEY);
    return s ? (JSON.parse(s) as DisplayGeometry) : null;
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
