/**
 * Mining and salvage: a page each, picked by the operator mode. How the ship hangs over the rock and
 * the buttons lead; shields, hull and fuel beside them, since a rock can blow up. The game sends
 * nothing about the laser or the rock.
 */
import { builtinDesign, page } from '../_designs.ts';

export default builtinDesign({
  id: 'builtin-design-mining',
  name: 'Mining',
  about: 'Height, drift and the mining buttons; shields, hull and fuel beside them. A page for salvage too.',
  order: 50,
  made_for: 'touch',
  shape: 'wide',
  look: 'ops',
  follow_maker: true,
  sample: 'mining',
  pages: [
    page({
      id: 'mining',
      name: 'Mining',
      panels: { hover: 'builtin-hover', keys: 'builtin-mining-controls', shields: 'builtin-shields', hull: 'builtin-hull', fuel: 'builtin-fuel', refinery: 'builtin-refinery' },
      forms: {
        strip: { hover: [0, 0, 5, 12], keys: [5, 0, 11, 12], shields: [16, 0, 4, 12], hull: [20, 0, 4, 12] },
        wide: { hover: [0, 0, 10, 6], shields: [10, 0, 5, 6], hull: [15, 0, 4, 6], fuel: [19, 0, 5, 6], keys: [0, 6, 17, 6], refinery: [17, 6, 7, 6] },
        desk: { hover: [0, 0, 11, 7], shields: [11, 0, 6, 7], hull: [17, 0, 7, 4], fuel: [17, 4, 7, 3], keys: [0, 7, 16, 5], refinery: [16, 7, 8, 5] },
        tall: { hover: [0, 0, 24, 4], shields: [0, 4, 12, 3], hull: [12, 4, 12, 3], keys: [0, 7, 24, 5] },
        column: { hover: [0, 0, 24, 3], shields: [0, 3, 14, 3], hull: [14, 3, 10, 3], fuel: [0, 6, 24, 1], refinery: [0, 7, 24, 1], keys: [0, 8, 24, 4] },
      },
    }),
    page({
      id: 'salvage',
      name: 'Salvage',
      panels: { hover: 'builtin-hover', keys: 'builtin-salvage-controls', shields: 'builtin-shields', hull: 'builtin-hull', fuel: 'builtin-fuel' },
      forms: {
        strip: { hover: [0, 0, 5, 12], keys: [5, 0, 11, 12], shields: [16, 0, 4, 12], hull: [20, 0, 4, 12] },
        wide: { keys: [0, 0, 14, 12], hover: [14, 0, 10, 6], shields: [14, 6, 5, 6], hull: [19, 6, 5, 3], fuel: [19, 9, 5, 3] },
        desk: { keys: [0, 6, 24, 6], hover: [0, 0, 11, 6], shields: [11, 0, 6, 6], hull: [17, 0, 7, 3], fuel: [17, 3, 7, 3] },
        tall: { hover: [0, 0, 24, 4], shields: [0, 4, 12, 3], hull: [12, 4, 12, 3], keys: [0, 7, 24, 5] },
        column: { hover: [0, 0, 24, 3], shields: [0, 3, 14, 3], hull: [14, 3, 10, 3], fuel: [0, 6, 24, 1], keys: [0, 7, 24, 5] },
      },
    }),
  ],
  follow: { mining: 'mining', salvage: 'salvage' },
});
