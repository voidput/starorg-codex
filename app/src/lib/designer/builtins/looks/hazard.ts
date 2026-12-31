/** Hazard Yard. A loading yard: safety yellow, white and slate, filled title bars and a striped rail. */
import { themeLook } from '../_looks.ts';

export default themeLook('hazard', 73, 'Hazard Yard', 'Yellow, white and slate, filled title bars, a striped rail', {
  bg: '#08090b',
  surface: '#14171b',
  heading: '#ffe169',
  muted: '#b3bfca',
  text: '#ffffff',
  on_accent: '#0a0b0d',
  ok: '#6fe6a4',
  warn: '#ff8a1f',
  danger: '#ff4d5e',
}, { accents: ['#ffd21f', '#eef1f4', '#8197ae'], spread: 'panels', rows: 'on', keys: 'tint' }, {
  shape: { corner: 'square', radius: 0, edge_width: 3, pad: 9, gap: 8 },
  type: { face: 'barlow_condensed', label_size: 15, value_size: 28, caps: true },
  effects: { glow: 0, glow_on: 'edges', scan: 0, backdrop: 'none', motion: 'none' },
  frame: { frame: 'box', title_at: 'bar', rail: 'right', rail_colors: ['#ffd21f', '#2a3037', '#ffd21f', '#2a3037', '#ffd21f', '#2a3037'], rail_marks: 'off', frame_marks: 'off', edge_double: 'off', rail_size: 8 },
  variants: { instrument: 'blade', bar: 'segments', gauge: 'segments', readout: 'plain', lamp: 'tile', button: 'flat', tape: 'ladder' },
});
