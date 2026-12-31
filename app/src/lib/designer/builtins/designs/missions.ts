/**
 * Missions: the steps of the contract you follow, the open ones, what is on cooldown and the session
 * so far; a second page with the earlier sessions. The lists name contracts, so a paired device
 * leaves them out and shows the counts and times. No money anywhere.
 */
import { builtinDesign, page } from '../_designs.ts';

export default builtinDesign({
  id: 'builtin-design-missions',
  name: 'Missions',
  about: 'The steps of your contract, the open ones, cooldowns with their times, this session and the earlier ones.',
  order: 60,
  made_for: 'touch',
  shape: 'wide',
  look: 'clean',
  sample: 'ship',
  pages: [
    page({
      id: 'missions',
      name: 'Missions',
      panels: { tracker: 'builtin-tracker', steps: 'builtin-contract-steps', open: 'builtin-contracts-open', cooldowns: 'builtin-cooldown-list', session: 'builtin-session', law: 'builtin-zone' },
      forms: {
        strip: { steps: [0, 0, 8, 8], open: [8, 0, 8, 8], cooldowns: [16, 0, 8, 8], tracker: [0, 8, 9, 4], session: [9, 8, 9, 4], law: [18, 8, 6, 4] },
        wide: { tracker: [0, 0, 12, 3], steps: [0, 3, 12, 5], session: [0, 8, 12, 4], open: [12, 0, 12, 4], cooldowns: [12, 4, 12, 5], law: [12, 9, 12, 3] },
        desk: { tracker: [0, 0, 12, 3], steps: [0, 3, 12, 5], session: [0, 8, 12, 4], open: [12, 0, 12, 4], cooldowns: [12, 4, 12, 5], law: [12, 9, 12, 3] },
        // An upright phone too: the lists fit its twelve rows, so nothing scrolls. Without them (a paired one) the contract and the session share the page.
        tall: { tracker: [0, 0, 24, 2], steps: [0, 2, 24, 3], open: [0, 5, 24, 2], session: [0, 7, 24, 2], cooldowns: [0, 9, 24, 3] },
        column: { tracker: [0, 0, 24, 1], steps: [0, 1, 24, 3], open: [0, 4, 24, 2], session: [0, 6, 24, 2], cooldowns: [0, 8, 24, 3], law: [0, 11, 24, 1] },
      },
    }),
    page({
      id: 'stats',
      name: 'Sessions',
      panels: { now: 'builtin-session-large', earlier: 'builtin-sessions', totals: 'builtin-totals' },
      forms: {
        strip: { now: [0, 0, 9, 12], earlier: [9, 0, 9, 12], totals: [18, 0, 6, 12] },
        wide: { now: [0, 0, 24, 5], earlier: [0, 5, 14, 7], totals: [14, 5, 10, 7] },
        desk: { now: [0, 0, 24, 5], earlier: [0, 5, 14, 7], totals: [14, 5, 10, 7] },
        tall: { now: [0, 0, 24, 5], earlier: [0, 5, 24, 3], totals: [0, 8, 24, 4] },
        column: { now: [0, 0, 24, 5], earlier: [0, 5, 24, 3], totals: [0, 8, 24, 4] },
      },
    }),
  ],
});
