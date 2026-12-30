/**
 * Controls pad: keys for the hand beside the stick, each group with its name: mode, what the seat
 * does, switches, scan and calls. A second page holds what an arrival takes (gear, the request to
 * land, the doors), picked by hand: a page never turns under a finger because the gear moved. On
 * foot it shows the everyday actions. The strip and an upright phone leave the doors to that page.
 * Another seat than the pilot's gets a gunner's keys and the ship's state in place of the pilot's.
 */
import { builtinDesign, page, seatIs, seatPage } from '../_designs.ts';

const ship = page({
  id: 'ship',
  name: 'Ship',
  panels: {
    mode: 'builtin-modes',
    seat: 'builtin-operator-modes',
    switches: 'builtin-switches-large',
    scan: 'builtin-scan-hail',
    doors: 'builtin-doors',
  },
  forms: {
    strip: { mode: [0, 0, 4, 12], seat: [4, 0, 8, 12], switches: [12, 0, 8, 12], scan: [20, 0, 4, 12] },
    wide: { mode: [0, 0, 8, 6], seat: [8, 0, 16, 6], switches: [0, 6, 12, 6], scan: [12, 6, 6, 6], doors: [18, 6, 6, 6] },
    desk: { mode: [0, 0, 8, 4], seat: [8, 0, 16, 4], switches: [0, 4, 12, 8], scan: [12, 4, 6, 8], doors: [18, 4, 6, 8] },
    tall: { mode: [0, 0, 24, 2], seat: [0, 2, 24, 4], switches: [0, 6, 24, 4], scan: [0, 10, 24, 2] },
    column: { mode: [0, 0, 24, 2], seat: [0, 2, 24, 3], switches: [0, 5, 24, 3], scan: [0, 8, 24, 2], doors: [0, 10, 24, 2] },
  },
});

export default builtinDesign({
  id: 'builtin-design-controls-pad',
  name: 'Controls pad',
  about: 'Large keys by group: modes, switches, scan and calls, doors; everyday actions on foot.',
  order: 16,
  made_for: 'touch',
  shape: 'strip',
  look: 'clean',
  sample: 'ship',
  pages: [
    ship,
    seatPage(ship, 'aboard', 'Aboard', { mode: 'builtin-threats', seat: 'builtin-gunner-actions', switches: 'builtin-shields-large', scan: 'builtin-fuel', doors: 'builtin-contract' }),
    page({
      id: 'landing',
      name: 'Landing and doors',
      panels: {
        gear: 'builtin-gear-lights',
        scan: 'builtin-scan-hail',
        doors: 'builtin-doors',
      },
      forms: {
        strip: { gear: [0, 0, 6, 12], scan: [6, 0, 9, 12], doors: [15, 0, 9, 12] },
        wide: { gear: [0, 0, 6, 12], scan: [6, 0, 10, 12], doors: [16, 0, 8, 12] },
        desk: { gear: [0, 0, 24, 4], scan: [0, 4, 12, 8], doors: [12, 4, 12, 8] },
        tall: { gear: [0, 0, 24, 3], scan: [0, 3, 24, 5], doors: [0, 8, 24, 4] },
        column: { gear: [0, 0, 24, 3], scan: [0, 3, 24, 5], doors: [0, 8, 24, 4] },
      },
    }),
    page({
      id: 'foot',
      name: 'On foot',
      panels: {
        vitals: 'builtin-vitals',
        law: 'builtin-zone',
        actions: 'builtin-foot-actions',
        emotes: 'builtin-emotes-all',
      },
      forms: {
        strip: { vitals: [0, 0, 9, 7], law: [0, 7, 9, 5], actions: [9, 0, 15, 6], emotes: [9, 6, 15, 6] },
        wide: { vitals: [0, 0, 8, 6], law: [0, 6, 8, 6], actions: [8, 0, 16, 6], emotes: [8, 6, 16, 6] },
        desk: { vitals: [0, 0, 14, 6], law: [14, 0, 10, 6], actions: [0, 6, 24, 3], emotes: [0, 9, 24, 3] },
        tall: { vitals: [0, 0, 24, 3], law: [0, 3, 24, 2], actions: [0, 5, 24, 4], emotes: [0, 9, 24, 3] },
        column: { vitals: [0, 0, 24, 3], law: [0, 3, 24, 2], actions: [0, 5, 24, 3], emotes: [0, 8, 24, 4] },
      },
    }),
  ],
  rules: [
    { when: seatIs('gunner', 'crew'), page: 'aboard' },
  ],
  follow: { foot: 'foot', ship: 'ship', ground: 'ship', quantum: 'ship', mining: 'ship', salvage: 'ship' },
});
