/**
 * One item edit saved against a file other windows may change (lib/designer/store.svelte.ts
 * `change`): save the edit made on the document as loaded; when the save finds the file changed
 * (`stale`, after which the store has read it again), make the same edit once more on the new
 * document if the item is as the editor found it (`unchanged`), else throw `DesignerConflict`;
 * `force` writes over the other window's version. Pure apart from the given save; node tests
 * (tests/designersaveflow.test.ts).
 */
import type { LayoutsParts, LoadedLayouts } from './layouts.ts';

/** The item was changed in another window since the editor opened it. */
export class DesignerConflict extends Error {
  constructor() {
    super('Changed in another window since you opened it.');
    this.name = 'DesignerConflict';
  }
}

export interface SaveIo {
  /** The document as the store holds it now (read again after a stale save). */
  data: () => LoadedLayouts;
  /** Save a whole document; throws `{ code: 'stale' }` (after reading the file again) or any other error. */
  save: (next: LayoutsParts) => Promise<void>;
}

const isStale = (e: unknown) => !!e && typeof e === 'object' && (e as { code?: unknown }).code === 'stale';

export async function itemChange(io: SaveIo, edit: (l: LayoutsParts) => LayoutsParts, unchanged: (l: LoadedLayouts) => boolean = () => true, force = false): Promise<void> {
  try {
    await io.save(edit(io.data()));
  } catch (e) {
    if (!isStale(e)) throw e;
    if (!force && !unchanged(io.data())) throw new DesignerConflict();
    await io.save(edit(io.data()));
  }
}
