/** Pennant. Navy ground, four flag colours in turn: square plates with a rail of four blocks, every instrument in its own colour. */
import { themeLook } from '../_looks.ts';

export default themeLook('pennant', 71, 'Pennant', 'Navy with blue, yellow, white and sea green in turn', {
  bg: '#050a1a',
  surface: '#0c1430',
  heading: '#dfe8ff',
  muted: '#a3bdf5',
  text: '#ffffff',
  on_accent: '#050a1a',
  ok: '#8bea70',
  warn: '#ff8a14',
  danger: '#ff5566',
}, { accents: ['#5a94ff', '#ffd12e', '#eef2fb', '#1fc8b4'], spread: 'parts', rows: 'on', keys: 'tint' }, {
  shape: { corner: 'square', radius: 0, edge_width: 3, pad: 8, gap: 8 },
  type: { face: 'barlow_condensed', label_size: 14, value_size: 27, caps: true },
  effects: { glow: 0, glow_on: 'edges', scan: 0, backdrop: 'none', motion: 'fade' },
  frame: { frame: 'box', title_at: 'inside', rail: 'left', rail_colors: [], rail_marks: 'off', frame_marks: 'off', edge_double: 'off', rail_size: 16 },
  variants: { instrument: 'blade', bar: 'solid', gauge: 'arc', readout: 'plain', lamp: 'tile', button: 'legend', tape: 'ticks' },
});
