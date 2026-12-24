/**
 * When the Live telemetry screen shows its "Custom panels (preview)" card
 * (docs/plans/specs/v2-panel-designer.md 9, step U1): with at least one user panel saved, or with
 * the developer flag in localStorage. Pure; node tests.
 */

/** `localStorage[DESIGNER_PREVIEW_KEY] = '1'` shows the card with no user panel. */
export const DESIGNER_PREVIEW_KEY = 'starorg.designer.preview';

export function previewShown(userPanels: number, flag: string | null): boolean {
  return userPanels > 0 || flag === '1';
}

/** The flag as stored (null when storage is off). */
export function readPreviewFlag(): string | null {
  try {
    return typeof localStorage === 'undefined' ? null : localStorage.getItem(DESIGNER_PREVIEW_KEY);
  } catch {
    return null;
  }
}
