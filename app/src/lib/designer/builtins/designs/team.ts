/**
 * Your team, for a second screen: everyone in the room with the urgent ones first, the ships by
 * their hull, the called target, and the calls for help with the key that calls.
 */
import { builtinDesign, page } from '../_designs.ts';

export default builtinDesign({
  id: 'builtin-design-team',
  name: 'Team',
  about: 'Your room on a relay: who is down, hull and shield of every ship, the called target, calls for help.',
  order: 20,
  made_for: 'touch',
  shape: 'wide',
  look: 'clean',
  sample: 'ship',
  pages: [
    page({
      id: 'team',
      name: 'Team',
      panels: { party: 'builtin-party', fleet: 'builtin-fleet', target: 'builtin-called-target', help: 'builtin-need-help' },
      forms: {
        strip: { party: [0, 0, 10, 12], fleet: [10, 0, 8, 12], target: [18, 0, 6, 4], help: [18, 4, 6, 8] },
        wide: { party: [0, 0, 12, 12], fleet: [12, 0, 12, 5], target: [12, 5, 12, 2], help: [12, 7, 12, 5] },
        desk: { party: [0, 0, 13, 12], fleet: [13, 0, 11, 5], target: [13, 5, 11, 2], help: [13, 7, 11, 5] },
        tall: { party: [0, 0, 24, 6], fleet: [0, 6, 24, 2], target: [0, 8, 24, 2], help: [0, 10, 24, 2] },
        column: { party: [0, 0, 24, 6], fleet: [0, 6, 24, 2], target: [0, 8, 24, 2], help: [0, 10, 24, 2] },
      },
    }),
  ],
});
