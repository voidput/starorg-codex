/**
 * On foot: the body first, then the air and the law, then what the hands do. The worked example of
 * a design: one page, all five shapes drawn by hand (the strip in one row read left to right, the
 * upright ones stacked with the buttons at the bottom, under the thumb), no cell left empty.
 */
import { builtinDesign, page } from '../_designs.ts';

export default builtinDesign({
  id: 'builtin-design-on-foot',
  name: 'On foot',
  about: 'Health, oxygen and pulse large; air, law, food and drink; the everyday actions.',
  order: 50,
  made_for: 'touch',
  shape: 'wide',
  look: 'ops',
  sample: 'foot',
  pages: [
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
        strip: { vitals: [0, 0, 11, 12], air: [11, 0, 6, 6], law: [11, 6, 6, 6], warn: [17, 0, 7, 5], actions: [17, 5, 7, 7] },
        wide: { vitals: [0, 0, 14, 8], air: [14, 0, 10, 4], law: [14, 4, 10, 4], warn: [0, 8, 12, 4], actions: [12, 8, 12, 4] },
        desk: { vitals: [0, 0, 14, 7], air: [14, 0, 10, 4], law: [14, 4, 10, 3], warn: [0, 7, 10, 5], actions: [10, 7, 14, 5] },
        tall: { vitals: [0, 0, 24, 4], air: [0, 4, 12, 2], law: [12, 4, 12, 2], actions: [0, 6, 24, 3], emotes: [0, 9, 24, 3] },
        column: { vitals: [0, 0, 24, 5], air: [0, 5, 24, 1], law: [0, 6, 24, 1], warn: [0, 7, 24, 1], actions: [0, 8, 24, 2], emotes: [0, 10, 24, 2] },
      },
    }),
  ],
});
