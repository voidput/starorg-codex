/**
 * Gunner: a turret seat. Threats and the guns first, then what the ship can still take, the
 * gunner's own body, and a gunner's actions. Nothing of the pilot's: no speed, no landing gear.
 * A passenger gets fuel, the contract and the jump in place of the guns.
 */
import { builtinDesign, page, seatIs, seatPage } from '../_designs.ts';

const gunner = page({
  id: 'gunner',
  name: 'Gunner',
  panels: { threats: 'builtin-threats', guns: 'builtin-guns', gunlist: 'builtin-gun-list', defence: 'builtin-defence', actions: 'builtin-gunner-actions', you: 'builtin-you' },
  forms: {
    strip: { threats: [0, 0, 10, 4], guns: [0, 4, 10, 4], gunlist: [0, 8, 10, 4], defence: [10, 0, 8, 9], actions: [18, 0, 6, 12], you: [10, 9, 8, 3] },
    wide: { threats: [0, 0, 14, 3], guns: [0, 3, 14, 3], gunlist: [0, 6, 14, 3], defence: [14, 0, 10, 6], actions: [14, 6, 10, 6], you: [0, 9, 14, 3] },
    desk: { threats: [0, 0, 13, 3], guns: [0, 3, 13, 3], gunlist: [0, 6, 13, 3], defence: [13, 0, 11, 6], actions: [13, 6, 11, 6], you: [0, 9, 13, 3] },
    tall: { threats: [0, 0, 24, 2], guns: [0, 2, 24, 2], gunlist: [0, 4, 24, 2], defence: [0, 6, 24, 3], actions: [0, 9, 24, 3] },
    column: { threats: [0, 0, 24, 1], guns: [0, 1, 24, 2], gunlist: [0, 3, 24, 2], defence: [0, 5, 24, 3], actions: [0, 8, 24, 3], you: [0, 11, 24, 1] },
  },
});

export default builtinDesign({
  id: 'builtin-design-gunner',
  name: 'Gunner',
  about: 'A turret seat: threats, guns ready and by name, shields and hull, your own vitals and a gunner\'s actions.',
  order: 65,
  made_for: 'touch',
  shape: 'strip',
  look: 'clean',
  sample: 'ship',
  pages: [
    gunner,
    // On an upright phone the jump view gets the room of the keys and more, and the contract a row of its own, whole.
    seatPage(gunner, 'passenger', 'Passenger', { guns: 'builtin-fuel', gunlist: 'builtin-contract', actions: 'builtin-jump-view' }, {
      tall: { threats: [0, 0, 14, 2], guns: [14, 0, 10, 2], gunlist: [0, 2, 24, 2], defence: [0, 4, 24, 3], actions: [0, 7, 24, 5] },
    }),
  ],
  rules: [
    { when: seatIs('crew'), page: 'passenger' },
  ],
});
