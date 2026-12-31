// The desk of the setup tests: an ultrawide main screen, a strip above it, an upright one on each side.
import type { MonitorInfo } from '../src/lib/display.ts';
export const mon = (name: string, x: number, y: number, width: number, height: number, primary = false): MonitorInfo => ({ name, x, y, width, height, scale: 1, primary, pixel_width: width, pixel_height: height });
export const MAIN = mon('MAIN', 1152, 720, 4096, 1728, true);
export const STRIP = mon('STRIP', 1920, 0, 2560, 720);
export const LEFT = mon('LEFT', 0, 560, 1152, 2048);
export const RIGHT = mon('RIGHT', 5248, 560, 1152, 2048);
export const DESK = [MAIN, STRIP, LEFT, RIGHT];
