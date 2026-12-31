/**
 * Landing: to be flown by with the eyes on the pad. The height over the ground is the one large
 * figure, the sink rate, the gear and the speed stand beside it; the gear button is the largest.
 * Another seat than the pilot's gets the ship's state where the pilot's hands go.
 */
import { builtinDesign, page, seatIs, seatPage } from '../_designs.ts';

export const landing = page({
  id: 'landing',
  name: 'Landing',
  panels: { landing: 'builtin-landing', gear: 'builtin-gear-lights', heading: 'builtin-heading', assists: 'builtin-assists', lamps: 'builtin-lamps' },
  forms: {
    strip: { landing: [0, 0, 13, 12], gear: [13, 0, 6, 12], heading: [19, 0, 5, 6], assists: [19, 6, 5, 6] },
    wide: { landing: [0, 0, 16, 7], gear: [16, 0, 8, 7], heading: [0, 7, 6, 5], assists: [6, 7, 6, 5], lamps: [12, 7, 12, 5] },
    desk: { landing: [0, 0, 16, 7], gear: [16, 0, 8, 7], heading: [0, 7, 6, 5], assists: [6, 7, 6, 5], lamps: [12, 7, 12, 5] },
    tall: { landing: [0, 0, 24, 5], gear: [0, 5, 24, 2], heading: [0, 7, 12, 3], assists: [12, 7, 12, 3], lamps: [0, 10, 24, 2] },
    column: { landing: [0, 0, 24, 4], gear: [0, 4, 24, 2], heading: [0, 6, 24, 3], assists: [0, 9, 24, 1], lamps: [0, 10, 24, 2] },
  },
});

export default builtinDesign({
  id: 'builtin-design-landing',
  name: 'Landing',
  about: 'Height over the ground, sink rate, gear and speed large; heading, assists and the gear button.',
  order: 35,
  made_for: 'touch',
  shape: 'wide',
  look: 'clean',
  sample: 'ship',
  pages: [
    landing,
    seatPage(landing, 'aboard', 'Aboard', { landing: 'builtin-shields-large', gear: 'builtin-threats', heading: 'builtin-fuel', assists: 'builtin-zone' }),
  ],
  rules: [
    { when: seatIs('gunner', 'crew'), page: 'aboard' },
  ],
});
