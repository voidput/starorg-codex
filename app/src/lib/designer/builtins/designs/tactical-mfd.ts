/**
 * Tactical MFD: an instrument-first cockpit layout in the StarOrg Instrument look, built for
 * square/desk bezel MFDs (Moza AMPCD, Cougar) and wide touch strips (Corsair Xeneon Edge).
 * One page, Tactical, with its keys along the reachable edges; Aboard is the same page for another seat.
 * Another seat than the pilot's gets the jump view and the contract where the pilot's speed and keys go.
 */
import { builtinDesign, page, seatIs, seatPage } from '../_designs.ts';

const tactical = page({
  id: 'tactical',
  name: 'Tactical',
  panels: {
    threats: 'builtin-threats',
    ship: 'builtin-shields-large',
    speed: 'builtin-speed',
    heading: 'builtin-heading',
    fuel: 'builtin-fuel',
    actions: 'builtin-combat-actions',
  },
  forms: {
    strip: { threats: [0, 0, 24, 2], ship: [0, 2, 7, 10], speed: [7, 2, 5, 5], heading: [7, 7, 5, 5], fuel: [12, 2, 6, 10], actions: [18, 2, 6, 10] },
    wide: { threats: [0, 0, 24, 2], ship: [0, 2, 9, 6], speed: [9, 2, 7, 4], heading: [9, 6, 7, 6], fuel: [0, 8, 9, 4], actions: [16, 2, 8, 10] },
    desk: { threats: [0, 0, 24, 2], ship: [0, 2, 11, 6], speed: [11, 2, 6, 4], heading: [11, 6, 6, 6], fuel: [0, 8, 11, 4], actions: [17, 2, 7, 10] },
    tall: { threats: [0, 0, 24, 2], ship: [0, 2, 12, 4], speed: [12, 2, 12, 2], heading: [12, 4, 12, 2], fuel: [0, 6, 24, 2], actions: [0, 8, 24, 4] },
    column: { threats: [0, 0, 24, 1], ship: [0, 1, 24, 3], speed: [0, 4, 12, 2], heading: [12, 4, 12, 2], fuel: [0, 6, 24, 2], actions: [0, 8, 24, 4] },
  },
});

export default builtinDesign({
  id: 'builtin-design-tactical-mfd',
  name: 'Tactical MFD',
  about: 'Instrument-first MFD for square bezel displays and wide touch strips: shields, speed, reserves and switches.',
  order: 25,
  made_for: 'touch',
  shape: 'desk',
  look: 'clean',
  sample: 'ship',
  pages: [
    tactical,
    seatPage(tactical, 'aboard', 'Aboard', { actions: 'builtin-jump-view', speed: 'builtin-contract' }),
  ],
  rules: [
    { when: seatIs('gunner', 'crew'), page: 'aboard' },
  ],
});
