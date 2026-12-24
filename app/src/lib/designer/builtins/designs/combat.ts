/**
 * Combat, for the pilot: what threatens the ship first, then what holds it off (shields, hull,
 * countermeasures), then the guns and the few actions of a fight at the edge a hand reaches.
 */
import { builtinDesign, page } from '../_designs.ts';

export default builtinDesign({
  id: 'builtin-design-combat',
  name: 'Combat',
  about: 'Threats first, then shields, hull and countermeasures, guns and the actions of a fight.',
  order: 25,
  made_for: 'touch',
  shape: 'strip',
  look: 'ops',
  follow_maker: true,
  sample: 'ship',
  pages: [
    page({
      id: 'combat',
      name: 'Combat',
      panels: {
        threats: 'builtin-threats',
        shields: 'builtin-shields-large',
        hull: 'builtin-hull',
        cm: 'builtin-countermeasures',
        guns: 'builtin-guns',
        actions: 'builtin-combat-actions',
      },
      forms: {
        strip: { threats: [0, 0, 9, 7], cm: [0, 7, 5, 5], hull: [5, 7, 4, 5], shields: [9, 0, 7, 12], guns: [16, 0, 8, 5], actions: [16, 5, 8, 7] },
        wide: { threats: [0, 0, 12, 4], cm: [0, 4, 12, 4], guns: [0, 8, 12, 4], shields: [12, 0, 6, 7], hull: [12, 7, 6, 5], actions: [18, 0, 6, 12] },
        desk: { threats: [0, 0, 12, 4], cm: [0, 4, 12, 4], guns: [0, 8, 12, 4], shields: [12, 0, 6, 7], hull: [12, 7, 6, 5], actions: [18, 0, 6, 12] },
        tall: { threats: [0, 0, 24, 2], shields: [0, 2, 24, 3], cm: [0, 5, 14, 2], hull: [14, 5, 10, 2], guns: [0, 7, 24, 2], actions: [0, 9, 24, 3] },
        column: { threats: [0, 0, 24, 2], shields: [0, 2, 24, 4], cm: [0, 6, 24, 1], hull: [0, 7, 24, 2], guns: [0, 9, 24, 1], actions: [0, 10, 24, 2] },
      },
    }),
  ],
});
