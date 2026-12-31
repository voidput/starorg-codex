/** Banu: a double rounded edge with a faint glow, closed rings, buttons with a curved side: a merchant's lacquer box. */
import { makerLook } from '../_looks.ts';

export default makerLook(
  'banu',
  110,
  'Double rounded edge, closed rings',
  {
    shape: { corner: 'round', radius: 18, edge_width: 1, pad: 11, gap: 8 },
    type: { face: 'inter', label_size: 13, value_size: 22, caps: false },
    effects: { glow: 0.3, glow_on: 'edges', scan: 0, backdrop: 'none', motion: 'slide' },
    frame: { frame: 'box', title_at: 'inside', rail: 'off', rail_colors: [], rail_marks: 'off', frame_marks: 'off', edge_double: 'on' },
    variants: { instrument: 'petal', bar: 'segments', gauge: 'ring', readout: 'plain', lamp: 'tile', button: 'legend', tape: 'ticks' },
  },
);
