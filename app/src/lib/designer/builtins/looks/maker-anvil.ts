/** Anvil: light square brackets with corner ticks round boxed figures, in a monospaced face: a checklist, not a poster. */
import { makerLook } from '../_looks.ts';

export default makerLook(
  'anvil',
  104,
  'Brackets with corner ticks, boxed figures',
  {
    shape: { corner: 'square', radius: 0, edge_width: 2, pad: 8, gap: 8 },
    type: { face: 'jetbrains_mono', value_face: 'inter', label_size: 12, value_size: 22, caps: true },
    effects: { glow: 0, glow_on: 'edges', scan: 0, backdrop: 'none', motion: 'none' },
    frame: { frame: 'bracket', title_at: 'inside', rail: 'off', rail_colors: [], rail_marks: 'off', frame_marks: 'corners', edge_double: 'off' },
    variants: { instrument: 'tick', bar: 'segments', gauge: 'arc', readout: 'boxed', lamp: 'tile', button: 'flat', tape: 'ladder' },
  },
  { ok: '#8fe06a' },
);
