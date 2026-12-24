/**
 * What a small element shows (docs/plans/specs/v2-panel-designer.md 3.1): a value is never cut
 * with an ellipsis. In a cell too small for everything a readout drops its label first, then its
 * tone word (the tone's colour stays, and the value keeps its tone in the screen reader text),
 * then shrinks its type down to the look's label size, and last shows the value alone without
 * its unit. Widths are estimated from character counts (the bundled faces are near 0.6 em a
 * figure, bold caps with their letter spacing near 0.78 em; 8 % is kept spare), so the choice is a pure function of the cell's size. Node tests
 * (tests/designerfit.test.ts).
 */

/** Width of `chars` characters at `px` (a figure of the bundled faces is about 0.6 em; caps a little wider). */
export function textWidth(chars: number, px: number, caps = false): number {
  return chars * px * (caps ? 0.78 : 0.62);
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
  /** The look's variant: `row` puts the label beside the value. */
  row: boolean;
}

export interface ReadoutFit {
  label: boolean;
  tone: boolean;
  unit: boolean;
  /** The value's font size, CSS px. */
  valuePx: number;
  /** The label's font size, CSS px. */
  labelPx: number;
}

const GAP = 6;

/** Which parts of a readout show in its cell, and the value's size. */
export function readoutFit(i: ReadoutFitIn): ReadoutFit {
  const w = Math.max(0, i.w);
  const h = Math.max(0, i.h);
  const minPx = Math.max(9, Math.min(i.labelPx, i.valuePx));
  const unitW = (px: number) => (i.unit ? textWidth(i.unit.length, px * 0.6) + 3 : 0);
  const valueW = (px: number, unit: boolean) => textWidth(i.value.length, px) + (unit ? unitW(px) : 0);
  const toneW = (lpx: number) => (i.toneWord ? textWidth(i.toneWord.length, lpx * 0.85, true) + GAP : 0);
  const labelW = (lpx: number) => (i.label ? textWidth(i.label.length, lpx, true) : 0);
  // The label's size follows the cell's height as the CSS does (30 % of it at most).
  const labelPx = Math.max(8, Math.min(i.labelPx, h * 0.3));

  const fits = (label: boolean, tone: boolean, unit: boolean, px: number) => {
    const lineH = px * 1.15;
    const labelH = label && !i.row ? labelPx * 1.2 + 2 : 0;
    if (lineH + labelH > h + 0.5) return false;
    const valueLine = valueW(px, unit) + (tone ? toneW(labelPx) : 0);
    const width = i.row && label ? labelW(labelPx) + GAP + valueLine : Math.max(valueLine, label ? labelW(labelPx) : 0);
    return width * 1.08 <= w + 0.5;
  };

  const steps: [boolean, boolean, boolean][] = [
    [!!i.label, !!i.toneWord, !!i.unit],
    [false, !!i.toneWord, !!i.unit],
    [false, false, !!i.unit],
  ];
  // The value at its own size (capped by the height), then smaller, down to the label size.
  const top = Math.min(i.valuePx, Math.max(minPx, h / 1.15));
  for (const [label, tone, unit] of steps) if (fits(label, tone, unit, top)) return { label, tone, unit, valuePx: top, labelPx };
  for (let px = Math.floor(top) - 1; px >= minPx; px--) if (fits(false, false, !!i.unit, px)) return { label: false, tone: false, unit: !!i.unit, valuePx: px, labelPx };
  // Last: the value alone, as large as the width allows (never under 8 px).
  const alone = Math.max(8, Math.min(minPx, w / Math.max(1, textWidth(i.value.length, 1))));
  return { label: false, tone: false, unit: false, valuePx: Math.floor(alone), labelPx };
}

/**
 * Half the gap, in percent of the tape's length, that the scale labels keep around the mark so
 * none touches the pointer value's box (`chars` long at `px`, with 6 px of room each side).
 */
export function tapeGap(lengthPx: number, chars: number, px: number): number {
  if (!(lengthPx > 0)) return 50;
  return Math.min(50, ((textWidth(chars, px) / 2 + 10) / lengthPx) * 100);
}
