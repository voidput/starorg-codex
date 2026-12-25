/**
 * Session and server: is it me, my PC or the server? Connection first, then how the game runs, the
 * alerts large in the middle, the law and the contract last. Nothing to press.
 */
import { builtinDesign, page } from '../_designs.ts';

export default builtinDesign({
  id: 'builtin-design-status',
  name: 'Session and server',
  about: 'Is it you, your PC or the server: connection, frame rate, every alert, the clocks and the law.',
  order: 75,
  made_for: 'view',
  shape: 'wide',
  look: 'night',
  sample: 'ship',
  pages: [
    page({
      id: 'status',
      name: 'Session and server',
      panels: { link: 'builtin-link', perf: 'builtin-performance', alerts: 'builtin-alerts-large', clocks: 'builtin-clocks', law: 'builtin-zone' },
      forms: {
        strip: { link: [0, 0, 7, 12], perf: [7, 0, 7, 8], alerts: [14, 0, 10, 12], clocks: [7, 8, 7, 4] },
        wide: { link: [0, 0, 12, 5], perf: [12, 0, 12, 5], alerts: [0, 5, 15, 7], clocks: [15, 5, 9, 4], law: [15, 9, 9, 3] },
        desk: { link: [0, 0, 12, 5], perf: [12, 0, 12, 5], alerts: [0, 5, 15, 7], clocks: [15, 5, 9, 4], law: [15, 9, 9, 3] },
        tall: { link: [0, 0, 24, 3], perf: [0, 3, 24, 3], alerts: [0, 6, 24, 4], clocks: [0, 10, 24, 2] },
        column: { link: [0, 0, 24, 3], perf: [0, 3, 24, 3], alerts: [0, 6, 24, 4], clocks: [0, 10, 24, 1], law: [0, 11, 24, 1] },
      },
    }),
  ],
});
