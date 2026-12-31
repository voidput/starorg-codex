/** Quarry. Moss, terracotta and bone on dark earth: titles on hanging tabs, open sides. */
import { themeLook } from '../_looks.ts';

export default themeLook('quarry', 75, 'Quarry', 'Moss, terracotta and bone on dark earth, titles on tabs', {
  bg: '#0d0b07',
  surface: '#1a160f',
  heading: '#efe4c8',
  muted: '#c3cb9b',
  text: '#f7efdc',
  on_accent: '#120f09',
  ok: '#45d6b0',
  warn: '#ffc21a',
  danger: '#ff5470',
}, { accents: ['#a3bf5b', '#e07f50', '#f6f0cd'], spread: 'parts', rows: 'on', keys: 'tint' }, {
  shape: { corner: 'round', radius: 8, edge_width: 3, pad: 10, gap: 8 },
  type: { face: 'inter', label_size: 12, value_size: 24, caps: false },
  effects: { glow: 0, glow_on: 'edges', scan: 0, backdrop: 'none', motion: 'fade' },
  frame: { frame: 'tab', title_at: 'inside', rail: 'off', rail_colors: [], rail_marks: 'off', frame_marks: 'off', edge_double: 'off' },
  variants: { instrument: 'slab', bar: 'solid', gauge: 'arc', readout: 'plain', lamp: 'dot', button: 'flat', tape: 'ladder' },
});
