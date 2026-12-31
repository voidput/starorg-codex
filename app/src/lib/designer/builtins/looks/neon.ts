/** Neon Dusk. City lights at dusk: cyan, magenta, lime and violet, cut corners, a grid and a soft glow. */
import { themeLook } from '../_looks.ts';

export default themeLook('neon', 74, 'Neon Dusk', 'Cyan, magenta, lime and violet, cut corners, a soft glow', {
  bg: '#0a0618',
  surface: '#150d2b',
  heading: '#d9f8ff',
  muted: '#c3b0ee',
  text: '#ffffff',
  on_accent: '#0a0618',
  ok: '#3ddc97',
  warn: '#ffb02e',
  danger: '#ff5a4f',
}, { accents: ['#62f7ff', '#ff5cdb', '#c0ff45', '#a58bff'], spread: 'parts', rows: 'off', keys: 'tint' }, {
  shape: { corner: 'cut', radius: 0, edge_width: 2, pad: 10, gap: 8 },
  type: { face: 'jetbrains_mono', label_size: 11, value_size: 22, caps: true },
  effects: { glow: 0.5, glow_on: 'all', scan: 0, backdrop: 'grid', motion: 'fade' },
  frame: { frame: 'cut', title_at: 'inside', rail: 'off', rail_colors: [], rail_marks: 'off', frame_marks: 'off', edge_double: 'off' },
  variants: { instrument: 'wire', bar: 'segments', gauge: 'ring', readout: 'boxed', lamp: 'tile', button: 'flat', tape: 'ticks' },
});
