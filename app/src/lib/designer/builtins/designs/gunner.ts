/**
 * Gunner: a turret seat. Threats and the guns first, then what the ship can still take, the
 * gunner's own body, and a gunner's actions. Nothing of the pilot's: no speed, no landing gear.
 */
import { builtinDesign, page } from '../_designs.ts';

export default builtinDesign({
  id: 'builtin-design-gunner',
  name: 'Gunner',
  about: 'A turret seat: threats, guns ready, shields and hull, your own vitals and a gunner\'s actions.',
  order: 65,
  made_for: 'touch',
  shape: 'strip',
  look: 'ops',
  follow_maker: true,
  sample: 'ship',
  pages: [
    page({
      id: 'gunner',
      name: 'Gunner',
      panels: {
        threats: 'builtin-threats',
        guns: 'builtin-guns',
        defence: 'builtin-defence',
        vitals: 'builtin-vitals',
        actions: 'builtin-gunner-actions',
      },
      forms: {
        strip: { threats: [0, 0, 8, 6], guns: [0, 6, 8, 6], defence: [8, 0, 9, 12], vitals: [17, 0, 7, 6], actions: [17, 6, 7, 6] },
        wide: { threats: [0, 0, 12, 4], guns: [0, 4, 12, 3], defence: [0, 7, 12, 5], vitals: [12, 0, 6, 12], actions: [18, 0, 6, 12] },
        desk: { threats: [0, 0, 12, 4], guns: [0, 4, 12, 3], defence: [0, 7, 12, 5], vitals: [12, 0, 6, 12], actions: [18, 0, 6, 12] },
        tall: { threats: [0, 0, 24, 3], guns: [0, 3, 24, 2], defence: [0, 5, 24, 4], actions: [0, 9, 24, 3] },
        column: { threats: [0, 0, 24, 2], guns: [0, 2, 24, 2], defence: [0, 4, 24, 4], vitals: [0, 8, 24, 2], actions: [0, 10, 24, 2] },
      },
    }),
  ],
});
