/**
 * The cockpit layouts document on the TypeScript side (docs/plans/specs/v2-panel-designer.md 6;
 * Rust keeps the file, contract/cockpit.rs, and checks only its envelope): every panel and look
 * is rebuilt by allowlist on each load (`parsePanel` / `parseLook` with `source: 'stored'`, so a
 * dangerous button the user kept stays), and the document for a save is built from the parsed
 * items only. Pure; node tests (tests/designerstore.test.ts).
 */
import type { CockpitDoc, CockpitFileState, CockpitLayoutsView, CockpitObject } from '../contract/cockpit';
import { parseLook, type Look } from './look.ts';
import { parsePanel, type NewerItem, type Panel, type PanelIssue } from './panel.ts';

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
  /** Items that could not be read at all, by id (kept out; a save drops them). */
  dropped: { kind: 'panel' | 'look'; id: string; error: string }[];
}

const ID = /^[A-Za-z0-9_-]{1,64}$/;

function entries(v: unknown): [string, unknown][] {
  return v && typeof v === 'object' && !Array.isArray(v) ? Object.entries(v as Record<string, unknown>).filter(([k]) => ID.test(k)) : [];
}

export function emptyLayouts(): LoadedLayouts {
  return { rev: 0, state: 'none', panels: Object.create(null), looks: Object.create(null), layouts: [], dropped: [] };
}

/** A layouts answer read into parsed panels and looks. */
export function loadLayouts(view: CockpitLayoutsView | null): LoadedLayouts {
  const out = emptyLayouts();
  if (!view || !view.doc) return out;
  out.rev = typeof view.doc.rev === 'number' ? view.doc.rev : 0;
  out.state = view.state;
  for (const [id, raw] of entries(view.doc.panels)) {
    const r = parsePanel(raw, { source: 'stored' });
    if (r.ok) out.panels[id] = { panel: r.panel, issues: r.issues, newer: r.newer };
    else out.dropped.push({ kind: 'panel', id, error: r.error });
  }
  for (const [id, raw] of entries(view.doc.looks)) {
    const r = parseLook(raw);
    if (r.ok) out.looks[id] = r.look;
    else out.dropped.push({ kind: 'look', id, error: r.error });
  }
  out.layouts = Array.isArray(view.doc.layouts) ? view.doc.layouts.filter((l) => !!l && typeof l === 'object' && !Array.isArray(l)).slice(0, 16) : [];
  return out;
}

/** The document a save sends: the parsed items only, `rev` as loaded (Rust sets the new one). */
export function docForSave(l: Pick<LoadedLayouts, 'rev' | 'panels' | 'looks' | 'layouts'>): CockpitDoc {
  const panels: Record<string, CockpitObject> = {};
  for (const [id, p] of Object.entries(l.panels)) if (ID.test(id)) panels[id] = JSON.parse(JSON.stringify(p.panel)) as CockpitObject;
  const looks: Record<string, CockpitObject> = {};
  for (const [id, k] of Object.entries(l.looks)) if (ID.test(id)) looks[id] = JSON.parse(JSON.stringify(k)) as CockpitObject;
  return { v: 1, rev: l.rev, panels, looks, layouts: l.layouts.map((x) => JSON.parse(JSON.stringify(x)) as CockpitObject) };
}

/** How many user-made panels there are (the Live screen's preview card shows with one or more). */
export function userPanelCount(l: LoadedLayouts): number {
  return Object.keys(l.panels).length;
}
