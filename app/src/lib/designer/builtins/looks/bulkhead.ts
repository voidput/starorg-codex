/**
 * Bulkhead: heavy industrial: cut corners, a double orange edge with glow on the edges only, ring gauges,
 * legend buttons, wide face.
 */
import { builtinLook } from '../_looks.ts';

export default builtinLook('bulkhead', 60, 'Bulkhead', 'Cut corners, double orange edge', {
  bg: '#090c11',
  surface: '#121922',
  edge: '#ff9f40',
  heading: '#ffdcb4',
  muted: '#a7b6c6',
  text: '#f3f7fb',
  accent: '#55b4ff',
  on_accent: '#04111d',
  track: '#55b4ff2e',
  ok: '#5ad593',
  warn: '#ff9f40',
  danger: '#ff5656',
}, {
  shape: { corner: 'cut', radius: 10, edge_width: 2, pad: 10, gap: 8 },
  type: { face: 'orbitron', label_size: 12, value_size: 24, caps: true },
  effects: { glow: 0.6, glow_on: 'edges', scan: 0, backdrop: 'none', motion: 'slide' },
  frame: { frame: 'cut', title_at: 'inside', rail: 'off', rail_colors: [], rail_marks: 'off', frame_marks: 'off', edge_double: 'on' },
  variants: { instrument: 'slab', bar: 'segments', gauge: 'ring', readout: 'boxed', lamp: 'tile', button: 'legend', tape: 'ticks' },
});
