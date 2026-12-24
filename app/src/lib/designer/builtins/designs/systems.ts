/**
 * Ship systems: what is left on the left, what is wrong beside it (what is switched off in words,
 * then the warning lights), and below them the power switches and where the levels are heading. An
 * upright phone leaves the trends out.
 */
import { builtinDesign, page } from '../_designs.ts';

export default builtinDesign({
  id: 'builtin-design-systems',
  name: 'Ship systems',
  about: 'Hull, shields, fuel and boost large; what is switched off; warning lights, power and trends.',
  order: 40,
  made_for: 'touch',
  shape: 'wide',
  look: 'ops',
  follow_maker: true,
  sample: 'ship',
  pages: [
    page({
      id: 'systems',
      name: 'Systems',
      panels: {
        reserves: 'builtin-reserves-large',
        off: 'builtin-switched-off',
        lamps: 'builtin-lamps',
        power: 'builtin-power-large',
        trends: 'builtin-trends',
      },
      forms: {
        strip: { reserves: [0, 0, 10, 12], off: [10, 0, 7, 4], power: [10, 4, 7, 8], lamps: [17, 0, 7, 5], trends: [17, 5, 7, 7] },
        wide: { reserves: [0, 0, 14, 7], off: [14, 0, 10, 3], lamps: [14, 3, 10, 4], power: [0, 7, 13, 5], trends: [13, 7, 11, 5] },
        desk: { reserves: [0, 0, 13, 7], off: [13, 0, 11, 3], lamps: [13, 3, 11, 4], power: [0, 7, 13, 5], trends: [13, 7, 11, 5] },
        tall: { reserves: [0, 0, 24, 5], off: [0, 5, 24, 2], lamps: [0, 7, 24, 2], power: [0, 9, 24, 3] },
        column: { reserves: [0, 0, 24, 4], off: [0, 4, 24, 1], lamps: [0, 5, 24, 2], power: [0, 7, 24, 3], trends: [0, 10, 24, 2] },
      },
    }),
  ],
});
