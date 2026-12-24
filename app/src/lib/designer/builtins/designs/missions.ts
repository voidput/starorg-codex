/**
 * Missions: the contract you track, when the next one is ready, and the session so far. The
 * session and timers pages in counts and times: titles and money stay on Missions & stats.
 */
import { builtinDesign, page } from '../_designs.ts';

export default builtinDesign({
  id: 'builtin-design-missions',
  name: 'Missions',
  about: 'Steps done and time left, the next contract off cooldown, and the session in counts.',
  order: 70,
  made_for: 'touch',
  shape: 'wide',
  look: 'ops',
  sample: 'ship',
  pages: [
    page({
      id: 'missions',
      name: 'Missions',
      panels: { tracker: 'builtin-tracker-large', cooldowns: 'builtin-cooldowns', session: 'builtin-session-large', law: 'builtin-zone' },
      forms: {
        strip: { tracker: [0, 0, 8, 12], cooldowns: [8, 0, 6, 7], law: [8, 7, 6, 5], session: [14, 0, 10, 12] },
        wide: { tracker: [0, 0, 13, 6], cooldowns: [13, 0, 11, 6], session: [0, 6, 15, 6], law: [15, 6, 9, 6] },
        desk: { tracker: [0, 0, 13, 6], cooldowns: [13, 0, 11, 6], session: [0, 6, 15, 6], law: [15, 6, 9, 6] },
        tall: { tracker: [0, 0, 24, 4], cooldowns: [0, 4, 24, 3], session: [0, 7, 24, 5] },
        column: { tracker: [0, 0, 24, 3], cooldowns: [0, 3, 24, 3], session: [0, 6, 24, 4], law: [0, 10, 24, 2] },
      },
    }),
  ],
});
