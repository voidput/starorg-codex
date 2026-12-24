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
 */
import { cockpitApi } from '@/lib/contract/cockpit';
import { api, toContractError } from '@/lib/contract/client';
import { designsOf, docForSave, emptyLayouts, loadLayouts, userPanelCount, type LayoutsParts, type LoadedLayouts } from '@/lib/designer/layouts';
import type { Design } from '@/lib/designer/designs';

/** The item was changed in another window since the editor opened it. */
export class DesignerConflict extends Error {
  constructor() {
    super('Changed in another window since you opened it.');
    this.name = 'DesignerConflict';
  }
}

class DesignerStore {
  data = $state.raw<LoadedLayouts>(emptyLayouts());
  loaded = $state(false);
  error = $state<string | null>(null);
  readonly userPanels = $derived(userPanelCount(this.data));
  readonly designs = $derived<Design[]>(designsOf(this.data).designs);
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

  /** Load once, and reload whenever another window saves (idempotent; lives as long as the window). */
  ensure(): void {
    if (!this.loaded) void this.load();
    this.#watching ??= api.onCockpitLayouts((e) => {
      if (e.rev !== this.data.rev) void this.load();
    });
  }

  /** Save `next` (built from what was loaded). Throws the contract error; on `stale` the file is read again first. */
  async save(next: LayoutsParts): Promise<void> {
    const base = this.data.rev;
    try {
      const v = await cockpitApi.saveLayouts({ doc: docForSave({ ...next, rev: base }), base_rev: base });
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
  async change(edit: (l: LayoutsParts) => LayoutsParts, unchanged: (l: LoadedLayouts) => boolean = () => true, force = false): Promise<void> {
    try {
      await this.save(edit(this.data));
    } catch (e) {
      if (toContractError(e).code !== 'stale') throw e;
      if (!force && !unchanged(this.data)) throw new DesignerConflict();
      await this.save(edit(this.data));
    }
  }
}

export const designer = new DesignerStore();
