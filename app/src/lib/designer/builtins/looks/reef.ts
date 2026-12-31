/** Reef. Deep water: teal, coral, sand and blue on ink blue, soft corners, pills and rings. */
import { themeLook } from '../_looks.ts';

export default themeLook('reef', 72, 'Reef', 'Deep water: teal, coral, sand and blue, soft corners', {
  bg: '#03121a',
  surface: '#07202c',
  heading: '#bff2ea',
  muted: '#7fd0c8',
  text: '#fbf0d9',
  on_accent: '#03121a',
  ok: '#92f09a',
  warn: '#ffae00',
  danger: '#ff4d6d',
}, { accents: ['#2ec4b6', '#ff8667', '#f0e2c4', '#5fb0f0'], spread: 'parts', rows: 'off', keys: 'tint' }, {
  shape: { corner: 'round', radius: 16, edge_width: 2, pad: 10, gap: 8 },
  type: { face: 'inter', label_size: 12, value_size: 24, caps: false },
  effects: { glow: 0, glow_on: 'edges', scan: 0, backdrop: 'none', motion: 'fade' },
  frame: { frame: 'box', title_at: 'inside', rail: 'off', rail_colors: [], rail_marks: 'off', frame_marks: 'off', edge_double: 'off' },
  variants: { instrument: 'petal', bar: 'solid', gauge: 'ring', readout: 'plain', lamp: 'dot', button: 'pill', tape: 'ticks' },
});
