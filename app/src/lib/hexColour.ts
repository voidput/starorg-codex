/**
 * Colours as `#RRGGBB`: contrast and mixing. Pure.
 */
export type Rgb = [number, number, number];

export function hexToRgb(hex: string): Rgb {
  const h = hex.replace('#', '');
  return [0, 2, 4].map((i) => parseInt(h.slice(i, i + 2), 16)) as Rgb;
}

export function rgbToHex([r, g, b]: Rgb): string {
  return '#' + [r, g, b].map((v) => Math.round(Math.min(255, Math.max(0, v))).toString(16).padStart(2, '0')).join('').toUpperCase();
}

function luminance([r, g, b]: Rgb): number {
  const ch = (v: number) => {
    const s = v / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * ch(r) + 0.7152 * ch(g) + 0.0722 * ch(b);
}

/** WCAG contrast ratio of two `#RRGGBB` colours. */
export function contrast(a: string, b: string): number {
  const la = luminance(hexToRgb(a));
  const lb = luminance(hexToRgb(b));
  return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05);
}

/** Text on a filled accent: near-black or white, whichever reads better. */
export function onAccent(color: string): string {
  return contrast(color, '#020617') >= contrast(color, '#FFFFFF') ? '#020617' : '#FFFFFF';
}

/** `over` at `alpha` on `base`, as the browser composites it. */
export function mixHex(base: string, over: string, alpha: number): string {
  const a = hexToRgb(base);
  const b = hexToRgb(over);
  return rgbToHex([0, 1, 2].map((i) => a[i]! * (1 - alpha) + b[i]! * alpha) as Rgb);
}
