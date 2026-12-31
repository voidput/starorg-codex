/**
 * The player's screens in setup: drawn to scale, numbered, and named by where each sits, so a
 * screen can be told apart without its model name. Pure (tests/monitormap.test.ts).
 */
import { monitorName, monitorPixels, type MonitorInfo } from '../../lib/display.ts';

/** The desktop's main screen, else the one at the origin, else the first. */
export const mainOf = (list: readonly MonitorInfo[]): MonitorInfo | null => list.find((m) => m.primary) ?? list.find((m) => m.x === 0 && m.y === 0) ?? list[0] ?? null;

/** Main first, then left to right, top to bottom: a screen's number is its place here plus one. */
export function screenOrder(list: readonly MonitorInfo[]): MonitorInfo[] {
  const main = mainOf(list);
  return [...list].sort((a, b) => Number(b === main) - Number(a === main) || a.x - b.x || a.y - b.y);
}

export const screenNumber = (list: readonly MonitorInfo[], m: MonitorInfo): number => screenOrder(list).indexOf(m) + 1;

export interface MapRect {
  monitor: MonitorInfo;
  n: number;
  main: boolean;
  x: number;
  y: number;
  w: number;
  h: number;
}

/** Every screen fitted into a box of `boxW` by `boxH`, to one scale and in the middle of it. */
export function layout(list: readonly MonitorInfo[], boxW: number, boxH: number): MapRect[] {
  if (!list.length) return [];
  const left = Math.min(...list.map((m) => m.x));
  const top = Math.min(...list.map((m) => m.y));
  const w = Math.max(...list.map((m) => m.x + m.width)) - left;
  const h = Math.max(...list.map((m) => m.y + m.height)) - top;
  if (!(w > 0 && h > 0)) return [];
  const k = Math.min(boxW / w, boxH / h);
  const [dx, dy] = [(boxW - w * k) / 2, (boxH - h * k) / 2];
  const main = mainOf(list);
  return screenOrder(list).map((m, i) => ({ monitor: m, n: i + 1, main: m === main, x: dx + (m.x - left) * k, y: dy + (m.y - top) * k, w: m.width * k, h: m.height * k }));
}

/** Where a screen sits: the larger of the two centre offsets, each as a share of the main screen. */
export function placeWord(m: MonitorInfo, main: MonitorInfo | null): string {
  if (!main || m === main) return 'Main screen';
  const dx = (m.x + m.width / 2 - (main.x + main.width / 2)) / main.width;
  const dy = (m.y + m.height / 2 - (main.y + main.height / 2)) / main.height;
  if (Math.abs(dx) >= Math.abs(dy)) return `${dx < 0 ? 'Left' : 'Right'} of the main screen`;
  return `${dy < 0 ? 'Above' : 'Below'} the main screen`;
}

/** Its model or name; null for one known only by a Windows device path, whose number is not the screen's here. */
const nameOf = (m: MonitorInfo): string | null => (m.model || (m.name && !m.name.startsWith('\\\\')) ? monitorName(m) : null);

/** "Screen 2: above the main screen, 2560 x 720, XENEON EDGE". */
export function screenLabel(list: readonly MonitorInfo[], m: MonitorInfo): string {
  const { w, h } = monitorPixels(m);
  const where = placeWord(m, mainOf(list));
  const name = nameOf(m);
  return [`Screen ${screenNumber(list, m)}: ${where[0]!.toLowerCase()}${where.slice(1)}`, `${w} x ${h}`, ...(name ? [name] : [])].join(', ');
}

/** The same, short, inside a sentence: "the main screen", "screen 2". */
export const shortScreen = (list: readonly MonitorInfo[], m: MonitorInfo): string => (m === mainOf(list) ? 'the main screen' : `screen ${screenNumber(list, m)}`);
