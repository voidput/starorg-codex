/**
 * The user's panels, looks and screen designs for one window (docs/plans/specs/v2-panel-designer.md
 * 6): loaded from Rust's cockpit layouts file (`cockpit_layouts_get`), parsed on every load
 * (lib/designer/layouts.ts), saved whole with the `rev` it was loaded at
 * (`cockpit_layouts_save`, the main window only).
 *
 * Saves are item edits (`change`, a pure function from the document to the next one): a save
 * that finds the file changed in another window (`stale`) reads the file again, and when the
 * item being saved is still as the editor found it (`unchanged`), the same edit is made again on
 * the new file, once. Otherwise it throws `DesignerConflict`: the editor asks whether to write
 * over the other window's version. A save by another window (`cockpit-layouts` event) reloads.
 *
 * Beside them, read-only, the looks and panels of the content packs that are switched on and of
 * the plugins that bring some
 * (`packItems`, lib/designer/packItems.ts), read again when a pack is added, removed or switched
 * (`packs` event). `panels` and `looks` are the user's and the packs' together: what a design may
 * name. `data` stays the user's own; a pack item is never saved.
 */
import { cockpitApi, type CockpitLayoutsSave, type CockpitLayoutsView } from '@/lib/contract/cockpit';
import { api, toContractError } from '@/lib/contract/client';
import { designsOf, docForSave, emptyLayouts, loadLayouts, userPanelCount, type LayoutsParts, type LoadedLayouts } from '@/lib/designer/layouts';
import type { Design } from '@/lib/designer/designs';
import { overlayList, type OverlayDesign } from '@/lib/designer/overlayDesigns';
import { itemChange } from '@/lib/designer/saveFlow';
import type { Look } from '@/lib/designer/look';
import type { Panel } from '@/lib/designer/panel';
import { packDesigns, readPackDocs, withPackLooks, withPackPanels, type PackItem } from '@/lib/designer/packItems';
import { packsApi, type PackDocument } from '@/lib/contract/packs';
import { pluginValues } from '@/lib/stores/pluginValues.svelte';

export { DesignerConflict } from '@/lib/designer/saveFlow';

class DesignerStore {
  data = $state.raw<LoadedLayouts>(emptyLayouts());
  loaded = $state(false);
  /**
   * A design another page asks the Designer to open for editing; taken once by it. Watched while the
   * Designer is open too (Open in editor of Build on screen, docs/plans/specs/game-overlay.md).
   */
  editNext = $state<string | null>(null);
  error = $state<string | null>(null);
  readonly userPanels = $derived(userPanelCount(this.data));
  readonly designs = $derived<Design[]>(designsOf(this.data).designs);
  readonly overlays = $derived<OverlayDesign[]>(overlayList(this.data.overlayDesigns));
  packItems = $state.raw<PackItem[]>([]);
  /** What a window can show: your designs, then the packs' screens (read-only). */
  readonly shown = $derived<Design[]>([...this.designs, ...packDesigns(this.packItems)]);
  /** Why the packs' looks and panels could not be read (yours are not touched by it). */
  packError = $state<string | null>(null);
  /** The panels a design may name besides the built-in ones: yours and the packs'. */
  readonly panels = $derived<Record<string, { panel: Panel }>>(withPackPanels(this.data.panels, this.packItems));
  readonly looks = $derived<Record<string, Look>>(withPackLooks(this.data.looks, this.packItems));
  #packLoads = 0;
  #packSeen = '';
  #packWatching: Promise<() => void> | null = null;
  #loads = 0;
  #watching: Promise<() => void> | null = null;

  async load(): Promise<void> {
    const n = ++this.#loads;
    try {
      const v = await cockpitApi.layouts();
      if (n !== this.#loads) return;
      this.data = loadLayouts(v);
      this.error = null;
    } catch (e) {
      if (n !== this.#loads) return;
      this.error = toContractError(e).message;
    } finally {
      if (n === this.#loads) this.loaded = true;
    }
  }

  /** The packs' looks and panels, read as an import; the same documents again change nothing. */
  async loadPacks(): Promise<void> {
    const n = ++this.#packLoads;
    try {
      const docs: PackDocument[] = (await Promise.all([packsApi.documents('panel'), packsApi.documents('look'), packsApi.documents('mfd'), packsApi.documents('overlay')])).flat();
      if (n !== this.#packLoads) return;
      this.packError = null;
      const seen = JSON.stringify(docs);
      if (seen === this.#packSeen) return;
      this.#packSeen = seen;
      this.packItems = readPackDocs(docs);
    } catch (e) {
      if (n === this.#packLoads) this.packError = toContractError(e).message;
    }
  }

  /** While the designer is open: a pack being made (`packs/dev/`) is read again every 2 s. Returns the stop. */
  watchLocalPacks(): () => void {
    const h = setInterval(() => {
      if (this.packItems.some((it) => it.local)) void this.loadPacks();
    }, 2000);
    return () => clearInterval(h);
  }

  /** Load once, and reload whenever another window saves (idempotent; lives as long as the window). */
  ensure(): void {
    pluginValues.ensure();
    // The packs' items first (it never throws), so a design is not drawn with them missing for a moment.
    if (!this.#packWatching) {
      this.#packWatching = api.onPacks(() => void this.loadPacks());
      void this.loadPacks().then(() => this.load());
    } else if (!this.loaded) void this.load();
    this.#watching ??= api.onCockpitLayouts((e) => {
      if (e.rev !== this.data.rev) void this.load();
    });
  }

  /** Loaded once, or after five seconds without it: a draft is read against what is there. */
  async ready(): Promise<void> {
    if (this.loaded) return;
    this.ensure();
    for (let i = 0; i < 100 && !this.loaded; i++) await new Promise((r) => setTimeout(r, 50));
  }

  /**
   * Save `next` (built from what was loaded). Throws the contract error; on `stale` the file is
   * read again first. `send`: another command that saves the same (an assistant's draft).
   */
  async save(next: LayoutsParts, send: (req: CockpitLayoutsSave) => Promise<CockpitLayoutsView> = cockpitApi.saveLayouts): Promise<void> {
    const base = this.data.rev;
    try {
      const v = await send({ doc: docForSave({ ...next, unread: next.unread ?? this.data.unread, overlays: next.overlays ?? this.data.overlays, overlayDesigns: next.overlayDesigns ?? this.data.overlayDesigns, before: next.before === undefined ? this.data.before : next.before, headers: next.headers === undefined ? this.data.headers : next.headers, rev: base }), base_rev: base });
      this.#loads++;
      this.data = loadLayouts(v);
    } catch (e) {
      const err = toContractError(e);
      if (err.code === 'stale') await this.load();
      throw err;
    }
  }

  /**
   * One item edit. On a stale file: read it again; when `unchanged(fresh)` holds (the item is as
   * the editor found it) the edit is made again on the new file, else `DesignerConflict`.
   * `force` writes over the other window's version.
   */
  async change(edit: (l: LayoutsParts) => LayoutsParts, unchanged: (l: LoadedLayouts) => boolean = () => true, force = false, send?: (req: CockpitLayoutsSave) => Promise<CockpitLayoutsView>): Promise<void> {
    await itemChange({ data: () => this.data, save: (next) => this.save(next, send) }, edit, unchanged, force);
  }

}

export const designer = new DesignerStore();
