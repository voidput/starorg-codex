/**
 * An import preview added to the saved layouts as new items (the Import dialog, and Duplicate on a
 * content pack's screen): fresh ids, names no existing item has, nothing written over.
 */
import { MAX_DESIGNS, type Design } from './designs';
import { MAX_OVERLAYS, freeOverlaySlot } from './overlayDesigns';
import { designsOf, lookIdsInUse, panelIdsInUse, putDesign, putLook, putOverlayDesign, putPanel, type LayoutsParts } from './layouts';
import { applyImport, type ImportPreview, type ImportResult } from './share';
import { inTheme } from './viewer';
import type { PackItem } from './packItems';
import { designer } from './store.svelte';
import { toContractError } from '@/lib/contract/client';
import { toast } from '@/lib/stores/toast.svelte';

/** Throws with the reason when nothing was added. */
export async function addImport(p: ImportPreview, theme: string | null = null): Promise<ImportResult> {
  const l = designer.data;
  const { designs, others } = designsOf(l);
  const res = applyImport(p, {
    panelIds: panelIdsInUse(l),
    lookIds: lookIdsInUse(l),
    designIds: designs.map((d) => d.id),
    panelNames: Object.values(l.panels).map((x) => x.panel.name),
    lookNames: Object.values(l.looks).map((x) => x.name),
    designNames: designs.map((d) => d.name),
    overlayNames: designer.overlays.map((d) => d.name),
  });
  if (res.design) res.design = inTheme(res.design, theme, l.looks);
  if (res.design && designs.length + others.length >= MAX_DESIGNS) throw new Error(`You have ${MAX_DESIGNS} designs: delete one to add another.`);
  if (res.overlay) {
    const slot = freeOverlaySlot(l.overlayDesigns, l.unread.overlayDesigns);
    if (!slot) throw new Error(`You have ${MAX_OVERLAYS} overlays: delete one to add another.`);
    res.overlay = { ...res.overlay, id: slot };
  }
  await designer.change((cur) => {
    let next: LayoutsParts = cur;
    for (const x of res.panels) next = putPanel(next, x.id, x.panel);
    for (const x of res.looks) next = putLook(next, x.id, x.look);
    if (res.design) next = putDesign(next, res.design);
    if (res.overlay) {
      // The free slot of the file as it is now: another window may have taken the first one.
      const slot = freeOverlaySlot(cur.overlayDesigns ?? {}, designer.data.unread.overlayDesigns);
      if (!slot) throw new Error(`You have ${MAX_OVERLAYS} overlays: delete one to add another.`);
      res.overlay = { ...res.overlay, id: slot };
      next = putOverlayDesign(next, slot, res.overlay);
    }
    return next;
  });
  return res;
}

/** A pack's screen as the user's own design, with its panels and looks, in the theme it was shown in; says what happened. Null: not added. */
export async function duplicatePackScreen(it: PackItem, theme: string | null = null): Promise<Design | null> {
  if (!it.screen) return null;
  try {
    const r = await addImport(it.screen.preview, theme);
    toast('success', `Added ${r.design?.name}`, `Your own copy, with ${r.panels.length} ${r.panels.length === 1 ? 'panel' : 'panels'} and ${r.looks.length} ${r.looks.length === 1 ? 'look' : 'looks'}.`);
    return r.design;
  } catch (e) {
    toast('error', 'Not duplicated', e instanceof Error && !('code' in e) ? e.message : toContractError(e).message);
    return null;
  }
}
