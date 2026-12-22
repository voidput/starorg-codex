/**
 * The quick bars of this window's storage, with runes: the cockpit document as lib/cockpit/store.ts
 * reads and writes it (the only writer of `starorg.cockpit.doc`), followed across the app's
 * windows through the `storage` event. A paired device has its own storage, so its own bar.
 */
import { loadDoc, saveDoc, watchDoc, withSetStored, type BarSurface, type CockpitDoc } from '@/lib/cockpit/store';
import type { BarSetId } from '@/lib/cockpit/controlSets';

function storage(): Storage | null {
  try {
    return typeof localStorage === 'undefined' ? null : localStorage;
  } catch {
    return null;
  }
}

class QuickBars {
  doc = $state.raw<CockpitDoc>(loadDoc(storage()).doc);
  /** A newer version of the app wrote the document: the built-ins show, nothing is saved. */
  newer = $state(loadDoc(storage()).newer);
  /** The last change could not be saved (storage blocked or newer): it holds in this window only. */
  unsaved = $state(false);

  constructor() {
    watchDoc((r) => {
      this.doc = r.doc;
      this.newer = r.newer;
    });
  }

  /** Replace a set's list, or reset it to the built-in one (`null`), over the stored document. */
  setList(surface: BarSurface, set: BarSetId, list: readonly string[] | null) {
    const next = withSetStored(storage(), this.doc, surface, set, list);
    this.doc = next;
    this.unsaved = this.newer || !saveDoc(storage(), next);
  }
}

export const quickBars = new QuickBars();
