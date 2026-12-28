/**
 * Mining and salvage: a page each, picked by the operator mode. How the ship hangs over the rock and
 * the buttons lead; shields, hull and fuel beside them, since a rock can blow up. The game sends
 * nothing about the laser or the rock.
 * A passenger gets threats and the jump where the pilot's and the operator's hands go.
 */
import { builtinDesign, page, seatIs, seatPage } from '../_designs.ts';

const mining = page({
  id: 'mining',
  name: 'Mining controls',
  panels: { line: 'builtin-alert-line', hover: 'builtin-hover', keys: 'builtin-mining-controls', ship: 'builtin-shields-large', fuel: 'builtin-fuel', you: 'builtin-you', refinery: 'builtin-refinery' },
  forms: {
    strip: { line: [0, 0, 24, 1], hover: [0, 1, 7, 8], keys: [13, 1, 11, 9], ship: [7, 1, 6, 7], fuel: [0, 9, 7, 3], you: [7, 8, 6, 4], refinery: [13, 10, 11, 2] },
    wide: { line: [0, 0, 24, 1], hover: [0, 1, 10, 5], keys: [0, 6, 18, 6], ship: [10, 1, 8, 5], fuel: [18, 1, 6, 2], you: [18, 3, 6, 3], refinery: [18, 6, 6, 6] },
    desk: { line: [0, 0, 24, 1], hover: [0, 1, 13, 5], keys: [0, 6, 24, 6], ship: [13, 1, 11, 5] },
    tall: { line: [0, 0, 24, 1], hover: [0, 1, 24, 3], keys: [0, 4, 24, 5], ship: [0, 9, 24, 3] },
    column: { line: [0, 0, 24, 1], hover: [0, 1, 24, 2], keys: [0, 3, 24, 4], ship: [0, 7, 24, 2], fuel: [0, 9, 24, 1], you: [0, 10, 24, 1], refinery: [0, 11, 24, 1] },
  },
});

export default builtinDesign({
  id: 'builtin-design-mining',
  name: 'Mining controls',
  about: 'Height over ground, speed and the mining keys; hull, fuel and the refinery beside them. A page for salvage too.',
  order: 50,
  made_for: 'touch',
  shape: 'wide',
  look: 'clean',
  sample: 'mining',
  pages: [
    mining,
    page({
      id: 'salvage',
      name: 'Salvage',
      panels: { line: 'builtin-alert-line', hover: 'builtin-hover', keys: 'builtin-salvage-controls', ship: 'builtin-shields-large', fuel: 'builtin-fuel', you: 'builtin-you' },
      forms: {
        strip: { line: [0, 0, 24, 1], hover: [0, 1, 7, 8], keys: [13, 1, 11, 11], ship: [7, 1, 6, 7], fuel: [0, 9, 7, 3], you: [7, 8, 6, 4] },
        wide: { line: [0, 0, 24, 1], hover: [0, 1, 10, 5], keys: [0, 6, 24, 6], ship: [10, 1, 8, 5], fuel: [18, 1, 6, 2], you: [18, 3, 6, 3] },
        desk: { line: [0, 0, 24, 1], hover: [0, 1, 13, 5], keys: [0, 6, 24, 6], ship: [13, 1, 11, 5] },
        tall: { line: [0, 0, 24, 1], hover: [0, 1, 24, 3], keys: [0, 4, 24, 5], ship: [0, 9, 24, 3] },
        column: { line: [0, 0, 24, 1], hover: [0, 1, 24, 2], keys: [0, 3, 24, 5], ship: [0, 8, 24, 2], fuel: [0, 10, 24, 1], you: [0, 11, 24, 1] },
      },
    }),
    seatPage(mining, 'passenger', 'Passenger', { hover: 'builtin-threats', keys: 'builtin-jump-view' }),
  ],
  rules: [
    { when: seatIs('crew'), page: 'passenger' },
  ],
  follow: { mining: 'mining', salvage: 'salvage' },
});
