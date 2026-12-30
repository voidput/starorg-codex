/**
 * On foot: the body first (the injuries on a figure beside the vitals), then the air and the law,
 * then what the hands do. Its Body is the figure alone (`builtin-body-figure`): the vitals beside it already show
 * health and oxygen. The worked example of a design: one page, all five shapes drawn by hand (the strip in three columns: the
 * body figure tall beside the vitals and warnings, the signals under them; the actions and emotes; air, law, contract and game, every key a row of its own 44 px high even on a
 * 1920x480 strip (tests/designerkeyfit.test.ts); the
 * upright ones stacked with the buttons at the bottom, under the thumb), no cell left empty.
 */
import { builtinDesign, page } from '../_designs.ts';

export default builtinDesign({
  id: 'builtin-design-on-foot',
  name: 'On foot',
  about: 'Injuries on a body figure; health, oxygen and pulse large; air, law, food and drink; actions and squad signals.',
  order: 45,
  made_for: 'touch',
  shape: 'wide',
  look: 'clean',
  sample: 'foot',
  pages: [
    page({
      id: 'foot',
      name: 'On foot',
      panels: { line: 'builtin-alert-line', body: 'builtin-body-figure', vitals: 'builtin-vitals-large', actions: 'builtin-foot-actions', air: 'builtin-air', law: 'builtin-zone', signals: 'builtin-signals', contract: 'builtin-contract', warn: 'builtin-body-warnings', emotes: 'builtin-emotes-all', more: 'builtin-foot-more' },
      forms: {
        strip: { line: [0, 0, 24, 1], body: [0, 1, 3, 7], vitals: [3, 1, 6, 4], warn: [3, 5, 6, 3], signals: [0, 8, 9, 4], actions: [9, 1, 9, 5], emotes: [9, 6, 9, 6], air: [18, 1, 6, 3], law: [18, 4, 3, 4], more: [21, 4, 3, 4], contract: [18, 8, 6, 4] },
        wide: { line: [0, 0, 24, 1], body: [0, 1, 5, 5], vitals: [5, 1, 8, 5], actions: [13, 1, 11, 4], air: [0, 8, 13, 2], law: [0, 10, 6, 2], contract: [6, 10, 7, 2], warn: [0, 6, 13, 2], signals: [13, 5, 11, 3], emotes: [13, 8, 11, 2], more: [13, 10, 11, 2] },
        desk: { line: [0, 0, 24, 1], body: [0, 1, 5, 6], vitals: [5, 1, 8, 6], actions: [13, 1, 11, 3], signals: [13, 4, 11, 3], air: [0, 7, 13, 2], law: [13, 7, 11, 2], contract: [13, 9, 11, 3], warn: [0, 9, 13, 3] },
        tall: { line: [0, 0, 24, 1], body: [0, 1, 10, 3], vitals: [10, 1, 14, 3], actions: [0, 4, 24, 4], air: [0, 8, 12, 2], law: [12, 8, 12, 2], signals: [0, 10, 24, 2] },
        column: { line: [0, 0, 24, 1], body: [0, 1, 10, 3], vitals: [10, 1, 14, 3], actions: [0, 4, 24, 2], air: [0, 6, 12, 1], law: [12, 6, 12, 1], contract: [0, 7, 24, 1], warn: [0, 8, 24, 1], signals: [0, 9, 16, 2], more: [16, 9, 8, 2], emotes: [0, 11, 24, 1] },
      },
    }),
  ],
});
