/**
 * Where a screen design is shown: in this window's Cockpit view, or on the display window (both
 * windows read the choice from localStorage). Shared by Cockpit view and the Screens page. A
 * pack's screen keeps its name beside the choice, so the place says what is missing when the pack
 * is removed or switched off.
 */
import { builtinDesignOf } from '@/lib/designer/builtins/designs';
import { VIEW_DESIGN_KEY, VIEW_NAME_KEY } from './viewer';
import type { Design } from './designs';
import { designer } from './store.svelte';
import { displayWin } from '@/lib/stores/displayWin.svelte';
import { toast } from '@/lib/stores/toast.svelte';

function write(win: 'main' | 'display', id: string): void {
  const it = designer.packItems.find((x) => x.ref === id && x.screen);
  try {
    if (it) localStorage.setItem(VIEW_NAME_KEY(win), `${it.packName}: ${it.name}`);
    else localStorage.removeItem(VIEW_NAME_KEY(win));
    localStorage.setItem(VIEW_DESIGN_KEY(win), id);
  } catch {
    /* storage blocked: the first design shows */
  }
}

/** The pack's screen this window should show and cannot: "missing: <pack>: <screen>"; null when it is there. */
export function missingScreen(win: 'main' | 'display', id: string | null): string | null {
  // A ready-made screen ships with the app: it is never missing.
  if (!id || !designer.loaded || builtinDesignOf(id) || designer.shown.some((d) => d.id === id)) return null;
  try {
    const name = localStorage.getItem(VIEW_NAME_KEY(win));
    return name ? `missing: ${name.slice(0, 120)}` : null;
  } catch {
    return null;
  }
}

/** The design Cockpit view opens with. */
export const showInView = (id: string): void => write('main', id);

/** Shows it on the display window, opening that when it is closed. */
export async function showOnDisplay(d: Pick<Design, 'id' | 'name'>): Promise<void> {
  write('display', d.id);
  if (!displayWin.open) await displayWin.toggle();
  toast('success', `${d.name} on the display window`, 'It shows there until you pick Classic pages.');
}
