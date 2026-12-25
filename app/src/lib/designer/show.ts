/** Where a screen design is shown in this window: Cockpit view (./screenChoice.ts). Displays: lib/stores/displays.svelte.ts. */
import { app } from '@/lib/stores/app.svelte';
import { writeScreen } from './screenChoice';

export { missingScreen } from './screenChoice';

/** The design Cockpit view opens with. */
export const showInView = (id: string): void => writeScreen('main', id);

/** Opens Cockpit view with this design; `full`: in full window at once. */
export function viewHere(id: string, full = false): void {
  showInView(id);
  app.viewNext = { id, full };
  app.go('tele-view');
}
