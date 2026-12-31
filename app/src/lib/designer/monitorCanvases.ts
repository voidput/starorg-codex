/** The canvas sizes the player's own monitors give (CanvasSize.svelte). Apart, so no overlay page carries it. */
import { monitorName, monitorPixels, type MonitorInfo } from '../display.ts';
import { canvasOf } from './overlayDesigns.ts';

/** A canvas for each connected monitor, the main one first; two of one name and size once. */
export function monitorCanvases(list: readonly MonitorInfo[]): { w: number; h: number; label: string }[] {
  const out: { w: number; h: number; label: string }[] = [];
  const all = list.map((m, i) => ({ m, name: monitorName(m, i), ...monitorPixels(m) })).filter((x) => x.w > 0 && x.h > 0);
  for (const { m, name, w, h } of [...all.filter((x) => x.m.primary), ...all.filter((x) => !x.m.primary)]) {
    const label = `${list.length === 1 ? 'This monitor' : name} (${w} x ${h}${list.length > 1 && m.primary ? ', main' : ''})`;
    if (!out.some((x) => x.label === label)) out.push({ ...canvasOf(w, h), label });
  }
  return out;
}
