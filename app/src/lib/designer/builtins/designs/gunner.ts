/**
 * Gunner: a turret seat. Every gun by name and the threats large; the ship's shields and hull stand
 * where a threat would, so that place is never empty. Then the
 * gunner's own body, and a gunner's actions. Nothing of the pilot's: no speed, no landing gear.
 * A passenger gets the contract and the jump in place of the guns and the keys.
 */
import { builtinDesign, page, seatIs, seatPage } from '../_designs.ts';

export const gunner = page({
  id: 'gunner',
  name: 'Gunner',
  panels: { threats: 'builtin-threats-ship', guns: 'builtin-gun-rack', actions: 'builtin-gunner-actions', you: 'builtin-you' },
  forms: {
    strip: { guns: [0, 0, 9, 12], threats: [9, 0, 9, 9], you: [9, 9, 9, 3], actions: [18, 0, 6, 12] },
    wide: { guns: [0, 0, 12, 9], threats: [12, 0, 12, 7], actions: [12, 7, 12, 5], you: [0, 9, 12, 3] },
    desk: { guns: [0, 0, 12, 9], threats: [12, 0, 12, 7], actions: [12, 7, 12, 5], you: [0, 9, 12, 3] },
    tall: { threats: [0, 0, 24, 4], guns: [0, 4, 24, 4], actions: [0, 8, 24, 4] },
    column: { threats: [0, 0, 24, 4], guns: [0, 4, 24, 4], actions: [0, 8, 24, 3], you: [0, 11, 24, 1] },
  },
});

export default builtinDesign({
  id: 'builtin-design-gunner',
  name: 'Gunner',
  about: 'A turret seat: every gun by name, threats with shields and hull, your own vitals and a gunner\'s actions.',
  order: 65,
  made_for: 'touch',
  shape: 'strip',
  look: 'clean',
  sample: 'ship',
  pages: [
    gunner,
    // The jump view gets more room than the keys do.
    seatPage(gunner, 'passenger', 'Passenger', { guns: 'builtin-jump-view', actions: 'builtin-contract' }, {
      tall: { threats: [0, 0, 24, 4], guns: [0, 4, 24, 5], actions: [0, 9, 24, 3] },
    }),
  ],
  rules: [
    { when: seatIs('crew'), page: 'passenger' },
  ],
});
