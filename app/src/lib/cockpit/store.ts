/**
 * The cockpit document (docs/plans/specs/telemetry-interactive-cockpit.md, section 5): stages 1-2
 * keep it in localStorage under `starorg.cockpit.doc`, written by this module only; the other
 * windows of the app follow the `storage` event (`watchDoc`). A paired device keeps its own in
 * its own origin's storage. Stage 1 holds the quick bars only (`layouts` stays empty).
 *
 * Everything read is checked and rebuilt from named fields (`parseDoc`): unknown keys go, action
 * ids must look like the game's (`a-z`, `0-9`, `_`, at most 64), at most 16 a set. A document
 * written by a newer version (`v` above 1) is never written over: the bars use the built-ins.
 * Pure but for the storage handed in, so node tests run it (tests/controlsets.test.ts).
 */
import { BAR_MAX, BAR_SETS, DEFAULT_SETS, type BarSetId } from './controlSets.ts';

export const COCKPIT_DOC_KEY = 'starorg.cockpit.doc';
export const DOC_VERSION = 1;

/** The quick bar of one surface. */
export type BarSurface = 'main' | 'display' | 'phone';
export const BAR_SURFACES: readonly BarSurface[] = ['main', 'display', 'phone'];

export interface QuickBarDoc {
  id: string;
  name: string;
  sets: Partial<Record<BarSetId, string[]>>;
}

export interface CockpitDoc {
  v: 1;
  rev: number;
  /** Stage 2 on. */
  layouts: unknown[];
  bars: QuickBarDoc[];
  assign: { main: string; display: Record<string, string>; pop: Record<string, never>; phone?: string };
}

/** The rule `trigger::valid_action_name` applies in Rust. */
export function validActionId(s: unknown): s is string {
  return typeof s === 'string' && (/^[a-z0-9_]{1,64}$/.test(s) || s === 'toggleEquipHelmet');
}

export function emptyDoc(): CockpitDoc {
  return { v: 1, rev: 0, layouts: [], bars: [], assign: { main: 'main', display: { '1': 'display' }, pop: {} } };
}

const BAR_NAME: Record<BarSurface, string> = { main: 'Main window', display: 'Cockpit display', phone: 'This device' };

function cleanSet(v: unknown): string[] | null {
  if (!Array.isArray(v)) return null;
  const out: string[] = [];
  for (const x of v) if (validActionId(x) && !out.includes(x) && out.length < BAR_MAX) out.push(x);
  return out;
}

function cleanBar(v: unknown): QuickBarDoc | null {
  if (!v || typeof v !== 'object') return null;
  const o = v as Record<string, unknown>;
  if (!(BAR_SURFACES as readonly unknown[]).includes(o.id)) return null;
  const id = o.id as BarSurface;
  const sets: Partial<Record<BarSetId, string[]>> = {};
  const raw = o.sets && typeof o.sets === 'object' ? (o.sets as Record<string, unknown>) : {};
  for (const s of BAR_SETS) {
    const c = cleanSet(raw[s]);
    if (c) sets[s] = c;
  }
  return { id, name: BAR_NAME[id], sets };
}

/** The document a stored text holds: checked and rebuilt; `newer` when a later version wrote it (never written over). */
export function parseDoc(text: string | null | undefined): { doc: CockpitDoc; newer: boolean } {
  if (!text) return { doc: emptyDoc(), newer: false };
  let v: unknown;
  try {
    v = JSON.parse(text);
  } catch {
    return { doc: emptyDoc(), newer: false };
  }
  if (!v || typeof v !== 'object') return { doc: emptyDoc(), newer: false };
  const o = v as Record<string, unknown>;
  if (typeof o.v === 'number' && o.v > DOC_VERSION) return { doc: emptyDoc(), newer: true };
  const doc = emptyDoc();
  doc.rev = typeof o.rev === 'number' && Number.isInteger(o.rev) && o.rev >= 0 ? o.rev : 0;
  const seen = new Set<string>();
  for (const b of Array.isArray(o.bars) ? o.bars : []) {
    const c = cleanBar(b);
    if (c && !seen.has(c.id)) {
      seen.add(c.id);
      doc.bars.push(c);
    }
  }
  return { doc, newer: false };
}

/** The bar of a surface: the saved one, else the built-in sets. */
export function barOf(doc: CockpitDoc, surface: BarSurface): QuickBarDoc {
  return doc.bars.find((b) => b.id === surface) ?? { id: surface, name: BAR_NAME[surface], sets: {} };
}

/** A set's actions: the saved list, else the built-in one; a context without either shows `default`. */
export function setOf(bar: QuickBarDoc, set: BarSetId): string[] {
  const own = bar.sets[set] ?? (DEFAULT_SETS[set] ? [...DEFAULT_SETS[set]!] : null);
  if (own) return own;
  return bar.sets.default ?? [...(DEFAULT_SETS.default ?? [])];
}

/** Whether the bar has its own (saved) list for this set. */
export function hasOwnSet(bar: QuickBarDoc, set: BarSetId): boolean {
  return Array.isArray(bar.sets[set]);
}

/** The document with one bar's set replaced (or reset to the built-in with `null`), one revision on. */
export function withSet(doc: CockpitDoc, surface: BarSurface, set: BarSetId, list: readonly string[] | null): CockpitDoc {
  const bar = barOf(doc, surface);
  const sets = { ...bar.sets };
  if (list === null) delete sets[set];
  else sets[set] = cleanSet(list) ?? [];
  const bars = [...doc.bars.filter((b) => b.id !== surface), { ...bar, sets }];
  return { ...doc, rev: doc.rev + 1, bars };
}

// ---- Editing a set (the bar editor's buttons) ---------------------------------------------------

export function moveUp(list: readonly string[], i: number): string[] {
  if (i <= 0 || i >= list.length) return [...list];
  const out = [...list];
  [out[i - 1], out[i]] = [out[i]!, out[i - 1]!];
  return out;
}

export function moveDown(list: readonly string[], i: number): string[] {
  if (i < 0 || i >= list.length - 1) return [...list];
  const out = [...list];
  [out[i], out[i + 1]] = [out[i + 1]!, out[i]!];
  return out;
}

export function removeAt(list: readonly string[], i: number): string[] {
  return list.filter((_, j) => j !== i);
}

/** Add at the end; nothing when it is there already, not a game id, or the set is full. */
export function addAction(list: readonly string[], action: string): string[] {
  if (!validActionId(action) || list.includes(action) || list.length >= BAR_MAX) return [...list];
  return [...list, action];
}

// ---- Storage ------------------------------------------------------------------------------------

type Store = Pick<Storage, 'getItem' | 'setItem'>;

export function loadDoc(storage: Store | null | undefined): { doc: CockpitDoc; newer: boolean } {
  try {
    return parseDoc(storage?.getItem(COCKPIT_DOC_KEY));
  } catch {
    return { doc: emptyDoc(), newer: false };
  }
}

/**
 * Write the document; false when storage is blocked or a newer version's document is there (it
 * is never written over).
 */
export function saveDoc(storage: Store | null | undefined, doc: CockpitDoc): boolean {
  if (!storage) return false;
  try {
    if (parseDoc(storage.getItem(COCKPIT_DOC_KEY)).newer) return false;
    storage.setItem(COCKPIT_DOC_KEY, JSON.stringify(doc));
    return true;
  } catch {
    return false;
  }
}

/**
 * One set's edit over the document as stored now, not this window's copy of it: the windows share
 * one document and each edits its own bar, so a missed `storage` event must not let this window
 * write back a stale copy of another window's bar. `mine` is the base only when storage has no
 * document, cannot be read, or holds a newer version's (then nothing is saved anyway).
 */
export function withSetStored(storage: Store | null | undefined, mine: CockpitDoc, surface: BarSurface, set: BarSetId, list: readonly string[] | null): CockpitDoc {
  let base = mine;
  try {
    const text = storage?.getItem(COCKPIT_DOC_KEY);
    if (text) {
      const r = parseDoc(text);
      if (!r.newer) base = r.doc;
    }
  } catch {
    // Unreadable: this window's copy.
  }
  return withSet(base, surface, set, list);
}

/** Follow the document another window writes. Returns the stop function. */
export function watchDoc(cb: (r: { doc: CockpitDoc; newer: boolean }) => void): () => void {
  if (typeof window === 'undefined') return () => {};
  const on = (e: StorageEvent) => {
    if (e.key === COCKPIT_DOC_KEY) cb(parseDoc(e.newValue));
  };
  window.addEventListener('storage', on);
  return () => window.removeEventListener('storage', on);
}
