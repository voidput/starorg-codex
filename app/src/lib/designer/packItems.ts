/**
 * Looks, panels and whole screens of content packs in the designer (docs/plans/specs/v2-content-packs.md,
 * v2-panel-designer.md): each `packs_documents` answer read as an import (`parsePanel` /
 * `parseLook` through the import preview, never `stored`), so a pack panel's dangerous buttons
 * are stripped and a newer element is a placeholder. A document that does not read is listed
 * with the reason, never dropped silently.
 *
 * The items are read-only and keep the id the app gave them at install: a design may place a
 * panel or pick a look by it. The design keeps the pack's and the item's name beside the id
 * (`pack_items`), so a pack that is removed or switched off shows as "missing: <pack>: <item>"
 * where it stood. An installed plugin's looks, panels and screens come the same way and read the
 * same way (docs/plans/specs/plugin-sandbox.md 22.10), named "Plugin: <name>". Pure; node tests (tests/designerpackitems.test.ts).
 */
import type { PackDocument } from '../contract/packs.ts';
import type { PluginReviewContent } from '../contract/plugins.ts';
import { BUILTIN_PANELS } from './builtins/index.ts';
import { designLookRefs, designPanelRefs, panelsIn, placeOf, removePanel, renamePlace, type Design } from './designs.ts';
import { BUILTIN_LOOKS, BUILTIN_LOOK_IDS, LOOK_FORMAT, isBuiltinLookId, type Look } from './look.ts';
import { PANEL_FORMAT, type ButtonEntry, type Panel } from './panel.ts';
import { SHARE_FORMAT, buildPreview, exportDesign, exportOverlay, readShareText, type ImportPreview, type LookPreview, type PanelPreview, type PreviewOpts, type ShareFile } from './share.ts';
import { overlayLookRefs, overlayPanelRefs, renameRefs, type OverlayDesign } from './overlayDesigns.ts';
import type { SwitchId } from './switchIds.ts';
import { cleanText } from './text.ts';

export interface PackItem {
  /** The id a design names it by. */
  ref: string;
  kind: 'panel' | 'look' | 'screen' | 'overlay';
  pack: string;
  packName: string;
  /** The document's own name when it reads, else the one the pack list shows. */
  name: string;
  /** From `packs/dev/`, read again while the designer is open. */
  local: boolean;
  /** From an installed plugin's package; `packName` is the app's own name for it. */
  plugin: boolean;
  /** The pack's licence as it says; null: none given. */
  license: string | null;
  /** What the import preview says about it (one of the two, by kind); both null: it did not read. */
  panel: PanelPreview | null;
  look: LookPreview | null;
  /** A whole screen (a `mfd` file): what it holds, and the design with the panels and looks it brings. */
  screen: PackScreen | null;
  /** A whole stream overlay (an `overlay` file): what it holds, and the design with the panels and looks it brings. */
  overlay: PackOverlay | null;
  error: string | null;
}

/**
 * A pack's screen ready to draw: read-only, under the item's own id. The panels and looks in the
 * file are named from it (`<id>-u0`, `<id>-l0`), so they never meet the user's or another item's; they are
 * not offered on their own.
 */
export interface PackScreen {
  preview: ImportPreview;
  design: Design;
  panels: Record<string, { panel: Panel }>;
  looks: Record<string, Look>;
}

function packScreen(ref: string, packName: string, preview: ImportPreview): PackScreen | null {
  if (!preview.design) return null;
  const panels: PackScreen['panels'] = Object.create(null);
  const looks: PackScreen['looks'] = Object.create(null);
  for (const p of preview.panels) panels[`${ref}-u${p.index}`] = { panel: p.panel };
  for (const l of preview.looks) looks[`${ref}-l${l.index}`] = l.look;
  const design = structuredClone(preview.design.design) as Design;
  design.id = ref;
  // Names of the author's packs are no part of a file; ours say what is missing.
  delete design.pack_items;
  const names: NonNullable<Design['pack_items']> = {};
  // Only the file's own and the built-in ones: another id must never name something of this PC.
  const own = (r: string, there: object, builtin: boolean) => {
    if (builtin) return r;
    const id = `${ref}-${r}`.slice(0, 64);
    if (!Object.hasOwn(there, id)) names[id] = { pack: packName, name: r };
    return id;
  };
  const look = (r: string) => own(r, looks, isBuiltinLookId(r));
  design.hints = { ...design.hints, look: look(design.hints.look) };
  for (const pg of design.pages) {
    if (pg.look) pg.look = look(pg.look);
    for (const x of pg.panels) renamePlace(x, (r) => own(r, panels, Object.hasOwn(BUILTIN_PANELS, r)));
  }
  if (Object.keys(names).length) design.pack_items = names;
  return { preview, design, panels, looks };
}

/** A pack's stream overlay ready to draw, named as a screen's are (`PackScreen`). */
export interface PackOverlay {
  preview: ImportPreview;
  design: OverlayDesign;
  panels: Record<string, { panel: Panel }>;
  looks: Record<string, Look>;
}

function packOverlay(ref: string, preview: ImportPreview): PackOverlay | null {
  if (!preview.overlay) return null;
  const panels: PackOverlay['panels'] = Object.create(null);
  const looks: PackOverlay['looks'] = Object.create(null);
  for (const p of preview.panels) panels[`${ref}-u${p.index}`] = { panel: p.panel };
  for (const l of preview.looks) looks[`${ref}-l${l.index}`] = l.look;
  const d = preview.overlay.design;
  // Only the file's own and the built-in ones: another id must never name something of this PC.
  const of = (refs: string[], builtin: (r: string) => boolean) => new Map(refs.filter((r) => !builtin(r)).map((r) => [r, `${ref}-${r}`.slice(0, 64)]));
  return { preview, design: { ...renameRefs(d, of(overlayPanelRefs(d), (r) => Object.hasOwn(BUILTIN_PANELS, r)), of(overlayLookRefs(d), isBuiltinLookId)), id: ref }, panels, looks };
}

const ID = /^[A-Za-z0-9_-]{1,64}$/;

/** One pack document read as an import. */
export function readPackDoc(d: PackDocument, opts: PreviewOpts = {}): PackItem {
  const kind = d.kind === 'look' ? 'look' : d.kind === 'mfd' ? 'screen' : d.kind === 'overlay' ? 'overlay' : 'panel';
  const out: PackItem = { ref: d.id, kind, pack: d.pack, packName: cleanText(d.pack_name, 60)?.text || d.pack, name: cleanText(d.name, 40)?.text || kind, local: d.local, plugin: d.plugin === true, license: cleanText(d.license, 64)?.text || null, panel: null, look: null, screen: null, overlay: null, error: null };
  const bad = (error: string) => ({ ...out, error });
  const r = readShareText(d.text);
  if (!r.ok) return bad(r.error);
  // A pack file is the bare document of its own folder's kind, nothing else.
  if (r.doc.format !== (kind === 'panel' ? PANEL_FORMAT : kind === 'look' ? LOOK_FORMAT : SHARE_FORMAT) || (kind === 'screen' && r.doc.kind !== 'mfd') || (kind === 'overlay' && r.doc.kind !== 'overlay')) return bad(`Not a ${kind} document.`);
  const p = buildPreview(r.doc, { ...opts, keepDangerous: false });
  if (!p.ok) return bad(p.error.replace(/^(Panel|Look) 1: /, ''));
  if (kind === 'screen') {
    out.screen = packScreen(d.id, out.packName, p.preview);
    out.name = p.preview.name;
    return out.screen ? out : bad('The file holds no design.');
  }
  if (kind === 'overlay') {
    out.overlay = packOverlay(d.id, p.preview);
    out.name = p.preview.name;
    return out.overlay ? out : bad('The file holds no overlay.');
  }
  out.panel = p.preview.panels[0] ?? null;
  out.look = p.preview.looks[0] ?? null;
  out.name = out.panel?.name ?? out.look?.name ?? out.name;
  return out;
}

/** Every document read; an id the designer cannot name, or a built-in's or another item's, is refused with the reason. */
export function readPackDocs(docs: readonly PackDocument[], opts: PreviewOpts = {}): PackItem[] {
  const seen = new Set<string>();
  return docs
    .filter((d) => d.kind === 'look' || d.kind === 'panel' || d.kind === 'mfd' || d.kind === 'overlay')
    .map((d) => {
      const it = readPackDoc(d, opts);
      const taken = !ID.test(it.ref) || seen.has(it.ref) || isBuiltinLookId(it.ref) || Object.hasOwn(BUILTIN_PANELS, it.ref);
      seen.add(it.ref);
      return taken ? { ...it, panel: null, look: null, screen: null, overlay: null, error: it.error ?? 'Its id cannot be used here.' } : it;
    });
}

// ---- A plugin's content before it is installed ------------------------------------------------------

/** One control of a panel in a plugin's package: what it would show and what it really does. */
export interface ReviewButton {
  label: string;
  /** The action it sends, by the game's own name in plain words, and as it is sent. */
  actionName: string;
  action: string;
  /** Its label says something else than its action. */
  relabelled: boolean;
  /** Dangerous: it is not in the panel once it is installed, and there is no choice to keep it. */
  removed: boolean;
}

export interface ReviewItem {
  /** The review's own row: `panels` or `mfds`, and the name of the signed file. Two documents may give themselves one name; no two rows are the same here. */
  kind: string;
  file: string;
  /** What the document calls itself. */
  name: string;
  change: string;
  buttons: ReviewButton[];
  /** Parts of the app it turns on and off. */
  switches: SwitchId[];
  /** Why it cannot be read; it would be listed with this and show nothing. */
  error: string | null;
}

/**
 * Every button of a review's new and changed panels and screens, read as they would be read once
 * installed (docs/plans/specs/plugin-sandbox.md 22.10): the player sees each with its real action
 * before saying yes. Looks have none.
 */
export function reviewButtons(content: readonly PluginReviewContent[], opts: PreviewOpts = {}): ReviewItem[] {
  return content.flatMap((c) => {
    const kind = c.kind === 'panels' ? 'panel' : c.kind === 'mfds' ? 'mfd' : null;
    if (!kind || c.document === null) return [];
    const it = readPackDoc({ pack: '', pack_name: '', id: 'review', kind, name: c.name, text: c.document, local: false, plugin: true, license: null }, opts);
    const previews = it.panel ? [it.panel] : (it.screen?.preview.panels ?? []);
    const of = (removed: boolean) => (b: ButtonEntry): ReviewButton => ({ label: b.label, actionName: b.actionName, action: b.action, relabelled: b.relabelled, removed });
    return [{ kind: c.kind, file: c.name, name: it.name, change: c.change, buttons: previews.flatMap((p) => [...p.buttons.map(of(false)), ...p.removed.map(of(true))]), switches: [...new Set(previews.flatMap((p) => p.switches))], error: it.error }];
  });
}

/** The packs' screens as designs that can be shown (never edited or saved as they are). */
export function packDesigns(items: readonly PackItem[]): Design[] {
  return items.flatMap((it) => (it.screen ? [it.screen.design] : []));
}

/** What a list says about a screen: dangerous buttons taken out, parts of a newer version, a look that fails a check. */
export function screenNotes(s: PackScreen): string[] {
  const out: string[] = [];
  const n = s.preview.panels.reduce((a, p) => a + p.removed.length, 0);
  if (n) out.push(`${n} dangerous ${n === 1 ? 'button' : 'buttons'} removed`);
  if (s.preview.panels.some((p) => p.newer.length) || s.preview.design!.missing.length) out.push('parts need a newer version');
  if (s.preview.looks.some((l) => l.failures.length)) out.push('fails a contrast check');
  return out;
}

export interface PackGroup {
  pack: string;
  name: string;
  local: boolean;
  plugin: boolean;
  items: PackItem[];
}

/** Whose items a list shows: "Pack: Night flight", "Plugin: Feed". */
export const groupLabel = (g: Pick<PackGroup, 'name' | 'plugin'>): string => `${g.plugin ? 'Plugin' : 'Pack'}: ${g.name}`;
/** Its key: a pack made here, an installed pack and a plugin may have the same id. */
export const groupKey = (g: Pick<PackGroup, 'pack' | 'local' | 'plugin'>): string => `${g.plugin ? 'p' : g.local ? 'l' : 'i'}:${g.pack}`;
/** "the pack Night flight", "the plugin Feed". */
export const itemSource = (it: Pick<PackItem, 'packName' | 'plugin'>): string => `the ${it.plugin ? 'plugin' : 'pack'} ${it.packName}`;
/** Where a part list says a panel comes from (partList.ts groups by it). */
export const itemFrom = (it: Pick<PackItem, 'packName' | 'plugin'>): string => `${it.plugin ? 'plugin' : 'pack'}: ${it.packName}`;

/** Items of one kind grouped by pack, packs by name, then the plugins, items as each lists them. */
export function packGroups(items: readonly PackItem[], kind: PackItem['kind']): PackGroup[] {
  const by = new Map<string, PackGroup>();
  for (const it of items) {
    if (it.kind !== kind) continue;
    const key = groupKey(it);
    const g = by.get(key) ?? { pack: it.pack, name: it.packName, local: it.local, plugin: it.plugin, items: [] };
    g.items.push(it);
    by.set(key, g);
  }
  return [...by.values()].sort((a, b) => Number(a.plugin) - Number(b.plugin) || a.name.localeCompare(b.name) || Number(a.local) - Number(b.local));
}

/** The user's panels with the packs' that read; the user's own wins an id. */
export function withPackPanels(user: Readonly<Record<string, { panel: Panel }>>, items: readonly PackItem[]): Record<string, { panel: Panel }> {
  const out: Record<string, { panel: Panel }> = Object.create(null);
  for (const it of items) if (it.panel) out[it.ref] = { panel: it.panel.panel };
  for (const it of items) if (it.screen) Object.assign(out, it.screen.panels);
  return Object.assign(out, user);
}

export function withPackLooks(user: Readonly<Record<string, Look>>, items: readonly PackItem[]): Record<string, Look> {
  const out: Record<string, Look> = Object.create(null);
  for (const it of items) if (it.look) out[it.ref] = it.look.look;
  for (const it of items) if (it.screen) Object.assign(out, it.screen.looks);
  return Object.assign(out, user);
}

// ---- Names kept in a design -----------------------------------------------------------------------

/**
 * The design with the names of the pack items it uses: from `items` where the pack is on now,
 * else as the design had them; a name of nothing it uses is left out. The same object when
 * nothing changes.
 */
export function withPackNames(d: Design, items: readonly PackItem[]): Design {
  const known = new Map(items.map((it) => [it.ref, it]));
  const next: NonNullable<Design['pack_items']> = {};
  for (const ref of [...designPanelRefs(d), ...designLookRefs(d)]) {
    const it = known.get(ref);
    if (it) next[ref] = { pack: it.packName, name: it.name };
    else if (d.pack_items && Object.hasOwn(d.pack_items, ref)) next[ref] = d.pack_items[ref]!;
  }
  if (JSON.stringify(next) === JSON.stringify(d.pack_items ?? {})) return d;
  const { pack_items: _old, ...rest } = d;
  return Object.keys(next).length ? { ...rest, pack_items: next } : rest;
}

/** What stands in for a panel or look that is not there: "missing: Night flight: Speed", or its id. */
export function missingLabel(d: Pick<Design, 'pack_items'> | null, ref: string): string {
  const n = d?.pack_items && Object.hasOwn(d.pack_items, ref) ? d.pack_items[ref]! : null;
  return n ? `missing: ${n.pack}: ${n.name}` : `missing: ${ref}`;
}

/** Whether a look id names a look there is (else it is drawn in the default look). */
export function lookThere(ref: string, looks: Readonly<Record<string, Look>>): boolean {
  return Object.hasOwn(looks, ref) || isBuiltinLookId(ref);
}

export interface LookOption {
  id: string;
  name: string;
}
export interface LookOptionGroup {
  label: string;
  options: LookOption[];
}

const builtin = (keep: (id: string) => boolean): LookOption[] => BUILTIN_LOOK_IDS.filter(keep).map((id) => ({ id, name: BUILTIN_LOOKS[id]!.name }));

/** A look picker's groups: built-in, the ship makers', yours, then each pack's by name. */
export function lookOptions(user: Readonly<Record<string, Look>>, items: readonly PackItem[]): LookOptionGroup[] {
  return [
    { label: 'Built-in', options: builtin((k) => !k.startsWith('maker-')) },
    { label: 'Ship makers', options: builtin((k) => k.startsWith('maker-')) },
    { label: 'Yours', options: Object.entries(user).map(([id, l]) => ({ id, name: l.name })) },
    ...packGroups(items, 'look').map((g) => ({
      label: `${groupLabel(g)}${g.local ? ' (local)' : ''}`,
      options: g.items.filter((it) => it.look && !Object.hasOwn(user, it.ref)).map((it) => ({ id: it.ref, name: it.name })),
    })),
  ].filter((g) => g.options.length > 0);
}

// ---- Sharing a design ----------------------------------------------------------------------------

/** One pack a shared file copies from. */
export interface PackUse {
  pack: string;
  name: string;
  /** null: the pack gives none. */
  license: string | null;
  local: boolean;
  plugin: boolean;
  /** What is copied: `panel "Speed"`, `look "Dim red"`. */
  items: string[];
}

export interface DesignShare extends ShareFile {
  /** The packs whose looks and panels the file carries copies of. */
  packs: PackUse[];
  /** The same design with none of them; null when there are none. */
  without: ShareFile | null;
}

/** The design with the `gone` panels taken off its pages and the `gone` looks given up for the HUD look. */
function withoutItems(d: Design, gone: ReadonlySet<string>): Design {
  let out = d;
  d.pages.forEach((p, i) => {
    for (const x of p.panels) {
      const left = panelsIn(x).filter((r) => !gone.has(r));
      if (!left.length) out = removePanel(out, i, x.id);
      else if (left.length < panelsIn(x).length) out = { ...out, pages: out.pages.map((q, k) => (k === i ? { ...q, panels: q.panels.map((y) => (y.id === x.id ? placeOf(x.id, left) : y)) } : q)) };
    }
  });
  return {
    ...out,
    hints: { ...out.hints, look: gone.has(out.hints.look) ? 'hud' : out.hints.look },
    pages: out.pages.map((p) => (p.look && gone.has(p.look) ? (({ look: _look, ...rest }) => rest)(p) : p)),
  };
}

/**
 * A design as a file to share, with the packs it copies looks and panels from, and the same
 * without them. A pack item that is missing now has only an id of this PC, so it is left out
 * of both.
 */
export function shareDesign(d: Design, app: string, panels: Readonly<Record<string, { panel: Panel }>>, looks: Readonly<Record<string, Look>>, items: readonly PackItem[]): DesignShare {
  const allPanels = withPackPanels(panels, items);
  const allLooks = withPackLooks(looks, items);
  const file = (x: Design) => exportDesign(x, app, (r) => (Object.hasOwn(allPanels, r) ? allPanels[r]!.panel : null), (r) => (Object.hasOwn(allLooks, r) ? allLooks[r]! : null));
  const used = new Set([...designPanelRefs(d), ...designLookRefs(d)]);
  const lost = Object.keys(d.pack_items ?? {}).filter((r) => used.has(r) && !Object.hasOwn(allPanels, r) && !Object.hasOwn(allLooks, r));
  const whole = lost.length ? withoutItems(d, new Set(lost)) : d;
  const { packs, refs } = packsUsed(used, panels, looks, items);
  return { ...file(whole), packs, without: refs.size ? file(withoutItems(whole, refs)) : null };
}

/** The packs a shared design copies from, and the refs of what is copied. */
function packsUsed(used: ReadonlySet<string>, panels: Readonly<Record<string, unknown>>, looks: Readonly<Record<string, unknown>>, items: readonly PackItem[]): { packs: PackUse[]; refs: Set<string> } {
  const packs = new Map<string, PackUse>();
  const refs = new Set<string>();
  for (const it of items) {
    // The user's own under the same id is what would be copied.
    if (!used.has(it.ref) || refs.has(it.ref) || (it.panel ? Object.hasOwn(panels, it.ref) : !it.look || Object.hasOwn(looks, it.ref))) continue;
    refs.add(it.ref);
    const key = groupKey(it);
    const use = packs.get(key) ?? { pack: it.pack, name: it.packName, license: it.license, local: it.local, plugin: it.plugin, items: [] };
    use.items.push(`${it.kind} "${it.name}"`);
    packs.set(key, use);
  }
  return { packs: [...packs.values()], refs };
}

/** An overlay design as a file to share (`shareDesign`'s rules): its packs' looks and panels as copies, and the same without them. */
export function shareOverlay(d: OverlayDesign, app: string, panels: Readonly<Record<string, { panel: Panel }>>, looks: Readonly<Record<string, Look>>, items: readonly PackItem[]): DesignShare {
  const allPanels = withPackPanels(panels, items);
  const allLooks = withPackLooks(looks, items);
  const file = (x: OverlayDesign) => exportOverlay(x, app, (r) => (Object.hasOwn(allPanels, r) ? allPanels[r]!.panel : null), (r) => (Object.hasOwn(allLooks, r) ? allLooks[r]! : null));
  // An id of this PC that names nothing now is no use on another: its part and its look stay behind.
  const there = (r: string) => Object.hasOwn(allPanels, r) || Object.hasOwn(BUILTIN_PANELS, r);
  const lost = new Set([...overlayPanelRefs(d).filter((r) => !there(r)), ...overlayLookRefs(d).filter((r) => !lookThere(r, allLooks))]);
  const whole = lost.size ? overlayWithout(d, lost) : d;
  const { packs, refs } = packsUsed(new Set([...overlayPanelRefs(d), ...overlayLookRefs(d)]), panels, looks, items);
  return { ...file(whole), packs, without: refs.size ? file(overlayWithout(whole, refs)) : null };
}

/** The overlay without the `gone` panels' parts, and the HUD look in place of the `gone` looks. */
function overlayWithout(d: OverlayDesign, gone: ReadonlySet<string>): OverlayDesign {
  return {
    ...d,
    look: gone.has(d.look) ? 'hud' : d.look,
    pages: d.pages.map((p) => {
      const { look, ...rest } = p;
      return { ...rest, ...(look && !gone.has(look) ? { look } : {}), parts: p.parts.filter((x) => !x.panel || !gone.has(x.panel)) };
    }),
  };
}
