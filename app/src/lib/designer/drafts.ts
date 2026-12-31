/**
 * An assistant's cockpit drafts on the app's side (docs/plans/specs/mcp-cockpit-designs.md): a
 * draft is read as an import (`buildPreview`), shown, and saved only by the player's click.
 *
 * - `readDraft`: the preview, what is told to the assistant, and for a change of the player's own
 *   item what it takes the place of (`over`).
 * - `applyDraft`: the items as they would be saved: new ones (Save as new), or over the player's
 *   (Replace), which keeps their ids.
 * - `replaceEdit` / `bringBack`: the edit of the layouts document. A Replace puts what it writes
 *   over into the document's `before`, in the same save, so it can be brought back after a restart
 *   too; another Replace of what the assistant wrote keeps the player's own version there. Bringing
 *   it back puts the replaced one there: going back and forth loses nothing.
 * - `draftChanges`: a change in short plain lines.
 *
 * Pure; node tests (tests/designerdrafts.test.ts).
 */
import './wheelMenu.ts';
import { INSTRUMENT_WORDS, type Instrument } from './instrumentStyle.ts';
import type { CockpitObject } from '../contract/cockpit';
import type { DesignDraft, DesignDraftKind, DesignDraftPart } from '../contract/designDrafts';
import { BUILTIN_PANELS } from './builtins/index.ts';
import { MAX_DESIGNS, SHAPE_LABEL, designLookRefs, designPanelRefs, panelsIn, parseDesign, renamePlace, type Design } from './designs.ts';
import { elementName, freshId } from './editor.ts';
import { designsOf, dropDesign, dropLook, dropOverlayDesign, dropPanel, lookIdsInUse, panelIdsInUse, putDesign, putLook, putOverlayDesign, putPanel, type LayoutsParts, type LoadedLayouts } from './layouts.ts';
import { BUILTIN_LOOKS, parseLook, type Look } from './look.ts';
import { SWITCH_LABEL, switchesOf } from './appSwitch.ts';
import { buttonsOf, parsePanel, toStored, type Element, type Panel } from './panel.ts';
import { applyImport, buildPreview, type ImportKeep, type ImportPreview, type ImportResult, crc32 } from './share.ts';
import { freeOverlaySlot, isOverlaySlot, overlayLookRefs, overlayPanelRefs, parseOverlay, type OverlayDesign, type OverlaySlot } from './overlayDesigns.ts';
import { cleanText } from './text.ts';

/** The player's item a draft is a change of, with its own panels and looks the draft changes. */
export interface DraftOver {
  id: string;
  name: string;
  /** The file's refs to the player's ids, checked: each is an item the changed design uses. */
  ids: Record<string, string>;
  /** Saved since the assistant read it. */
  stale: boolean;
  /** Items to be written over that other designs or panel overlays use too, and which. */
  shared: { name: string; by: string[] }[];
  /** It has parts of a newer version, which a Replace would lose. */
  newer: boolean;
}

export type DraftReading = { ok: true; preview: ImportPreview; over: DraftOver | null; keep: ImportKeep | null; parts: DesignDraftPart[] } | { ok: false; error: string; parts: DesignDraftPart[] };

export interface ReadOpts {
  keepDangerous?: boolean;
  gameActions?: ReadonlySet<string> | null;
  /** Panels of the content packs that are on, by id (the player's own are added). */
  panels?: Readonly<Record<string, { panel: Panel }>>;
}

const designOf = (l: LoadedLayouts, id: string): Design | null => designsOf(l).designs.find((d) => d.id === id) ?? null;
const overlayOf = (l: LayoutsParts, id: string): OverlayDesign | null => (isOverlaySlot(id) ? (l.overlayDesigns?.[id] ?? null) : null);

/** A design or a stream overlay of the player's with what it names; null for a panel or a look. */
function wholeOf(l: LoadedLayouts, kind: DesignDraftKind, id: string): { name: string; panels: string[]; looks: string[] } | null {
  const d = kind === 'design' ? designOf(l, id) : null;
  if (d) return { name: d.name, panels: designPanelRefs(d), looks: designLookRefs(d) };
  const o = kind === 'overlay' ? overlayOf(l, id) : null;
  return o && { name: o.name, panels: overlayPanelRefs(o), looks: overlayLookRefs(o) };
}

/** Designs and panel overlays that use a panel or a look, but for `except`, by name. */
function usersOf(l: LoadedLayouts, kind: 'panel' | 'look', id: string, except: string | null): string[] {
  const designs = designsOf(l).designs.filter((d) => d.id !== except && (kind === 'panel' ? designPanelRefs(d) : designLookRefs(d)).includes(id)).map((d) => d.name);
  const overlays = Object.values(l.overlays).filter((o) => o && o[kind] === id).map((o) => `${o!.name} (panel overlay)`);
  const whole = Object.values(l.overlayDesigns).filter((o) => o && o.id !== except && (kind === 'panel' ? overlayPanelRefs(o) : overlayLookRefs(o)).includes(id)).map((o) => `${o!.name} (overlay)`);
  return [...designs, ...overlays, ...whole];
}

/** What the draft takes the place of; null for a new one, and when that item is gone. */
function overOf(d: DesignDraft, l: LoadedLayouts): DraftOver | null {
  if (!d.replaces) return null;
  const { id, rev } = d.replaces;
  const out: DraftOver = { id, name: '', ids: {}, stale: rev !== l.rev, shared: [], newer: false };
  const panel = (ref: string, pid: string, except: string | null) => {
    const p = Object.hasOwn(l.panels, pid) ? l.panels[pid]! : null;
    if (!p) return false;
    out.ids[ref] = pid;
    out.newer ||= p.newer.length > 0;
    const by = usersOf(l, 'panel', pid, except);
    if (by.length) out.shared.push({ name: p.panel.name, by });
    return true;
  };
  const look = (ref: string, lid: string, except: string | null) => {
    if (!Object.hasOwn(l.looks, lid)) return false;
    out.ids[ref] = lid;
    const by = usersOf(l, 'look', lid, except);
    if (by.length) out.shared.push({ name: l.looks[lid]!.name, by });
    return true;
  };
  if (d.kind === 'panel') return panel('u0', id, null) ? { ...out, name: l.panels[id]!.panel.name } : null;
  if (d.kind === 'look') return look('l0', id, null) ? { ...out, name: l.looks[id]!.name } : null;
  const cur = wholeOf(l, d.kind, id);
  if (!cur) return null;
  out.ids.d0 = id;
  out.name = cur.name;
  // The first check refused a wrong `own`; the file is still only a file, so it is looked at again.
  const { panels, looks } = cur;
  const seen = new Set<string>();
  for (const [ref, to] of Object.entries(d.own ?? {})) {
    if (typeof to !== 'string' || seen.has(to)) continue;
    seen.add(to);
    if (/^u\d{1,2}$/.test(ref) && panels.includes(to)) panel(ref, to, id);
    else if (/^l\d$/.test(ref) && looks.includes(to)) look(ref, to, id);
  }
  return out;
}

const MAX_PARTS = 40;

/** What the import left out or changed, in words for the assistant. */
function partsOf(p: ImportPreview): DesignDraftPart[] {
  const out: DesignDraftPart[] = [];
  const add = (path: string, what: string, detail = '') => out.push({ path, what, detail });
  for (const x of p.panels) {
    const at = (path: string) => `panels.${x.index}${path ? `.${path}` : ''}`;
    for (const b of x.removed) add(at(b.path), 'dangerous_removed', `${b.actionName}: left out unless the player ticks to keep it`);
    for (const i of x.issues) if (i.code !== 'dangerous_removed') add(at(i.path), i.code, i.detail ?? '');
    for (const n of x.newer) add(at(n.path), n.what === 'signal' ? 'unknown_signal' : n.what === 'kind' ? 'unknown_kind' : 'more', n.what === 'more' ? `${n.count ?? 0} more` : n.name);
    for (const i of x.identity) add(at(i.path), 'identity_signal', 'reads "Not shown here" on every screen');
  }
  for (const x of p.looks) {
    for (const i of x.issues) add(`looks.${x.index}.${i.path}`, i.code);
    if (x.failures.length) add(`looks.${x.index}`, 'contrast', `${x.failures.length} pairs of colours are too close to read well`);
  }
  for (const i of p.design?.issues ?? []) add(`layouts.0.${i.path}`, 'changed', i.what);
  for (const ref of p.design?.missing ?? []) add('layouts.0', 'unknown_panel', ref);
  for (const i of p.overlay?.issues ?? []) add(`overlays.0.${i.path}`, 'changed', i.what);
  for (const ref of p.overlay?.missing ?? []) add('overlays.0', 'unknown_panel', ref);
  for (const u of p.unreadable) add('', 'unreadable', u);
  return out.length > MAX_PARTS ? [...out.slice(0, MAX_PARTS), { path: '', what: 'more', detail: `${out.length - MAX_PARTS} more` }] : out;
}

/** A draft read as an import, over the layouts as they are now. */
export function readDraft(d: DesignDraft, l: LoadedLayouts, opts: ReadOpts = {}): DraftReading {
  const cur = d.kind === 'design' && d.replaces ? designOf(l, d.replaces.id) : null;
  const was = d.replaces ? wholeOf(l, d.kind, d.replaces.id) : null;
  const refs = new Set(was ? [...was.panels, ...was.looks] : []);
  const there = { ...opts.panels, ...l.panels };
  const known = new Map([...refs].map((r) => [r, there[r]?.panel.name ?? cur?.pack_items?.[r]?.name ?? r]));
  const r = buildPreview(d.document, { keepDangerous: opts.keepDangerous, gameActions: opts.gameActions, known });
  if (!r.ok) return { ok: false, error: r.error, parts: [] };
  const over = overOf(d, l);
  const keep: ImportKeep | null = was || over ? { ids: over?.ids ?? {}, refs, packItems: cur?.pack_items } : null;
  return { ok: true, preview: r.preview, over, keep, parts: partsOf(r.preview) };
}

/** The draft's items as they would be saved. `replace`: over the player's own. */
export function applyDraft(r: Extract<DraftReading, { ok: true }>, l: LoadedLayouts, replace: boolean, rand: () => number = Math.random): ImportResult {
  const { designs } = designsOf(l);
  const over = new Set(replace && r.over ? Object.values(r.over.ids) : []);
  const names = <T>(m: Readonly<Record<string, T>>, name: (x: T) => string) => Object.entries(m).filter(([id]) => !over.has(id)).map(([, x]) => name(x));
  const res = applyImport(
    r.preview,
    {
      panelIds: panelIdsInUse(l),
      lookIds: lookIdsInUse(l),
      designIds: designs.map((d) => d.id),
      panelNames: names(l.panels, (x) => x.panel.name),
      lookNames: names(l.looks, (x) => x.name),
      designNames: designs.filter((d) => !over.has(d.id)).map((d) => d.name),
      overlayNames: Object.values(l.overlayDesigns).filter((o) => !over.has(o.id)).map((o) => o.name),
    },
    rand,
    r.keep && (replace ? r.keep : { ...r.keep, ids: {} }),
  );
  // A panel the draft names but neither carries nor may keep is "not there" on the card, so it must
  // not become one of the player's or of a pack by its id: that one's buttons were never shown.
  if (res.overlay && replace && r.over) {
    // The player's own switches: a draft never turns one on, and a Replace leaves them as they are.
    const now = overlayOf(l, r.over.id);
    if (now) res.overlay = { ...res.overlay, id: now.id, crime_stat: now.crime_stat, sound: now.sound };
  } else if (res.overlay) res.overlay = { ...res.overlay, id: freeOverlaySlot(l.overlayDesigns, l.unread.overlayDesigns) ?? 'overlay' };
  const named: { panel: string; tabs?: string[] }[] = [...(res.design?.pages.flatMap((pg) => pg.panels) ?? []), ...(res.overlay?.pages.flatMap((pg) => pg.parts.filter((x): x is typeof x & { panel: string } => !!x.panel)) ?? [])];
  if (named.length) {
    const mine = new Set(res.panels.map((x) => x.id));
    const taken = [...panelIdsInUse(l), ...mine, ...(r.keep?.refs ?? [])];
    const none = new Map<string, string>();
    const sure = (ref: string): string => {
      if (mine.has(ref) || Object.hasOwn(BUILTIN_PANELS, ref) || r.keep?.refs.has(ref)) return ref;
      if (!none.has(ref)) none.set(ref, freshId('gone', [...taken, ...none.values()], rand));
      return none.get(ref)!;
    };
    for (const x of named) renamePlace(x, sure);
  }
  return res;
}

/** The id of the item the draft became. */
export const savedId = (res: ImportResult): string => res.design?.id ?? res.overlay?.id ?? res.panels[0]?.id ?? res.looks[0]!.id;

const plain = <T>(v: T): T => JSON.parse(JSON.stringify(v)) as T;

function putAll(l: LayoutsParts, res: ImportResult): LayoutsParts {
  let next = l;
  for (const x of res.panels) next = putPanel(next, x.id, x.panel);
  for (const x of res.looks) next = putLook(next, x.id, x.look);
  if (res.design) next = putDesign(next, res.design);
  if (res.overlay && isOverlaySlot(res.overlay.id)) next = putOverlayDesign(next, res.overlay.id, res.overlay);
  return next;
}

/** Whether another design fits (Rust keeps 16 layouts). */
export const roomForDesign = (l: LayoutsParts): boolean => {
  const { designs, others } = designsOf(l);
  return designs.length + others.length < MAX_DESIGNS;
};

/** Where another stream overlay goes, or null when all 8 are used. */
export const roomForOverlay = (l: Pick<LoadedLayouts, 'overlayDesigns' | 'unread'>): OverlaySlot | null => freeOverlaySlot(l.overlayDesigns, l.unread.overlayDesigns);

export const addEdit = (res: ImportResult) => (l: LayoutsParts): LayoutsParts => putAll(l, res);

// ---- Replace and the version before it --------------------------------------------------------------

/** What a Replace wrote over. `null` for an item it added: bringing back takes it out again. */
export interface Before {
  /** Unix milliseconds. */
  at: number;
  kind: DesignDraftKind;
  id: string;
  name: string;
  panels: Record<string, Panel | null>;
  looks: Record<string, Look | null>;
  /** With `kind` design, null: it was deleted when this was kept. */
  design: Design | null;
  /** The same with `kind` overlay. */
  overlay?: OverlayDesign | null;
  /** The kept version is the player's own: the mark (`markOf`) of what the assistant's Replace left in its place. */
  wrote: string | null;
  /** The kept version is what an assistant wrote, with no edit of the player's in it. */
  theirs: boolean;
}

type Items = Pick<Before, 'kind' | 'id' | 'name'> & { panels: string[]; looks: string[] };
const itemsOf = (b: Before): Items => ({ kind: b.kind, id: b.id, name: b.name, panels: Object.keys(b.panels), looks: Object.keys(b.looks) });
const itemsWritten = (res: ImportResult, over: DraftOver, kind: DesignDraftKind): Items => ({ kind, id: over.id, name: over.name, panels: res.panels.map((x) => x.id), looks: res.looks.map((x) => x.id) });

/** The items as they are now, as the file has them. */
function stateOf(l: LayoutsParts, what: Items) {
  const design = what.kind === 'design' ? (designsOf(l).designs.find((d) => d.id === what.id) ?? null) : null;
  const panels = Object.fromEntries(what.panels.map((id) => [id, Object.hasOwn(l.panels, id) ? toStored(l.panels[id]!.panel) : null]));
  const looks = Object.fromEntries(what.looks.map((id) => [id, Object.hasOwn(l.looks, id) ? l.looks[id]! : null]));
  // Only where it is one: the marks of the versions kept before stay as they were.
  return plain({ panels, looks, design, ...(what.kind === 'overlay' ? { overlay: overlayOf(l, what.id) } : {}) });
}

/** A short mark of the items' state, to see later whether they were edited. */
function markOf(l: LayoutsParts, what: Items): string {
  const text = JSON.stringify(sorted(stateOf(l, what)));
  return `${text.length.toString(16)}-${crc32(new TextEncoder().encode(text)).toString(16)}`;
}

/** The items a save would change, as they are now. */
function snapshot(l: LayoutsParts, what: Items, at: number, more: { wrote?: string; theirs?: true }): CockpitObject {
  const s = stateOf(l, what);
  const name = s.design?.name ?? s.overlay?.name ?? (what.kind === 'design' || what.kind === 'overlay' ? null : (s.panels[what.id]?.name ?? s.looks[what.id]?.name)) ?? what.name;
  return { at, kind: what.kind, id: what.id, name, ...s, ...more } as unknown as CockpitObject;
}

/** The kept version when a Replace of `id` keeps it: the player's own of the same item, with nothing edited since the last Replace. */
function sameBefore(l: LayoutsParts, id: string, kind: DesignDraftKind): Before | null {
  const b = parseBefore(l.before ?? null);
  return b && b.kind === kind && b.id === id && b.wrote !== null && b.wrote === markOf(l, itemsOf(b)) ? b : null;
}

/** Whether a Replace leaves the kept version as it is: Bring it back still goes to the player's own. */
export const keepsBefore = (l: LayoutsParts, over: DraftOver, kind: DesignDraftKind): boolean => !!sameBefore(l, over.id, kind);

/** The kept version a Replace would drop (one is kept); null: none, or it stays. */
export function droppedBefore(l: LayoutsParts, over: DraftOver, kind: DesignDraftKind): { name: string; at: number } | null {
  const b = keepsBefore(l, over, kind) ? null : parseBefore(l.before ?? null);
  return b && { name: b.name, at: b.at };
}

/**
 * Writes a draft over the player's items; what was there goes to `before` in the same document.
 * Over what the last Replace wrote, and nobody edited since, the older `before` stays: it is the
 * player's own version. Items only this Replace touches join it as they are now.
 */
export function replaceEdit(res: ImportResult, over: DraftOver, kind: DesignDraftKind, now = Date.now()): (l: LayoutsParts) => LayoutsParts {
  return (l) => {
    const what = itemsWritten(res, over, kind);
    const next = putAll(l, res);
    const kept = sameBefore(l, over.id, kind);
    if (!kept) return { ...next, before: snapshot(l, what, now, { wrote: markOf(next, what) }) };
    const old = obj(l.before)!;
    const add = stateOf(l, what);
    const panels = { ...add.panels, ...obj(old.panels) };
    const looks = { ...add.looks, ...obj(old.looks) };
    const wrote = markOf(next, { ...what, panels: Object.keys(panels), looks: Object.keys(looks) });
    return { ...next, before: { ...old, panels, looks, wrote } as unknown as CockpitObject };
  };
}

const ID = /^[A-Za-z0-9_-]{1,64}$/;
const obj = (v: unknown): Record<string, unknown> | null => (v && typeof v === 'object' && !Array.isArray(v) ? (v as Record<string, unknown>) : null);

/** `before` as the file has it, read as strictly as the rest of the file; null when there is nothing to bring back. */
export function parseBefore(raw: CockpitObject | null): Before | null {
  const o = obj(raw);
  if (!o || typeof o.id !== 'string' || !ID.test(o.id) || typeof o.at !== 'number' || !(o.at >= 0 && o.at < 8.64e15)) return null;
  if (o.kind !== 'design' && o.kind !== 'panel' && o.kind !== 'look' && !(o.kind === 'overlay' && isOverlaySlot(o.id))) return null;
  const wrote = typeof o.wrote === 'string' && /^[0-9a-f]{1,8}-[0-9a-f]{1,8}$/.test(o.wrote) ? o.wrote : null;
  const out: Before = { at: o.at, kind: o.kind, id: o.id, name: '', panels: Object.create(null), looks: Object.create(null), design: null, wrote, theirs: wrote === null && o.theirs === true };
  for (const [id, v] of Object.entries(obj(o.panels) ?? {})) {
    if (!ID.test(id)) return null;
    const r = v === null ? null : parsePanel(v, { source: 'stored' });
    if (r && !r.ok) return null;
    out.panels[id] = r ? r.panel : null;
  }
  for (const [id, v] of Object.entries(obj(o.looks) ?? {})) {
    if (!ID.test(id)) return null;
    const r = v === null ? null : parseLook(v);
    if (r && !r.ok) return null;
    out.looks[id] = r ? r.look : null;
  }
  if (o.kind === 'design' && o.design !== null) {
    const r = parseDesign(o.design);
    if (!r || r.design.id !== o.id) return null;
    out.design = r.design;
  }
  if (o.kind === 'overlay') {
    const r = o.overlay === null ? null : parseOverlay(o.overlay, o.id);
    if (o.overlay !== null && !r) return null;
    out.overlay = r?.design ?? null;
  }
  if (!out.design && !out.overlay && ![...Object.values(out.panels), ...Object.values(out.looks)].some(Boolean)) return null;
  // Without its design: the name it had, kept beside it.
  const name = o.kind === 'design' || o.kind === 'overlay' ? (out.design?.name ?? out.overlay?.name ?? cleanText(o.name, 40)?.text) : (out.panels[o.id]?.name ?? out.looks[o.id]?.name);
  if (!name) return null;
  return { ...out, name };
}

/**
 * Puts the kept version back; the one it takes the place of is kept instead, unless there is
 * nothing at all of it any more. Items the Replace added go, unless something uses them. A kept
 * version without its design (it was deleted then) takes the design out again.
 */
export function bringBack(b: Before, now = Date.now()): (l: LayoutsParts) => LayoutsParts {
  return (l) => {
    const what = itemsOf(b);
    let next: LayoutsParts = l;
    for (const [id, p] of Object.entries(b.panels)) if (p) next = putPanel(next, id, p);
    for (const [id, k] of Object.entries(b.looks)) if (k) next = putLook(next, id, k);
    if (b.design) next = putDesign(next, b.design);
    else if (b.kind === 'design') next = dropDesign(next, b.id);
    if (b.overlay) next = putOverlayDesign(next, b.id as OverlaySlot, b.overlay);
    else if (b.kind === 'overlay') next = dropOverlayDesign(next, b.id as OverlaySlot);
    const used = (kind: 'panel' | 'look', id: string) => usersOf(next as LoadedLayouts, kind, id, null).length > 0;
    for (const [id, p] of Object.entries(b.panels)) if (!p && !used('panel', id)) next = dropPanel(next, id);
    for (const [id, k] of Object.entries(b.looks)) if (!k && !used('look', id)) next = dropLook(next, id);
    if (!somethingLeft(l, what)) return { ...next, before: null };
    // Whose is whose stays known: an assistant's version nobody edited may be written over again.
    const more = b.wrote !== null ? (b.wrote === markOf(l, what) ? { theirs: true as const } : {}) : b.theirs ? { wrote: markOf(next, what) } : {};
    return { ...next, before: snapshot(l, what, now, more) };
  };
}

function somethingLeft(l: LayoutsParts, what: Items): boolean {
  const s = stateOf(l, what);
  return !!s.design || !!s.overlay || [...Object.values(s.panels), ...Object.values(s.looks)].some(Boolean);
}

/** What bringing `b` back over `l` does, in words: beside the button, and when it is done. */
export function bringBackWords(b: Before, l: LayoutsParts): { line: string; title: string; done: string } {
  const left = somethingLeft(l, itemsOf(b));
  const whole = b.kind === 'design' || b.kind === 'overlay';
  if (whole && !b.design && !b.overlay)
    return { line: `The panels and looks that were there before ${b.name} was brought back are kept. Bringing them back takes ${b.name} out again.`, title: `Took out ${b.name} again`, done: left ? 'Its panels and looks are as they were before. What was there is kept: bring it back the same way.' : 'Its panels and looks are as they were before.' };
  const here = b.kind === 'overlay' ? overlayOf(l, b.id) : null;
  const other = here && here.name !== b.name ? ` ${here.name} is at its address in OBS now, and is kept in its place.` : '';
  const line = (b.wrote !== null ? `Your version of ${b.name} from before your assistant changed it is kept.` : `The version of ${b.name} that was there before the last change is kept.`) + other;
  const title = `Brought back ${b.name}`;
  const gone = b.kind === 'design' ? !designsOf(l).designs.some((d) => d.id === b.id) : b.kind === 'overlay' ? !here : !left;
  if (!left) return { line, title, done: 'It was deleted, so there was nothing else to keep.' };
  return { line, title, done: gone ? 'It was deleted. The panels and looks that were there are kept: bring them back the same way.' : 'The version it takes the place of is kept: bring it back the same way.' };
}

/** Panels and looks bringing `b` back changes that other designs or panel overlays use too, and which. */
export function bringBackShared(b: Before, l: LoadedLayouts): DraftOver['shared'] {
  const now = stateOf(l, itemsOf(b));
  const except = b.kind === 'design' || b.kind === 'overlay' ? b.id : null;
  const out: DraftOver['shared'] = [];
  const add = (kind: 'panel' | 'look', id: string, name: string, changes: boolean) => {
    const by = changes ? usersOf(l, kind, id, except) : [];
    if (by.length) out.push({ name, by });
  };
  for (const [id, p] of Object.entries(b.panels)) if (p) add('panel', id, p.name, !same(plain(toStored(p)), now.panels[id]));
  for (const [id, k] of Object.entries(b.looks)) if (k) add('look', id, k.name, !same(plain(k), now.looks[id]));
  return out;
}

/** The items as text, to see whether they are still what was shown. */
export function fingerprint(l: LayoutsParts, over: DraftOver): string {
  const d = designsOf(l).designs.find((x) => x.id === over.id) ?? null;
  const o = overlayOf(l, over.id);
  return JSON.stringify([d, ...(o ? [o] : []), ...Object.values(over.ids).sort().map((id) => [id, l.panels[id]?.panel ?? l.looks[id] ?? null])]);
}

// ---- What a change changes ---------------------------------------------------------------------------

const same = (a: unknown, b: unknown) => JSON.stringify(sorted(a)) === JSON.stringify(sorted(b));
function sorted(v: unknown): unknown {
  if (Array.isArray(v)) return v.map(sorted);
  const o = obj(v);
  return o ? Object.fromEntries(Object.keys(o).filter((k) => o[k] !== undefined).sort().map((k) => [k, sorted(o[k])])) : v;
}

const list = (xs: string[]) => {
  const n = new Map<string, number>();
  for (const x of xs) n.set(x, (n.get(x) ?? 0) + 1);
  const words = [...n].map(([x, k]) => (k > 1 ? `${x} (${k})` : x));
  return words.length > 6 ? `${words.slice(0, 6).join(', ')} and ${words.length - 6} more` : words.join(', ');
};

/** What of `a` is not in `b`, each as often as it is there. */
function minus<T>(a: readonly T[], b: readonly T[], eq: (x: T, y: T) => boolean = same): T[] {
  const rest = [...b];
  return a.filter((x) => {
    const i = rest.findIndex((y) => eq(x, y));
    if (i >= 0) rest.splice(i, 1);
    return i < 0;
  });
}

function panelLines(a: Panel, b: Panel): string[] {
  const out: string[] = [];
  if (a.name !== b.name) out.push(`name now "${b.name}"`);
  if ((a.title ?? '') !== (b.title ?? '')) out.push(b.title ? `title now "${b.title}"` : 'no title any more');
  if (!same(a.size, b.size)) out.push('another size');
  const gone = minus<Element>(a.elements, b.elements);
  const added = minus<Element>(b.elements, a.elements);
  const moved: string[] = [];
  const changed: string[] = [];
  for (const e of [...gone]) {
    const bare = (x: Element) => ({ ...x, at: null });
    const i = added.findIndex((x) => same(bare(x), bare(e)));
    const k = i >= 0 ? i : added.findIndex((x) => x.kind === e.kind && (elementName(x) === elementName(e) || same(x.at, e.at)));
    if (k < 0) continue;
    (i >= 0 ? moved : changed).push(elementName(added[k]!));
    added.splice(k, 1);
    gone.splice(gone.indexOf(e), 1);
  }
  if (added.length) out.push(`added ${list(added.map(elementName))}`);
  if (gone.length) out.push(`took out ${list(gone.map(elementName))}`);
  if (changed.length) out.push(`changed ${list(changed)}`);
  if (moved.length) out.push(`moved ${list(moved)}`);
  const press = (p: Panel) => buttonsOf(p).map((x) => x.actionName);
  const more = minus(press(b), press(a));
  const less = minus(press(a), press(b));
  if (more.length) out.push(`now presses ${list(more)}`);
  if (less.length) out.push(`no longer presses ${list(less)}`);
  const parts = (p: Panel) => switchesOf(p).map((id) => SWITCH_LABEL[id]);
  const moreParts = minus(parts(b), parts(a));
  const lessParts = minus(parts(a), parts(b));
  if (moreParts.length) out.push(`now turns on and off ${list(moreParts)}`);
  if (lessParts.length) out.push(`no longer turns on and off ${list(lessParts)}`);
  const rest = (p: Panel) => ({ ...toStored(p), name: 0, title: 0, size: 0, elements: 0 });
  if (!same(rest(a), rest(b))) out.push('arranged differently on some shapes');
  return out;
}

function lookLines(a: Look, b: Look): string[] {
  const out: string[] = [];
  if (a.name !== b.name) out.push(`name now "${b.name}"`);
  const of = (l: Look) => l as unknown as Record<string, unknown>;
  const words: Record<string, string> = { colour: 'colours', type: 'lettering', shape: 'corners and edges', frame: 'frames' };
  const keys = [...new Set([...Object.keys(a), ...Object.keys(b)])].filter((k) => k !== 'name' && !same(of(a)[k], of(b)[k]));
  if (keys.length) out.push(`other ${list(keys.map((k) => words[k] ?? k.replace(/_/g, ' ')))}`);
  return out;
}

/** What a change of a stream overlay changes; its pages by name first, then by place. */
const styleWord = (v?: Instrument): string => (v && v !== 'classic' ? INSTRUMENT_WORDS[v][0] : "the theme's");
function overlayLines(cur: OverlayDesign, d: OverlayDesign, nameOf: (ref: string) => string, lookName: (ref: string) => string, panels: Readonly<Record<string, { panel: Panel }>>): string[] {
  const out: string[] = [];
  if (cur.name !== d.name) out.push(`Name: "${cur.name}" becomes "${d.name}"`);
  if (cur.w !== d.w || cur.h !== d.h) out.push(`Size: ${cur.w} x ${cur.h} becomes ${d.w} x ${d.h}`);
  if (cur.look !== d.look) out.push(`Look: ${lookName(cur.look)} becomes ${lookName(d.look)}`);
  if (cur.instrument !== d.instrument) out.push(`Instruments: ${styleWord(cur.instrument)} become ${styleWord(d.instrument)}`);
  if (!!cur.follow_maker !== !!d.follow_maker) out.push(d.follow_maker ? 'Follows the colours of the ship you fly' : 'No longer follows the colours of the ship you fly');
  const left = [...cur.pages];
  for (const [i, p] of d.pages.entries()) {
    const k = left.findIndex((x) => x.name === p.name);
    const at = k >= 0 ? k : d.pages.some((x) => x.name === cur.pages[i]?.name) ? -1 : left.indexOf(cur.pages[i]!);
    const was = at >= 0 ? left.splice(at, 1)[0]! : null;
    const word = (x: { panel?: string }) => (x.panel ? (panels[x.panel]?.panel.name ?? nameOf(x.panel)) : 'the alerts in words');
    if (!was) {
      out.push(`New page ${p.name}: ${list(p.parts.map(word)) || 'empty'}`);
      continue;
    }
    const bits: string[] = [];
    if (was.name !== p.name) bits.push(`was "${was.name}"`);
    const ref = (x: { panel?: string }) => x.panel ?? '';
    const added = minus(p.parts.map(ref), was.parts.map(ref));
    const gone = minus(was.parts.map(ref), p.parts.map(ref));
    const named = (refs: string[]) => list(refs.map((r) => word(r ? { panel: r } : {})));
    if (added.length) bits.push(`added ${named(added)}`);
    if (gone.length) bits.push(`took out ${named(gone)}`);
    if ((was.look ?? '') !== (p.look ?? '')) bits.push(p.look ? `look ${lookName(p.look)}` : "the overlay's own look");
    const both = (pg: typeof p, f: (x: (typeof p.parts)[number]) => unknown) => pg.parts.filter((x) => !added.concat(gone).includes(ref(x))).map((x) => JSON.stringify([ref(x), f(x)])).sort();
    const differ = (f: (x: (typeof p.parts)[number]) => unknown) => !same(both(was, f), both(p, f));
    if (differ((x) => [x.x, x.y, x.w, x.h])) bits.push('parts moved or resized');
    if (differ((x) => (x.show ? sorted(x.show) : null))) bits.push('parts show at other times');
    if (differ((x) => x.effect)) bits.push('parts come and go differently');
    if (bits.length) out.push(`Page ${p.name}: ${bits.join('; ')}`);
  }
  for (const p of left) out.push(`Page ${p.name} is gone`);
  const logic = (x: OverlayDesign) => (x.logic ? { ...x.logic, rules: x.logic.rules.map((r) => ({ when: r.when, page: x.pages.findIndex((p) => p.id === r.page) })), default: x.pages.findIndex((p) => p.id === x.logic!.default) } : null);
  if (!same(logic(cur), logic(d))) out.push('The rules that pick the page');
  return out;
}

/** Where a page stands among the others: ", under Flight", ", always one press away"; '' for most. */
function groupWords(d: Design, p: Design['pages'][number]): string {
  if (p.parent) return `, under ${d.pages.find((x) => x.id === p.parent)?.name ?? 'another page'}`;
  return p.shared ? ', always one press away' : '';
}

/** The places of a page with tabs, by their panels' names. */
const tabWords = (p: Design['pages'][number], nameOf: (ref: string) => string): string[] => p.panels.filter((x) => x.tabs).map((x) => panelsIn(x).map(nameOf).join(', '));

/** A change of the player's item in short lines; empty: nothing changed. */
export function draftChanges(res: ImportResult, l: LoadedLayouts, panels: Readonly<Record<string, { panel: Panel }>> = l.panels): string[] {
  const out: string[] = [];
  const nameOf = (ref: string) => res.panels.find((p) => p.id === ref)?.panel.name ?? panels[ref]?.panel.name ?? BUILTIN_PANELS[ref]?.name ?? 'a missing panel';
  const lookName = (ref: string) => res.looks.find((x) => x.id === ref)?.look.name ?? l.looks[ref]?.name ?? (Object.hasOwn(BUILTIN_LOOKS, ref) ? BUILTIN_LOOKS[ref as keyof typeof BUILTIN_LOOKS].name : 'a pack\'s look');
  const d = res.design;
  const cur = d ? designOf(l, d.id) : null;
  if (d && cur) {
    if (cur.name !== d.name) out.push(`Name: "${cur.name}" becomes "${d.name}"`);
    if (cur.hints.shape !== d.hints.shape) out.push(`Shape: ${SHAPE_LABEL[cur.hints.shape]} becomes ${SHAPE_LABEL[d.hints.shape]}`);
    if (cur.hints.look !== d.hints.look) out.push(`Look: ${lookName(cur.hints.look)} becomes ${lookName(d.hints.look)}`);
    if (cur.hints.instrument !== d.hints.instrument) out.push(`Instruments: ${styleWord(cur.hints.instrument)} become ${styleWord(d.hints.instrument)}`);
    if (!!cur.hints.follow_maker !== !!d.hints.follow_maker) out.push(d.hints.follow_maker ? 'Follows the colours of the ship you fly' : 'No longer follows the colours of the ship you fly');
    // Pages by name first (a shared file numbers them again), then by place.
    const left = [...cur.pages];
    const pairs = d.pages.map((p, i) => {
      const k = left.findIndex((x) => x.name === p.name);
      if (k >= 0) return [p, left.splice(k, 1)[0]!] as const;
      const at = left.indexOf(cur.pages[i]!);
      return [p, at >= 0 && !d.pages.some((x) => x.name === cur.pages[i]!.name) ? left.splice(at, 1)[0]! : null] as const;
    });
    for (const [p, was] of pairs) {
      if (!was) {
        out.push(`New page ${p.name}: ${list(p.panels.flatMap(panelsIn).map(nameOf)) || 'empty'}${groupWords(d, p)}`);
        continue;
      }
      const bits: string[] = [];
      if (was.name !== p.name) bits.push(`was "${was.name}"`);
      const a = was.panels.flatMap(panelsIn);
      const b = p.panels.flatMap(panelsIn);
      const added = minus(b, a);
      const gone = minus(a, b);
      if (added.length) bits.push(`added ${list(added.map(nameOf))}`);
      if (gone.length) bits.push(`took out ${list(gone.map((r) => panels[r]?.panel.name ?? nameOf(r)))}`);
      if ((was.look ?? '') !== (p.look ?? '')) bits.push(p.look ? `look ${lookName(p.look)}` : "the design's own look");
      const placed = (pg: typeof p) => Object.fromEntries(Object.entries(pg.forms).map(([s, items]) => [s, (items ?? []).map((it) => `${pg.panels.find((x) => x.id === it.p)?.panel} ${it.x} ${it.y} ${it.w} ${it.h}`).filter((x) => !added.concat(gone).some((r) => x.startsWith(`${r} `))).sort()]));
      if (!same(placed(was), placed(p))) bits.push('panels moved or resized');
      const [t0, t1] = [tabWords(was, nameOf), tabWords(p, nameOf)];
      if (!same(t0, t1)) bits.push(t1.length ? `tabs in one place: ${t1.join('; ')}` : 'no tabs any more');
      const [g0, g1] = [groupWords(cur, was), groupWords(d, p)];
      if (g0 !== g1) bits.push(g1.slice(2) || (was.parent ? 'on the top level' : 'no longer always one press away'));
      if (bits.length) out.push(`Page ${p.name}: ${bits.join('; ')}`);
    }
    for (const p of left) out.push(`Page ${p.name} is gone`);
    const logic = (x: Design) => (x.logic ? { ...x.logic, rules: x.logic.rules.map((r) => ({ when: r.when, page: x.pages.findIndex((p) => p.id === r.page) })), default: x.pages.findIndex((p) => p.id === x.logic!.default) } : null);
    if (!same(logic(cur), logic(d))) out.push('The rules that pick the page');
  }
  const o = res.overlay;
  const had = o ? overlayOf(l, o.id) : null;
  if (o && had) out.push(...overlayLines(had, o, nameOf, lookName, panels));
  const whole = !!d || !!o;
  for (const x of res.panels) {
    const a = l.panels[x.id]?.panel;
    const lines = a ? panelLines(a, x.panel) : [];
    if (lines.length) out.push(`${whole ? 'Panel ' : ''}${a!.name}: ${lines.join('; ')}`);
  }
  for (const x of res.looks) {
    const a = l.looks[x.id];
    const lines = a ? lookLines(a, x.look) : [];
    if (lines.length) out.push(`${whole ? 'Look ' : ''}${a!.name}: ${lines.join('; ')}`);
  }
  return out;
}
