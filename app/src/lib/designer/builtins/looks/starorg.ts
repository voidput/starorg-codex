/**
 * StarOrg. The app's own look on a cockpit (UI redesign, 2.1): its void plates and cyan, names in
 * Orbitron capitals with plain Inter figures, cut corners, a hairline of the accent and a soft glow
 * on the edges only. The colours are the tokens of app/src/app.css.
 */
import { builtinLook, type BuiltinLook } from '../_looks.ts';

const starorg: BuiltinLook = {
  ...builtinLook('starorg', 66, 'StarOrg', "The app's own: void plates, cyan, cut corners", {
    bg: '#020617',
    surface: '#0f172a',
    edge: '#3cc8ff47',
    heading: '#3cc8ff',
    muted: '#94a3b8',
    text: '#f8fafc',
    accent: '#3cc8ff',
    on_accent: '#04121a',
    track: '#94a3b833',
    ok: '#86efac',
    warn: '#ffc247',
    danger: '#ff5470',
  }, {
    shape: { corner: 'cut', radius: 10, edge_width: 1, pad: 12, gap: 10 },
    type: { face: 'orbitron', value_face: 'inter', label_size: 11, value_size: 24, caps: true },
    effects: { glow: 1, glow_on: 'edges', scan: 0, backdrop: 'none', motion: 'fade' },
    frame: { frame: 'cut', title_at: 'inside', rail: 'off', rail_colors: [], rail_marks: 'off', frame_marks: 'off', edge_double: 'off' },
    variants: { instrument: 'needle', bar: 'solid', gauge: 'arc', readout: 'plain', lamp: 'tile', button: 'flat', tape: 'ticks' },
  }),
  theme: true,
};
export default starorg;
