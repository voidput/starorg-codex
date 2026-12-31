/**
 * What changed between two rounds of an assistant's draft (docs/plans/specs/mcp-cockpit-designs.md,
 * "The workspace"): short lines, the same as for a change of the player's own item (drafts.ts
 * `draftChanges`), and which panels and parts to mark in the drawing.
 *
 * A draft's refs are places in a list: one panel put in front renames all the others. So the panels
 * and looks of the two rounds are paired by name first, then by place, and both rounds are built
 * with the same ids for a pair. Pure; node tests (tests/draftrounds.test.ts).
 */
import type { DesignDraftKind } from '../contract/designDrafts';
import type { Scene } from './anchors.ts';
import { draftChanges, type DraftReading } from './drafts.ts';
import { emptyLayouts, putDesign, putLook, putOverlayDesign, putPanel, type LoadedLayouts } from './layouts.ts';
import { toStored, walk, type Element, type Panel } from './panel.ts';
import { applyImport, type ImportPreview, type ImportResult } from './share.ts';

export type ReadRound = Extract<DraftReading, { ok: true }>;

/** Something to mark: a panel of a page of the newer round by its id there, or one part of it. */
export interface Mark {
  page: number;
  panel: string;
  part?: { kind: string; at: readonly number[] };
}

export interface RoundChange {
  lines: string[];
  marks: Mark[];
}

/** For each of `next` its partner in `prev`, or null: the first of its name, else the one at its place when neither has another. */
export function pair(prev: readonly string[], next: readonly string[]): (number | null)[] {
  const used = new Set<number>();
  const out = next.map((n) => {
    const i = prev.findIndex((p, k) => p === n && !used.has(k));
    if (i < 0) return null;
    used.add(i);
    return i;
  });
  return out.map((x, k) => {
    if (x !== null || k >= prev.length || used.has(k)) return x;
    used.add(k);
    return k;
  });
}

/** A random source that gives the same numbers for the same words: new items keep their ids from round to round, so a drawing is changed and not made anew. */
export function seeded(words: string): () => number {
  let h = 2166136261;
  for (let i = 0; i < words.length; i++) h = Math.imul(h ^ words.charCodeAt(i), 16777619);
  return () => {
    h = (h + 0x6d2b79f5) | 0;
    let t = Math.imul(h ^ (h >>> 15), 1 | h);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/** The slot an overlay has while it is compared; it is saved nowhere. */
const SLOT = 'overlay-1';
const NONE = { panelIds: [], lookIds: [], designIds: [], panelNames: [], lookNames: [], designNames: [] };

const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

/** The round's items under the ids given; `keep`: what the design uses from outside the file. */
function built(r: ReadRound, kind: DesignDraftKind, panels: readonly string[], looks: readonly string[]): ImportResult {
  const ids = Object.fromEntries([...r.preview.panels.map((x, i) => [`u${x.index}`, panels[i]!]), ...r.preview.looks.map((x, i) => [`l${x.index}`, looks[i]!]), ['d0', kind === 'overlay' ? SLOT : 'design-round']]);
  return applyImport(r.preview, NONE, seeded('round'), { ids, refs: r.keep?.refs ?? new Set(), packItems: r.keep?.packItems });
}

const names = (p: ImportPreview) => ({ panels: p.panels.map((x) => x.panel.name), looks: p.looks.map((x) => x.look.name) });
const flat = (p: Panel): Element[] => {
  const out: Element[] = [];
  for (const els of [p.elements, ...Object.values(p.shapes ?? {}).map((x) => x!.elements)]) walk(els, '', (e) => e.kind !== 'stack' && out.push(e));
  return out;
};

/** `scenes`: the two rounds as drawn (anchors.ts); `known`: the player's own and the packs' panels, for their names. */
export function roundChange(kind: DesignDraftKind, prev: ReadRound, next: ReadRound, scenes: { prev: Scene; next: Scene }, known: Readonly<Record<string, { panel: Panel }>> = {}): RoundChange {
  const a = names(prev.preview);
  const b = names(next.preview);
  const ids = (n: number, letter: string) => Array.from({ length: n }, (_, i) => `${letter}-old-${i}`);
  const oldPanels = ids(a.panels.length, 'panel');
  const oldLooks = ids(a.looks.length, 'look');
  const paired = (was: readonly string[], now: readonly string[], old: readonly string[], letter: string) => pair(was, now).map((i, k) => (i === null ? `${letter}-new-${k}` : old[i]!));
  const newPanels = paired(a.panels, b.panels, oldPanels, 'panel');
  const was = built(prev, kind, oldPanels, oldLooks);
  const now = built(next, kind, newPanels, paired(a.looks, b.looks, oldLooks, 'look'));

  let base: LoadedLayouts = emptyLayouts();
  for (const x of was.panels) base = { ...base, ...putPanel(base, x.id, x.panel) } as LoadedLayouts;
  for (const x of was.looks) base = { ...base, ...putLook(base, x.id, x.look) } as LoadedLayouts;
  if (was.design) base = { ...base, ...putDesign(base, was.design) } as LoadedLayouts;
  if (was.overlay) base = { ...base, ...putOverlayDesign(base, SLOT, was.overlay) } as LoadedLayouts;
  const lines = draftChanges(now, base, { ...known, ...base.panels });

  // The marks: a panel that is new on its page or has another place, else the parts that differ in it.
  const idOf = (r: ReadRound, list: readonly string[]) => new Map(r.preview.panels.map((x, i) => [`u${x.index}`, list[i]!]));
  const wasId = idOf(prev, oldPanels);
  const nowId = idOf(next, newPanels);
  const before = new Map(was.panels.map((x) => [x.id, x.panel]));
  const after = new Map(now.panels.map((x) => [x.id, x.panel]));
  const marks: Mark[] = [];
  const pages = pair(scenes.prev.pages.map((p) => p.name), scenes.next.pages.map((p) => p.name));
  for (const [page, pg] of scenes.next.pages.entries()) {
    const from = pages[page] === null ? [] : [...scenes.prev.pages[pages[page]!]!.panels];
    for (const x of pg.panels) {
      const id = x.ref === null ? '' : (nowId.get(x.ref) ?? x.ref);
      const twins = from.filter((y) => (y.ref === null ? '' : (wasId.get(y.ref) ?? y.ref)) === id);
      const old = twins.find((y) => same(y.box, x.box)) ?? twins[0];
      if (old) from.splice(from.indexOf(old), 1);
      if (!old || !same(old.box, x.box)) {
        marks.push({ page, panel: x.id });
        continue;
      }
      const p = before.get(id);
      const q = after.get(id);
      if (!p || !q || same(toStored(p), toStored(q))) continue;
      const rest = flat(p).map((e) => JSON.stringify(e));
      const parts = flat(q).filter((e) => {
        const i = rest.indexOf(JSON.stringify(e));
        if (i >= 0) rest.splice(i, 1);
        return i < 0;
      });
      if (!parts.length) marks.push({ page, panel: x.id });
      for (const e of parts) marks.push({ page, panel: x.id, part: { kind: e.kind, at: e.at } });
    }
  }
  return { lines, marks };
}
