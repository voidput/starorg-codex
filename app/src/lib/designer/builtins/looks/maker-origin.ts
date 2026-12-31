/** Origin: one hairline with large round corners, wide margins, large quiet figures, sentence case. */
import { makerLook } from '../_looks.ts';

export default makerLook(
  'origin',
  152,
  'A hairline under the title, wide margins',
  {
    shape: { corner: 'round', radius: 16, edge_width: 1, pad: 12, gap: 8 },
    type: { face: 'inter', label_size: 12, value_size: 24, caps: false },
    effects: { glow: 0, glow_on: 'edges', scan: 0, backdrop: 'none', motion: 'fade' },
    frame: { frame: 'underline', title_at: 'inside', rail: 'off', rail_colors: [], rail_marks: 'off', frame_marks: 'off', edge_double: 'off' },
    variants: { instrument: 'hairline', bar: 'solid', gauge: 'arc', readout: 'plain', lamp: 'dot', button: 'flat', tape: 'ticks' },
  },
);
