/**
 * Where a screen design is shown: in this window's Cockpit view, or on the display window (both
 * windows read the choice from localStorage). Shared by Cockpit view and the Screens page.
 */
import { VIEW_DESIGN_KEY } from './viewer';
import type { Design } from './designs';
import { displayWin } from '@/lib/stores/displayWin.svelte';
import { toast } from '@/lib/stores/toast.svelte';

function write(win: 'main' | 'display', id: string): void {
  try {
    localStorage.setItem(VIEW_DESIGN_KEY(win), id);
  } catch {
    /* storage blocked: the first design shows */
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
