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
 *   too. Bringing it back puts the replaced one there: going back and forth loses nothing.
 * - `draftChanges`: a change in short plain lines.
 *
 * Pure; node tests (tests/designerdrafts.test.ts).
 */
import type { CockpitObject } from '../contract/cockpit';
import type { DesignDraft, DesignDraftKind, DesignDraftPart } from '../contract/designDrafts';
import { BUILTIN_PANELS } from './builtins/index.ts';
import { MAX_DESIGNS, SHAPE_LABEL, designLookRefs, designPanelRefs, parseDesign, type Design } from './designs.ts';
import { elementName } from './editor.ts';
import { designsOf, dropLook, dropPanel, lookIdsInUse, panelIdsInUse, putDesign, putLook, putPanel, type LayoutsParts, type LoadedLayouts } from './layouts.ts';
import { BUILTIN_LOOKS, parseLook, type Look } from './look.ts';
import { buttonsOf, parsePanel, toStored, type Element, type Panel } from './panel.ts';
import { applyImport, buildPreview, type ImportKeep, type ImportPreview, type ImportResult } from './share.ts';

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

/** Designs and panel overlays that use a panel or a look, but for `except`, by name. */
function usersOf(l: LoadedLayouts, kind: 'panel' | 'look', id: string, except: string | null): string[] {
  const designs = designsOf(l).designs.filter((d) => d.id !== except && (kind === 'panel' ? designPanelRefs(d) : designLookRefs(d)).includes(id)).map((d) => d.name);
  const overlays = Object.values(l.overlays).filter((o) => o && o[kind] === id).map((o) => `${o!.name} (panel overlay)`);
  return [...designs, ...overlays];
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
  const cur = designOf(l, id);
  if (!cur) return null;
  out.ids.d0 = id;
  out.name = cur.name;
  // The first check refused a wrong `own`; the file is still only a file, so it is looked at again.
  const panels = designPanelRefs(cur);
  const looks = designLookRefs(cur);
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
  for (const u of p.unreadable) add('', 'unreadable', u);
  return out.length > MAX_PARTS ? [...out.slice(0, MAX_PARTS), { path: '', what: 'more', detail: `${out.length - MAX_PARTS} more` }] : out;
}

/** A draft read as an import, over the layouts as they are now. */
export function readDraft(d: DesignDraft, l: LoadedLayouts, opts: ReadOpts = {}): DraftReading {
  const cur = d.kind === 'design' && d.replaces ? designOf(l, d.replaces.id) : null;
  const refs = new Set(cur ? [...designPanelRefs(cur), ...designLookRefs(cur)] : []);
  const there = { ...opts.panels, ...l.panels };
  const known = new Map([...refs].map((r) => [r, there[r]?.panel.name ?? cur?.pack_items?.[r]?.name ?? r]));
  const r = buildPreview(d.document, { keepDangerous: opts.keepDangerous, gameActions: opts.gameActions, known });
  if (!r.ok) return { ok: false, error: r.error, parts: [] };
  const over = overOf(d, l);
  const keep: ImportKeep | null = cur || over ? { ids: over?.ids ?? {}, refs, packItems: cur?.pack_items } : null;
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
    },
    rand,
    r.keep && (replace ? r.keep : { ...r.keep, ids: {} }),
  );
  return res;
}

/** The id of the item the draft became. */
export const savedId = (res: ImportResult): string => res.design?.id ?? res.panels[0]?.id ?? res.looks[0]!.id;

const plain = <T>(v: T): T => JSON.parse(JSON.stringify(v)) as T;

function putAll(l: LayoutsParts, res: ImportResult): LayoutsParts {
  let next = l;
  for (const x of res.panels) next = putPanel(next, x.id, x.panel);
  for (const x of res.looks) next = putLook(next, x.id, x.look);
  if (res.design) next = putDesign(next, res.design);
  return next;
}

/** Whether another design fits (Rust keeps 16 layouts). */
export const roomForDesign = (l: LayoutsParts): boolean => {
  const { designs, others } = designsOf(l);
  return designs.length + others.length < MAX_DESIGNS;
};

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
  design: Design | null;
}

/** The items a save would change, as they are now. */
function snapshot(l: LayoutsParts, what: Pick<Before, 'kind' | 'id'> & { panels: string[]; looks: string[]; design: boolean }, at: number): CockpitObject {
  const design = what.design ? (designsOf(l).designs.find((d) => d.id === what.id) ?? null) : null;
  const panels = Object.fromEntries(what.panels.map((id) => [id, Object.hasOwn(l.panels, id) ? toStored(l.panels[id]!.panel) : null]));
  const looks = Object.fromEntries(what.looks.map((id) => [id, Object.hasOwn(l.looks, id) ? l.looks[id]! : null]));
  const name = design?.name ?? panels[what.id]?.name ?? looks[what.id]?.name ?? '';
  return plain({ at, kind: what.kind, id: what.id, name, panels, looks, design }) as unknown as CockpitObject;
}

/** Writes a draft over the player's items; what was there goes to `before` in the same document. */
export function replaceEdit(res: ImportResult, over: DraftOver, kind: DesignDraftKind, now = Date.now()): (l: LayoutsParts) => LayoutsParts {
  return (l) => ({ ...putAll(l, res), before: snapshot(l, { kind, id: over.id, panels: res.panels.map((x) => x.id), looks: res.looks.map((x) => x.id), design: !!res.design }, now) });
}

const ID = /^[A-Za-z0-9_-]{1,64}$/;
const obj = (v: unknown): Record<string, unknown> | null => (v && typeof v === 'object' && !Array.isArray(v) ? (v as Record<string, unknown>) : null);

/** `before` as the file has it, read as strictly as the rest of the file; null when there is nothing to bring back. */
export function parseBefore(raw: CockpitObject | null): Before | null {
  const o = obj(raw);
  if (!o || typeof o.id !== 'string' || !ID.test(o.id) || typeof o.at !== 'number' || !(o.at >= 0 && o.at < 8.64e15)) return null;
  if (o.kind !== 'design' && o.kind !== 'panel' && o.kind !== 'look') return null;
  const out: Before = { at: o.at, kind: o.kind, id: o.id, name: '', panels: Object.create(null), looks: Object.create(null), design: null };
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
  if (o.kind === 'design') {
    const r = parseDesign(o.design);
    if (!r || r.design.id !== o.id) return null;
    out.design = r.design;
  }
  const name = out.design?.name ?? out.panels[o.id]?.name ?? out.looks[o.id]?.name;
  if (!name) return null;
  return { ...out, name };
}

/** Puts the version before the last Replace back; the one it replaces becomes `before`. Items the Replace added go, unless something uses them. */
export function bringBack(b: Before, now = Date.now()): (l: LayoutsParts) => LayoutsParts {
  return (l) => {
    const was = snapshot(l, { kind: b.kind, id: b.id, panels: Object.keys(b.panels), looks: Object.keys(b.looks), design: !!b.design }, now);
    let next: LayoutsParts = l;
    for (const [id, p] of Object.entries(b.panels)) if (p) next = putPanel(next, id, p);
    for (const [id, k] of Object.entries(b.looks)) if (k) next = putLook(next, id, k);
    if (b.design) next = putDesign(next, b.design);
    const used = (kind: 'panel' | 'look', id: string) => usersOf(next as LoadedLayouts, kind, id, null).length > 0;
    for (const [id, p] of Object.entries(b.panels)) if (!p && !used('panel', id)) next = dropPanel(next, id);
    for (const [id, k] of Object.entries(b.looks)) if (!k && !used('look', id)) next = dropLook(next, id);
    // Deleted since: there is no other version to go back to.
    const gone = (was.design ?? null) === null && !obj(was.panels)?.[b.id] && !obj(was.looks)?.[b.id];
    return { ...next, before: gone ? null : was };
  };
}

/** The items as text, to see whether they are still what was shown. */
export function fingerprint(l: LayoutsParts, over: DraftOver): string {
  const d = designsOf(l).designs.find((x) => x.id === over.id) ?? null;
  return JSON.stringify([d, ...Object.values(over.ids).sort().map((id) => [id, l.panels[id]?.panel ?? l.looks[id] ?? null])]);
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
        out.push(`New page ${p.name}: ${list(p.panels.map((x) => nameOf(x.panel))) || 'empty'}`);
        continue;
      }
      const bits: string[] = [];
      if (was.name !== p.name) bits.push(`was "${was.name}"`);
      const a = was.panels.map((x) => x.panel);
      const b = p.panels.map((x) => x.panel);
      const added = minus(b, a);
      const gone = minus(a, b);
      if (added.length) bits.push(`added ${list(added.map(nameOf))}`);
      if (gone.length) bits.push(`took out ${list(gone.map((r) => panels[r]?.panel.name ?? nameOf(r)))}`);
      if ((was.look ?? '') !== (p.look ?? '')) bits.push(p.look ? `look ${lookName(p.look)}` : "the design's own look");
      const placed = (pg: typeof p) => Object.fromEntries(Object.entries(pg.forms).map(([s, items]) => [s, (items ?? []).map((it) => `${pg.panels.find((x) => x.id === it.p)?.panel} ${it.x} ${it.y} ${it.w} ${it.h}`).filter((x) => !added.concat(gone).some((r) => x.startsWith(`${r} `))).sort()]));
      if (!same(placed(was), placed(p))) bits.push('panels moved or resized');
      if (bits.length) out.push(`Page ${p.name}: ${bits.join('; ')}`);
    }
    for (const p of left) out.push(`Page ${p.name} is gone`);
    const logic = (x: Design) => (x.logic ? { ...x.logic, rules: x.logic.rules.map((r) => ({ when: r.when, page: x.pages.findIndex((p) => p.id === r.page) })), default: x.pages.findIndex((p) => p.id === x.logic!.default) } : null);
    if (!same(logic(cur), logic(d))) out.push('The rules that pick the page');
  }
  for (const x of res.panels) {
    const a = l.panels[x.id]?.panel;
    const lines = a ? panelLines(a, x.panel) : [];
    if (lines.length) out.push(`${d ? 'Panel ' : ''}${a!.name}: ${lines.join('; ')}`);
  }
  for (const x of res.looks) {
    const a = l.looks[x.id];
    const lines = a ? lookLines(a, x.look) : [];
    if (lines.length) out.push(`${d ? 'Look ' : ''}${a!.name}: ${lines.join('; ')}`);
  }
  return out;
}
