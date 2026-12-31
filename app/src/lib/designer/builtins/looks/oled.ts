/**
 * OLED Black. For panels that light each pixel by itself: page and plates are true black (off), the
 * scales are outlines, and nothing glows or moves. Everything is a dimmed white; colour is left to the
 * tones. Its sibling with colours is `oled-colour`.
 */
import { builtinLook, type BuiltinLook } from '../_looks.ts';

const oled: BuiltinLook = {
  ...builtinLook('oled', 68, 'OLED Black', 'True black, dimmed white, thin outlines: for OLED screens', {
    bg: '#000000',
    surface: '#000000',
    edge: '#ffffff24',
    heading: '#aebac4',
    muted: '#8e99a3',
    text: '#d6dbdf',
    accent: '#c2cad1',
    on_accent: '#000000',
    track: '#ffffff2b',
    ok: '#6fd39c',
    warn: '#f2ae3d',
    danger: '#ff5a5f',
  }, {
    shape: { corner: 'square', radius: 0, edge_width: 1, pad: 10, gap: 8 },
    type: { face: 'inter', label_size: 13, value_size: 24, caps: false },
    effects: { glow: 0, glow_on: 'edges', scan: 0, backdrop: 'none', motion: 'none' },
    frame: { frame: 'underline', title_at: 'inside', rail: 'off', rail_colors: [], rail_marks: 'off', frame_marks: 'off', edge_double: 'off' },
    variants: { instrument: 'wire', bar: 'solid', gauge: 'arc', readout: 'plain', lamp: 'dot', button: 'flat', tape: 'ticks' },
  }),
  theme: true,
};
export default oled;
