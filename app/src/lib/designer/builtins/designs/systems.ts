/**
 * Ship systems: what is left on the left, what is wrong beside it (what is switched off in words,
 * then the warning lights), and below them the power switches and where the levels are heading. An
 * upright phone leaves the trends out.
 */
import { builtinDesign, page } from '../_designs.ts';

export default builtinDesign({
  id: 'builtin-design-systems',
  name: 'Ship systems',
  about: 'Hull, shields, fuel and boost large; warning lights, every power switch and the last ten minutes.',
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
      panels: { reserves: 'builtin-reserves-large', lamps: 'builtin-lamps', power: 'builtin-power-large', trends: 'builtin-trends' },
      forms: {
        strip: { reserves: [0, 0, 10, 12], lamps: [10, 0, 7, 5], power: [10, 5, 7, 7], trends: [17, 0, 7, 12] },
        wide: { reserves: [0, 0, 14, 7], lamps: [14, 0, 10, 5], power: [14, 5, 10, 7], trends: [0, 7, 14, 5] },
        desk: { reserves: [0, 0, 13, 7], lamps: [13, 0, 11, 5], power: [13, 5, 11, 7], trends: [0, 7, 13, 5] },
        tall: { reserves: [0, 0, 24, 5], lamps: [0, 5, 24, 2], power: [0, 7, 24, 5] },
        column: { reserves: [0, 0, 24, 4], lamps: [0, 4, 24, 2], power: [0, 6, 24, 4], trends: [0, 10, 24, 2] },
      },
    }),
  ],
});
