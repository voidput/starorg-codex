/** Words of the Sharing overview (components/screens/SharingScreen.svelte). Pure. */
import type { ShareScreenId } from './nav';

export interface ShareState {
  /** `gone`: not in this build. */
  mark: 'loading' | 'on' | 'off' | 'attention' | 'gone';
  /** What it does now, when it says so itself. */
  line: string | null;
}

export const SHARE_WORDS: Record<Exclude<ShareState['mark'], 'loading' | 'gone'>, string> = { on: 'On', off: 'Off', attention: 'Needs attention' };

const LINE: Record<ShareScreenId, string> = {
  'share-bridge': 'Stream Deck keys and dashboards on this PC read the live data.',
  'share-relay': "What you choose goes to your team's room, off this PC.",
  'share-lan': 'The live data on your own phone or tablet on this network.',
  'share-overlay': 'Your ship, alerts and contract in OBS, served only on this PC.',
};
export const shareLine = (id: ShareScreenId): string => LINE[id];
