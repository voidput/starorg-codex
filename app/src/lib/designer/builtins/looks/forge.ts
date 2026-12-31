/** Forge. A hot workshop: orange, steel and brass on soot, brackets and boxed figures. */
import { themeLook } from '../_looks.ts';

export default themeLook('forge', 77, 'Forge', 'Hot orange, steel and brass, brackets and boxed figures', {
  bg: '#0b0605',
  surface: '#190f0b',
  heading: '#ffd9c2',
  muted: '#e0b49c',
  text: '#fff6ee',
  on_accent: '#0b0605',
  ok: '#63e6a8',
  warn: '#ffe84d',
  danger: '#ff4766',
}, { accents: ['#ff7d33', '#a9bfd3', '#cfa24a'], spread: 'parts', rows: 'off', keys: 'tint' }, {
  shape: { corner: 'cut', radius: 0, edge_width: 3, pad: 10, gap: 8 },
  type: { face: 'barlow_condensed', label_size: 14, value_size: 28, caps: true },
  effects: { glow: 0, glow_on: 'edges', scan: 0, backdrop: 'dots', motion: 'fade' },
  frame: { frame: 'bracket', title_at: 'bar', rail: 'off', rail_colors: [], rail_marks: 'off', frame_marks: 'off', edge_double: 'off' },
  variants: { instrument: 'blade', bar: 'segments', gauge: 'segments', readout: 'boxed', lamp: 'tile', button: 'legend', tape: 'ladder' },
});
