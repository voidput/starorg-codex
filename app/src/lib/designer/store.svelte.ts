/**
 * The user's panels and looks for one window (docs/plans/specs/v2-panel-designer.md 6): loaded
 * from Rust's cockpit layouts file (`cockpit_layouts_get`), parsed on every load
 * (lib/designer/layouts.ts), saved whole with the `rev` it was loaded at
 * (`cockpit_layouts_save`, the main window only). A save that finds the file changed in another
 * window fails `stale`; the store reads the file again and the caller redoes the change.
 */
import { cockpitApi } from '@/lib/contract/cockpit';
import { toContractError } from '@/lib/contract/client';
import { docForSave, emptyLayouts, loadLayouts, userPanelCount, type LoadedLayouts } from '@/lib/designer/layouts';

class DesignerStore {
  data = $state.raw<LoadedLayouts>(emptyLayouts());
  loaded = $state(false);
  error = $state<string | null>(null);
  readonly userPanels = $derived(userPanelCount(this.data));
  #loads = 0;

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

  /** Save `next` (built from what was loaded). Throws the contract error; on `stale` the file is read again first. */
  async save(next: Pick<LoadedLayouts, 'panels' | 'looks' | 'layouts'>): Promise<void> {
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
}

export const designer = new DesignerStore();
