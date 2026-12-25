/** Where a screen design is shown in this window: Cockpit view (./screenChoice.ts). Displays: lib/stores/displays.svelte.ts. */
import { writeScreen } from './screenChoice';

export { missingScreen } from './screenChoice';

/** The design Cockpit view opens with. */
export const showInView = (id: string): void => writeScreen('main', id);
