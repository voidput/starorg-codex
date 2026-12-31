/**
 * Phosphor: one green hue at several strengths on near-black; tones differ by strength and by their word,
 * never by hue; mono face, grid backdrop, corner marks, a faint scan.
 */
import { builtinLook } from '../_looks.ts';

export default builtinLook('phosphor', 40, 'Phosphor', 'One green hue, grid and corner marks', {
  bg: '#020904',
  surface: '#03110a',
  edge: '#4be08a73',
  heading: '#b4ffd0',
  muted: '#4fc983',
  text: '#7cf5ac',
  accent: '#7cf5ac',
  on_accent: '#021007',
  track: '#7cf5ac26',
  ok: '#3fb873',
  warn: '#a6ffc9',
  danger: '#f4fff8',
}, {
  shape: { corner: 'square', radius: 0, edge_width: 1, pad: 6, gap: 6 },
  type: { face: 'jetbrains_mono', label_size: 11, value_size: 22, caps: true },
  effects: { glow: 0.35, glow_on: 'all', scan: 0.25, backdrop: 'grid', motion: 'none' },
  frame: { frame: 'box', title_at: 'inside', rail: 'off', rail_colors: [], rail_marks: 'off', frame_marks: 'corners', edge_double: 'off' },
  variants: { instrument: 'scope', bar: 'segments', gauge: 'ring', readout: 'plain', lamp: 'dot', button: 'flat', tape: 'ladder' },
});
