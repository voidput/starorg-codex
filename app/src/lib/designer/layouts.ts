/**
 * The cockpit layouts document on the TypeScript side (docs/plans/specs/v2-panel-designer.md 6;
 * Rust keeps the file, contract/cockpit.rs, and checks only its envelope): every panel and look
 * is rebuilt by allowlist on each load (`parsePanel` / `parseLook` with `source: 'stored'`, so a
 * dangerous button the user kept stays), and the document for a save is built from the parsed
 * items only. An item nobody changed goes back as it came, so that what a later version of the app
 * wrote into it is still there after a save by this one. Pure; node tests (tests/designerstore.test.ts).
 */
import './wheelMenu.ts';
import type { CockpitDoc, CockpitFileState, CockpitLayoutsView, CockpitObject } from '../contract/cockpit';
import { parseLook, type Look } from './look.ts';
import { parsePanel, toStored, type NewerItem, type Panel, type PanelIssue } from './panel.ts';
import { withHeader } from './headers.ts';
import { layoutsFor, parseDesigns, type Design } from './designs.ts';
import { freeOverlaySlot, parseOverlays, type OverlayDesign, type OverlaySlot } from './overlayDesigns.ts';
import { parseOverlaySources, type OverlaySource, type PanelSlot } from './overlaySources.ts';

export interface StoredPanel {
  panel: Panel;
  issues: PanelIssue[];
  newer: NewerItem[];
}

export interface LoadedLayouts {
  rev: number;
  state: CockpitFileState;
  panels: Record<string, StoredPanel>;
  looks: Record<string, Look>;
  layouts: CockpitObject[];
  /** Panel overlay sources by slot (lib/designer/overlaySources.ts). */
  overlays: Partial<Record<PanelSlot, OverlaySource>>;
  /** Overlay designs by slot (lib/designer/overlayDesigns.ts). */
  overlayDesigns: Partial<Record<OverlaySlot, OverlayDesign>>;
  /**
   * Items this build could not read (made by a newer version, or damaged), by id: not shown, but
   * kept as they came and written back unchanged by every save (`unread`).
   */
  dropped: { kind: 'panel' | 'look'; id: string; error: string; newer: boolean }[];
  /** The raw objects of `dropped`, by kind and id. */
  unread: { panels: Record<string, CockpitObject>; looks: Record<string, CockpitObject>; overlayDesigns: Record<string, CockpitObject> };
  /** What the last Replace of an assistant's draft wrote over, as saved (drafts.ts `parseBefore` reads it); null: nothing. */
  before: CockpitObject | null;
  /** The header row's choice as it is in the file (headers.ts); null: none anywhere. */
  headers: CockpitObject | null;
}

const ID = /^[A-Za-z0-9_-]{1,64}$/;

function entries(v: unknown): [string, unknown][] {
  return v && typeof v === 'object' && !Array.isArray(v) ? Object.entries(v as Record<string, unknown>).filter(([k]) => ID.test(k)) : [];
}

export function emptyLayouts(): LoadedLayouts {
  return { rev: 0, state: 'none', panels: Object.create(null), looks: Object.create(null), layouts: [], overlays: {}, overlayDesigns: {}, dropped: [], unread: { panels: Object.create(null), looks: Object.create(null), overlayDesigns: {} }, before: null, headers: null };
}

/** What a parsed item was in the file, and what it is as text: written back while that is the same. */
const asRead = new WeakMap<object, { raw: CockpitObject; text: string }>();
function came<T extends object>(item: T, raw: unknown, stored: unknown = item): T {
  asRead.set(item, { raw: raw as CockpitObject, text: JSON.stringify(stored) });
  return item;
}
/** The item for the file: as it came, or when it was changed, as it is now. */
function forFile(item: object, stored: object = item): CockpitObject {
  const text = JSON.stringify(stored);
  const was = asRead.get(item);
  return was?.text === text ? was.raw : (JSON.parse(text) as CockpitObject);
}

/** A layouts answer read into parsed panels and looks. */
export function loadLayouts(view: CockpitLayoutsView | null): LoadedLayouts {
  const out = emptyLayouts();
  if (!view || !view.doc) return out;
  out.rev = typeof view.doc.rev === 'number' ? view.doc.rev : 0;
  out.state = view.state;
  for (const [id, raw] of entries(view.doc.panels)) {
    const r = parsePanel(raw, { source: 'stored' });
    if (r.ok) out.panels[id] = { panel: came(r.panel, raw, toStored(r.panel)), issues: r.issues, newer: r.newer };
    else {
      out.dropped.push({ kind: 'panel', id, error: r.error, newer: r.newer });
      out.unread.panels[id] = raw as CockpitObject;
    }
  }
  for (const [id, raw] of entries(view.doc.looks)) {
    const r = parseLook(raw);
    if (r.ok) out.looks[id] = came(r.look, raw);
    else {
      out.dropped.push({ kind: 'look', id, error: r.error, newer: r.newer });
      out.unread.looks[id] = raw as CockpitObject;
    }
  }
  out.overlays = parseOverlaySources(view.doc.overlays);
  for (const [k, v] of Object.entries(out.overlays)) if (v) came(v, view.doc.overlays![k]);
  const od = parseOverlays(view.doc.overlay_designs);
  for (const [k, v] of Object.entries(od.designs)) if (v) came(v, view.doc.overlay_designs![k]);
  out.overlayDesigns = od.designs;
  out.unread.overlayDesigns = od.unread as Record<string, CockpitObject>;
  const b = view.doc.before;
  out.before = b && typeof b === 'object' && !Array.isArray(b) ? b : null;
  const h = view.doc.headers;
  out.headers = h && typeof h === 'object' && !Array.isArray(h) ? h : null;
  out.layouts = Array.isArray(view.doc.layouts) ? view.doc.layouts.filter((l) => !!l && typeof l === 'object' && !Array.isArray(l)).slice(0, 16) : [];
  return out;
}

/**
 * The document a save sends, `rev` as loaded (Rust sets the new one): the parsed items as stored
 * (an element this build does not know goes back under its own kind with its own fields), and
 * every item this build could not read written back as it came, so no save loses one.
 */
export function docForSave(l: Pick<LoadedLayouts, 'rev' | 'panels' | 'looks' | 'layouts'> & { unread?: LoadedLayouts['unread']; overlays?: LoadedLayouts['overlays']; overlayDesigns?: LoadedLayouts['overlayDesigns']; before?: LoadedLayouts['before']; headers?: LoadedLayouts['headers'] }): CockpitDoc {
  const panels: Record<string, CockpitObject> = {};
  for (const [id, raw] of Object.entries(l.unread?.panels ?? {})) if (ID.test(id)) panels[id] = raw;
  for (const [id, p] of Object.entries(l.panels)) if (ID.test(id)) panels[id] = forFile(p.panel, toStored(p.panel));
  const looks: Record<string, CockpitObject> = {};
  for (const [id, raw] of Object.entries(l.unread?.looks ?? {})) if (ID.test(id)) looks[id] = raw;
  for (const [id, k] of Object.entries(l.looks)) if (ID.test(id)) looks[id] = forFile(k);
  const overlays: Record<string, CockpitObject> = {};
  for (const [k, v] of Object.entries(l.overlays ?? {})) if (v) overlays[k] = forFile(v);
  const designs: Record<string, CockpitObject> = { ...l.unread?.overlayDesigns };
  for (const [k, v] of Object.entries(l.overlayDesigns ?? {})) if (v) designs[k] = forFile(v);
  return { v: 1, rev: l.rev, panels, looks, layouts: l.layouts.map((x) => JSON.parse(JSON.stringify(x)) as CockpitObject), overlays, ...(Object.keys(designs).length ? { overlay_designs: designs } : {}), ...(l.before ? { before: l.before } : {}), ...(l.headers ? { headers: l.headers } : {}) };
}

/** How many user-made panels there are (the Live screen's preview card shows with one or more). */
export function userPanelCount(l: LoadedLayouts): number {
  return Object.keys(l.panels).length;
}

// ---- Item edits (the designer's saves) ----------------------------------------------------------

/** The parts of the document a save replaces. */
export type LayoutsParts = Pick<LoadedLayouts, 'panels' | 'looks' | 'layouts'> & { unread?: LoadedLayouts['unread']; overlays?: LoadedLayouts['overlays']; overlayDesigns?: LoadedLayouts['overlayDesigns']; /** Absent: as it is in the file; null: none any more. */ before?: LoadedLayouts['before']; /** The same. */ headers?: LoadedLayouts['headers'] };

const partsOf = (l: LayoutsParts): LayoutsParts => ({ panels: { ...l.panels }, looks: { ...l.looks }, layouts: [...l.layouts], ...(l.unread ? { unread: l.unread } : {}), ...(l.overlays ? { overlays: { ...l.overlays } } : {}), ...(l.overlayDesigns ? { overlayDesigns: { ...l.overlayDesigns } } : {}), ...(l.before !== undefined ? { before: l.before } : {}), ...(l.headers !== undefined ? { headers: l.headers } : {}) });

/** The document with a header row chosen (headers.ts `withHeader`). */
export function putHeader(l: LayoutsParts, win: string | null, to: string | null | undefined): LayoutsParts {
  return { ...partsOf(l), headers: withHeader(l.headers ?? null, win, to) };
}

/** The document with a user panel put in (added or replaced) under `id`. */
export function putPanel(l: LayoutsParts, id: string, panel: Panel): LayoutsParts {
  const out = partsOf(l);
  out.panels[id] = { panel, issues: [], newer: [] };
  return out;
}

export function dropPanel(l: LayoutsParts, id: string): LayoutsParts {
  const out = partsOf(l);
  delete out.panels[id];
  return out;
}

export function putLook(l: LayoutsParts, id: string, look: Look): LayoutsParts {
  const out = partsOf(l);
  out.looks[id] = look;
  return out;
}

export function dropLook(l: LayoutsParts, id: string): LayoutsParts {
  const out = partsOf(l);
  delete out.looks[id];
  return out;
}

/** The screen designs in the document (lib/designer/designs.ts), and every other layout object as it came. */
export function designsOf(l: Pick<LoadedLayouts, 'layouts'>): { designs: Design[]; others: CockpitObject[] } {
  const r = parseDesigns(l.layouts);
  return { designs: r.designs, others: r.others as CockpitObject[] };
}

/** The document with a design put in (replacing the one with its id, else added at the end); the others as they came. */
export function putDesign(l: LayoutsParts, design: Design): LayoutsParts {
  const { designs, raws, others } = parseDesigns(l.layouts);
  const i = designs.findIndex((d) => d.id === design.id);
  const next = i >= 0 ? raws.map((d, k) => (k === i ? design : d)) : [...raws, design];
  return { ...partsOf(l), layouts: layoutsFor(next, others) as CockpitObject[] };
}

export function dropDesign(l: LayoutsParts, id: string): LayoutsParts {
  const { designs, raws, others } = parseDesigns(l.layouts);
  return { ...partsOf(l), layouts: layoutsFor(raws.filter((_, k) => designs[k]!.id !== id), others) as CockpitObject[] };
}

/** Every panel id in the file, unread ones included (a new id must be none of them). */
export function panelIdsInUse(l: Pick<LoadedLayouts, 'panels' | 'unread'>): string[] {
  return [...Object.keys(l.panels), ...Object.keys(l.unread.panels)];
}

/** Every look id in the file, unread ones included. */
export function lookIdsInUse(l: Pick<LoadedLayouts, 'looks' | 'unread'>): string[] {
  return [...Object.keys(l.looks), ...Object.keys(l.unread.looks)];
}

/** The document with a panel overlay source put in its slot. */
export function putOverlay(l: LayoutsParts, slot: PanelSlot, src: OverlaySource): LayoutsParts {
  const out = partsOf(l);
  out.overlays = { ...(out.overlays ?? {}), [slot]: src };
  return out;
}

export function dropOverlay(l: LayoutsParts, slot: PanelSlot): LayoutsParts {
  const out = partsOf(l);
  const o = { ...(out.overlays ?? {}) };
  delete o[slot];
  out.overlays = o;
  return out;
}

/** The document with an overlay design put in its slot (its id says which). */
export function putOverlayDesign(l: LayoutsParts, slot: OverlaySlot, d: OverlayDesign): LayoutsParts {
  return { ...partsOf(l), overlayDesigns: { ...(l.overlayDesigns ?? {}), [slot]: { ...d, id: slot } } };
}

/** Undo of a delete: back in its own slot, or in the first free one when something took it since. */
export function restoreOverlayDesign(l: LayoutsParts, slot: OverlaySlot, d: OverlayDesign): { parts: LayoutsParts; slot: OverlaySlot } {
  const designs = l.overlayDesigns ?? {};
  const taken = !!designs[slot] || Object.hasOwn(l.unread?.overlayDesigns ?? {}, slot);
  const to = taken ? freeOverlaySlot(designs, l.unread?.overlayDesigns) : slot;
  if (!to) throw new Error('Every overlay place is taken: delete one to bring this one back.');
  return { parts: putOverlayDesign(l, to, d), slot: to };
}

export function dropOverlayDesign(l: LayoutsParts, slot: OverlaySlot): LayoutsParts {
  const o = { ...(l.overlayDesigns ?? {}) };
  delete o[slot];
  return { ...partsOf(l), overlayDesigns: o };
}
