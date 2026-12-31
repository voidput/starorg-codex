/** Drake: heavy amber brackets over amber-tinted plates; the caution tone is a lemon yellow so it never reads as the frame. */
import { makerLook } from '../_looks.ts';

export default makerLook(
  'drake',
  120,
  'Amber brackets on amber glass',
  {
    shape: { corner: 'square', radius: 0, edge_width: 3, pad: 10, gap: 8 },
    type: { face: 'inter', label_size: 13, value_size: 22, caps: true },
    effects: { glow: 0, glow_on: 'edges', scan: 0, backdrop: 'none', motion: 'fade' },
    frame: { frame: 'bracket', title_at: 'inside', rail: 'off', rail_colors: [], rail_marks: 'off', frame_marks: 'off', edge_double: 'off' },
    variants: { instrument: 'blade', bar: 'segments', gauge: 'segments', readout: 'plain', lamp: 'tile', button: 'legend', tape: 'ticks' },
  },
  { warn: '#fff04d', danger: '#ff5a4a' },
);
