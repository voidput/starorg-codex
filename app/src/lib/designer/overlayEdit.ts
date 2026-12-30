/**
 * The edits of an overlay design that its two editors share (docs/plans/specs/overlay-designer.md;
 * docs/plans/specs/game-overlay.md, Arrange on screen): the list of panels to add, adding, placing
 * and taking off a part, each with what the editor says about it. Pure; node tests
 * (tests/overlaydesigns.test.ts).
 */
import { PANEL_GROUPS } from './builtins/index.ts';
import { MAX_PARTS, addPart, duplicatePart, orderPart, patchPart, removePart, stepScale, type OverlayDesign, type OverlayPart, type PartRect } from './overlayDesigns.ts';
import { itemFrom, type PackItem } from './packItems.ts';
import type { Panel } from './panel.ts';

export interface PanelOffer {
  ref: string;
  panel: Panel;
  /** Whose it is, in words. */
  from: string;
}

/** The panels an overlay can take: the player's own, the built-in ones by group, the packs'. */
export function panelOffers(own: Readonly<Record<string, { panel: Panel }>>, packs: readonly PackItem[]): PanelOffer[] {
  return [
    ...Object.entries(own).map(([ref, p]) => ({ ref, panel: p.panel, from: 'yours' })),
    ...PANEL_GROUPS.flatMap((g) => Object.entries(g.panels).map(([ref, panel]) => ({ ref, panel, from: `built-in, ${g.label}` }))),
    ...packs.flatMap((it) => (it.panel && !Object.hasOwn(own, it.ref) ? [{ ref: it.ref, panel: it.panel.panel, from: itemFrom(it) }] : [])),
  ];
}

/** What a list of parts offers. `ref` null: the alerts in words. */
export interface PartOffer {
  ref: string | null;
  name: string;
  cells: readonly [number, number];
}

/** An edit made and what to say; no design: nothing was changed, and why. */
export interface PartEdit {
  design: OverlayDesign | null;
  /** The part to select. */
  id: string | null;
  say: string;
}

/** A part added to page `pi`: with its centre at `at`, or in the first free place (`keepCentre`: away from the screen's middle and the boxes of `avoid`). */
export function addOffer(d: OverlayDesign, pi: number, it: PartOffer, at?: { x: number; y: number }, keepCentre = false, avoid: readonly PartRect[] = []): PartEdit {
  const r = addPart(d, pi, it.ref ? { panel: it.ref, cells: it.cells } : 'alerts', at, keepCentre, avoid);
  if (r) return { ...r, say: `Added ${it.name}.` };
  return { design: null, id: null, say: (d.pages[pi]?.parts.length ?? 0) >= MAX_PARTS ? `A page holds ${MAX_PARTS} parts at most.` : 'This page already shows the alerts.' };
}

/** A part's own size in words: "85 %". */
export const sizeWords = (p: { scale?: number }): string => `${Math.round((p.scale ?? 1) * 100)} %`;

/** A part moved or sized, with its own size (`scale`) when given, and where it is now in the canvas's pixels. */
export function placePart(d: OverlayDesign, pi: number, id: string, r: PartRect, names: (p: OverlayPart) => string, scale?: number): { design: OverlayDesign; say: string } {
  const design = patchPart(d, pi, id, scale === undefined ? r : { ...r, scale });
  const p = design.pages[pi]?.parts.find((x) => x.id === id);
  const size = p && (scale !== undefined || p.scale !== undefined) ? `, size ${sizeWords(p)}` : '';
  return { design, say: p ? `${names(p)}: ${Math.round(p.x * d.w)}, ${Math.round(p.y * d.h)}, ${Math.round(p.w * d.w)} by ${Math.round(p.h * d.h)} pixels${size}.` : '' };
}

/** A part's own size set to `to`, its box with it around its centre (a Size stepper or field). */
export function sizePart(d: OverlayDesign, pi: number, id: string, to: number, names: (p: OverlayPart) => string): { design: OverlayDesign; say: string } | null {
  const p = d.pages[pi]?.parts.find((x) => x.id === id);
  if (!p) return null;
  const n = stepScale(p, p.scale ?? 1, to);
  return placePart(d, pi, id, n.rect, names, n.scale);
}

export function takeOffPart(d: OverlayDesign, pi: number, id: string, names: (p: OverlayPart) => string): { design: OverlayDesign; say: string } {
  const p = d.pages[pi]?.parts.find((x) => x.id === id);
  return { design: removePart(d, pi, id), say: `${p ? names(p) : 'The part'} taken off. Undo brings it back.` };
}

/** A copy of a part beside it, selected; nothing for the alerts or a full page, and why. */
export function copyPart(d: OverlayDesign, pi: number, id: string, names: (p: OverlayPart) => string): PartEdit {
  const p = d.pages[pi]?.parts.find((x) => x.id === id);
  const r = duplicatePart(d, pi, id);
  if (r) return { ...r, say: `${p ? names(p) : 'The part'} duplicated.` };
  return { design: null, id: null, say: p?.alerts ? 'A page shows the alerts once.' : `A page holds ${MAX_PARTS} parts at most.` };
}

/** A part one step over the next one (`1`) or under the one before (`-1`); nothing at the end of the order. */
export function stepPart(d: OverlayDesign, pi: number, id: string, by: 1 | -1, names: (p: OverlayPart) => string): PartEdit {
  const pg = d.pages[pi];
  const i = pg?.parts.findIndex((x) => x.id === id) ?? -1;
  const p = pg?.parts[i];
  if (!pg || !p || i + by < 0 || i + by >= pg.parts.length) return { design: null, id: null, say: by > 0 ? 'It is on top already.' : 'It is at the back already.' };
  return { design: orderPart(d, pi, id, by), id, say: by > 0 ? `${names(p)} moved over the next part.` : `${names(p)} moved under the part before.` };
}
