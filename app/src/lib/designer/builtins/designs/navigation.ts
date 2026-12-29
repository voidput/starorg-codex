/**
 * Navigation: the way to the destination first, the places around you beside it, then what flying
 * there needs. The first two show only where the player allows it (docs/plans/specs/nav-game-overlay.md).
 * Another seat than the pilot's keeps the route, with quantum and fuel for speed and height.
 */
import { builtinDesign, page, seatIs, seatPage } from '../_designs.ts';

const nav = page({
  id: 'nav',
  name: 'Navigation',
  panels: { way: 'builtin-nav-strip', radar: 'builtin-nav-radar', speed: 'builtin-speed', height: 'builtin-altitude' },
  forms: {
    strip: { way: [0, 0, 12, 12], radar: [12, 0, 6, 12], speed: [18, 0, 6, 6], height: [18, 6, 6, 6] },
    wide: { way: [0, 0, 14, 6], radar: [14, 0, 10, 12], speed: [0, 6, 7, 6], height: [7, 6, 7, 6] },
    desk: { way: [0, 0, 14, 6], radar: [14, 0, 10, 12], speed: [0, 6, 7, 6], height: [7, 6, 7, 6] },
    tall: { way: [0, 0, 24, 3], radar: [0, 3, 24, 5], speed: [0, 8, 10, 4], height: [10, 8, 14, 4] },
    column: { way: [0, 0, 24, 3], radar: [0, 3, 24, 5], speed: [0, 8, 10, 4], height: [10, 8, 14, 4] },
  },
});

export default builtinDesign({
  id: 'builtin-design-navigation',
  name: 'Navigation',
  about: 'The way to a place on a planet, and what is around you. Needs the plugin Navigation.',
  order: 32,
  made_for: 'view',
  shape: 'wide',
  look: 'clean',
  sample: 'ship',
  pages: [
    nav,
    // Upright, Quantum takes a row from the radar: in a jump its last line is under the size that reads at four rows.
    seatPage(nav, 'aboard', 'Aboard', { speed: 'builtin-quantum', height: 'builtin-fuel' }, {
      tall: { way: [0, 0, 24, 3], radar: [0, 3, 24, 4], speed: [0, 7, 10, 5], height: [10, 7, 14, 5] },
      column: { way: [0, 0, 24, 3], radar: [0, 3, 24, 4], speed: [0, 7, 10, 5], height: [10, 7, 14, 5] },
    }),
  ],
  rules: [
    { when: seatIs('gunner', 'crew'), page: 'aboard' },
  ],
});
