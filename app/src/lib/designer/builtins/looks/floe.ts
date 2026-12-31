/** Floe. Pack ice: ice blue, white and one hot orange between a thick and a thin band. */
import { themeLook } from '../_looks.ts';

export default themeLook('floe', 76, 'Floe', 'Ice blue, orange and white between thick and thin bands', {
  bg: '#06101a',
  surface: '#0d1e2d',
  heading: '#d6f1ff',
  muted: '#9ecbe4',
  text: '#ffffff',
  on_accent: '#06101a',
  ok: '#6be8aa',
  warn: '#ffdb3d',
  danger: '#ff4f6c',
}, { accents: ['#97d9ff', '#ff8f4a', '#f1f7fb'], spread: 'parts', rows: 'off', keys: 'tint' }, {
  shape: { corner: 'square', radius: 3, edge_width: 3, pad: 7, gap: 8 },
  type: { face: 'barlow_condensed', label_size: 13, value_size: 30, caps: false },
  effects: { glow: 0, glow_on: 'edges', scan: 0, backdrop: 'none', motion: 'fade' },
  frame: { frame: 'band', title_at: 'inside', rail: 'off', rail_colors: [], rail_marks: 'off', frame_marks: 'off', edge_double: 'off' },
  variants: { instrument: 'tick', bar: 'solid', gauge: 'segments', readout: 'plain', lamp: 'tile', button: 'pill', tape: 'ticks' },
});
