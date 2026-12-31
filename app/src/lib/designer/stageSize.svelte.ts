/**
 * How large the designers draw their canvas: a height the player dragged (null: from the window),
 * and whether it takes the editor's whole width. One choice for the screen, overlay and panel
 * editors, kept on this PC.
 */
const KEY = 'starorg.designer.stage';
export const STAGE_MIN = 220;
export const STAGE_MAX = 2000;

export interface StageSize {
  h: number | null;
  wide: boolean;
}
export function parseStage(text: string | null | undefined): StageSize {
  try {
    const o = JSON.parse(text ?? '') as Partial<StageSize> | null;
    const h = o?.h;
    return { h: typeof h === 'number' && Number.isFinite(h) ? Math.min(STAGE_MAX, Math.max(STAGE_MIN, Math.round(h))) : null, wide: o?.wide === true };
  } catch {
    return { h: null, wide: false };
  }
}

const read = () => (typeof localStorage === 'undefined' ? null : localStorage.getItem(KEY));
let kept = $state<StageSize>(parseStage(read()));

export const stage = {
  get h() {
    return kept.h;
  },
  get wide() {
    return kept.wide;
  },
  set(next: Partial<StageSize>) {
    kept = parseStage(JSON.stringify({ ...kept, ...next }));
    try {
      localStorage.setItem(KEY, JSON.stringify(kept));
    } catch {
      // A full or closed store: the size holds until the window closes.
    }
  },
};
