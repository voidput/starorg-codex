/**
 * Pocket: the dashboard for a phone or a tablet held upright. The same pages in the same order and
 * the same page logic, with fewer panels: each page is the one thing the moment is about, large at
 * the top, what is left under it, and the few keys it needs under the thumb.
 */
import { builtinDesign, page } from '../_designs.ts';
import { DASHBOARD_FOLLOW, DASHBOARD_RULES } from '../_dashboard.ts';

export default builtinDesign({
  id: 'builtin-design-dashboard-phone',
  name: 'Pocket',
  about: 'The dashboard for an upright phone or tablet: fewer panels, larger, with the keys under your thumb.',
  order: 15,
  made_for: 'touch',
  shape: 'tall',
  look: 'ops',
  follow_maker: true,
  sample: 'ship',
  pages: [
    page({
      id: 'ship',
      name: 'Ship',
      panels: { flight: 'builtin-flight-large', shields: 'builtin-shields', hull: 'builtin-hull', modes: 'builtin-modes', gear: 'builtin-gear-lights' },
      forms: {
        strip: { flight: [0, 0, 11, 12], shields: [11, 0, 4, 12], hull: [15, 0, 3, 12], modes: [18, 0, 6, 7], gear: [18, 7, 6, 5] },
        wide: { flight: [0, 0, 14, 8], shields: [14, 0, 5, 8], hull: [19, 0, 5, 8], modes: [0, 8, 14, 4], gear: [14, 8, 10, 4] },
        desk: { flight: [0, 0, 14, 8], shields: [14, 0, 10, 4], hull: [14, 4, 10, 4], modes: [0, 8, 14, 4], gear: [14, 8, 10, 4] },
        tall: { flight: [0, 0, 24, 5], shields: [0, 5, 14, 3], hull: [14, 5, 10, 3], modes: [0, 8, 24, 2], gear: [0, 10, 24, 2] },
        column: { flight: [0, 0, 24, 5], shields: [0, 5, 14, 3], hull: [14, 5, 10, 3], modes: [0, 8, 24, 2], gear: [0, 10, 24, 2] },
      },
    }),
    page({
      id: 'combat',
      name: 'Combat',
      panels: { threats: 'builtin-threats', shields: 'builtin-shields-large', ring: 'builtin-shields', cm: 'builtin-countermeasures', hull: 'builtin-hull', actions: 'builtin-combat-actions' },
      forms: {
        strip: { threats: [0, 0, 9, 7], cm: [0, 7, 5, 5], hull: [5, 7, 4, 5], ring: [9, 0, 6, 12], actions: [15, 0, 9, 12] },
        wide: { threats: [0, 0, 11, 6], cm: [0, 6, 6, 6], hull: [6, 6, 5, 6], shields: [11, 0, 7, 12], actions: [18, 0, 6, 12] },
        desk: { threats: [0, 0, 13, 4], cm: [0, 4, 7, 4], hull: [7, 4, 6, 4], shields: [13, 0, 11, 8], actions: [0, 8, 24, 4] },
        tall: { threats: [0, 0, 24, 3], shields: [0, 3, 24, 3], cm: [0, 6, 14, 2], hull: [14, 6, 10, 2], actions: [0, 8, 24, 4] },
        column: { threats: [0, 0, 24, 2], shields: [0, 2, 24, 4], cm: [0, 6, 14, 2], hull: [14, 6, 10, 2], actions: [0, 8, 24, 4] },
      },
    }),
    page({
      id: 'quantum',
      name: 'Quantum',
      panels: { jump: 'builtin-jump-large', check: 'builtin-jump-check' },
      forms: {
        strip: { jump: [0, 0, 14, 12], check: [14, 0, 10, 12] },
        wide: { jump: [0, 0, 14, 12], check: [14, 0, 10, 12] },
        desk: { jump: [0, 0, 24, 7], check: [0, 7, 24, 5] },
        tall: { jump: [0, 0, 24, 7], check: [0, 7, 24, 5] },
        column: { jump: [0, 0, 24, 8], check: [0, 8, 24, 4] },
      },
    }),
    page({
      id: 'mining',
      name: 'Mining',
      panels: { hover: 'builtin-hover', shields: 'builtin-shields', keys: 'builtin-mining-controls' },
      forms: {
        strip: { hover: [0, 0, 8, 12], shields: [8, 0, 5, 12], keys: [13, 0, 11, 12] },
        wide: { hover: [0, 0, 15, 6], shields: [15, 0, 9, 6], keys: [0, 6, 24, 6] },
        desk: { hover: [0, 0, 15, 6], shields: [15, 0, 9, 6], keys: [0, 6, 24, 6] },
        tall: { hover: [0, 0, 24, 4], shields: [0, 4, 24, 3], keys: [0, 7, 24, 5] },
        column: { hover: [0, 0, 24, 4], shields: [0, 4, 24, 4], keys: [0, 8, 24, 4] },
      },
    }),
    page({
      id: 'salvage',
      name: 'Salvage',
      panels: { hover: 'builtin-hover', keys: 'builtin-salvage-controls' },
      forms: {
        strip: { hover: [0, 0, 13, 12], keys: [13, 0, 11, 12] },
        wide: { hover: [0, 0, 10, 12], keys: [10, 0, 14, 12] },
        desk: { hover: [0, 0, 24, 5], keys: [0, 5, 24, 7] },
        tall: { hover: [0, 0, 24, 5], keys: [0, 5, 24, 7] },
        column: { hover: [0, 0, 24, 5], keys: [0, 5, 24, 7] },
      },
    }),
    page({
      id: 'ground',
      name: 'Ground vehicle',
      panels: { drive: 'builtin-drive-large', vehicle: 'builtin-vehicle', lamps: 'builtin-vehicle-lamps' },
      forms: {
        strip: { drive: [0, 0, 12, 12], vehicle: [12, 0, 12, 7], lamps: [12, 7, 12, 5] },
        wide: { drive: [0, 0, 13, 12], vehicle: [13, 0, 11, 7], lamps: [13, 7, 11, 5] },
        desk: { drive: [0, 0, 24, 6], vehicle: [0, 6, 13, 6], lamps: [13, 6, 11, 6] },
        tall: { drive: [0, 0, 24, 6], vehicle: [0, 6, 24, 3], lamps: [0, 9, 24, 3] },
        column: { drive: [0, 0, 24, 5], vehicle: [0, 5, 24, 4], lamps: [0, 9, 24, 3] },
      },
    }),
    page({
      id: 'foot',
      name: 'On foot',
      panels: { vitals: 'builtin-vitals-large', air: 'builtin-air', law: 'builtin-zone', actions: 'builtin-foot-actions' },
      forms: {
        strip: { vitals: [0, 0, 11, 12], air: [11, 0, 6, 6], law: [11, 6, 6, 6], actions: [17, 0, 7, 12] },
        wide: { vitals: [0, 0, 14, 8], air: [14, 0, 10, 4], law: [14, 4, 10, 4], actions: [0, 8, 24, 4] },
        desk: { vitals: [0, 0, 14, 8], air: [14, 0, 10, 4], law: [14, 4, 10, 4], actions: [0, 8, 24, 4] },
        tall: { vitals: [0, 0, 24, 4], air: [0, 4, 24, 2], law: [0, 6, 24, 2], actions: [0, 8, 24, 4] },
        column: { vitals: [0, 0, 24, 5], air: [0, 5, 24, 2], law: [0, 7, 24, 2], actions: [0, 9, 24, 3] },
      },
    }),
  ],
  follow: DASHBOARD_FOLLOW,
  rules: DASHBOARD_RULES,
});
