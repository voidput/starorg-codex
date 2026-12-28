/**
 * Pilot essentials: only what a pilot must know and the game's own HUD makes hard to read at a
 * glance (asked for by org pilots, 2026-12): a missile over the whole width, shields and hull,
 * decoys and noise left, heading. Left out on purpose: speed, G and landed (the advanced HUD has
 * them) and every key, so nothing here can be pressed by accident. Power pips, emissions and armor
 * are not in the game's telemetry. The decoy tile is low and wide: its large figures need that shape.
 */
import { builtinDesign, page } from '../_designs.ts';

export default builtinDesign({
  id: 'builtin-design-pilot-essentials',
  name: 'Pilot essentials',
  about: 'Only the must-haves, large: missile warning, shields and hull, decoys and noise, heading. No keys.',
  order: 19,
  made_for: 'touch',
  shape: 'wide',
  look: 'clean',
  sample: 'ship',
  pages: [
    page({
      id: 'pilot',
      name: 'Pilot',
      panels: { threats: 'builtin-threats', ship: 'builtin-shields-large', cm: 'builtin-countermeasures', heading: 'builtin-heading' },
      forms: {
        strip: { threats: [0, 0, 24, 4], ship: [0, 4, 11, 8], cm: [11, 4, 13, 4], heading: [11, 8, 13, 4] },
        wide: { threats: [0, 0, 24, 3], ship: [0, 3, 15, 9], cm: [15, 3, 9, 3], heading: [15, 6, 9, 6] },
        desk: { threats: [0, 0, 24, 3], ship: [0, 3, 14, 9], cm: [14, 3, 10, 3], heading: [14, 6, 10, 6] },
        tall: { threats: [0, 0, 24, 2], ship: [0, 2, 24, 5], cm: [0, 7, 24, 2], heading: [0, 9, 24, 3] },
        column: { threats: [0, 0, 24, 1], ship: [0, 1, 24, 6], cm: [0, 7, 24, 1], heading: [0, 8, 24, 4] },
      },
    }),
  ],
});
