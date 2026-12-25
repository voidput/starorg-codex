/**
 * Quantum travel: the jump takes most of the screen, what it needs (altitude, mode, drive, fuel)
 * and the buttons for it sit beside it, then the ship you will arrive in. On an upright screen
 * the jump is on top and the buttons lie under the thumb.
 */
import { builtinDesign, page } from '../_designs.ts';

export default builtinDesign({
  id: 'builtin-design-quantum',
  name: 'Quantum travel',
  about: 'The jump large: spool and calibration, then arrival, distance and progress; the check before it.',
  order: 30,
  made_for: 'touch',
  shape: 'strip',
  look: 'ops',
  follow_maker: true,
  sample: 'quantum',
  pages: [
    page({
      id: 'quantum',
      name: 'Quantum',
      panels: { line: 'builtin-alert-line', jump: 'builtin-jump-large', check: 'builtin-jump-check', ship: 'builtin-shields-large', you: 'builtin-you' },
      forms: {
        strip: { line: [0, 0, 24, 1], jump: [0, 1, 14, 11], check: [14, 1, 10, 6], ship: [14, 7, 6, 5], you: [20, 7, 4, 5] },
        wide: { line: [0, 0, 24, 1], jump: [0, 1, 14, 9], check: [14, 1, 10, 7], ship: [14, 8, 10, 4], you: [0, 10, 14, 2] },
        desk: { line: [0, 0, 24, 1], jump: [0, 1, 24, 5], check: [0, 6, 13, 6], ship: [13, 6, 11, 6] },
        tall: { line: [0, 0, 24, 1], jump: [0, 1, 24, 4], check: [0, 5, 24, 4], ship: [0, 9, 24, 3] },
        column: { line: [0, 0, 24, 1], jump: [0, 1, 24, 5], check: [0, 6, 24, 3], ship: [0, 9, 24, 2], you: [0, 11, 24, 1] },
      },
    }),
  ],
});
