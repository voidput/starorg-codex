/**
 * Quantum travel: the jump takes most of the screen, drawn as a picture (the jump view: the portal
 * as the drive calibrates, the tunnel with the time left) with the phases, spool, calibration,
 * distance and progress round it; what it needs (altitude, mode, drive, fuel) and the buttons for it
 * sit beside it, then the ship you will arrive in. Beside the warning line
 * the place and the destination, under them (on a strip under the jump) the climb height: this PC's own windows only (panels/pc.ts),
 * so not in the upright arrangement, which phones use. On an upright screen the jump is on top and the
 * buttons lie under the thumb.
 */
import { builtinDesign, page } from '../_designs.ts';

export default builtinDesign({
  id: 'builtin-design-quantum',
  name: 'Quantum travel',
  about: 'The jump as a picture, large: spool and calibration, then arrival, distance and progress; the check before it.',
  order: 30,
  made_for: 'touch',
  shape: 'strip',
  look: 'clean',
  sample: 'quantum',
  pages: [
    page({
      id: 'quantum',
      name: 'Quantum',
      panels: { line: 'builtin-alert-line', jump: 'builtin-jump-view', check: 'builtin-jump-check', ship: 'builtin-shields-large', climb: 'builtin-qt-climb', place: 'builtin-place', you: 'builtin-you' },
      forms: {
        strip: { line: [0, 0, 14, 1], place: [14, 0, 10, 1], jump: [0, 1, 12, 7], climb: [0, 8, 6, 4], you: [6, 8, 6, 4], check: [12, 1, 7, 11], ship: [19, 1, 5, 11] },
        wide: { line: [0, 0, 14, 1], place: [14, 0, 10, 1], jump: [0, 1, 14, 9], check: [14, 1, 10, 5], climb: [14, 6, 10, 2], ship: [14, 8, 10, 4], you: [0, 10, 14, 2] },
        desk: { line: [0, 0, 14, 1], place: [14, 0, 10, 1], jump: [0, 1, 14, 8], check: [14, 1, 10, 6], ship: [14, 7, 10, 3], climb: [14, 10, 10, 2], you: [0, 9, 14, 3] },
        tall: { line: [0, 0, 24, 1], jump: [0, 1, 24, 4], check: [0, 5, 24, 4], ship: [0, 9, 24, 3] },
        column: { line: [0, 0, 24, 1], jump: [0, 1, 24, 4], climb: [0, 5, 14, 1], place: [14, 5, 10, 1], check: [0, 6, 24, 3], ship: [0, 9, 24, 2], you: [0, 11, 24, 1] },
      },
    }),
  ],
});
