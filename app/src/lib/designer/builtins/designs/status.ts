/**
 * Session and server: is it me, my PC or the server? Connection first, then how the game runs, the
 * alerts large in the middle, the law and the contract last. Nothing to press.
 */
import { builtinDesign, page } from '../_designs.ts';

export default builtinDesign({
  id: 'builtin-design-status',
  name: 'Session and server',
  about: 'Is it you, your PC or the server: connection, frame rate, every alert, the law and your session.',
  order: 75,
  made_for: 'view',
  shape: 'wide',
  look: 'ops',
  sample: 'ship',
  pages: [
    page({
      id: 'status',
      name: 'Session and server',
      panels: {
        link: 'builtin-link',
        perf: 'builtin-performance',
        alerts: 'builtin-alerts-large',
        law: 'builtin-zone',
        session: 'builtin-session',
      },
      forms: {
        strip: { link: [0, 0, 7, 7], law: [0, 7, 7, 5], alerts: [7, 0, 10, 12], perf: [17, 0, 7, 7], session: [17, 7, 7, 5] },
        wide: { link: [0, 0, 12, 5], perf: [12, 0, 12, 5], alerts: [0, 5, 14, 7], law: [14, 5, 10, 3], session: [14, 8, 10, 4] },
        desk: { link: [0, 0, 12, 5], perf: [12, 0, 12, 5], alerts: [0, 5, 14, 7], law: [14, 5, 10, 3], session: [14, 8, 10, 4] },
        tall: { link: [0, 0, 24, 3], perf: [0, 3, 24, 3], alerts: [0, 6, 24, 4], law: [0, 10, 24, 2] },
        column: { link: [0, 0, 24, 3], perf: [0, 3, 24, 3], alerts: [0, 6, 24, 4], law: [0, 10, 24, 1], session: [0, 11, 24, 1] },
      },
    }),
  ],
});
