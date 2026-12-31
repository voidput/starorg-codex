/** Beacon. High contrast: yellow, cyan and white on black, thick frames, the largest type. */
import { themeLook } from '../_looks.ts';

export default themeLook('beacon', 80, 'Beacon', 'High contrast: yellow, cyan and white on black, large type', {
  bg: '#000000',
  surface: '#000000',
  heading: '#ffffff',
  muted: '#e6e6e6',
  text: '#ffffff',
  on_accent: '#000000',
  ok: '#5cff8f',
  warn: '#ff9d2e',
  danger: '#ff6b7d',
}, { accents: ['#ffe600', '#22e2ff', '#ffffff'], spread: 'panels', rows: 'on', keys: 'plain' }, {
  shape: { corner: 'square', radius: 0, edge_width: 3, pad: 8, gap: 6 },
  type: { face: 'barlow_condensed', label_size: 17, value_size: 34, caps: true },
  effects: { glow: 0, glow_on: 'edges', scan: 0, backdrop: 'none', motion: 'none' },
  frame: { frame: 'box', title_at: 'bar', rail: 'off', rail_colors: [], rail_marks: 'off', frame_marks: 'off', edge_double: 'off' },
  variants: { instrument: 'slab', bar: 'solid', gauge: 'arc', readout: 'plain', lamp: 'tile', button: 'flat', tape: 'ladder' },
});
