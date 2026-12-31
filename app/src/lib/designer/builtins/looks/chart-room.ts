/** Chart Room. A light one for a bright room: navy, teal and plum ink on chart paper, ruled squares. */
import { themeLook } from '../_looks.ts';

export default themeLook('chart-room', 79, 'Chart Room', 'A light one: navy, teal and plum ink on chart paper', {
  bg: '#ddd6c4',
  surface: '#f8f4e9',
  heading: '#17375f',
  muted: '#46525d',
  text: '#16202b',
  on_accent: '#ffffff',
  ok: '#128153',
  warn: '#a36d00',
  danger: '#8a0012',
}, { accents: ['#1d4f91', '#065c58', '#84407f'], spread: 'parts', rows: 'on', keys: 'tint' }, {
  shape: { corner: 'round', radius: 4, edge_width: 2, pad: 10, gap: 8 },
  type: { face: 'inter', label_size: 12, value_size: 24, caps: false },
  effects: { glow: 0, glow_on: 'edges', scan: 0, backdrop: 'grid', motion: 'fade' },
  frame: { frame: 'box', title_at: 'inside', rail: 'off', rail_colors: [], rail_marks: 'off', frame_marks: 'corners', edge_double: 'off' },
  variants: { instrument: 'needle', bar: 'solid', gauge: 'arc', readout: 'plain', lamp: 'tile', button: 'flat', tape: 'ticks' },
});
