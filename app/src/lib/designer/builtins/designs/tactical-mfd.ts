/**
 * Tactical MFD: an instrument-first cockpit layout in the StarOrg Instrument look, built for
 * square/desk bezel MFDs (Moza AMPCD, Cougar) and wide touch strips (Corsair Xeneon Edge).
 * One page, Tactical, with its keys along the reachable edges; Aboard is the same page for another seat.
 * Another seat than the pilot's gets the jump view, then the shields and the hull where the pilot's keys and speed go.
 */
import { builtinDesign, page, seatIs, seatPage } from '../_designs.ts';

const tactical = page({
  id: 'tactical',
  name: 'Tactical',
  panels: {
    threats: 'builtin-threats',
    ship: 'builtin-shields-large',
    speed: 'builtin-speed',
    actions: 'builtin-combat-actions',
    // Last, so a smaller screen drops these two first.
    heading: 'builtin-heading',
    fuel: 'builtin-fuel',
  },
  forms: {
    // A strip is low: the shields and the keys take its whole height, the threat line sits between them at a size that reads.
    strip: { ship: [0, 0, 7, 12], threats: [7, 0, 11, 3], heading: [7, 3, 5, 9], speed: [12, 3, 6, 5], fuel: [12, 8, 6, 4], actions: [18, 0, 6, 12] },
    wide: { threats: [0, 0, 24, 2], ship: [0, 2, 9, 6], speed: [9, 2, 7, 4], heading: [9, 6, 7, 6], fuel: [0, 8, 9, 4], actions: [16, 2, 8, 10] },
    desk: { threats: [0, 0, 24, 2], ship: [0, 2, 11, 6], speed: [11, 2, 6, 4], heading: [11, 6, 6, 6], fuel: [0, 8, 11, 4], actions: [17, 2, 7, 10] },
    // A phone held upright: the four that matter large (as Combat does); heading and fuel on the wider shapes.
    tall: { threats: [0, 0, 24, 2], ship: [0, 2, 24, 4], speed: [0, 6, 24, 3], actions: [0, 9, 24, 3] },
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
    // On the desk shape the shields take the wide place beside the jump, where the narrow key column would cut their figures.
    seatPage(tactical, 'aboard', 'Aboard', { ship: 'builtin-jump-view', actions: 'builtin-shields-large', speed: 'builtin-hull' }, {
      desk: { threats: [0, 0, 24, 2], ship: [0, 2, 11, 6], actions: [11, 2, 13, 6], speed: [0, 8, 6, 4], heading: [6, 8, 6, 4], fuel: [12, 8, 12, 4] },
    }),
  ],
  rules: [
    { when: seatIs('gunner', 'crew'), page: 'aboard' },
  ],
});
