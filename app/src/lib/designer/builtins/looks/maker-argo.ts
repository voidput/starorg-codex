/** Argo: a heavy square box with its name in a solid bar, blocky meters and key-cap buttons: a work vehicle. */
import { makerLook } from '../_looks.ts';

export default makerLook(
  'argo',
  108,
  'Heavy box, solid title bar',
  {
    shape: { corner: 'square', radius: 0, edge_width: 4, pad: 10, gap: 8 },
    type: { face: 'inter', label_size: 13, value_size: 22, caps: true },
    effects: { glow: 0, glow_on: 'edges', scan: 0, backdrop: 'none', motion: 'none' },
    frame: { frame: 'box', title_at: 'bar', rail: 'off', rail_colors: [], rail_marks: 'off', frame_marks: 'off', edge_double: 'off' },
    variants: { instrument: 'slab', bar: 'solid', gauge: 'arc', readout: 'plain', lamp: 'tile', button: 'legend', tape: 'ticks' },
  },
  { warn: '#fff04d', danger: '#ff4a5e' },
);
