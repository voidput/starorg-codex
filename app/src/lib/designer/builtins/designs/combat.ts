/**
 * Combat, for the pilot: what threatens the ship first, then what holds it off (shields, hull,
 * countermeasures), then the guns and the few actions of a fight at the edge a hand reaches. A
 * gunner gets the same page with a gunner's actions; a passenger gets it with what the ship and
 * the jump out are doing in place of the guns. Neither gets the pilot's speed.
 */
import { builtinDesign, page, seatIs, seatPage } from '../_designs.ts';

export const combat = page({
  id: 'combat',
  name: 'Combat',
  panels: { threats: 'builtin-threats', ship: 'builtin-shields-large', guns: 'builtin-guns', cm: 'builtin-countermeasures', actions: 'builtin-combat-actions', gunlist: 'builtin-gun-list', speed: 'builtin-speed', you: 'builtin-you' },
  forms: {
    strip: { threats: [0, 0, 11, 4], ship: [11, 0, 7, 6], guns: [11, 6, 7, 3], gunlist: [0, 4, 11, 4], cm: [0, 8, 6, 4], actions: [18, 0, 6, 12], speed: [6, 8, 5, 4], you: [11, 9, 7, 3] },
    wide: { threats: [0, 0, 14, 3], ship: [14, 0, 10, 4], guns: [0, 3, 14, 3], gunlist: [0, 6, 14, 3], cm: [0, 9, 7, 3], actions: [14, 4, 10, 6], speed: [7, 9, 7, 3], you: [14, 10, 10, 2] },
    desk: { threats: [0, 0, 13, 3], ship: [13, 0, 11, 6], guns: [0, 3, 13, 3], gunlist: [0, 6, 13, 3], cm: [0, 9, 7, 3], actions: [13, 6, 11, 6], speed: [7, 9, 6, 3] },
    tall: { threats: [0, 0, 24, 2], ship: [0, 2, 24, 3], guns: [0, 5, 24, 2], gunlist: [0, 7, 13, 2], cm: [13, 7, 11, 2], actions: [0, 9, 24, 3] },
    column: { threats: [0, 0, 24, 1], ship: [0, 1, 24, 3], guns: [0, 4, 24, 1], cm: [0, 5, 24, 1], actions: [0, 6, 24, 4], gunlist: [0, 10, 24, 1], speed: [0, 11, 12, 1], you: [12, 11, 12, 1] },
  },
});

export default builtinDesign({
  id: 'builtin-design-combat',
  name: 'Combat',
  about: 'Threats first, then shields, hull and countermeasures, guns and the actions of a fight.',
  order: 14,
  made_for: 'touch',
  shape: 'strip',
  look: 'clean',
  sample: 'ship',
  pages: [
    combat,
    seatPage(combat, 'gunner', 'Gunner', { actions: 'builtin-gunner-actions', speed: 'builtin-fuel' }),
    // On an upright phone the jump view takes the room of the keys and the gun rows, and the contract a row of its own, whole.
    seatPage(combat, 'passenger', 'Passenger', { guns: 'builtin-fuel', gunlist: 'builtin-contract', actions: 'builtin-jump-view', speed: 'builtin-zone' }, {
      tall: { threats: [0, 0, 12, 2], cm: [12, 0, 12, 2], ship: [0, 2, 14, 3], guns: [14, 2, 10, 3], actions: [0, 5, 24, 5], gunlist: [0, 10, 24, 2] },
    }),
  ],
  rules: [
    { when: seatIs('gunner'), page: 'gunner' },
    { when: seatIs('crew'), page: 'passenger' },
  ],
});
