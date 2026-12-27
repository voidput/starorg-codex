/**
 * The sidebar's width (components/shell/Sidebar.svelte): the stored value, its limits in a window
 * of a given width, and the separator's keys. All in CSS px, so Interface size does not change it.
 *
 * The stored value is the player's choice; a window too narrow for it shows it clamped and leaves
 * the stored value alone, so widening the window brings it back.
 */

export const SIDEBAR_KEY = 'starorg:sidebar';
export const SIDEBAR_MIN = 180;
/** A wide window still leaves most of itself to the page. */
export const SIDEBAR_MAX = 400;
export const SIDEBAR_DEFAULT = 208;
/** At most this share of the window. */
export const SIDEBAR_MAX_SHARE = 0.4;
/** The page beside it keeps at least this. */
export const PAGE_MIN = 560;
/** Arrow keys move it by this; with Shift by `SIDEBAR_STEP_BIG`. */
export const SIDEBAR_STEP = 16;
export const SIDEBAR_STEP_BIG = 64;

export type SidebarSaved = { w: number; collapsed: boolean };

/** The widest it may be in a window `vw` wide; never under the minimum. */
export function maxWidthFor(vw: number): number {
  if (!Number.isFinite(vw)) return SIDEBAR_MAX;
  return Math.max(SIDEBAR_MIN, Math.floor(Math.min(SIDEBAR_MAX, vw * SIDEBAR_MAX_SHARE, vw - PAGE_MIN)));
}

/** `w` within the limits for a window `vw` wide, rounded to whole px; junk gives the default (clamped too). */
export function clampWidth(w: number, vw: number): number {
  const v = Number.isFinite(w) ? Math.round(w) : SIDEBAR_DEFAULT;
  return Math.min(maxWidthFor(vw), Math.max(SIDEBAR_MIN, v));
}

/**
 * What localStorage holds, checked: a width that is not a finite number reads as the default, one
 * outside the absolute limits (saved under older limits) as the nearest limit; `collapsed` that is
 * not `true` reads as expanded. Never throws.
 */
export function parseSidebar(raw: string | null): SidebarSaved {
  let v: unknown = null;
  try {
    v = raw === null ? null : JSON.parse(raw);
  } catch {
    v = null;
  }
  const o = v && typeof v === 'object' && !Array.isArray(v) ? (v as Record<string, unknown>) : {};
  const w = typeof o.w === 'number' && Number.isFinite(o.w) ? Math.min(SIDEBAR_MAX, Math.max(SIDEBAR_MIN, Math.round(o.w))) : SIDEBAR_DEFAULT;
  return { w, collapsed: o.collapsed === true };
}

/**
 * The width a key on the separator leads to from the width on show (`shown`), or null for any
 * other key: Left/Right step (Shift: bigger step), Home/End go to the minimum/maximum.
 */
export function keyWidth(key: string, shift: boolean, shown: number, vw: number): number | null {
  const step = shift ? SIDEBAR_STEP_BIG : SIDEBAR_STEP;
  if (key === 'ArrowLeft') return clampWidth(shown - step, vw);
  if (key === 'ArrowRight') return clampWidth(shown + step, vw);
  if (key === 'Home') return SIDEBAR_MIN;
  if (key === 'End') return maxWidthFor(vw);
  return null;
}
