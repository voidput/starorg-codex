/**
 * Keeps the keyboard's place after a button that takes itself away or turns itself off (Save,
 * "Switch to LIVE", Remove, "Read game data"): the browser drops the focus to the page then, and a
 * screen reader starts over. After Enter, Space or Delete on something in `<main>`, for a few
 * seconds: back on the same control when it still works, else on the one that took its place, else
 * on the nearest before it, else on `<main>`. It never takes the focus from anything that has it
 * (a dialog, a page change, the user). App.svelte installs it once.
 */

export const FOCUSABLE = 'button, a[href], input, select, textarea, summary, [tabindex]:not([tabindex="-1"]), [role=radio], [role=tab], [role=treeitem], [role=row][tabindex]';

/** When to look after the key, in ms: an answer comes at once, or after a save or a short read. */
const LOOKS = [60, 250, 700, 1500, 3000];
/** How long a control that only turned itself off may come back before a neighbour gets the focus. */
const WAIT_OFF = 700;

/** Which of `n` controls takes the place of number `i` that is gone: the one now there, else the last. */
export function placeOf(i: number, n: number): number | null {
  return n <= 0 ? null : Math.min(Math.max(i, 0), n - 1);
}

const works = (e: HTMLElement) => e.isConnected && !e.matches(':disabled, [aria-disabled="true"]') && e.getClientRects().length > 0 && !e.closest('[inert]');
const inside = (root: Element) => [...root.querySelectorAll<HTMLElement>(FOCUSABLE)].filter(works);

export function keepFocus(main: () => HTMLElement | null): () => void {
  let timers: ReturnType<typeof setTimeout>[] = [];
  const stop = () => {
    timers.forEach(clearTimeout);
    timers = [];
  };
  const onKey = (e: KeyboardEvent) => {
    stop();
    const root = main();
    const el = e.target as HTMLElement | null;
    if (!['Enter', ' ', 'Delete'].includes(e.key) || !root || !el || el === root || !root.contains(el)) return;
    // Its place in each box around it, the closest first: any of them may be gone afterwards.
    const boxes: { box: Element; at: number }[] = [];
    for (let b = el.parentElement; b; b = b.parentElement) {
      boxes.push({ box: b, at: inside(b).indexOf(el) });
      if (b === root) break;
    }
    const look = (ms: number) => {
      const now = document.activeElement;
      if (now && now !== document.body && now !== el) return stop();
      if (works(el)) {
        if (now !== el) el.focus({ preventScroll: true });
        return;
      }
      if (el.isConnected && ms < WAIT_OFF) return;
      stop();
      const near = boxes.find((b) => b.box.isConnected && inside(b.box).length > 0);
      const list = near ? inside(near.box) : [];
      // One that is off still stands there: the control before it, else the one after.
      const at = placeOf(el.isConnected && near ? near.at - 1 : (near?.at ?? 0), list.length);
      (at === null ? root : list[at]!).focus({ preventScroll: at !== null });
    };
    timers = LOOKS.map((ms) => setTimeout(() => look(ms), ms));
  };
  window.addEventListener('keydown', onKey, true);
  return () => {
    stop();
    window.removeEventListener('keydown', onKey, true);
  };
}
