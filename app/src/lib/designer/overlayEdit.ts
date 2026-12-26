/**
 * The edits of an overlay design that its two editors share (docs/plans/specs/overlay-designer.md;
 * docs/plans/specs/game-overlay.md, Arrange on screen): the list of panels to add, adding, placing
 * and taking off a part, each with what the editor says about it. Pure; node tests
 * (tests/overlaydesigns.test.ts).
 */
import { PANEL_GROUPS } from './builtins/index.ts';
import { MAX_PARTS, addPart, patchPart, removePart, stepScale, type OverlayDesign, type OverlayPart, type PartRect } from './overlayDesigns.ts';
import type { PackItem } from './packItems.ts';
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
    ...packs.flatMap((it) => (it.panel && !Object.hasOwn(own, it.ref) ? [{ ref: it.ref, panel: it.panel.panel, from: `pack: ${it.packName}` }] : [])),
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

/** A part added to page `pi`: with its centre at `at`, or in the first free place. */
export function addOffer(d: OverlayDesign, pi: number, it: PartOffer, at?: { x: number; y: number }): PartEdit {
  const r = addPart(d, pi, it.ref ? { panel: it.ref, cells: it.cells } : 'alerts', at);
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
