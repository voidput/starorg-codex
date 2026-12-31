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
      // The lists last: an upright phone has none of them and shows the counts and times.
      panels: { tracker: 'builtin-tracker', next: 'builtin-cooldowns', session: 'builtin-session', law: 'builtin-zone', steps: 'builtin-contract-steps', open: 'builtin-contracts-open', cooldowns: 'builtin-cooldown-list' },
      forms: {
        strip: { tracker: [0, 0, 9, 4], steps: [0, 4, 9, 4], session: [0, 8, 9, 4], open: [9, 0, 15, 4], cooldowns: [9, 4, 15, 4], next: [9, 8, 8, 4], law: [17, 8, 7, 4] },
        wide: { tracker: [0, 0, 13, 3], steps: [0, 3, 13, 6], session: [0, 9, 13, 3], open: [13, 0, 11, 4], cooldowns: [13, 4, 11, 4], next: [13, 8, 11, 2], law: [13, 10, 11, 2] },
        desk: { tracker: [0, 0, 13, 3], steps: [0, 3, 13, 6], session: [0, 9, 13, 3], open: [13, 0, 11, 4], cooldowns: [13, 4, 11, 4], next: [13, 8, 11, 2], law: [13, 10, 11, 2] },
        tall: { tracker: [0, 0, 24, 3], next: [0, 3, 24, 3], session: [0, 6, 24, 4], law: [0, 10, 24, 2] },
        column: { tracker: [0, 0, 24, 2], steps: [0, 2, 24, 3], open: [0, 5, 24, 1], cooldowns: [0, 6, 24, 2], next: [0, 8, 24, 1], session: [0, 9, 24, 2], law: [0, 11, 24, 1] },
      },
    }),
    page({
      id: 'stats',
      name: 'Sessions',
      panels: { now: 'builtin-session-large', clocks: 'builtin-clocks', earlier: 'builtin-sessions', totals: 'builtin-totals' },
      forms: {
        strip: { now: [0, 0, 9, 9], clocks: [0, 9, 9, 3], earlier: [9, 0, 9, 12], totals: [18, 0, 6, 12] },
        wide: { now: [0, 0, 16, 5], clocks: [16, 0, 8, 5], earlier: [0, 5, 14, 7], totals: [14, 5, 10, 7] },
        desk: { now: [0, 0, 16, 5], clocks: [16, 0, 8, 5], earlier: [0, 5, 14, 7], totals: [14, 5, 10, 7] },
        tall: { now: [0, 0, 24, 9], clocks: [0, 9, 24, 3] },
        column: { now: [0, 0, 24, 5], clocks: [0, 5, 24, 1], earlier: [0, 6, 24, 3], totals: [0, 9, 24, 3] },
      },
    }),
  ],
});
