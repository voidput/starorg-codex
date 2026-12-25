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
  order: 45,
  made_for: 'touch',
  shape: 'wide',
  look: 'quarry',
  sample: 'foot',
  pages: [
    page({
      id: 'foot',
      name: 'On foot',
      panels: { line: 'builtin-alert-line', vitals: 'builtin-vitals-large', actions: 'builtin-foot-actions', air: 'builtin-air', law: 'builtin-zone', contract: 'builtin-contract', warn: 'builtin-body-warnings', emotes: 'builtin-emotes', more: 'builtin-foot-more' },
      forms: {
        strip: { line: [0, 0, 24, 1], vitals: [0, 1, 9, 8], actions: [9, 1, 9, 5], air: [18, 1, 6, 4], law: [18, 5, 6, 2], contract: [18, 7, 6, 3], warn: [0, 9, 9, 3], emotes: [9, 6, 9, 6], more: [18, 10, 6, 2] },
        wide: { line: [0, 0, 24, 1], vitals: [0, 1, 13, 5], actions: [13, 1, 11, 5], air: [0, 8, 13, 2], law: [0, 10, 6, 2], contract: [6, 10, 7, 2], warn: [0, 6, 13, 2], emotes: [13, 6, 11, 4], more: [13, 10, 11, 2] },
        desk: { line: [0, 0, 24, 1], vitals: [0, 1, 13, 6], actions: [13, 1, 11, 6], air: [0, 7, 13, 2], law: [13, 7, 11, 2], contract: [13, 9, 11, 3], warn: [0, 9, 13, 3] },
        tall: { line: [0, 0, 24, 1], vitals: [0, 1, 24, 4], actions: [0, 5, 24, 3], air: [0, 8, 24, 2], law: [0, 10, 24, 2] },
        column: { line: [0, 0, 24, 1], vitals: [0, 1, 24, 3], actions: [0, 4, 24, 2], air: [0, 6, 24, 1], law: [0, 7, 24, 1], contract: [0, 8, 24, 1], warn: [0, 9, 24, 1], emotes: [0, 10, 24, 1], more: [0, 11, 24, 1] },
      },
    }),
  ],
});
