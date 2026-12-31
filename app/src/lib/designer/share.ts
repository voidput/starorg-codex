/**
 * Sharing panels, looks and screen designs (docs/plans/specs/v2-panel-designer.md 6; cockpit spec
 * 8): a file, or a code for chat, and the import preview shown before anything is saved.
 *
 * File (`<name>.codexlayout.json`): the cockpit layout file's envelope with the kinds this spec
 * adds:
 *
 *   { "format": "starorg-codex-layout", "version": 1, "kind": "panel" | "look" | "mfd" | "overlay",
 *     "name", "app", "panels": [...], "looks": [...], "layouts": [...], "overlays": [...] }
 *
 * `mfd` is one design with the user panels and the user look it uses. Ids are replaced by short
 * indexes (`u0`: the file's first panel, `l0`: its first look; built-in ids stay). No author, no
 * date, no input kind of a screen. `overlay` is one overlay design (docs/plans/specs/overlay-designer.md)
 * in `overlays` the same way, without its CrimeStat and sound switches: an import leaves both off. A bare panel or look document is read too.
 *
 * Code: `SCL1.` + base64url(deflate-raw(minified JSON)) + `.` + CRC-32 of the JSON's UTF-8 bytes
 * (8 lower-case hex); `SCL0.` the same without compression where the webview has no
 * `CompressionStream`. Base64url without padding.
 *
 * Import (untrusted): the size caps first (a file 256 KB, a code 64 K characters, inflated 512 KB
 * with a counting reader that stops early), never parsing more; then format and version (newer:
 * refused); then every panel through `parsePanel` (dangerous buttons removed unless kept by hand),
 * every look through `parseLook` and `checkLook`, the design through `parseDesign`. The preview
 * lists each button as its label beside its real action (relabelled ones marked), identity
 * bindings by name, what needs a newer version, removed dangerous buttons, contrast failures.
 * Applying gives everything fresh ids and a name no existing item has ("Name (imported)",
 * numbered on a clash): nothing is ever written over.
 *
 * Pure apart from the code's (de)compression streams; node tests (tests/designershare.test.ts).
 */
import './wheelMenu.ts';
import { switchesOf } from './appSwitch.ts';
import { BUILTIN_PANELS } from './builtins/index.ts';
import { DESIGN_KIND, designLookRefs, designPanelRefs, panelsIn, parseDesign, placeOf, renamePlace, type Design, type DesignIssue } from './designs.ts';
import { copyName, freshId } from './editor.ts';
import { BUILTIN_LOOKS, LOOK_FORMAT, checkLook, isBuiltinLookId, parseLook, type Look, type LookFailure, type LookIssue } from './look.ts';
import { overlayLookRefs, overlayPanelRefs, parseOverlay, renameRefs, type OverlayDesign, type OverlayIssue } from './overlayDesigns.ts';
import { DANGEROUS_ACTIONS, PANEL_FORMAT, buttonsOf, parsePanel, toStored, type ButtonEntry, type NewerItem, type Panel, type PanelIssue } from './panel.ts';
import type { InputKind } from './shapes.ts';
import type { SwitchId } from './switchIds.ts';

export const SHARE_FORMAT = 'starorg-codex-layout';
export const SHARE_VERSION = 1;
export type ShareKind = 'panel' | 'look' | 'mfd' | 'overlay';
export const FILE_MAX_BYTES = 256 * 1024;
/** The panels and looks one design brings along (more are not read). */
export const MAX_FILE_PANELS = 96;
export const MAX_FILE_LOOKS = 8;
export const CODE_MAX_CHARS = 64 * 1024;
export const INFLATED_MAX_BYTES = 512 * 1024;
export const FILE_SUFFIX = '.codexlayout.json';

type Raw = Record<string, unknown>;
const obj = (v: unknown): Raw | null => (v && typeof v === 'object' && !Array.isArray(v) ? (v as Raw) : null);
const own = (o: Raw, k: string): unknown => (Object.hasOwn(o, k) ? o[k] : undefined);

export interface ShareFile {
  fileName: string;
  text: string;
  /** Why an import would not take all of it, in sentences; left out when it would. */
  problems?: string[];
}

/** A file name from an item's name: lower-case words joined by `-`, never empty. */
export function fileNameFor(name: string): string {
  const base = name
    .normalize('NFKD')
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .slice(0, 40);
  return `${base || 'shared'}${FILE_SUFFIX}`;
}

/**
 * A panel as it is written out: rebuilt by allowlist (nothing but named fields leaves), and an
 * element kind this build does not know (a `placeholder`) written back under its own kind name
 * with its place, so a newer build reading the file still knows what it was.
 */
export function cleanPanel(p: Panel): Panel {
  const r = parsePanel(JSON.parse(JSON.stringify(toStored(p, false))), { source: 'stored' });
  return toStored(r.ok ? r.panel : p, false);
}

function cleanLook(l: Look): Look {
  const r = parseLook(JSON.parse(JSON.stringify(l)));
  return r.ok ? r.look : l;
}

function envelope(kind: ShareKind, name: string, app: string, body: { panels?: Panel[]; looks?: Look[]; layouts?: Raw[]; overlays?: Raw[] }): ShareFile {
  const doc = { format: SHARE_FORMAT, version: SHARE_VERSION, kind, name, app, ...body };
  const text = `${JSON.stringify(doc, null, 2)}\n`;
  // Many pages, laid out for reading, can pass the size an import takes: then without the layout.
  const out = byteLength(text) > FILE_MAX_BYTES ? `${JSON.stringify(doc)}\n` : text;
  const problems: string[] = [];
  const over = (items: readonly { name: string }[] = [], cap: number, what: string) => {
    const lost = items.slice(cap).map((x) => x.name);
    if (lost.length) problems.push(`It uses ${items.length} ${what} that are not ready-made, and an import reads ${cap}. These will be missing: ${lost.join(', ')}.`);
  };
  over(body.panels, MAX_FILE_PANELS, 'panels');
  over(body.looks, MAX_FILE_LOOKS, 'looks');
  const kb = Math.ceil(byteLength(out) / 1024);
  if (byteLength(out) > FILE_MAX_BYTES) problems.push(`The file has ${kb} KB, and an import takes ${FILE_MAX_BYTES / 1024} KB at most: nobody can import it. Split it into two designs with fewer pages each.`);
  return { fileName: fileNameFor(name), text: out, ...(problems.length ? { problems } : {}) };
}

export function exportPanel(p: Panel, app: string): ShareFile {
  return envelope('panel', p.name, app, { panels: [cleanPanel(p)] });
}

export function exportLook(l: Look, app: string): ShareFile {
  return envelope('look', l.name, app, { looks: [cleanLook(l)] });
}

/**
 * One of the user's own panels or looks as a file of a content pack (`panels/<name>.json`,
 * `looks/<name>.json`): the bare document, rebuilt by the same clean-up as sharing, so it
 * carries no id of this PC. `packs_export` names the file from the document's name.
 */
export function packDocText(kind: 'panel', p: Panel): string;
export function packDocText(kind: 'look', l: Look): string;
export function packDocText(kind: 'panel' | 'look', x: Panel | Look): string {
  return `${JSON.stringify(kind === 'panel' ? cleanPanel(x as Panel) : cleanLook(x as Look), null, 2)}\n`;
}

/**
 * One design with the user panels and the user look it uses (`mfd`). `userPanel` / `userLook`
 * give the user's own by id (null: a built-in or a missing one, kept by id).
 */
export function exportDesign(d: Design, app: string, userPanel: (id: string) => Panel | null, userLook: (id: string) => Look | null): ShareFile {
  const panels: Panel[] = [];
  const panelIdx = new Map<string, string>();
  for (const ref of designPanelRefs(d)) {
    const p = userPanel(ref);
    if (p) {
      panelIdx.set(ref, `u${panels.length}`);
      panels.push(cleanPanel(p));
    }
  }
  const looks: Look[] = [];
  const lookIdx = new Map<string, string>();
  for (const ref of designLookRefs(d)) {
    const l = userLook(ref);
    if (l) {
      lookIdx.set(ref, `l${looks.length}`);
      looks.push(cleanLook(l));
    }
  }
  const pageIdx = new Map(d.pages.map((p, i) => [p.id, `page-${i + 1}`]));
  const out: Raw = {
    kind: DESIGN_KIND,
    id: 'd0',
    name: d.name,
    ...(d.made_for ? { made_for: d.made_for } : {}),
    hints: { shape: d.hints.shape, look: lookIdx.get(d.hints.look) ?? d.hints.look, ...(d.hints.follow_maker ? { follow_maker: true } : {}), ...(d.hints.instrument ? { instrument: d.hints.instrument } : {}) },
    pages: d.pages.map((p, i) => {
      const ids = new Map(p.panels.map((x, k) => [x.id, `p${k + 1}`]));
      const forms: Raw = {};
      for (const [s, items] of Object.entries(p.forms)) forms[s] = (items ?? []).map((it) => ({ p: ids.get(it.p) ?? it.p, x: it.x, y: it.y, w: it.w, h: it.h }));
      return {
        id: `page-${i + 1}`,
        name: p.name,
        ...(p.look ? { look: lookIdx.get(p.look) ?? p.look } : {}),
        ...(p.parent && pageIdx.has(p.parent) ? { parent: pageIdx.get(p.parent)! } : {}),
        ...(p.shared ? { shared: true } : {}),
        panels: p.panels.map((x) => placeOf(ids.get(x.id)!, panelsIn(x).map((r) => panelIdx.get(r) ?? r))),
        forms,
      };
    }),
    ...(d.logic ? { logic: { on: d.logic.on, rules: d.logic.rules.filter((r) => pageIdx.has(r.page)).map((r) => ({ when: r.when, page: pageIdx.get(r.page)! })), default: d.logic.default ? (pageIdx.get(d.logic.default) ?? null) : null, wait_ms: d.logic.wait_ms } } : {}),
  };
  return envelope('mfd', d.name, app, { panels, looks, layouts: [out] });
}

/**
 * One overlay design with the user panels and looks it uses (`overlay`). Its CrimeStat and sound
 * switches stay with the player: neither is in the file.
 */
export function exportOverlay(d: OverlayDesign, app: string, userPanel: (id: string) => Panel | null, userLook: (id: string) => Look | null): ShareFile {
  const panels: Panel[] = [];
  const looks: Look[] = [];
  const pmap = new Map<string, string>();
  const lmap = new Map<string, string>();
  for (const ref of overlayPanelRefs(d)) {
    const p = userPanel(ref);
    if (p) pmap.set(ref, `u${panels.push(cleanPanel(p)) - 1}`);
  }
  for (const ref of overlayLookRefs(d)) {
    const l = userLook(ref);
    if (l) lmap.set(ref, `l${looks.push(cleanLook(l)) - 1}`);
  }
  const { crime_stat: _c, sound: _s, ...rest } = parseOverlay(JSON.parse(JSON.stringify(renameRefs(d, pmap, lmap))), 'd0')!.design;
  return envelope('overlay', d.name, app, { panels, looks, overlays: [rest as unknown as Raw] });
}

// ---- Reading ------------------------------------------------------------------------------------

export type ReadResult = { ok: true; doc: Raw; bytes: number } | { ok: false; error: string };

/** UTF-8 length of a text (what the file caps count). */
export function byteLength(text: string): number {
  return new TextEncoder().encode(text).length;
}

/** A shared text read as JSON: the byte cap first (never parsed past it), then JSON. */
export function readShareText(text: string, maxBytes = FILE_MAX_BYTES): ReadResult {
  if (typeof text !== 'string') return { ok: false, error: 'Not text.' };
  // A UTF-8 byte is at least one UTF-16 unit, so a text over the cap in units is over it in bytes.
  if (text.length > maxBytes) return { ok: false, error: `Larger than ${Math.round(maxBytes / 1024)} KB.` };
  const bytes = byteLength(text);
  if (bytes > maxBytes) return { ok: false, error: `Larger than ${Math.round(maxBytes / 1024)} KB.` };
  let v: unknown;
  try {
    v = JSON.parse(text);
  } catch {
    return { ok: false, error: 'Not a shared panel, look, design or overlay (the text is not JSON).' };
  }
  const o = obj(v);
  if (!o) return { ok: false, error: 'Not a shared panel, look or design.' };
  return { ok: true, doc: o, bytes };
}

export interface PanelPreview {
  index: number;
  name: string;
  panel: Panel;
  buttons: ButtonEntry[];
  /** Parts of the app it turns on and off (`app_switch`). */
  switches: SwitchId[];
  removed: ButtonEntry[];
  newer: NewerItem[];
  identity: { path: string; signal: string; count?: number }[];
  issues: PanelIssue[];
  /** Actions the game does not list now (they show disabled until it does). */
  unlisted: string[];
}

export interface LookPreview {
  index: number;
  name: string;
  look: Look;
  failures: LookFailure[];
  issues: LookIssue[];
}

export interface DesignPreview {
  design: Design;
  pages: { name: string; panels: string[] }[];
  /** Panel refs the file does not carry and this build has no built-in for. */
  missing: string[];
  /** What was left out or changed in the design itself. */
  issues: DesignIssue[];
}

export interface OverlayPreview {
  /** CrimeStat and sound off, whatever the file says. */
  design: OverlayDesign;
  pages: { name: string; parts: string[] }[];
  missing: string[];
  issues: OverlayIssue[];
}

export interface ImportPreview {
  kind: ShareKind;
  name: string;
  /** Set when the file says which app version made it. */
  app: string | null;
  madeFor: InputKind | null;
  panels: PanelPreview[];
  looks: LookPreview[];
  design: DesignPreview | null;
  overlay: OverlayPreview | null;
  /** Items that could not be read at all. */
  unreadable: string[];
}

export interface PreviewOpts {
  keepDangerous?: boolean;
  dangerous?: readonly string[];
  /** Actions the game lists now; null when unknown (nothing marked). */
  gameActions?: ReadonlySet<string> | null;
  /** Panels from outside the file that are there all the same (a changed design's own), by id: their names. */
  known?: ReadonlyMap<string, string>;
}

function previewPanel(raw: unknown, index: number, opts: PreviewOpts, unreadable: string[]): PanelPreview | null {
  const text = JSON.stringify(raw);
  const r = parsePanel(raw, { source: 'import', keepDangerous: !!opts.keepDangerous, dangerous: opts.dangerous ?? DANGEROUS_ACTIONS, textLength: text?.length ?? 0 });
  if (!r.ok) {
    unreadable.push(`Panel ${index + 1}: ${r.error}`);
    return null;
  }
  const buttons = buttonsOf(r.panel, { dangerous: opts.dangerous ?? DANGEROUS_ACTIONS });
  const unlisted = opts.gameActions ? [...new Set(buttons.map((b) => b.action).filter((a) => !opts.gameActions!.has(a)))] : [];
  return { index, name: r.panel.name, panel: r.panel, buttons, switches: switchesOf(r.panel), removed: r.removed, newer: r.newer, identity: r.identity, issues: r.issues, unlisted };
}

function previewLook(raw: unknown, index: number, unreadable: string[]): LookPreview | null {
  const r = parseLook(raw, { textLength: JSON.stringify(raw)?.length ?? 0 });
  if (!r.ok) {
    unreadable.push(`Look ${index + 1}: ${r.error}`);
    return null;
  }
  return { index, name: r.look.name, look: r.look, failures: checkLook(r.look), issues: r.issues };
}

const list = (v: unknown, cap: number): unknown[] => (Array.isArray(v) ? v.slice(0, cap) : []);

/** What a shared document holds, read for the preview; an error when it cannot be imported at all. */
export function buildPreview(doc: Raw, opts: PreviewOpts = {}): { ok: true; preview: ImportPreview } | { ok: false; error: string } {
  const unreadable: string[] = [];
  const format = own(doc, 'format');
  // A bare panel or look document.
  if (format === PANEL_FORMAT) {
    const p = previewPanel(doc, 0, opts, unreadable);
    if (!p) return { ok: false, error: unreadable[0] ?? 'Not a panel.' };
    return { ok: true, preview: { kind: 'panel', name: p.name, app: null, madeFor: null, panels: [p], looks: [], design: null, overlay: null, unreadable } };
  }
  if (format === LOOK_FORMAT) {
    const l = previewLook(doc, 0, unreadable);
    if (!l) return { ok: false, error: unreadable[0] ?? 'Not a look.' };
    return { ok: true, preview: { kind: 'look', name: l.name, app: null, madeFor: null, panels: [], looks: [l], design: null, overlay: null, unreadable } };
  }
  if (format !== SHARE_FORMAT) return { ok: false, error: 'Not a shared panel, look or design.' };
  const version = own(doc, 'version');
  if (typeof version !== 'number' || !Number.isInteger(version) || version < 1) return { ok: false, error: 'The file has no version.' };
  if (version > SHARE_VERSION) return { ok: false, error: 'Made by a newer version of the app: update to import it.' };
  const kind = own(doc, 'kind');
  if (kind !== 'panel' && kind !== 'look' && kind !== 'mfd' && kind !== 'overlay') {
    return { ok: false, error: typeof kind === 'string' && /^[a-z]{1,16}$/.test(kind) ? `A ${kind} file: this version imports panels, looks, designs and overlays.` : 'Not a shared panel, look or design.' };
  }
  const app = typeof own(doc, 'app') === 'string' ? cleanApp(own(doc, 'app') as string) : null;
  // Each kind carries only its own items: a look file's panels (or a panel file's looks) are not read.
  const panels = list(kind === 'look' ? undefined : own(doc, 'panels'), kind === 'panel' ? 1 : MAX_FILE_PANELS)
    .map((p, i) => previewPanel(p, i, opts, unreadable))
    .filter((p): p is PanelPreview => !!p);
  const looks = list(kind === 'panel' ? undefined : own(doc, 'looks'), kind === 'look' ? 1 : MAX_FILE_LOOKS)
    .map((l, i) => previewLook(l, i, unreadable))
    .filter((l): l is LookPreview => !!l);
  let design: DesignPreview | null = null;
  let overlay: OverlayPreview | null = null;
  /** What the file, this build or the player has under a design's panel ref; else it is listed as missing. */
  const nameOf = (ref: string, missing: string[]): string => {
    const m = /^u([0-9]{1,3})$/.exec(ref);
    const n = (m ? panels.find((p) => p.index === Number(m[1]))?.name : undefined) ?? (Object.hasOwn(BUILTIN_PANELS, ref) ? BUILTIN_PANELS[ref]!.name : (opts.known?.get(ref) ?? null));
    if (n === null && !missing.includes(ref)) missing.push(ref);
    return n ?? `${ref} (needs a newer version)`;
  };
  if (kind === 'overlay') {
    const r = parseOverlay(list(own(doc, 'overlays'), 1)[0]);
    if (!r) return { ok: false, error: 'The file holds no overlay.' };
    const missing: string[] = [];
    const pages = r.design.pages.map((pg) => ({ name: pg.name, parts: pg.parts.map((x) => (x.panel ? nameOf(x.panel, missing) : 'Alerts in words')) }));
    overlay = { design: { ...r.design, crime_stat: false, sound: false }, pages, missing, issues: r.issues };
  }
  if (kind === 'mfd') {
    const r = parseDesign(list(own(doc, 'layouts'), 1)[0]);
    if (!r) return { ok: false, error: 'The file holds no design.' };
    const missing: string[] = [];
    const pages = r.design.pages.map((pg) => ({
      name: pg.name,
      panels: pg.panels.map((x) => panelsIn(x).map((r) => nameOf(r, missing)).join(' / ')),
    }));
    design = { design: r.design, pages, missing, issues: r.issues };
  }
  if (kind === 'panel' && !panels.length) return { ok: false, error: unreadable[0] ?? 'The file holds no panel.' };
  if (kind === 'look' && !looks.length) return { ok: false, error: unreadable[0] ?? 'The file holds no look.' };
  const name = design?.design.name ?? overlay?.design.name ?? panels[0]?.name ?? looks[0]?.name ?? 'Imported';
  return { ok: true, preview: { kind, name, app, madeFor: design?.design.made_for ?? null, panels, looks, design, overlay, unreadable } };
}

function cleanApp(s: string): string | null {
  return /^[0-9A-Za-z.+-]{1,32}$/.test(s) ? s : null;
}

export interface ImportTaken {
  panelIds: Iterable<string>;
  lookIds: Iterable<string>;
  designIds: Iterable<string>;
  panelNames: Iterable<string>;
  lookNames: Iterable<string>;
  designNames: Iterable<string>;
  overlayNames?: Iterable<string>;
}

export interface ImportResult {
  panels: { id: string; panel: Panel }[];
  looks: { id: string; look: Look }[];
  design: Design | null;
  /** Its id is the file's until it has a slot (addImport.ts). */
  overlay: OverlayDesign | null;
}

/** An assistant's change of one of the player's items (lib/designer/drafts.ts); an import has none. */
export interface ImportKeep {
  /** The file's refs (`u0`, `l0`, `d0` the design or overlay) that are written over an item of the player's: its id. */
  ids: Readonly<Record<string, string>>;
  /** Ids outside the file the changed design uses already (a content pack's): they stay. */
  refs: ReadonlySet<string>;
  packItems?: Design['pack_items'];
}

/**
 * What an import adds: every item with a fresh id and a name no existing item has ("(imported)",
 * numbered on a clash); a design's refs moved to the new ids. Nothing is written over, but the
 * items `keep` names.
 */
export function applyImport(p: ImportPreview, taken: ImportTaken, rand: () => number = Math.random, keep: ImportKeep | null = null): ImportResult {
  const kept = (ref: string) => (keep && Object.hasOwn(keep.ids, ref) ? keep.ids[ref]! : null);
  const panelIds = [...taken.panelIds];
  const lookIds = [...taken.lookIds];
  const panelNames = [...taken.panelNames];
  const lookNames = [...taken.lookNames];
  const pmap = new Map<string, string>();
  const panels = p.panels.map((x) => {
    const id = kept(`u${x.index}`) ?? freshId('panel', [...panelIds, ...Object.keys(BUILTIN_PANELS)], rand);
    panelIds.push(id);
    const name = panelNames.includes(x.panel.name) ? copyName(x.panel.name, panelNames, 'imported') : x.panel.name;
    panelNames.push(name);
    pmap.set(`u${x.index}`, id);
    return { id, panel: { ...x.panel, name } };
  });
  const lmap = new Map<string, string>();
  const looks = p.looks.map((x) => {
    const id = kept(`l${x.index}`) ?? freshId('look', lookIds, rand);
    lookIds.push(id);
    const name = lookNames.includes(x.look.name) ? copyName(x.look.name, lookNames, 'imported') : x.look.name;
    lookNames.push(name);
    lmap.set(`l${x.index}`, id);
    return { id, look: { ...x.look, name } };
  });
  let design: Design | null = null;
  if (p.design) {
    const d = structuredClone(p.design.design) as Design;
    d.id = kept('d0') ?? freshId('design', taken.designIds, rand);
    // Names of this PC's packs are no part of a shared file.
    delete d.pack_items;
    const used = new Set([...designPanelRefs(d), ...designLookRefs(d)]);
    const packNames = Object.entries(keep?.packItems ?? {}).filter(([k]) => used.has(k));
    if (packNames.length) d.pack_items = Object.fromEntries(packNames);
    const names = [...taken.designNames];
    if (names.includes(d.name)) d.name = copyName(d.name, names, 'imported');
    const look = (ref: string) => lmap.get(ref) ?? (isBuiltinLookId(ref) || keep?.refs.has(ref) ? ref : 'hud');
    d.hints = { ...d.hints, look: look(d.hints.look) };
    for (const pg of d.pages) {
      if (pg.look) pg.look = look(pg.look);
      for (const x of pg.panels) renamePlace(x, (r) => pmap.get(r) ?? r);
    }
    design = d;
  }
  let overlay: OverlayDesign | null = null;
  if (p.overlay) {
    const o = p.overlay.design;
    // A look of neither the file nor this build is given up for the HUD look.
    const lookMap = new Map(overlayLookRefs(o).map((r) => [r, lmap.get(r) ?? (isBuiltinLookId(r) || keep?.refs.has(r) ? r : 'hud')]));
    const names = [...(taken.overlayNames ?? [])];
    overlay = { ...renameRefs(structuredClone(o) as OverlayDesign, pmap, lookMap), id: kept('d0') ?? 'overlay', name: names.includes(o.name) ? copyName(o.name, names, 'imported') : o.name };
  }
  return { panels, looks, design, overlay };
}

/** The built-in look a ref names, for a preview (user looks are looked up by the caller). */
export const builtinLook = (ref: string): Look | null => (isBuiltinLookId(ref) ? BUILTIN_LOOKS[ref] : null);

// ---- Codes --------------------------------------------------------------------------------------

let CRC: Uint32Array | null = null;

/** CRC-32 (IEEE) of bytes. */
export function crc32(bytes: Uint8Array): number {
  if (!CRC) {
    CRC = new Uint32Array(256);
    for (let n = 0; n < 256; n++) {
      let c = n;
      for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
      CRC[n] = c >>> 0;
    }
  }
  let c = 0xffffffff;
  for (const b of bytes) c = CRC[(c ^ b) & 0xff]! ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}

export function toBase64Url(bytes: Uint8Array): string {
  let s = '';
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(s).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}

export function fromBase64Url(s: string): Uint8Array | null {
  if (!/^[A-Za-z0-9_-]*$/.test(s)) return null;
  try {
    const bin = atob(s.replace(/-/g, '+').replace(/_/g, '/') + '='.repeat((4 - (s.length % 4)) % 4));
    const out = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
    return out;
  } catch {
    return null;
  }
}

const hex8 = (n: number) => n.toString(16).padStart(8, '0');

async function pipeAll(input: Uint8Array, stream: { readable: ReadableStream<Uint8Array>; writable: WritableStream<Uint8Array> }, cap: number): Promise<Uint8Array | null> {
  const writer = stream.writable.getWriter();
  // Fed in small chunks (queued, not awaited: the reader below pulls them through), so a reader
  // that stops at the cap leaves the rest unfed.
  for (let i = 0; i < input.length; i += 4096) void writer.write(input.subarray(i, i + 4096) as Uint8Array<ArrayBuffer>).catch(() => {});
  void writer.close().catch(() => {});
  const reader = stream.readable.getReader();
  const parts: Uint8Array[] = [];
  let n = 0;
  try {
    for (;;) {
      const { value, done } = await reader.read();
      if (done) break;
      n += value.length;
      // A counting reader: stops as soon as the output passes the cap (a deflate bomb).
      if (n > cap) {
        await reader.cancel().catch(() => {});
        return null;
      }
      parts.push(value);
    }
  } catch {
    return null;
  }
  const out = new Uint8Array(n);
  let o = 0;
  for (const p of parts) {
    out.set(p, o);
    o += p.length;
  }
  return out;
}

/**
 * A share code for minified JSON text: `SCL1.` (deflate-raw) where the webview can compress, else
 * `SCL0.`; null when the code would be longer than an import takes (CODE_MAX_CHARS): share the
 * file instead.
 */
export async function encodeShareCode(json: string): Promise<string | null> {
  const code = await encodeRaw(json);
  return code.length <= CODE_MAX_CHARS ? code : null;
}

async function encodeRaw(json: string): Promise<string> {
  const bytes = new TextEncoder().encode(json);
  const sum = hex8(crc32(bytes));
  if (typeof CompressionStream === 'function') {
    const z = await pipeAll(bytes, new CompressionStream('deflate-raw') as unknown as { readable: ReadableStream<Uint8Array>; writable: WritableStream<Uint8Array> }, Number.MAX_SAFE_INTEGER);
    if (z) return `SCL1.${toBase64Url(z)}.${sum}`;
  }
  return `SCL0.${toBase64Url(bytes)}.${sum}`;
}

/** The JSON text a share code carries: caps, base64url, inflate (stopping past 512 KB) and checksum checked. */
export async function decodeShareCode(code: string): Promise<{ ok: true; text: string } | { ok: false; error: string }> {
  const c = code.trim();
  if (c.length > CODE_MAX_CHARS) return { ok: false, error: `The code is longer than ${CODE_MAX_CHARS / 1024} K characters.` };
  const m = /^SCL([01])\.([A-Za-z0-9_-]+)\.([0-9a-fA-F]{8})$/.exec(c);
  if (!m) return { ok: false, error: /^SCL[2-9]\./.test(c) ? 'Made by a newer version of the app: update to import it.' : 'Not a share code (it starts with SCL1. or SCL0.).' };
  const raw = fromBase64Url(m[2]!);
  if (!raw) return { ok: false, error: 'The code is damaged.' };
  let bytes: Uint8Array | null = raw;
  if (m[1] === '1') {
    if (typeof DecompressionStream !== 'function') return { ok: false, error: 'This window cannot read compressed codes.' };
    bytes = await pipeAll(raw, new DecompressionStream('deflate-raw') as unknown as { readable: ReadableStream<Uint8Array>; writable: WritableStream<Uint8Array> }, INFLATED_MAX_BYTES);
    if (!bytes) return { ok: false, error: `The code is damaged or holds more than ${INFLATED_MAX_BYTES / 1024} KB.` };
  } else if (bytes.length > INFLATED_MAX_BYTES) return { ok: false, error: `The code holds more than ${INFLATED_MAX_BYTES / 1024} KB.` };
  if (hex8(crc32(bytes)) !== m[3]!.toLowerCase()) return { ok: false, error: 'The code is damaged (its checksum does not match).' };
  try {
    return { ok: true, text: new TextDecoder('utf-8', { fatal: true }).decode(bytes) };
  } catch {
    return { ok: false, error: 'The code is damaged.' };
  }
}

/** A file's text or a pasted code, read into a document under the right caps. */
export async function readShared(input: string): Promise<ReadResult> {
  const t = input.trim();
  if (/^SCL\d\./.test(t)) {
    const d = await decodeShareCode(t);
    if (!d.ok) return d;
    return readShareText(d.text, INFLATED_MAX_BYTES);
  }
  return readShareText(input);
}

/** The minified JSON a code carries for a file (the file's own text, minified). */
export function minify(file: ShareFile): string {
  return JSON.stringify(JSON.parse(file.text));
}
