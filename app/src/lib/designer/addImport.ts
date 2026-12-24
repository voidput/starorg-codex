/**
 * An import preview added to the saved layouts as new items (the Import dialog, and Duplicate on a
 * content pack's screen): fresh ids, names no existing item has, nothing written over.
 */
import { MAX_DESIGNS } from './designs';
import { designsOf, lookIdsInUse, panelIdsInUse, putDesign, putLook, putPanel, type LayoutsParts } from './layouts';
import { applyImport, type ImportPreview, type ImportResult } from './share';
import { designer } from './store.svelte';

/** Throws with the reason when nothing was added. */
export async function addImport(p: ImportPreview): Promise<ImportResult> {
  const l = designer.data;
  const { designs, others } = designsOf(l);
  const res = applyImport(p, {
    panelIds: panelIdsInUse(l),
    lookIds: lookIdsInUse(l),
    designIds: designs.map((d) => d.id),
    panelNames: Object.values(l.panels).map((x) => x.panel.name),
    lookNames: Object.values(l.looks).map((x) => x.name),
    designNames: designs.map((d) => d.name),
  });
  if (res.design && designs.length + others.length >= MAX_DESIGNS) throw new Error(`You have ${MAX_DESIGNS} designs: delete one to add another.`);
  await designer.change((cur) => {
    let next: LayoutsParts = cur;
    for (const x of res.panels) next = putPanel(next, x.id, x.panel);
    for (const x of res.looks) next = putLook(next, x.id, x.look);
    if (res.design) next = putDesign(next, res.design);
    return next;
  });
  return res;
}
