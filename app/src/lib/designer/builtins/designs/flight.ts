/**
 * Flight: the first screen in a ship. The large panel answers how fast, where to, how high, and
 * what boost is left; round it the assists, the tanks, the hull and the warning lights. The gear and
 * the lights sit where the hand comes from: at the right end of a strip, at the bottom upright.
 * Another seat than the pilot's gets the jump, threats and shields where the pilot's hands go.
 */
import { builtinDesign, page, seatIs, seatPage } from '../_designs.ts';

const flight = page({
  id: 'flight',
  name: 'Flight',
  panels: { flight: 'builtin-flight-large', gear: 'builtin-gear-lights', fuel: 'builtin-fuel', hull: 'builtin-hull', assists: 'builtin-assists', lamps: 'builtin-lamps' },
  forms: {
    strip: { flight: [0, 0, 15, 12], gear: [15, 0, 9, 5], fuel: [15, 5, 9, 3], hull: [15, 8, 4, 4], assists: [19, 8, 5, 4] },
    wide: { flight: [0, 0, 16, 8], gear: [16, 0, 8, 4], fuel: [16, 4, 8, 2], hull: [16, 6, 8, 2], assists: [16, 8, 8, 4], lamps: [0, 8, 16, 4] },
    desk: { flight: [0, 0, 16, 8], gear: [16, 0, 8, 4], fuel: [16, 4, 8, 2], hull: [16, 6, 8, 2], assists: [16, 8, 8, 4], lamps: [0, 8, 16, 4] },
    tall: { flight: [0, 0, 24, 5], gear: [0, 5, 24, 2], fuel: [0, 7, 12, 3], hull: [12, 7, 12, 3], assists: [0, 10, 24, 2] },
    column: { flight: [0, 0, 24, 4], gear: [0, 4, 24, 2], fuel: [0, 6, 24, 1], hull: [0, 7, 24, 2], assists: [0, 9, 24, 1], lamps: [0, 10, 24, 2] },
  },
});

export default builtinDesign({
  id: 'builtin-design-flight',
  name: 'Flight',
  about: 'Speed, heading, height, G and boost large; gear, fuel, hull, assists and warning lights beside them.',
  order: 12,
  made_for: 'touch',
  shape: 'wide',
  look: 'clean',
  sample: 'ship',
  pages: [
    flight,
    seatPage(flight, 'aboard', 'Aboard', { flight: 'builtin-jump-view', gear: 'builtin-threats', assists: 'builtin-shields' }),
  ],
  rules: [
    { when: seatIs('gunner', 'crew'), page: 'aboard' },
  ],
});
