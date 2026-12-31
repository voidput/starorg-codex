/** OLED Colour. OLED Black with a colour for each panel, drawn in outlines: page and plates stay off. */
import { themeLook } from '../_looks.ts';

export default themeLook('oled-colour', 69, 'OLED Colour', 'True black, thin outlines in four colours: for OLED screens', {
  bg: '#000000',
  surface: '#000000',
  heading: '#c2cad1',
  muted: '#8e99a3',
  text: '#d6dbdf',
  on_accent: '#000000',
  ok: '#6fd39c',
  warn: '#ffb52e',
  danger: '#ff5a5f',
}, { accents: ['#3fa9e8', '#a783f0', '#d873b8', '#5f94f5'], spread: 'panels', rows: 'off', keys: 'plain' }, {
  shape: { corner: 'square', radius: 0, edge_width: 1, pad: 10, gap: 8 },
  type: { face: 'inter', label_size: 13, value_size: 24, caps: false },
  effects: { glow: 0, glow_on: 'edges', scan: 0, backdrop: 'none', motion: 'none' },
  frame: { frame: 'box', title_at: 'inside', rail: 'off', rail_colors: [], rail_marks: 'off', frame_marks: 'off', edge_double: 'off' },
  variants: { instrument: 'wire', bar: 'solid', gauge: 'arc', readout: 'plain', lamp: 'dot', button: 'flat', tape: 'ticks' },
});
