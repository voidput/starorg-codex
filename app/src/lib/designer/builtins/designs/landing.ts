/**
 * Landing: to be flown by with the eyes on the pad. The height over the ground is the one large
 * figure, the sink rate, the gear and the speed stand beside it; the gear button is the largest.
 */
import { builtinDesign, page } from '../_designs.ts';

export default builtinDesign({
  id: 'builtin-design-landing',
  name: 'Landing',
  about: 'Height over the ground, sink rate, gear and speed large; heading, assists and the gear button.',
  order: 35,
  made_for: 'touch',
  shape: 'wide',
  look: 'ops',
  follow_maker: true,
  sample: 'ship',
  pages: [
    page({
      id: 'landing',
      name: 'Landing',
      panels: { landing: 'builtin-landing', heading: 'builtin-heading', assists: 'builtin-assists', gear: 'builtin-gear-lights', lamps: 'builtin-lamps', boost: 'builtin-boost' },
      forms: {
        strip: { landing: [0, 0, 12, 12], heading: [12, 0, 5, 12], assists: [17, 0, 7, 5], gear: [17, 5, 7, 7] },
        wide: { landing: [0, 0, 16, 7], heading: [16, 0, 8, 7], assists: [0, 7, 8, 5], boost: [8, 7, 7, 5], gear: [15, 7, 9, 5] },
        desk: { landing: [0, 0, 16, 8], heading: [16, 0, 8, 5], assists: [16, 5, 8, 3], boost: [0, 8, 8, 4], gear: [8, 8, 16, 4] },
        tall: { landing: [0, 0, 24, 5], heading: [0, 5, 12, 3], assists: [12, 5, 12, 3], lamps: [0, 8, 24, 2], gear: [0, 10, 24, 2] },
        column: { landing: [0, 0, 24, 4], heading: [0, 4, 24, 3], assists: [0, 7, 24, 1], lamps: [0, 8, 24, 1], boost: [0, 9, 24, 1], gear: [0, 10, 24, 2] },
      },
    }),
  ],
});
