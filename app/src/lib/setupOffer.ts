/**
 * The one offer of the new setup on Home, for people who had the app before it
 * (SetupOfferCard.svelte; docs/plans/specs/feature-setup.md). A first run and a finished setup
 * mark it seen, so nobody is offered what they have just done. Closed is kept in this webview's
 * storage, like "What is new" (lib/whatsNew.ts). Pure, so node tests read it.
 */
export const SETUP_OFFER_KEY = 'starorg.setupOffer.2_3';

export const SETUP_OFFER = {
  title: 'New: one setup for everything',
  text: 'Pick a cockpit, put MFDs on your other screens, add overlays and choose how the app starts with your PC. It shows what you already have and changes only what you change.',
} as const;

/** At app start: show it, mark it seen, or nothing. `firstRun` null: that could not be read. */
export function setupOfferAtStart(firstRun: boolean | null, setupDone: boolean, seen: boolean): 'show' | 'mark' | 'none' {
  if (seen || firstRun === null) return 'none';
  return firstRun || setupDone ? 'mark' : 'show';
}
