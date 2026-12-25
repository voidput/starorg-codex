/** The stream overlay's hud theme as a look: its own colour values (app/src/overlay.css, graphic style). */
import { overlayLook } from '../_looks.ts';

export default overlayLook('hud', 10, 'HUD', 'The stream overlay: see-through, cyan', {
  bg: '#060e1800',
  surface: '#060e18a6',
  edge: '#52d6ff47',
  heading: '#eef8ff',
  muted: '#c4d8e6',
  text: '#eef8ff',
  accent: '#52d6ff',
  on_accent: '#06101a',
  track: '#eaf6ff29',
  ok: '#5ee0a0',
  warn: '#ffc83d',
  danger: '#ff5a5f',
});
