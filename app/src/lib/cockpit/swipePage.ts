/**
 * A page that a finger swipes to the next one (a design's pages, DesignViewer.svelte; the built-in
 * display's strip, DisplayPages.svelte). A swipe or drag that begins on a key there never presses it:
 *
 * - Held keys ask `onSwipedPage()` and give it to their HoldPress (`swiped`).
 * - Keys that are plain buttons are pressed by the browser's click. Chromium withholds it after a
 *   drag; WebKitGTK turns a drag that follows a long touch into mouse events, and a click follows
 *   when both ends lie on one button. `keepDragsQuiet` on the page swallows that click.
 */
import { getContext, setContext } from 'svelte';
import { COMPAT_MS, SLOP_PX, travel } from './hold.ts';

const KEY = 'cockpit-swiped-page';

/** Called by the page while it initialises. */
export const setSwipedPage = (): void => void setContext(KEY, true);
/** Whether the component being initialised lies on such a page. */
export const onSwipedPage = (): boolean => getContext(KEY) === true;

/** Said on the window when something opens over a page: a press under way there is over. */
export const COVERED = 'cockpit-page-covered';

/** The last touch on the page: where it began, whether it travelled, when it ended (null: still down). */
export interface Drag {
  x: number;
  y: number;
  far: boolean;
  ended: number | null;
}

export const dragFrom = (x: number, y: number): Drag => ({ x, y, far: false, ended: null });
export const dragTo = (d: Drag, x: number, y: number): Drag => (d.far || travel(d, { x, y }) <= SLOP_PX ? d : { ...d, far: true });
/** A click with a pointer behind it that belongs to a touch that travelled: no press. */
export function isDragClick(d: Drag | null, detail: number, now: number): boolean {
  return !!d?.far && detail !== 0 && (d.ended === null || now - d.ended <= COMPAT_MS);
}

/** For the page's element: `{@attach keepDragsQuiet}`. */
export function keepDragsQuiet(node: HTMLElement): () => void {
  let drag: Drag | null = null;
  const start = (e: TouchEvent) => {
    const t = e.changedTouches[0];
    if (t && e.touches.length <= 1) drag = dragFrom(t.clientX, t.clientY);
  };
  const move = (e: TouchEvent) => {
    const t = e.changedTouches[0];
    if (t && drag) drag = dragTo(drag, t.clientX, t.clientY);
  };
  const end = (e: TouchEvent) => {
    move(e);
    if (drag) drag = { ...drag, ended: Date.now() };
  };
  const click = (e: MouseEvent) => {
    if (!isDragClick(drag, e.detail, Date.now())) return;
    e.stopPropagation();
    e.preventDefault();
  };
  const opts = { capture: true, passive: true } as const;
  node.addEventListener('touchstart', start, opts);
  node.addEventListener('touchmove', move, opts);
  node.addEventListener('touchend', end, opts);
  node.addEventListener('touchcancel', end, opts);
  node.addEventListener('click', click, true);
  return () => {
    node.removeEventListener('touchstart', start, opts);
    node.removeEventListener('touchmove', move, opts);
    node.removeEventListener('touchend', end, opts);
    node.removeEventListener('touchcancel', end, opts);
    node.removeEventListener('click', click, true);
  };
}
