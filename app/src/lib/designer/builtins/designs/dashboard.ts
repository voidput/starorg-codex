/**
 * The full dashboard: one screen that turns to what you are doing, for the second monitor or the
 * strip under it. Over every page runs one line for the worst warning, empty while all is well; under
 * it what the moment is about, large; then what the ship has left; then the keys; then the compact
 * rows (you, the contract, notes; in that order of worth). Beside the warning line the place, and on the Quantum page
 * the climb height: this PC's own windows only (panels/pc.ts), so not in the upright arrangement, which phones use. The mode keys and the switches get four rows each on the strip: a
 * 44 px key and its edge need about 56 px under the panel's head, and a 1920x480 strip has 30 px rows
 * (tests/designerkeyfit.test.ts keeps every key name whole there and on the Live page). So the strip
 * drops the notes, the end of that order. No panel with a title has under three rows on the strip, and one
 * with bars or lamps has four: with two, its body is thinner than its words (2026-12-29). On foot the strip
 * has the actions and the emotes as two upright blocks, their keys 8 px apart, and leaves out More, which
 * the taller arrangements have. scripts/render-display.cjs `pages` measures all of it. A smaller screen drops from the end of that order, never
 * from its front. It takes the look of the ship's maker.
 *
 * Page logic: a gunner's seat, an attack, gear down (the Ship page's flight panel turns to the
 * landing), guns mode, quantum mode, then the usual table (quantum, mining, salvage, ground, ship, on foot).
 */
import { builtinDesign, page } from '../_designs.ts';
import { DASHBOARD_FOLLOW, DASHBOARD_RULES } from '../_dashboard.ts';

export default builtinDesign({
  id: 'builtin-design-dashboard',
  name: 'Full dashboard',
  about: 'Everything on one screen; the page follows you: ship, combat, gunner, quantum, mining, salvage, ground, foot.',
  order: 10,
  made_for: 'touch',
  shape: 'strip',
  look: 'clean',
  sample: 'ship',
  pages: [
    page({
      id: 'ship',
      name: 'Ship',
      panels: { line: 'builtin-alert-line', flight: 'builtin-flight-live', ship: 'builtin-shields-large', fuel: 'builtin-fuel', lamps: 'builtin-lamps', modes: 'builtin-flight-keys', switches: 'builtin-switches', place: 'builtin-place', you: 'builtin-you', contract: 'builtin-contract', notes: 'builtin-ship-notes' },
      forms: {
        strip: { line: [0, 0, 10, 1], place: [10, 0, 7, 1], flight: [0, 1, 12, 7], lamps: [0, 8, 8, 4], you: [8, 8, 4, 4], ship: [12, 1, 5, 7], fuel: [12, 8, 5, 4], modes: [17, 0, 7, 4], switches: [17, 4, 7, 4], contract: [17, 8, 7, 4] },
        wide: { line: [0, 0, 14, 1], place: [14, 0, 10, 1], flight: [0, 1, 13, 6], ship: [13, 1, 6, 6], fuel: [13, 7, 6, 3], lamps: [0, 7, 13, 3], modes: [19, 1, 5, 6], switches: [19, 7, 5, 5], you: [0, 10, 6, 2], notes: [6, 10, 7, 2], contract: [13, 10, 6, 2] },
        desk: { line: [0, 0, 14, 1], place: [14, 0, 10, 1], flight: [0, 1, 13, 6], ship: [13, 1, 11, 5], fuel: [0, 7, 13, 2], lamps: [0, 9, 13, 3], modes: [13, 6, 11, 3], switches: [13, 9, 11, 3] },
        tall: { line: [0, 0, 24, 1], flight: [0, 1, 24, 4], ship: [0, 5, 14, 2], fuel: [14, 5, 10, 2], lamps: [0, 7, 24, 2], modes: [0, 9, 24, 3] },
        column: { line: [0, 0, 24, 1], flight: [0, 1, 24, 3], ship: [0, 4, 14, 2], fuel: [14, 4, 10, 2], lamps: [0, 6, 24, 1], modes: [0, 7, 24, 1], switches: [0, 8, 24, 1], you: [0, 9, 14, 1], place: [14, 9, 10, 1], notes: [0, 10, 24, 1], contract: [0, 11, 24, 1] },
      },
    }),
    page({
      id: 'combat',
      name: 'Combat',
      panels: { threats: 'builtin-threats', ship: 'builtin-shields-large', guns: 'builtin-guns', cm: 'builtin-countermeasures', actions: 'builtin-combat-actions', speed: 'builtin-speed', you: 'builtin-you' },
      forms: {
        strip: { threats: [0, 0, 11, 3], ship: [11, 0, 7, 8], guns: [0, 3, 11, 3], cm: [0, 6, 6, 6], actions: [18, 0, 6, 12], speed: [6, 6, 5, 6], you: [11, 8, 7, 4] },
        wide: { threats: [0, 0, 14, 3], ship: [14, 0, 10, 4], guns: [0, 3, 14, 4], cm: [0, 7, 7, 5], actions: [14, 4, 10, 6], speed: [7, 7, 7, 5], you: [14, 10, 10, 2] },
        desk: { threats: [0, 0, 13, 3], ship: [13, 0, 11, 6], guns: [0, 3, 13, 3], cm: [0, 6, 13, 3], actions: [13, 6, 11, 6], speed: [0, 9, 13, 3] },
        tall: { threats: [0, 0, 24, 2], ship: [0, 2, 24, 3], guns: [0, 5, 24, 2], cm: [0, 7, 24, 2], actions: [0, 9, 24, 3] },
        column: { threats: [0, 0, 24, 1], ship: [0, 1, 24, 3], guns: [0, 4, 24, 1], cm: [0, 5, 24, 1], actions: [0, 6, 24, 4], speed: [0, 10, 24, 1], you: [0, 11, 24, 1] },
      },
    }),
    page({
      id: 'gunner',
      name: 'Gunner',
      // Where the guns have a tall place, the lower half names them: four short words do not fill it.
      panels: { threats: 'builtin-threats', guns: 'builtin-guns', defence: 'builtin-defence', actions: 'builtin-gunner-actions', you: 'builtin-you', gunlist: 'builtin-gun-list' },
      forms: {
        strip: { threats: [0, 0, 10, 4], guns: [0, 4, 10, 4], gunlist: [0, 8, 10, 4], defence: [10, 0, 8, 8], actions: [18, 0, 6, 12], you: [10, 8, 8, 4] },
        wide: { threats: [0, 0, 14, 3], guns: [0, 3, 14, 3], gunlist: [0, 6, 14, 3], defence: [14, 0, 10, 6], actions: [14, 6, 10, 6], you: [0, 9, 14, 3] },
        desk: { threats: [0, 0, 13, 3], guns: [0, 3, 13, 3], gunlist: [0, 6, 13, 3], defence: [13, 0, 11, 6], actions: [13, 6, 11, 6], you: [0, 9, 13, 3] },
        tall: { threats: [0, 0, 24, 2], guns: [0, 2, 24, 3], defence: [0, 5, 24, 4], actions: [0, 9, 24, 3] },
        column: { threats: [0, 0, 24, 1], guns: [0, 1, 24, 3], defence: [0, 4, 24, 4], actions: [0, 8, 24, 3], you: [0, 11, 24, 1] },
      },
    }),
    page({
      id: 'quantum',
      name: 'Quantum',
      panels: { line: 'builtin-alert-line', jump: 'builtin-jump-large', check: 'builtin-jump-check', ship: 'builtin-shields-large', climb: 'builtin-qt-climb', place: 'builtin-place', you: 'builtin-you' },
      forms: {
        strip: { line: [0, 0, 14, 1], place: [14, 0, 10, 1], jump: [0, 1, 12, 7], climb: [0, 8, 6, 4], you: [6, 8, 6, 4], check: [12, 1, 7, 11], ship: [19, 1, 5, 11] },
        wide: { line: [0, 0, 14, 1], place: [14, 0, 10, 1], jump: [0, 1, 14, 9], check: [14, 1, 10, 5], climb: [14, 6, 10, 2], ship: [14, 8, 10, 4], you: [0, 10, 14, 2] },
        desk: { line: [0, 0, 14, 1], place: [14, 0, 10, 1], jump: [0, 1, 24, 5], check: [0, 6, 13, 6], ship: [13, 6, 11, 4], climb: [13, 10, 11, 2] },
        tall: { line: [0, 0, 24, 1], jump: [0, 1, 24, 4], check: [0, 5, 24, 4], ship: [0, 9, 24, 3] },
        column: { line: [0, 0, 24, 1], jump: [0, 1, 24, 4], climb: [0, 5, 14, 1], place: [14, 5, 10, 1], check: [0, 6, 24, 3], ship: [0, 9, 24, 2], you: [0, 11, 24, 1] },
      },
    }),
    page({
      id: 'mining',
      name: 'Mining controls',
      panels: { line: 'builtin-alert-line', hover: 'builtin-hover', keys: 'builtin-mining-controls', ship: 'builtin-shields-large', fuel: 'builtin-fuel', you: 'builtin-you', refinery: 'builtin-refinery' },
      forms: {
        strip: { line: [0, 0, 24, 1], hover: [0, 1, 7, 7], keys: [13, 1, 11, 8], ship: [7, 1, 6, 7], fuel: [0, 8, 7, 4], you: [7, 8, 6, 4], refinery: [13, 9, 11, 3] },
        wide: { line: [0, 0, 24, 1], hover: [0, 1, 10, 5], keys: [0, 6, 18, 6], ship: [10, 1, 8, 5], fuel: [18, 1, 6, 2], you: [18, 3, 6, 3], refinery: [18, 6, 6, 6] },
        desk: { line: [0, 0, 24, 1], hover: [0, 1, 13, 5], keys: [0, 6, 24, 6], ship: [13, 1, 11, 5] },
        tall: { line: [0, 0, 24, 1], hover: [0, 1, 24, 3], keys: [0, 4, 24, 5], ship: [0, 9, 24, 3] },
        column: { line: [0, 0, 24, 1], hover: [0, 1, 24, 2], keys: [0, 3, 24, 4], ship: [0, 7, 24, 2], fuel: [0, 9, 24, 1], you: [0, 10, 24, 1], refinery: [0, 11, 24, 1] },
      },
    }),
    page({
      id: 'salvage',
      name: 'Salvage',
      panels: { line: 'builtin-alert-line', hover: 'builtin-hover', keys: 'builtin-salvage-controls', ship: 'builtin-shields-large', fuel: 'builtin-fuel', you: 'builtin-you' },
      forms: {
        strip: { line: [0, 0, 24, 1], hover: [0, 1, 7, 7], keys: [13, 1, 11, 11], ship: [7, 1, 6, 7], fuel: [0, 8, 7, 4], you: [7, 8, 6, 4] },
        wide: { line: [0, 0, 24, 1], hover: [0, 1, 10, 5], keys: [0, 6, 24, 6], ship: [10, 1, 8, 5], fuel: [18, 1, 6, 2], you: [18, 3, 6, 3] },
        desk: { line: [0, 0, 24, 1], hover: [0, 1, 13, 5], keys: [0, 6, 24, 6], ship: [13, 1, 11, 5] },
        tall: { line: [0, 0, 24, 1], hover: [0, 1, 24, 3], keys: [0, 4, 24, 5], ship: [0, 9, 24, 3] },
        column: { line: [0, 0, 24, 1], hover: [0, 1, 24, 2], keys: [0, 3, 24, 5], ship: [0, 8, 24, 2], fuel: [0, 10, 24, 1], you: [0, 11, 24, 1] },
      },
    }),
    page({
      id: 'ground',
      name: 'Ground vehicle',
      panels: { line: 'builtin-alert-line', drive: 'builtin-drive-large', vehicle: 'builtin-vehicle', air: 'builtin-air', lamps: 'builtin-vehicle-lamps', you: 'builtin-you' },
      forms: {
        strip: { line: [0, 0, 24, 1], drive: [0, 1, 10, 11], vehicle: [10, 1, 8, 6], air: [18, 1, 6, 6], lamps: [10, 7, 8, 5], you: [18, 7, 6, 5] },
        wide: { line: [0, 0, 24, 1], drive: [0, 1, 13, 7], vehicle: [13, 1, 11, 5], air: [13, 6, 11, 3], lamps: [0, 8, 13, 4], you: [13, 9, 11, 3] },
        desk: { line: [0, 0, 24, 1], drive: [0, 1, 13, 7], vehicle: [13, 1, 11, 5], air: [13, 6, 11, 3], lamps: [0, 8, 13, 4], you: [13, 9, 11, 3] },
        tall: { line: [0, 0, 24, 1], drive: [0, 1, 24, 4], vehicle: [0, 5, 24, 3], air: [0, 8, 24, 2], lamps: [0, 10, 24, 2] },
        column: { line: [0, 0, 24, 1], drive: [0, 1, 24, 4], vehicle: [0, 5, 24, 2], air: [0, 7, 24, 1], lamps: [0, 8, 24, 2], you: [0, 10, 24, 2] },
      },
    }),
    page({
      id: 'foot',
      name: 'On foot',
      panels: { line: 'builtin-alert-line', vitals: 'builtin-vitals-large', actions: 'builtin-foot-actions', air: 'builtin-air', law: 'builtin-zone', contract: 'builtin-contract', warn: 'builtin-body-warnings', emotes: 'builtin-emotes', more: 'builtin-foot-more' },
      forms: {
        strip: { line: [0, 0, 24, 1], vitals: [0, 1, 7, 7], actions: [7, 1, 5, 11], emotes: [12, 1, 6, 11], air: [18, 1, 6, 4], law: [18, 5, 6, 3], contract: [18, 8, 6, 4], warn: [0, 8, 7, 4] },
        wide: { line: [0, 0, 24, 1], vitals: [0, 1, 13, 5], actions: [13, 1, 11, 5], air: [0, 8, 13, 2], law: [0, 10, 6, 2], contract: [6, 10, 7, 2], warn: [0, 6, 13, 2], emotes: [13, 6, 11, 4], more: [13, 10, 11, 2] },
        desk: { line: [0, 0, 24, 1], vitals: [0, 1, 13, 6], actions: [13, 1, 11, 6], air: [0, 7, 13, 2], law: [13, 7, 11, 2], contract: [13, 9, 11, 3], warn: [0, 9, 13, 3] },
        tall: { line: [0, 0, 24, 1], vitals: [0, 1, 24, 3], actions: [0, 4, 24, 4], air: [0, 8, 24, 2], law: [0, 10, 24, 2] },
        column: { line: [0, 0, 24, 1], vitals: [0, 1, 24, 3], actions: [0, 4, 24, 2], air: [0, 6, 24, 1], law: [0, 7, 24, 1], contract: [0, 8, 24, 1], warn: [0, 9, 24, 1], emotes: [0, 10, 24, 1], more: [0, 11, 24, 1] },
      },
    }),
    page({
      id: 'passenger',
      name: 'Passenger',
      panels: { jump: 'builtin-jump-view', ship: 'builtin-shields-large', threats: 'builtin-threats', fuel: 'builtin-fuel', contract: 'builtin-contract', you: 'builtin-you' },
      forms: {
        strip: { jump: [0, 0, 10, 12], ship: [10, 0, 7, 8], fuel: [10, 8, 7, 4], threats: [17, 0, 7, 4], contract: [17, 4, 7, 4], you: [17, 8, 7, 4] },
        wide: { jump: [0, 0, 14, 9], ship: [14, 0, 10, 6], fuel: [14, 6, 10, 3], threats: [0, 9, 14, 3], contract: [14, 9, 10, 3] },
        desk: { jump: [0, 0, 13, 9], ship: [13, 0, 11, 6], fuel: [13, 6, 11, 3], threats: [0, 9, 13, 3], contract: [13, 9, 11, 3] },
        tall: { jump: [0, 0, 24, 5], ship: [0, 5, 14, 3], fuel: [14, 5, 10, 3], threats: [0, 8, 24, 2], contract: [0, 10, 24, 2] },
        column: { jump: [0, 0, 24, 4], ship: [0, 4, 24, 3], threats: [0, 7, 24, 1], fuel: [0, 8, 24, 2], contract: [0, 10, 24, 1], you: [0, 11, 24, 1] },
      },
    }),
  ],
  follow: DASHBOARD_FOLLOW,
  rules: DASHBOARD_RULES,
});
