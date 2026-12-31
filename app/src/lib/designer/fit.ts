/**
 * What a small element shows (docs/plans/specs/v2-panel-designer.md 3.1): a value is never cut
 * with an ellipsis. In a cell too small for everything a readout drops its tone word first (the
 * tone's colour stays, and the value keeps its tone in the screen reader text), then shrinks its
 * type down to the look's label size, then drops its unit; then the label goes on two lines (two
 * words or more) and the value shrinks to 9.5 px with it, and only then the label goes: a value
 * without its name says nothing (the render check flags it, `dropped`). Widths are estimated from character counts (the bundled faces are near 0.6 em a
 * figure, bold caps with their letter spacing near 0.78 em; 8 % is kept spare), so the choice is a pure function of the cell's size. Node tests
 * (tests/designerfit.test.ts).
 */
import type { DrawElement, TextSize } from './panel.ts';

/** Width of `chars` characters at `px` (a figure of the bundled faces is about 0.6 em; caps a little wider). */
export function textWidth(chars: number, px: number, caps = false): number {
  return chars * px * (caps ? 0.78 : 0.62);
}

/** The height a page keeps on a phone lying on its side: twelve rows a finger can hit. */
export const LYING_H = 640;
/**
 * The height a page of `w` by `h` is laid out for. A phone on its side has no room for twelve rows:
 * the page keeps its size there and scrolls. A long low strip (from 3:1) is a display of its own
 * and is always shown whole.
 */
export const pageHeight = (w: number, h: number): number => (h > 0 && h < 480 && w > h && w / h < 3 ? LYING_H : h);

/**
 * How high a page's message line is drawn while it warns: its own `row` where that holds words of
 * `px` (the size of the page's large readouts), else down to `limit`, where the content of the
 * panels below it begins: over their titles whole, never half, and over nothing else.
 */
export const warningHeight = (row: number, limit: number, px: number): number => (px / 0.72 + 18 <= row ? row : Math.max(row, Math.floor(limit)));

/** Smallest type a small cell shrinks its words to; under it they are cut with an ellipsis. */
export const MIN_WORD_PX = 11;

/** The accent notch before a title set inside the frame (customPanel.css `.cp-title::before`): 3 px and a 6 px gap. */
export const TITLE_NOTCH = 9;
/**
 * The room a panel's title has on a body `w` wide: less the STALE tag (`staleW`), a tab's slant and
 * padding (16), and the notch where the look draws one (title inside, not on an elbow, underline or
 * tab frame).
 */
export function titleRoom(w: number, frame: { frame?: string; title_at?: string } | undefined, staleW = 0): number {
  return w - staleW - (frame?.frame === 'tab' ? 16 : 0) - titleNotch(frame);
}
/** The type and the sides of the line that says whose values a panel shows (customPanel.css `.cp-from`). */
export const FROM_PX = 11;
const FROM_SIDES = 12 + 8;
/**
 * How a panel's title shares its line with "from Feed" (`from`, null: none): the title's room, the
 * px the line took of it, and whether the two are drawn on two lines, because on one the title
 * would be cut at the smallest type. The line itself is never left out.
 */
export function titleShare(room: number, titleChars: number, from: string | null): { room: number; took: number; wrap: boolean } {
  if (from === null) return { room, took: 0, wrap: false };
  const took = textWidth(from.length, FROM_PX) + FROM_SIDES;
  return room - took >= textWidth(titleChars, MIN_WORD_PX, true) ? { room: room - took, took, wrap: false } : { room, took: 0, wrap: true };
}

/** The px the title's notch takes in this frame: TITLE_NOTCH, or 0 where none is drawn. */
export function titleNotch(frame: { frame?: string; title_at?: string } | undefined): number {
  const f = frame?.frame;
  return (frame?.title_at ?? 'inside') === 'inside' && f !== 'elbow' && f !== 'underline' && f !== 'tab' ? TITLE_NOTCH : 0;
}

/** What an element's `size` does to the look's value and label size. */
export const SIZE_FACTOR: Readonly<Record<TextSize, { value: number; label: number }>> = {
  m: { value: 1, label: 1 },
  l: { value: 1.8, label: 1.15 },
  xl: { value: 3.2, label: 1.3 },
};

/**
 * How much larger a look's type is drawn on a whole screen of `w` by `h` CSS px, so a page reads
 * at arm's length: 1 up to a tablet, about 1.4 on a 2560x720 strip, 1.5 on a 1080p monitor. By
 * the screen's area, so turning it changes nothing. A panel drawn on its own keeps 1.
 */
export function surfaceScale(w: number, h: number): number {
  if (!(w > 0 && h > 0)) return 1;
  return Math.round(Math.min(2.2, Math.max(1, Math.sqrt(w * h) / 950)) * 100) / 100;
}

/** How much wider a look's face runs than the others (Orbitron is a wide one, Barlow Condensed a narrow one). */
export const FACE_WIDTH: Readonly<Record<string, number>> = { inter: 1, jetbrains_mono: 1, orbitron: 1.22, barlow_condensed: 0.74 };

/** The smallest a name is drawn in a panel (a readout's label goes no lower either). */
export const LEAST_LABEL_PX = 9.5;

/**
 * A look's label size (titles, names) as drawn at `scale`, CSS px. On a display read at arm's length
 * (a scale over 1) at least 14 px times it: a narrow face needs 16 to read as well, a wide one 12.
 * On a tablet or a phone, and in a panel on its own, the look's own size.
 *
 * `own`: an overlay part's own size (overlayDesigns.ts `scale`). The label goes with it in
 * proportion, so a part scaled by a corner looks the same, only smaller or larger; smaller, never
 * under `LEAST_LABEL_PX` (nor under the size it would have, where that is less).
 */
export function labelSize(size: number, scale: number, wide = 1, own = 1): number {
  const least = scale > 1 ? (wide < 1 ? 16 : wide > 1 ? 12 : 14) : 0;
  const at = Math.max(size, least) * scale;
  return own === 1 ? at : Math.max(at * own, Math.min(at, LEAST_LABEL_PX));
}

const KEYS: ReadonlySet<string> = new Set(['button', 'toggle', 'selector', 'stepper', 'wheel', 'wheel_menu']);

/**
 * Whether the names in a panel's body, `w` wide, need more room than a wide face leaves them at the
 * smallest readable size: then the body is set in the plain face and only the title keeps the wide
 * one (PanelBody). By names and cells alone, so the values never turn it.
 */
export function namesTight(elements: readonly DrawElement[], w: number, wide: number, readout = 'plain'): boolean {
  if (!(w > 0) || wide <= 1) return false;
  return elements.some((e) => {
    const cell = (w * e.at[2]) / 24 - 8;
    const [names, room] = e.kind === 'lamps' ? [e.items.map((x) => x.label ?? x.signal.split('.').at(-1) ?? ''), cell / (e.columns ?? Math.min(4, e.items.length)) - 20] : ['label' in e && typeof e.label === 'string' ? [e.label] : [], KEYS.has(e.kind) ? cell - 16 : e.kind !== 'readout' ? cell : readout === 'row' ? cell / 2 : readout === 'boxed' ? cell - 16 : cell];
    // A bar's name shares its line with the figure and a mark, a timer's with its icon.
    const beside = e.kind === 'bar' && e.dir !== 'up' ? 6 : e.kind === 'timer' ? 2 : 'icon' in e && e.icon ? 2 : 0;
    return names.some((n) => textWidth(n.length + beside, MIN_WORD_PX, true) * wide > room);
  });
}

/**
 * How many columns a grid of lamps gets in `w` by `h`: `want`, or fewer where a name would have to
 * go under the smallest readable size and the rows stay high enough for name over state (34 px and
 * the gap), or, in a cell that small anyway (34 px high, 96 wide: the name alone, the state its
 * colour; customPanel.css), for the name on one line (22 px).
 */
export function lampColumns(i: { w: number; h: number; n: number; name: number; want: number; wide?: number }): number {
  if (!(i.w > 0 && i.h > 0)) return i.want;
  const need = textWidth(i.name, MIN_WORD_PX, true) * (i.wide ?? 1) + 18;
  for (let c = i.want; c >= 1; c--) {
    const row = i.h / Math.ceil(i.n / c);
    if (c < i.want && row < 42 && !(row >= 22 && i.w / c <= 96)) break;
    if (i.w / c - 4 >= need) return c;
  }
  return i.want;
}

export interface ReadoutFitIn {
  /** The cell's inner size, CSS px. */
  w: number;
  h: number;
  label: string;
  value: string;
  unit: string;
  /** The tone word shown beside the value (empty for none). */
  toneWord: string;
  labelPx: number;
  valuePx: number;
  /** The face's own width (`FACE_WIDTH`). */
  wide?: number;
  /** The look's variant: `row` puts the label beside the value. */
  row: boolean;
  /**
   * The label beside the value because the row is too short to have it above (ReadoutElement): as
   * `row`, and the label may be as tall as the line, not 30 % of the cell.
   */
  beside?: boolean;
}

/** The tone word's size beside a label of `labelPx`. */
export const toneWordPx = (labelPx: number): number => Math.max(MIN_WORD_PX, Math.round(labelPx * 7.5) / 10);

export interface ReadoutFit {
  label: boolean;
  tone: boolean;
  unit: boolean;
  /** The value's font size, CSS px. */
  valuePx: number;
  /** The label's font size, CSS px. */
  labelPx: number;
  /** The label on two lines (it has two words or more): only where one line would leave it out. */
  lines?: 2;
}

const GAP = 6;

/** A value's length in figures: M, W and % run about half a figure wider, other capitals a little ("SCM", "NAV", "90%"). */
const figures = (v: string): number => v.length + 0.45 * (v.match(/[MWm%]/g)?.length ?? 0) + 0.12 * (v.match(/[A-LN-VX-Z]/g)?.length ?? 0);

/** Which parts of a readout show in its cell, and the value's size. */
export function readoutFit(i: ReadoutFitIn): ReadoutFit {
  // A wide face is a narrower cell.
  const w = Math.max(0, i.w) / (i.wide ?? 1);
  const h = Math.max(0, i.h);
  // A large figure may get as small as 12 px before its name goes.
  const minPx = Math.max(9, Math.min(i.labelPx, i.valuePx, 12));
  const unitW = (px: number) => (i.unit ? textWidth(figures(i.unit), Math.max(11, px * 0.5)) + 3 : 0);
  const chars = figures(i.value);
  const valueW = (px: number, unit: boolean) => textWidth(chars, px) + (unit ? unitW(px) : 0);
  const toneW = (lpx: number) => (i.toneWord ? textWidth(i.toneWord.length, toneWordPx(lpx), true) + GAP : 0);
  const labelW = (lpx: number) => (i.label ? textWidth(i.label.length, lpx, true) : 0);
  // The label's size follows its cell as the CSS does: 30 % of the height at most, shrunk to the
  // width (in a row, to half of it), 11 px at least.
  let labelPx = i.label ? wordPx(i.label.length, i.row ? w / 2 : w, Math.max(9.5, Math.min(i.labelPx, h * (i.beside ? 0.7 : 0.3)))) : i.labelPx;

  // A name goes to 9.5 px before a figure stands there without one.
  if (i.label && !i.row && labelW(labelPx) > w) labelPx = Math.max(9.5, Math.floor((w / textWidth(i.label.length, 1, true)) * 10) / 10);

  const fits = (label: boolean, tone: boolean, unit: boolean, px: number) => {
    const lineH = px * 1.17;
    const labelH = label && !i.row ? labelPx * 1.2 + 2 : 0;
    if (lineH + labelH > h + 0.5) return false;
    if (label && !i.row && labelW(labelPx) > w + 0.5) return false;
    const valueLine = (valueW(px, unit) + (tone ? toneW(labelPx) : 0)) * 1.08;
    return (i.row && label ? labelW(labelPx) + GAP : 0) + valueLine <= w + 0.5;
  };
  const top = Math.min(i.valuePx, Math.max(minPx, h / 1.15));
  const out = (label: boolean, tone: boolean, unit: boolean, px: number): ReadoutFit => ({ label, tone, unit, valuePx: px, labelPx });
  // The tone word goes first (the colour says it too), then the value shrinks beside its label:
  // a figure that does not say what it is is worse than a smaller one.
  if (fits(!!i.label, !!i.toneWord, !!i.unit, top)) return out(!!i.label, !!i.toneWord, !!i.unit, top);
  for (let px = top; px >= minPx; px = Math.floor(px) - (px === Math.floor(px) ? 1 : 0)) if (fits(!!i.label, false, !!i.unit, px)) return out(!!i.label, false, !!i.unit, px);
  // Then the unit.
  if (fits(!!i.label, false, false, minPx)) return out(!!i.label, false, false, minPx);
  // A value never stands without its name while one fits: the name on two lines where it has two
  // words (the label wraps), and the value smaller, down to the least a name is drawn at, before the
  // name goes.
  if (i.label && !i.row) {
    const words = i.label.trim().split(/\s+/);
    // An icon comes as padding on the label (two characters): it stands on the first line.
    const pad = i.label.length - i.label.trim().length;
    const halves = pad + (words.length > 1 ? Math.min(...words.slice(1).map((_, k) => Math.max(words.slice(0, k + 1).join(' ').length, words.slice(k + 1).join(' ').length))) : i.label.trim().length);
    const named = (lines: 1 | 2, px: number, least: number, unit: boolean): ReadoutFit | null => {
      const chars = lines === 2 ? halves : i.label.length;
      const lpx = Math.max(least, Math.min(i.labelPx, h * 0.3, w / textWidth(chars, 1, true)));
      if (lpx > i.labelPx || textWidth(chars, lpx, true) > w + 0.5) return null;
      if (px * 1.17 + (lpx * 1.2 + 2) * lines - (lines === 2 ? 2 : 0) > h + 0.5) return null;
      if (valueW(px, unit) * 1.08 > w + 0.5) return null;
      return { label: true, tone: false, unit, valuePx: px, labelPx: Math.round(lpx * 10) / 10, ...(lines === 2 ? { lines: 2 } : {}) };
    };
    // A name at 11 px on two lines before one line under it.
    const at = (px: number, unit: boolean) => named(1, px, MIN_WORD_PX, unit) ?? (words.length > 1 ? named(2, px, MIN_WORD_PX, unit) : null) ?? named(1, px, LEAST_LABEL_PX, unit) ?? (words.length > 1 ? named(2, px, LEAST_LABEL_PX, unit) : null);
    const down = (px: number) => Math.floor(px) - (px === Math.floor(px) ? 1 : 0);
    // The value as large as the room has, with its unit; then without; then under 12 px.
    for (const unit of i.unit ? [true, false] : [false]) for (let px = top; px >= minPx; px = down(px)) { const got = at(px, unit); if (got) return got; }
    for (let px = Math.min(minPx, 11); px >= LEAST_LABEL_PX; px = Math.max(LEAST_LABEL_PX, down(px))) {
      const got = at(px, false);
      if (got) return got;
      if (px === LEAST_LABEL_PX) break;
    }
  }
  // Last, the label.
  if (fits(false, !!i.toneWord, !!i.unit, top)) return out(false, !!i.toneWord, !!i.unit, top);
  for (let px = top; px >= minPx; px = Math.floor(px) - (px === Math.floor(px) ? 1 : 0)) if (fits(false, false, !!i.unit, px)) return out(false, false, !!i.unit, px);
  // Last: the value alone, as large as the width allows (never under 8 px).
  const alone = Math.max(8, Math.min(minPx, w / Math.max(1, textWidth(chars, 1))));
  return out(false, false, false, Math.floor(alone));
}

/** The size at which `chars` bold capitals fit `w` px, at most `px`, never under `MIN_WORD_PX`. */
export function wordPx(chars: number, w: number, px: number): number {
  if (!(w > 0) || chars <= 0) return px;
  return Math.round(Math.max(Math.min(px, MIN_WORD_PX), Math.min(px, w / textWidth(chars, 1, true))) * 10) / 10;
}

/** A bar's words: its label at one end, its value and tone word at the other. The tone word goes first (`mark`: a "!" stands for it), then the type shrinks. */
export function barFit(i: { w: number; h: number; label: string; value: string; toneWord: string; mark?: boolean; /** The value is drawn this much larger (a danger). */ big?: number; labelPx: number; stacked: boolean; wide?: number }): { px: number; tone: boolean } {
  const w = i.w / (i.wide ?? 1);
  if (!(w > 0)) return { px: i.labelPx, tone: !!i.toneWord };
  const px = Math.min(i.labelPx, Math.max(MIN_WORD_PX, i.h * 0.4));
  const value = i.value.length * (i.big ?? 1);
  const chars = (tone: boolean) => (i.stacked ? Math.max(i.label.length, value, tone ? i.toneWord.length : 0) : i.label.length + value + 1 + (tone ? i.toneWord.length + 1 : i.mark ? 2 : 0));
  // The tone word is drawn at 22 % of the cell's height at most: under 11 px it says nothing.
  const tone = !!i.toneWord && i.h * 0.22 >= MIN_WORD_PX && textWidth(chars(true), px, true) <= w;
  return { px: wordPx(chars(tone), w, px), tone };
}

/**
 * Half the gap, in percent of the tape's length, that the scale labels keep around the mark so
 * none touches the pointer value's box (`chars` long at `px`, with 6 px of room each side).
 */
export function tapeGap(lengthPx: number, chars: number, px: number): number {
  if (!(lengthPx > 0)) return 50;
  return Math.min(50, ((textWidth(chars, px) / 2 + 10) / lengthPx) * 100);
}
