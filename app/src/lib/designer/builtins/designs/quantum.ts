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
  order: 45,
  made_for: 'touch',
  shape: 'strip',
  look: 'hud',
  sample: 'quantum',
  pages: [
    page({
      id: 'quantum',
      name: 'Quantum',
      panels: { jump: 'builtin-jump-large', check: 'builtin-jump-check', hull: 'builtin-hull', shields: 'builtin-shields' },
      forms: {
        strip: { jump: [0, 0, 14, 12], check: [14, 0, 10, 6], hull: [14, 6, 5, 6], shields: [19, 6, 5, 6] },
        wide: { jump: [0, 0, 14, 12], check: [14, 0, 10, 6], hull: [14, 6, 5, 6], shields: [19, 6, 5, 6] },
        desk: { jump: [0, 0, 24, 7], check: [0, 7, 14, 5], hull: [14, 7, 5, 5], shields: [19, 7, 5, 5] },
        tall: { jump: [0, 0, 24, 5], hull: [0, 5, 12, 3], shields: [12, 5, 12, 3], check: [0, 8, 24, 4] },
        column: { jump: [0, 0, 24, 7], hull: [0, 7, 12, 2], shields: [12, 7, 12, 2], check: [0, 9, 24, 3] },
      },
    }),
  ],
});
