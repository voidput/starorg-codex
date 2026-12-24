/**
 * Flight: the first screen in a ship. The large panel answers how fast, where to, how high, and
 * what boost is left; round it the assists, the tanks, the hull and the warning lights. The gear and
 * the lights sit where the hand comes from: at the right end of a strip, at the bottom upright.
 */
import { builtinDesign, page } from '../_designs.ts';

export default builtinDesign({
  id: 'builtin-design-flight',
  name: 'Flight',
  about: 'Speed, heading, height, G and boost large; assists, fuel, hull and warning lights beside them.',
  order: 30,
  made_for: 'touch',
  shape: 'wide',
  look: 'ops',
  follow_maker: true,
  sample: 'ship',
  pages: [
    page({
      id: 'flight',
      name: 'Flight',
      panels: { flight: 'builtin-flight-large', assists: 'builtin-assists', fuel: 'builtin-fuel', hull: 'builtin-hull', lamps: 'builtin-lamps', gear: 'builtin-gear-lights' },
      forms: {
        strip: { flight: [0, 0, 12, 12], assists: [12, 0, 6, 6], fuel: [12, 6, 6, 6], lamps: [18, 0, 6, 6], gear: [18, 6, 6, 6] },
        wide: { flight: [0, 0, 16, 8], assists: [16, 0, 8, 4], fuel: [16, 4, 8, 4], lamps: [0, 8, 14, 4], gear: [14, 8, 10, 4] },
        desk: { flight: [0, 0, 16, 8], assists: [16, 0, 8, 4], fuel: [16, 4, 8, 4], lamps: [0, 8, 16, 4], gear: [16, 8, 8, 4] },
        tall: { flight: [0, 0, 24, 6], assists: [0, 6, 12, 2], fuel: [12, 6, 12, 2], lamps: [0, 8, 24, 2], gear: [0, 10, 24, 2] },
        column: { flight: [0, 0, 24, 5], assists: [0, 5, 24, 1], fuel: [0, 6, 24, 1], hull: [0, 7, 24, 2], lamps: [0, 9, 24, 1], gear: [0, 10, 24, 2] },
      },
    }),
  ],
});
