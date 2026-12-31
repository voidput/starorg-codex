/** Kruger: one even rounded line round everything, boxes in boxes, closed rings: precise and closed. */
import { makerLook } from '../_looks.ts';

export default makerLook(
  'kruger',
  140,
  'Even rounded line, boxes in boxes',
  {
    shape: { corner: 'round', radius: 14, edge_width: 2, pad: 8, gap: 8 },
    type: { face: 'inter', label_size: 12, value_size: 24, caps: true },
    effects: { glow: 0, glow_on: 'edges', scan: 0, backdrop: 'none', motion: 'fade' },
    frame: { frame: 'box', title_at: 'inside', rail: 'off', rail_colors: [], rail_marks: 'off', frame_marks: 'off', edge_double: 'off' },
    variants: { instrument: 'orbit', bar: 'solid', gauge: 'ring', readout: 'boxed', lamp: 'tile', button: 'flat', tape: 'ladder' },
  },
  { ok: '#62d94a' },
);
