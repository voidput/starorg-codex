/**
 * Clean. The look every ready-made cockpit starts with (owner, 2026-12-25): charcoal plates with soft
 * corners and hairlines, one blue, plain words, no bands, glow or capitals. Colour is left to the tones.
 */
import { builtinLook, type BuiltinLook } from '../_looks.ts';

const clean: BuiltinLook = {
  ...builtinLook('clean', 65, 'Clean', 'Charcoal and one blue, soft corners, nothing extra', {
    bg: '#0b0d10',
    surface: '#15181d',
    edge: '#ffffff1f',
    heading: '#e6e9ee',
    muted: '#a4adb9',
    text: '#f5f7fa',
    accent: '#5b9dff',
    on_accent: '#06101f',
    track: '#ffffff33',
    ok: '#6be8aa',
    warn: '#ffb84a',
    danger: '#ff6166',
  }, {
    shape: { corner: 'round', radius: 12, edge_width: 1, pad: 12, gap: 10 },
    type: { face: 'inter', label_size: 13, value_size: 24, caps: false },
    effects: { glow: 0, glow_on: 'edges', scan: 0, backdrop: 'none', motion: 'fade' },
    frame: { frame: 'box', title_at: 'inside', rail: 'off', rail_colors: [], rail_marks: 'off', frame_marks: 'off', edge_double: 'off' },
    variants: { instrument: 'hairline', bar: 'solid', gauge: 'arc', readout: 'plain', lamp: 'dot', button: 'flat', tape: 'ticks' },
  }),
  theme: true,
};
export default clean;
