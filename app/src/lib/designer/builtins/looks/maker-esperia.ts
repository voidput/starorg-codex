/** Esperia: heavy brackets with their corners rounded off, a glow on the edge, a wide face, open arcs. */
import { makerLook } from '../_looks.ts';

export default makerLook(
  'esperia',
  124,
  'Glowing round brackets, wide face',
  {
    shape: { corner: 'round', radius: 7, edge_width: 3, pad: 10, gap: 8 },
    type: { face: 'orbitron', value_face: 'inter', label_size: 12, value_size: 22, caps: true },
    effects: { glow: 0.5, glow_on: 'edges', scan: 0, backdrop: 'none', motion: 'slide' },
    frame: { frame: 'bracket', title_at: 'inside', rail: 'off', rail_colors: [], rail_marks: 'off', frame_marks: 'off', edge_double: 'off' },
    variants: { instrument: 'claw', bar: 'segments', gauge: 'arc', readout: 'plain', lamp: 'dot', button: 'legend', tape: 'ladder' },
  },
  { danger: '#ff3d6e' },
);
