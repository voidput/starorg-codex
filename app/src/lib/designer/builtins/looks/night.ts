/** Night Watch. For a dark room: low red, ochre and stone, hairlines, nothing bright but a warning. */
import { themeLook } from '../_looks.ts';

export default themeLook('night', 78, 'Night Watch', 'Low red, ochre and stone for a dark room', {
  bg: '#070302',
  surface: '#100907',
  heading: '#c9b08c',
  muted: '#a8977f',
  text: '#dccbb2',
  on_accent: '#070302',
  ok: '#a3cf94',
  warn: '#ffb637',
  danger: '#ff5555',
}, { accents: ['#bd5927', '#967338', '#8a8378'], spread: 'panels', rows: 'off', keys: 'plain' }, {
  shape: { corner: 'round', radius: 6, edge_width: 1, pad: 10, gap: 8 },
  type: { face: 'inter', label_size: 12, value_size: 22, caps: false },
  effects: { glow: 0, glow_on: 'edges', scan: 0, backdrop: 'none', motion: 'none' },
  frame: { frame: 'underline', title_at: 'inside', rail: 'off', rail_colors: [], rail_marks: 'off', frame_marks: 'off', edge_double: 'off' },
  variants: { instrument: 'hairline', bar: 'solid', gauge: 'arc', readout: 'plain', lamp: 'dot', button: 'flat', tape: 'ticks' },
});
