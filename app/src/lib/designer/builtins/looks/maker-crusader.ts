/** Crusader: smooth plates without an edge under a full title bar, wide spacing, sentence case: an airliner's cabin sign. */
import { makerLook } from '../_looks.ts';

export default makerLook(
  'crusader',
  116,
  'Smooth plates under a title bar',
  {
    shape: { corner: 'round', radius: 10, edge_width: 1, pad: 12, gap: 8 },
    type: { face: 'inter', label_size: 13, value_size: 24, caps: false },
    effects: { glow: 0, glow_on: 'edges', scan: 0, backdrop: 'none', motion: 'fade' },
    frame: { frame: 'none', title_at: 'bar', rail: 'off', rail_colors: [], rail_marks: 'off', frame_marks: 'off', edge_double: 'off' },
    variants: { instrument: 'orbit', bar: 'solid', gauge: 'arc', readout: 'plain', lamp: 'dot', button: 'flat', tape: 'ticks' },
  },
);
