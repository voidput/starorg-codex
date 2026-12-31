/**
 * The player's Save as new, Replace and Discard of an assistant's draft, for the card and the
 * workspace alike (docs/plans/specs/mcp-cockpit-designs.md). Each names the round the player saw;
 * Rust checks it with the drafts folder locked and refuses any other.
 */
import { designDraftsApi, type DesignDraft } from '@/lib/contract/designDrafts';
import { drafts } from '@/lib/stores/designDrafts.svelte';
import { toast } from '@/lib/stores/toast.svelte';
import { addEdit, applyDraft, fingerprint, replaceEdit, savedId, type DraftReading } from './drafts';
import { designer } from './store.svelte';

/** False: that round no longer waits, nothing was saved, and the player is told. Throws `DesignerConflict` when the item changed under the player's eyes. */
export async function saveDraft(shown: DesignDraft, r: Extract<DraftReading, { ok: true }>, replace: boolean, staysKept: boolean): Promise<boolean> {
  if (replace && !r.over) return false;
  const { id, round, kind } = shown;
  const res = applyDraft(r, designer.data, replace);
  const print = replace ? fingerprint(designer.data, r.over!) : '';
  let moved = false;
  try {
    await designer.change(
      replace ? replaceEdit(res, r.over!, kind) : addEdit(res),
      // A new overlay goes to a free place: another window may have taken it since.
      (l) => (replace ? fingerprint(l, r.over!) === print : !res.overlay || !Object.hasOwn(l.overlayDesigns ?? {}, res.overlay.id)),
      false,
      async (req) => {
        const v = await designDraftsApi.save({ id, round, saved_as: savedId(res), save: req });
        moved = !v;
        if (!v) throw new Error('moved');
        return v;
      },
    );
  } catch (e) {
    if (!moved) throw e;
    toast('info', 'Not saved', 'Your assistant handed in a newer version of this draft, or it is gone. Nothing was changed.');
    await drafts.load();
    return false;
  }
  toast('success', replace ? `Replaced ${r.over!.name}` : `Saved ${r.preview.name}`, replace ? (staysKept ? 'Your own version from before is still kept: you can bring it back on this page.' : 'You can bring back the version before on this page.') : 'Added as new: nothing was written over.');
  await drafts.load();
  return true;
}

/** False: a newer round is there; nothing was thrown away. */
export async function discardDraft(shown: DesignDraft): Promise<boolean> {
  const ok = await designDraftsApi.answer({ id: shown.id, round: shown.round, state: 'discarded' });
  if (!ok) toast('info', 'Not discarded', 'A newer version of this draft arrived.');
  await drafts.load();
  return ok;
}
