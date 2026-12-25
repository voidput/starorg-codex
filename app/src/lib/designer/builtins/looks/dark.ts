/** The stream overlay's dark theme as a look: its own colour values (app/src/overlay.css, graphic style). */
import { overlayLook } from '../_looks.ts';

export default overlayLook('dark', 20, 'Dark', 'The overlay, dark plate', {
  bg: '#0e101400',
  surface: '#0e1014a6',
  edge: '#ffffff29',
  heading: '#eef8ff',
  muted: '#c9ced6',
  text: '#eef8ff',
  accent: '#dfe6ee',
  on_accent: '#06101a',
  track: '#f2f4f729',
  ok: '#5ee0a0',
  warn: '#ffc83d',
  danger: '#ff5a5f',
});
