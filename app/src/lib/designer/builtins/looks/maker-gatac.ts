/** Gatac: cut corners under a full bar, open figures on a grid, a wide face, dials in parts. */
import { makerLook } from '../_looks.ts';

export default makerLook(
  'gatac',
  128,
  'Cut plates, full top bar, grid',
  {
    shape: { corner: 'cut', radius: 0, edge_width: 1, pad: 12, gap: 8 },
    type: { face: 'orbitron', value_face: 'inter', label_size: 12, value_size: 22, caps: true },
    effects: { glow: 0, glow_on: 'edges', scan: 0, backdrop: 'grid', motion: 'slide' },
    frame: { frame: 'cut', title_at: 'bar', rail: 'off', rail_colors: [], rail_marks: 'off', frame_marks: 'off', edge_double: 'off' },
    variants: { instrument: 'claw', bar: 'solid', gauge: 'segments', readout: 'plain', lamp: 'tile', button: 'flat', tape: 'ladder' },
  },
);
