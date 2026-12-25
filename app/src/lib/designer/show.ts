/** Where a screen design is shown in this window: Cockpit view (./screenChoice.ts). Displays: lib/stores/displays.svelte.ts. */
import { app } from '@/lib/stores/app.svelte';
import { writeScreen } from './screenChoice';
import { writeTheme } from './themes';

export { missingScreen } from './screenChoice';

/** The design Cockpit view opens with. */
export const showInView = (id: string): void => writeScreen('main', id);

/** Opens Cockpit view with this design; `full`: in full window at once; `theme`: the one it is drawn in, null (from the Designer) for its own look. */
export function viewHere(id: string, full = false, theme: string | null = null): void {
  showInView(id);
  writeTheme('main', theme);
  app.viewNext = { id, full, theme };
  app.go('tele-view');
}
