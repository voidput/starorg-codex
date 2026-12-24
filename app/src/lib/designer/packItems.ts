/**
 * Looks and panels of content packs in the designer (docs/plans/specs/v2-content-packs.md,
 * v2-panel-designer.md): each `packs_documents` answer read as an import (`parsePanel` /
 * `parseLook` through the import preview, never `stored`), so a pack panel's dangerous buttons
 * are stripped and a newer element is a placeholder. A document that does not read is listed
 * with the reason, never dropped silently.
 *
 * The items are read-only and keep the id the app gave them at install: a design may place a
 * panel or pick a look by it. The design keeps the pack's and the item's name beside the id
 * (`pack_items`), so a pack that is removed or switched off shows as "missing: <pack>: <item>"
 * where it stood. Pure; node tests (tests/designerpackitems.test.ts).
 */
import type { PackDocument } from '../contract/packs.ts';
import { BUILTIN_PANELS } from './builtins/index.ts';
import { designLookRefs, designPanelRefs, removePanel, type Design } from './designs.ts';
import { BUILTIN_LOOKS, BUILTIN_LOOK_IDS, LOOK_FORMAT, isBuiltinLookId, type Look } from './look.ts';
import { PANEL_FORMAT, type Panel } from './panel.ts';
import { buildPreview, exportDesign, readShareText, type LookPreview, type PanelPreview, type PreviewOpts, type ShareFile } from './share.ts';
import { cleanText } from './text.ts';

export interface PackItem {
  /** The id a design names it by. */
  ref: string;
  kind: 'panel' | 'look';
  pack: string;
  packName: string;
  /** The document's own name when it reads, else the one the pack list shows. */
  name: string;
  /** From `packs/dev/`, read again while the designer is open. */
  local: boolean;
  /** The pack's licence as it says; null: none given. */
  license: string | null;
  /** What the import preview says about it (one of the two, by kind); both null: it did not read. */
  panel: PanelPreview | null;
  look: LookPreview | null;
  error: string | null;
}

const ID = /^[A-Za-z0-9_-]{1,64}$/;

/** One pack document read as an import. */
export function readPackDoc(d: PackDocument, opts: PreviewOpts = {}): PackItem {
  const kind = d.kind === 'look' ? 'look' : 'panel';
  const out: PackItem = { ref: d.id, kind, pack: d.pack, packName: cleanText(d.pack_name, 60)?.text || d.pack, name: cleanText(d.name, 40)?.text || kind, local: d.local, license: cleanText(d.license, 64)?.text || null, panel: null, look: null, error: null };
  const bad = (error: string) => ({ ...out, error });
  const r = readShareText(d.text);
  if (!r.ok) return bad(r.error);
  // A pack file is the bare document of its own folder's kind, nothing else.
  if (r.doc.format !== (kind === 'panel' ? PANEL_FORMAT : LOOK_FORMAT)) return bad(`Not a ${kind} document.`);
  const p = buildPreview(r.doc, { ...opts, keepDangerous: false });
  if (!p.ok) return bad(p.error.replace(/^(Panel|Look) 1: /, ''));
  out.panel = p.preview.panels[0] ?? null;
  out.look = p.preview.looks[0] ?? null;
  out.name = out.panel?.name ?? out.look?.name ?? out.name;
  return out;
}

/** Every document read; an id the designer cannot name, or a built-in's or another item's, is refused with the reason. */
export function readPackDocs(docs: readonly PackDocument[], opts: PreviewOpts = {}): PackItem[] {
  const seen = new Set<string>();
  return docs
    .filter((d) => d.kind === 'look' || d.kind === 'panel')
    .map((d) => {
      const it = readPackDoc(d, opts);
      const taken = !ID.test(it.ref) || seen.has(it.ref) || isBuiltinLookId(it.ref) || Object.hasOwn(BUILTIN_PANELS, it.ref);
      seen.add(it.ref);
      return taken ? { ...it, panel: null, look: null, error: it.error ?? 'Its id cannot be used here.' } : it;
    });
}

export interface PackGroup {
  pack: string;
  name: string;
  local: boolean;
  items: PackItem[];
}

/** Items of one kind grouped by pack, packs by name, items as the pack lists them. */
export function packGroups(items: readonly PackItem[], kind: PackItem['kind']): PackGroup[] {
  const by = new Map<string, PackGroup>();
  for (const it of items) {
    if (it.kind !== kind) continue;
    const key = `${it.local ? 'l' : 'i'}:${it.pack}`;
    const g = by.get(key) ?? { pack: it.pack, name: it.packName, local: it.local, items: [] };
    g.items.push(it);
    by.set(key, g);
  }
  return [...by.values()].sort((a, b) => a.name.localeCompare(b.name) || Number(a.local) - Number(b.local));
}

/** The user's panels with the packs' that read; the user's own wins an id. */
export function withPackPanels(user: Readonly<Record<string, { panel: Panel }>>, items: readonly PackItem[]): Record<string, { panel: Panel }> {
  const out: Record<string, { panel: Panel }> = Object.create(null);
  for (const it of items) if (it.panel) out[it.ref] = { panel: it.panel.panel };
  return Object.assign(out, user);
}

export function withPackLooks(user: Readonly<Record<string, Look>>, items: readonly PackItem[]): Record<string, Look> {
  const out: Record<string, Look> = Object.create(null);
  for (const it of items) if (it.look) out[it.ref] = it.look.look;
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
      label: `Pack: ${g.name}${g.local ? ' (local)' : ''}`,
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
    for (const x of p.panels) if (gone.has(x.panel)) out = removePanel(out, i, x.id);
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
  const packs = new Map<string, PackUse>();
  const refs = new Set<string>();
  for (const it of items) {
    // The user's own under the same id is what would be copied.
    if (!used.has(it.ref) || refs.has(it.ref) || (it.panel ? Object.hasOwn(panels, it.ref) : !it.look || Object.hasOwn(looks, it.ref))) continue;
    refs.add(it.ref);
    const key = `${it.local}:${it.pack}`;
    const use = packs.get(key) ?? { pack: it.pack, name: it.packName, license: it.license, local: it.local, items: [] };
    use.items.push(`${it.kind} "${it.name}"`);
    packs.set(key, use);
  }
  return { ...file(whole), packs: [...packs.values()], without: refs.size ? file(withoutItems(whole, refs)) : null };
}
