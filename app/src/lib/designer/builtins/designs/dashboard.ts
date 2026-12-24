/**
 * The full dashboard: one screen that turns to what you are doing, for the second monitor or the
 * strip under it. The order is the same on every page: what the moment is about first (speed, the
 * threat, the jump, the rock, the body), what the ship has left beside it, warnings and the keys
 * where the hand comes from. It takes the look of the ship's maker.
 *
 * Page logic: an attack shows Combat at once, gear down holds the Ship page for the landing, guns
 * mode shows Combat, then the usual table (quantum, mining, salvage, ground, ship, on foot).
 */
import { builtinDesign, page } from '../_designs.ts';
import { DASHBOARD_FOLLOW, DASHBOARD_RULES } from '../_dashboard.ts';

export default builtinDesign({
  id: 'builtin-design-dashboard',
  name: 'Full dashboard',
  about: 'Everything on one screen; the page follows you: ship, combat, quantum, mining, salvage, ground, on foot.',
  order: 10,
  made_for: 'touch',
  shape: 'strip',
  look: 'ops',
  follow_maker: true,
  sample: 'ship',
  pages: [
    page({
      id: 'ship',
      name: 'Ship',
      panels: {
        flight: 'builtin-flight-large',
        shields: 'builtin-shields',
        hull: 'builtin-hull',
        fuel: 'builtin-fuel',
        lamps: 'builtin-lamps',
        modes: 'builtin-modes',
        switches: 'builtin-switches-large',
      },
      forms: {
        strip: { flight: [0, 0, 10, 7], lamps: [0, 7, 10, 5], shields: [10, 0, 4, 6], hull: [14, 0, 3, 6], modes: [10, 6, 7, 6], switches: [17, 0, 7, 9], fuel: [17, 9, 7, 3] },
        wide: { flight: [0, 0, 13, 5], shields: [13, 0, 6, 6], hull: [19, 0, 5, 6], lamps: [0, 5, 13, 3], modes: [0, 8, 8, 4], fuel: [8, 8, 5, 4], switches: [13, 6, 11, 6] },
        desk: { flight: [0, 0, 12, 5], shields: [12, 0, 7, 6], hull: [19, 0, 5, 6], lamps: [0, 5, 12, 3], modes: [0, 8, 8, 4], fuel: [8, 8, 4, 4], switches: [12, 6, 12, 6] },
        tall: { flight: [0, 0, 24, 4], shields: [0, 4, 13, 2], hull: [13, 4, 11, 2], lamps: [0, 6, 24, 2], switches: [0, 8, 24, 4] },
        column: { flight: [0, 0, 24, 4], shields: [0, 4, 14, 2], hull: [14, 4, 10, 2], fuel: [0, 6, 24, 1], lamps: [0, 7, 24, 1], modes: [0, 8, 24, 1], switches: [0, 9, 24, 3] },
      },
    }),
    page({
      id: 'combat',
      name: 'Combat',
      panels: {
        threats: 'builtin-threats',
        cm: 'builtin-countermeasures',
        shields: 'builtin-shields-large',
        hull: 'builtin-hull',
        speed: 'builtin-speed',
        guns: 'builtin-guns',
        actions: 'builtin-combat-actions',
      },
      forms: {
        strip: { threats: [0, 0, 9, 7], cm: [0, 7, 5, 5], hull: [5, 7, 4, 5], shields: [9, 0, 7, 7], speed: [9, 7, 7, 5], guns: [16, 0, 8, 4], actions: [16, 4, 8, 8] },
        wide: { threats: [0, 0, 12, 4], cm: [0, 4, 12, 3], speed: [0, 7, 5, 5], guns: [5, 7, 7, 5], shields: [12, 0, 6, 7], hull: [12, 7, 6, 5], actions: [18, 0, 6, 12] },
        desk: { threats: [0, 0, 12, 4], cm: [0, 4, 12, 3], speed: [0, 7, 5, 5], guns: [5, 7, 7, 5], shields: [12, 0, 6, 7], hull: [12, 7, 6, 5], actions: [18, 0, 6, 12] },
        tall: { threats: [0, 0, 24, 3], shields: [0, 3, 24, 3], cm: [0, 6, 14, 2], hull: [14, 6, 10, 2], actions: [0, 8, 24, 4] },
        column: { threats: [0, 0, 24, 2], shields: [0, 2, 24, 3], cm: [0, 5, 24, 1], hull: [0, 6, 10, 2], speed: [10, 6, 14, 2], guns: [0, 8, 24, 1], actions: [0, 9, 24, 3] },
      },
    }),
    page({
      id: 'quantum',
      name: 'Quantum',
      panels: { jump: 'builtin-jump-large', check: 'builtin-jump-check', shields: 'builtin-shields', hull: 'builtin-hull', lamps: 'builtin-lamps' },
      forms: {
        strip: { jump: [0, 0, 12, 12], check: [12, 0, 12, 7], shields: [12, 7, 7, 5], hull: [19, 7, 5, 5] },
        wide: { jump: [0, 0, 14, 8], lamps: [0, 8, 14, 4], check: [14, 0, 10, 7], shields: [14, 7, 5, 5], hull: [19, 7, 5, 5] },
        desk: { jump: [0, 0, 24, 6], check: [0, 6, 14, 6], shields: [14, 6, 5, 6], hull: [19, 6, 5, 6] },
        tall: { jump: [0, 0, 24, 5], shields: [0, 5, 14, 3], hull: [14, 5, 10, 3], check: [0, 8, 24, 4] },
        column: { jump: [0, 0, 24, 6], shields: [0, 6, 14, 2], hull: [14, 6, 10, 2], lamps: [0, 8, 24, 1], check: [0, 9, 24, 3] },
      },
    }),
    page({
      id: 'mining',
      name: 'Mining',
      panels: { hover: 'builtin-hover', shields: 'builtin-shields', hull: 'builtin-hull', fuel: 'builtin-fuel', keys: 'builtin-mining-controls' },
      forms: {
        strip: { hover: [0, 0, 6, 12], shields: [6, 0, 5, 7], hull: [11, 0, 3, 7], fuel: [6, 7, 8, 5], keys: [14, 0, 10, 12] },
        wide: { hover: [0, 0, 12, 6], shields: [12, 0, 7, 6], hull: [19, 0, 5, 6], fuel: [0, 6, 7, 6], keys: [7, 6, 17, 6] },
        desk: { hover: [0, 0, 12, 6], shields: [12, 0, 7, 6], hull: [19, 0, 5, 6], fuel: [0, 6, 7, 6], keys: [7, 6, 17, 6] },
        tall: { hover: [0, 0, 24, 4], shields: [0, 4, 14, 3], hull: [14, 4, 10, 3], keys: [0, 7, 24, 5] },
        column: { hover: [0, 0, 24, 4], shields: [0, 4, 14, 3], hull: [14, 4, 10, 3], fuel: [0, 7, 24, 1], keys: [0, 8, 24, 4] },
      },
    }),
    page({
      id: 'salvage',
      name: 'Salvage',
      panels: { hover: 'builtin-hover', shields: 'builtin-shields', hull: 'builtin-hull', fuel: 'builtin-fuel', keys: 'builtin-salvage-controls' },
      forms: {
        strip: { hover: [0, 0, 5, 12], shields: [5, 0, 5, 7], hull: [10, 0, 3, 7], fuel: [5, 7, 8, 5], keys: [13, 0, 11, 12] },
        wide: { hover: [0, 0, 10, 6], shields: [0, 6, 5, 6], hull: [5, 6, 5, 3], fuel: [5, 9, 5, 3], keys: [10, 0, 14, 12] },
        desk: { hover: [0, 0, 11, 6], shields: [11, 0, 6, 6], hull: [17, 0, 7, 3], fuel: [17, 3, 7, 3], keys: [0, 6, 24, 6] },
        tall: { hover: [0, 0, 24, 4], shields: [0, 4, 14, 3], hull: [14, 4, 10, 3], keys: [0, 7, 24, 5] },
        column: { hover: [0, 0, 24, 3], shields: [0, 3, 14, 3], hull: [14, 3, 10, 3], fuel: [0, 6, 24, 1], keys: [0, 7, 24, 5] },
      },
    }),
    page({
      id: 'ground',
      name: 'Ground vehicle',
      panels: { drive: 'builtin-drive-large', vehicle: 'builtin-vehicle', lamps: 'builtin-vehicle-lamps', vitals: 'builtin-vitals', air: 'builtin-air' },
      forms: {
        strip: { drive: [0, 0, 10, 12], vehicle: [10, 0, 8, 7], lamps: [10, 7, 8, 5], vitals: [18, 0, 6, 7], air: [18, 7, 6, 5] },
        wide: { drive: [0, 0, 12, 9], vehicle: [12, 0, 12, 6], vitals: [12, 6, 12, 6], lamps: [0, 9, 12, 3] },
        desk: { drive: [0, 0, 14, 8], vehicle: [14, 0, 10, 6], vitals: [14, 6, 10, 6], lamps: [0, 8, 14, 4] },
        tall: { drive: [0, 0, 24, 4], vehicle: [0, 4, 24, 3], lamps: [0, 7, 24, 2], vitals: [0, 9, 24, 3] },
        column: { drive: [0, 0, 24, 4], vehicle: [0, 4, 24, 2], lamps: [0, 6, 24, 2], vitals: [0, 8, 24, 2], air: [0, 10, 24, 2] },
      },
    }),
    page({
      id: 'foot',
      name: 'On foot',
      panels: {
        vitals: 'builtin-vitals-large',
        air: 'builtin-air',
        law: 'builtin-zone',
        warn: 'builtin-body-warnings',
        actions: 'builtin-foot-actions',
        emotes: 'builtin-emotes',
      },
      forms: {
        strip: { vitals: [0, 0, 10, 12], air: [10, 0, 5, 6], law: [10, 6, 5, 6], warn: [15, 0, 9, 5], actions: [15, 5, 9, 7] },
        wide: { vitals: [0, 0, 14, 8], air: [14, 0, 10, 4], law: [14, 4, 10, 4], warn: [0, 8, 12, 4], actions: [12, 8, 12, 4] },
        desk: { vitals: [0, 0, 14, 7], air: [14, 0, 10, 4], law: [14, 4, 10, 3], warn: [0, 7, 10, 5], actions: [10, 7, 14, 5] },
        tall: { vitals: [0, 0, 24, 4], air: [0, 4, 24, 2], law: [0, 6, 24, 2], actions: [0, 8, 24, 4] },
        column: { vitals: [0, 0, 24, 5], air: [0, 5, 24, 1], law: [0, 6, 24, 1], warn: [0, 7, 24, 1], actions: [0, 8, 24, 2], emotes: [0, 10, 24, 2] },
      },
    }),
  ],
  follow: DASHBOARD_FOLLOW,
  rules: DASHBOARD_RULES,
});
