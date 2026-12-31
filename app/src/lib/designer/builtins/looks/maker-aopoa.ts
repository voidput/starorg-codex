/** Aopoa: no frame at all: soft pebbles on a dotted ground, closed rings, pebble buttons, no capitals. */
import { makerLook } from '../_looks.ts';

export default makerLook(
  'aopoa',
  106,
  'Frameless pebbles, closed rings, dots',
  {
    shape: { corner: 'round', radius: 24, edge_width: 1, pad: 11, gap: 8 },
    type: { face: 'inter', label_size: 13, value_size: 24, caps: false },
    effects: { glow: 0, glow_on: 'edges', scan: 0, backdrop: 'dots', motion: 'slide' },
    frame: { frame: 'none', title_at: 'inside', rail: 'off', rail_colors: [], rail_marks: 'off', frame_marks: 'off', edge_double: 'off' },
    variants: { instrument: 'petal', bar: 'solid', gauge: 'ring', readout: 'plain', lamp: 'dot', button: 'flat', tape: 'ladder' },
  },
);
