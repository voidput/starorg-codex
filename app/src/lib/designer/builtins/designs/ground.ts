/**
 * Ground vehicle: speed and heading first, then what the vehicle has left, its warnings, and the
 * driver (you may be on foot a moment later). The buttons are part of the drive panel.
 */
import { builtinDesign, page } from '../_designs.ts';

export default builtinDesign({
  id: 'builtin-design-ground',
  name: 'Ground vehicle',
  about: 'Speed and heading large; hull, fuel and boost; the warnings, you and the air outside.',
  order: 70,
  made_for: 'touch',
  shape: 'wide',
  look: 'ops',
  sample: 'ground',
  pages: [
    page({
      id: 'ground',
      name: 'Ground vehicle',
      panels: { drive: 'builtin-drive-large', vehicle: 'builtin-vehicle', lamps: 'builtin-vehicle-lamps', vitals: 'builtin-vitals', air: 'builtin-air' },
      forms: {
        strip: { drive: [0, 0, 10, 12], vehicle: [10, 0, 8, 8], vitals: [18, 0, 6, 8], lamps: [10, 8, 14, 4] },
        wide: { drive: [0, 0, 12, 8], vehicle: [12, 0, 12, 6], vitals: [12, 6, 12, 6], lamps: [0, 8, 12, 4] },
        desk: { drive: [0, 0, 14, 8], vehicle: [14, 0, 10, 6], vitals: [14, 6, 10, 6], lamps: [0, 8, 14, 4] },
        tall: { drive: [0, 0, 24, 4], vehicle: [0, 4, 24, 3], lamps: [0, 7, 24, 2], vitals: [0, 9, 24, 3] },
        column: { drive: [0, 0, 24, 4], vehicle: [0, 4, 24, 2], lamps: [0, 6, 24, 2], vitals: [0, 8, 24, 2], air: [0, 10, 24, 2] },
      },
    }),
  ],
});
