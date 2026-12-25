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
  look: 'hazard',
  sample: 'ground',
  pages: [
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
  ],
});
