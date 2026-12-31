/**
 * StarOrg Instrument. The StarOrg Instrument Design Language flagship look: void plates with
 * recessed wells, cyan accent notch and hairlines, cut corners, Orbitron caps with Inter tabular
 * figures, soft edge glow, tile lamps and tactile hardware keycaps.
 */
import { builtinLook, type BuiltinLook } from '../_looks.ts';

const starorgInstrument: BuiltinLook = {
  ...builtinLook('starorg-instrument', 67, 'StarOrg Instrument', 'Void plates, cut corners, tactile keycaps and cyan edge glow', {
    bg: '#030712',
    surface: '#0b1220',
    edge: '#3cc8ff3d',
    heading: '#f8fafc',
    muted: '#94a3b8',
    text: '#f8fafc',
    accent: '#3cc8ff',
    on_accent: '#04121a',
    track: '#94a3b829',
    ok: '#86efac',
    warn: '#ffc247',
    danger: '#ff5470',
  }, {
    shape: { corner: 'cut', radius: 10, edge_width: 1, pad: 12, gap: 10 },
    type: { face: 'orbitron', value_face: 'inter', label_size: 11, value_size: 24, caps: true },
    effects: { glow: 0.35, glow_on: 'edges', scan: 0, backdrop: 'none', motion: 'fade' },
    frame: { frame: 'cut', title_at: 'inside', rail: 'off', rail_colors: [], rail_marks: 'off', frame_marks: 'off', edge_double: 'off' },
    variants: { instrument: 'orbit', bar: 'solid', gauge: 'arc', readout: 'plain', lamp: 'tile', button: 'keycap', tape: 'ticks' },
  }),
  theme: true,
};
export default starorgInstrument;
