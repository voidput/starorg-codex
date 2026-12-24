/**
 * Where a screen design is shown: in this window's Cockpit view, or on a display window (both
 * windows read the choice from localStorage, ./screenChoice.ts). Shared by Cockpit view and the
 * Screens page.
 */
import type { Design } from './designs';
import { writeScreen } from './screenChoice';
import { displayName, type DisplaySlot } from '@/lib/display';
import { displays } from '@/lib/stores/displays.svelte';
import { displayWin } from '@/lib/stores/displayWin.svelte';
import { toast } from '@/lib/stores/toast.svelte';

export { missingScreen } from './screenChoice';

/** The design Cockpit view opens with. */
export const showInView = (id: string): void => writeScreen('main', id);

/** Shows it on display `slot`, opening that when it is closed; left out: the open one, else the first. */
export async function showOnDisplay(d: Pick<Design, 'id' | 'name'>, slot: DisplaySlot = displayWin.openSlots[0] ?? 1): Promise<void> {
  displays.setScreen(slot, d.id, d.name);
  if (!displayWin.isOpen(slot)) await displays.openSlot(slot);
  const where = displayWin.openSlots.length > 1 ? displayName(slot).toLowerCase() : 'the display window';
  toast('success', `${d.name} on ${where}`, 'It shows there until you pick Classic pages.');
}
