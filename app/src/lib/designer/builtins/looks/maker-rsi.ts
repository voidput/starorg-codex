/** RSI: a notched plate with corner ticks, boxed figures, dials in parts and key-cap buttons. */
import { makerLook } from '../_looks.ts';

export default makerLook(
  'rsi',
  156,
  'Notched plate, corner ticks, boxed figures',
  {
    shape: { corner: 'cut', radius: 0, edge_width: 2, pad: 8, gap: 8 },
    type: { face: 'inter', label_size: 12, value_size: 24, caps: true },
    effects: { glow: 0, glow_on: 'edges', scan: 0, backdrop: 'none', motion: 'fade' },
    frame: { frame: 'cut', title_at: 'inside', rail: 'off', rail_colors: [], rail_marks: 'off', frame_marks: 'corners', edge_double: 'off' },
    variants: { instrument: 'needle', bar: 'segments', gauge: 'segments', readout: 'boxed', lamp: 'dot', button: 'legend', tape: 'ticks' },
  },
);
