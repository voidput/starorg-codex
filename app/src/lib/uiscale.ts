/**
 * Settings → Appearance → Interface size (docs/user-guide.md#interface-size). The value is a
 * percent, one of `UI_SCALES`; Rust zooms the window's webview to it at start-up and on every
 * settings save (app/src-tauri/src/uiscale.rs), so nothing here touches the page's CSS.
 * Ctrl+= / Ctrl+- step through the list, Ctrl+0 goes back to 100%.
 */

export const UI_SCALES = [80, 90, 100, 110, 125, 150, 175, 200] as const;
export type UiScale = (typeof UI_SCALES)[number];
export const DEFAULT_UI_SCALE: UiScale = 100;

export function isUiScale(v: unknown): v is UiScale {
  return typeof v === 'number' && (UI_SCALES as readonly number[]).includes(v);
}

/** The value when it is one of the steps, else 100 (older settings without the key, junk). */
export function normalizeUiScale(v: unknown): UiScale {
  return isUiScale(v) ? v : DEFAULT_UI_SCALE;
}

/**
 * The next step up (`dir` 1) or down (-1), staying at the ends. A value between steps moves to
 * the nearest step in that direction.
 */
export function stepUiScale(current: unknown, dir: 1 | -1): UiScale {
  const cur = typeof current === 'number' && Number.isFinite(current) ? current : DEFAULT_UI_SCALE;
  if (dir > 0) return UI_SCALES.find((s) => s > cur) ?? UI_SCALES[UI_SCALES.length - 1]!;
  return [...UI_SCALES].reverse().find((s) => s < cur) ?? UI_SCALES[0];
}

export type ZoomKey = 'in' | 'out' | 'reset';

/**
 * Ctrl/Cmd with `=`/`+`, `-`/`_` or `0` (top row or keypad), without Alt: the zoom shortcuts.
 * Alt+0..9 stay screen shortcuts.
 */
export function zoomKey(e: Pick<KeyboardEvent, 'key' | 'code' | 'ctrlKey' | 'metaKey' | 'altKey'>): ZoomKey | null {
  if (!(e.ctrlKey || e.metaKey) || e.altKey) return null;
  if (e.key === '=' || e.key === '+' || e.code === 'NumpadAdd') return 'in';
  if (e.key === '-' || e.key === '_' || e.code === 'NumpadSubtract') return 'out';
  if (e.key === '0' || e.code === 'Numpad0') return 'reset';
  return null;
}

/** The value a zoom shortcut leads to from `current`. */
export function zoomTarget(current: unknown, k: ZoomKey): UiScale {
  return k === 'reset' ? DEFAULT_UI_SCALE : stepUiScale(current, k === 'in' ? 1 : -1);
}

export const uiScaleLabel = (p: number) => `${p}%`;
