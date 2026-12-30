/**
 * Pocket: the dashboard for a phone or a tablet held upright. The same pages in the same order and
 * the same page logic, with fewer panels: each page is the one thing the moment is about, large at
 * the top, what is left under it, the few keys it needs, and page keys under the thumb.
 */
import { builtinDesign, page } from '../_designs.ts';
import { DASHBOARD_FOLLOW, DASHBOARD_RULES } from '../_dashboard.ts';

export default builtinDesign({
  id: 'builtin-design-dashboard-phone',
  name: 'Pocket',
  about: 'The dashboard for an upright phone or tablet: fewer panels, larger, with the keys under your thumb.',
  order: 18,
  made_for: 'touch',
  shape: 'tall',
  look: 'clean',
  sample: 'ship',
  pages: [
    page({
      id: 'ship',
      name: 'Ship',
      panels: { line: 'builtin-alert-line', flight: 'builtin-flight-live', ship: 'builtin-shields-large', fuel: 'builtin-fuel', modes: 'builtin-flight-keys', you: 'builtin-you', notes: 'builtin-ship-notes', contract: 'builtin-contract', pages: 'builtin-page-keys' },
      forms: {
        strip: { line: [0, 0, 24, 1], flight: [0, 1, 11, 11], ship: [11, 1, 7, 7], fuel: [11, 8, 7, 4], modes: [18, 1, 6, 11] },
        wide: { line: [0, 0, 24, 1], flight: [0, 1, 13, 7], ship: [13, 1, 11, 5], fuel: [0, 8, 13, 2], modes: [13, 6, 11, 6], you: [0, 10, 13, 2] },
        desk: { line: [0, 0, 24, 1], flight: [0, 1, 13, 7], ship: [13, 1, 11, 5], fuel: [0, 8, 13, 2], modes: [13, 6, 11, 6], you: [0, 10, 13, 2] },
        tall: { line: [0, 0, 24, 1], flight: [0, 1, 24, 4], ship: [0, 5, 14, 2], fuel: [14, 5, 10, 2], modes: [0, 7, 24, 2], you: [0, 9, 24, 2], pages: [0, 11, 24, 1] },
        column: { line: [0, 0, 24, 1], flight: [0, 1, 24, 3], ship: [0, 4, 14, 2], fuel: [14, 4, 10, 2], modes: [0, 6, 24, 2], you: [0, 8, 24, 1], notes: [0, 9, 24, 1], contract: [0, 10, 24, 1], pages: [0, 11, 24, 1] },
      },
    }),
    page({
      id: 'combat',
      name: 'Combat',
      panels: { threats: 'builtin-threats', ship: 'builtin-shields-large', cm: 'builtin-countermeasures', actions: 'builtin-combat-actions', guns: 'builtin-guns', you: 'builtin-you', pages: 'builtin-page-keys' },
      forms: {
        strip: { threats: [0, 0, 9, 6], ship: [9, 0, 7, 12], cm: [0, 6, 9, 6], actions: [16, 0, 8, 12] },
        wide: { threats: [0, 0, 14, 4], ship: [14, 0, 10, 6], cm: [0, 4, 14, 4], actions: [14, 6, 10, 6], guns: [0, 8, 14, 4] },
        desk: { threats: [0, 0, 13, 4], ship: [13, 0, 11, 6], cm: [0, 4, 13, 4], actions: [13, 6, 11, 6], guns: [0, 8, 13, 4] },
        tall: { threats: [0, 0, 24, 2], ship: [0, 2, 24, 3], cm: [0, 5, 24, 2], actions: [0, 7, 24, 4], pages: [0, 11, 24, 1] },
        column: { threats: [0, 0, 24, 1], ship: [0, 1, 24, 3], cm: [0, 4, 24, 1], actions: [0, 5, 24, 4], guns: [0, 9, 24, 1], you: [0, 10, 24, 1], pages: [0, 11, 24, 1] },
      },
    }),
    page({
      id: 'gunner',
      name: 'Gunner',
      // Where the guns have a tall place, the lower half names them: four short words do not fill it.
      panels: { threats: 'builtin-threats', guns: 'builtin-guns', defence: 'builtin-defence', actions: 'builtin-gunner-actions', you: 'builtin-you', gunlist: 'builtin-gun-list', pages: 'builtin-page-keys' },
      forms: {
        strip: { threats: [0, 0, 9, 4], guns: [0, 4, 9, 3], gunlist: [0, 7, 9, 3], you: [0, 10, 9, 2], defence: [9, 0, 7, 12], actions: [16, 0, 8, 12] },
        wide: { threats: [0, 0, 13, 4], guns: [0, 4, 13, 3], gunlist: [0, 7, 13, 3], you: [0, 10, 13, 2], defence: [13, 0, 11, 6], actions: [13, 6, 11, 6] },
        desk: { threats: [0, 0, 13, 4], guns: [0, 4, 13, 3], gunlist: [0, 7, 13, 3], you: [0, 10, 13, 2], defence: [13, 0, 11, 6], actions: [13, 6, 11, 6] },
        tall: { threats: [0, 0, 24, 2], guns: [0, 2, 24, 2], defence: [0, 4, 24, 4], actions: [0, 8, 24, 3], pages: [0, 11, 24, 1] },
        column: { threats: [0, 0, 24, 1], guns: [0, 1, 24, 3], defence: [0, 4, 24, 3], actions: [0, 7, 24, 3], you: [0, 10, 24, 1], pages: [0, 11, 24, 1] },
      },
    }),
    page({
      id: 'quantum',
      name: 'Quantum',
      panels: { line: 'builtin-alert-line', jump: 'builtin-jump-large', check: 'builtin-jump-check', you: 'builtin-you', pages: 'builtin-page-keys' },
      forms: {
        // The checks at seven rows keep their keys square; your vitals have the rest (eleven rows squeezed the keys to strips).
        strip: { line: [0, 0, 24, 1], jump: [0, 1, 14, 11], check: [14, 1, 10, 7], you: [14, 8, 10, 4] },
        wide: { line: [0, 0, 24, 1], jump: [0, 1, 14, 11], check: [14, 1, 10, 7], you: [14, 8, 10, 4] },
        desk: { line: [0, 0, 24, 1], jump: [0, 1, 24, 6], check: [0, 7, 24, 5] },
        tall: { line: [0, 0, 24, 1], jump: [0, 1, 24, 5], check: [0, 6, 24, 5], pages: [0, 11, 24, 1] },
        column: { line: [0, 0, 24, 1], jump: [0, 1, 24, 5], check: [0, 6, 24, 4], you: [0, 10, 24, 1], pages: [0, 11, 24, 1] },
      },
    }),
    page({
      id: 'mining',
      name: 'Mining controls',
      panels: { line: 'builtin-alert-line', hover: 'builtin-hover', keys: 'builtin-mining-controls', ship: 'builtin-shields-large', you: 'builtin-you', pages: 'builtin-page-keys' },
      forms: {
        strip: { line: [0, 0, 24, 1], hover: [0, 1, 8, 11], keys: [8, 1, 16, 11] },
        wide: { line: [0, 0, 24, 1], hover: [0, 1, 13, 5], keys: [0, 6, 24, 6], ship: [13, 1, 11, 5] },
        desk: { line: [0, 0, 24, 1], hover: [0, 1, 13, 5], keys: [0, 6, 24, 6], ship: [13, 1, 11, 5] },
        tall: { line: [0, 0, 24, 1], hover: [0, 1, 24, 4], keys: [0, 5, 24, 6], pages: [0, 11, 24, 1] },
        column: { line: [0, 0, 24, 1], hover: [0, 1, 24, 3], keys: [0, 4, 24, 4], ship: [0, 8, 24, 2], you: [0, 10, 24, 1], pages: [0, 11, 24, 1] },
      },
    }),
    page({
      id: 'salvage',
      name: 'Salvage',
      panels: { line: 'builtin-alert-line', hover: 'builtin-hover', keys: 'builtin-salvage-controls', ship: 'builtin-shields-large', you: 'builtin-you', pages: 'builtin-page-keys' },
      forms: {
        strip: { line: [0, 0, 24, 1], hover: [0, 1, 8, 11], keys: [8, 1, 16, 11] },
        wide: { line: [0, 0, 24, 1], hover: [0, 1, 13, 5], keys: [0, 6, 24, 6], ship: [13, 1, 11, 5] },
        desk: { line: [0, 0, 24, 1], hover: [0, 1, 13, 5], keys: [0, 6, 24, 6], ship: [13, 1, 11, 5] },
        tall: { line: [0, 0, 24, 1], hover: [0, 1, 24, 4], keys: [0, 5, 24, 6], pages: [0, 11, 24, 1] },
        column: { line: [0, 0, 24, 1], hover: [0, 1, 24, 3], keys: [0, 4, 24, 4], ship: [0, 8, 24, 2], you: [0, 10, 24, 1], pages: [0, 11, 24, 1] },
      },
    }),
    page({
      id: 'ground',
      name: 'Ground vehicle',
      panels: { line: 'builtin-alert-line', drive: 'builtin-drive-large', vehicle: 'builtin-vehicle', air: 'builtin-air', lamps: 'builtin-vehicle-lamps', you: 'builtin-you', pages: 'builtin-page-keys' },
      forms: {
        strip: { line: [0, 0, 24, 1], drive: [0, 1, 12, 11], vehicle: [12, 1, 12, 6], air: [12, 7, 12, 5] },
        wide: { line: [0, 0, 24, 1], drive: [0, 1, 13, 8], vehicle: [13, 1, 11, 5], air: [13, 6, 11, 3], lamps: [13, 9, 11, 3], you: [0, 9, 13, 3] },
        desk: { line: [0, 0, 24, 1], drive: [0, 1, 13, 8], vehicle: [13, 1, 11, 5], air: [13, 6, 11, 3], lamps: [13, 9, 11, 3], you: [0, 9, 13, 3] },
        tall: { line: [0, 0, 24, 1], drive: [0, 1, 24, 5], vehicle: [0, 6, 24, 3], air: [0, 9, 24, 2], pages: [0, 11, 24, 1] },
        column: { line: [0, 0, 24, 1], drive: [0, 1, 24, 4], vehicle: [0, 5, 24, 2], air: [0, 7, 24, 1], lamps: [0, 8, 24, 2], you: [0, 10, 24, 1], pages: [0, 11, 24, 1] },
      },
    }),
    page({
      id: 'foot',
      name: 'On foot',
      panels: { line: 'builtin-alert-line', vitals: 'builtin-vitals-large', actions: 'builtin-foot-actions', air: 'builtin-air', law: 'builtin-zone', contract: 'builtin-contract', emotes: 'builtin-emotes', pages: 'builtin-page-keys' },
      forms: {
        strip: { line: [0, 0, 24, 1], vitals: [0, 1, 10, 11], actions: [10, 1, 8, 11], air: [18, 1, 6, 6], law: [18, 7, 6, 5] },
        wide: { line: [0, 0, 24, 1], vitals: [0, 1, 12, 8], actions: [12, 1, 12, 5], air: [12, 6, 12, 3], law: [0, 9, 12, 3], contract: [12, 9, 12, 3] },
        desk: { line: [0, 0, 24, 1], vitals: [0, 1, 12, 8], actions: [12, 1, 12, 5], air: [12, 6, 12, 3], law: [0, 9, 12, 3], contract: [12, 9, 12, 3] },
        tall: { line: [0, 0, 24, 1], vitals: [0, 1, 24, 4], actions: [0, 5, 24, 4], air: [0, 9, 24, 2], pages: [0, 11, 24, 1] },
        column: { line: [0, 0, 24, 1], vitals: [0, 1, 24, 3], actions: [0, 4, 24, 3], air: [0, 7, 24, 1], law: [0, 8, 24, 1], contract: [0, 9, 24, 1], emotes: [0, 10, 24, 1], pages: [0, 11, 24, 1] },
      },
    }),
    page({
      id: 'passenger',
      name: 'Passenger',
      panels: { jump: 'builtin-jump-view', ship: 'builtin-shields-large', threats: 'builtin-threats', fuel: 'builtin-fuel', contract: 'builtin-contract', you: 'builtin-you', pages: 'builtin-page-keys' },
      forms: {
        strip: { jump: [0, 0, 10, 12], ship: [10, 0, 7, 8], fuel: [10, 8, 7, 4], threats: [17, 0, 7, 6], contract: [17, 6, 7, 6] },
        wide: { jump: [0, 0, 13, 8], ship: [13, 0, 11, 6], fuel: [13, 6, 11, 3], threats: [0, 8, 13, 4], contract: [13, 9, 11, 3] },
        desk: { jump: [0, 0, 13, 8], ship: [13, 0, 11, 6], fuel: [13, 6, 11, 3], threats: [0, 8, 13, 4], contract: [13, 9, 11, 3] },
        tall: { jump: [0, 0, 24, 4], ship: [0, 4, 24, 2], threats: [0, 6, 24, 1], fuel: [0, 7, 24, 2], contract: [0, 9, 24, 2], pages: [0, 11, 24, 1] },
        column: { jump: [0, 0, 24, 4], ship: [0, 4, 24, 3], threats: [0, 7, 24, 1], fuel: [0, 8, 24, 1], contract: [0, 9, 24, 1], you: [0, 10, 24, 1], pages: [0, 11, 24, 1] },
      },
    }),
  ],
  follow: DASHBOARD_FOLLOW,
  rules: DASHBOARD_RULES,
});
