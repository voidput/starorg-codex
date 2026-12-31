<script lang="ts">
  /**
   * Save as new, Replace and Discard of one shown round of an assistant's draft, with the question
   * before a Replace of something that changed since. `newer`: another round is there, so all of
   * them are off. In the workspace (`may`) they stay focusable while off, as the reason comes and
   * goes by itself, and a click counts only when `may` says so (lib/designer/followRule.ts).
   */
  import ActionDialog from '@/components/common/ActionDialog.svelte';
  import ConfirmButton from '@/components/common/ConfirmButton.svelte';
  import { Button } from '@/components/ui/button';
  import { toContractError } from '@/lib/contract/client';
  import type { DesignDraftKind } from '@/lib/contract/designDrafts';
  import { discardDraft, saveDraft } from '@/lib/designer/draftActions';
  import type { DraftView } from '@/lib/designer/draftView.svelte';
  import { DesignerConflict } from '@/lib/designer/store.svelte';
  import { toast } from '@/lib/stores/toast.svelte';

  let {
    view,
    newer,
    may = undefined,
    tight = false,
    busy = $bindable(false),
    asking = $bindable(false),
    onedit,
    ondone,
  }: { view: DraftView; newer: boolean; may?: () => boolean; /** One row in a narrow window: what else there is stands elsewhere. */ tight?: boolean; busy?: boolean; /** The question before a Replace is open. */ asking?: boolean; onedit: (id: string, kind: DesignDraftKind) => void; ondone: () => void } = $props();

  const over = $derived(view.over);
  const soft = $derived(!!may);
  const off = $derived(busy || newer);
  const state = (no: boolean) => (soft ? { 'aria-disabled': no || undefined, class: `pointer-coarse:min-h-11${no ? ' opacity-50' : ''}` } : { disabled: no, class: 'pointer-coarse:min-h-11' });
  const go = (no: boolean, f: () => void) => () => {
    if (no || (may && !may())) return;
    f();
  };

  /** Throws `DesignerConflict` when the item changed under the player's eyes. */
  async function save(replace: boolean): Promise<void> {
    if (view.reading.ok && (await saveDraft(view.shown, view.reading, replace, view.stays))) ondone();
  }
  async function run(replace: boolean) {
    busy = true;
    try {
      await save(replace);
    } catch (e) {
      if (e instanceof DesignerConflict && replace) asking = true;
      else if (e instanceof DesignerConflict) toast('info', 'Not saved', 'Another overlay was saved at the same moment. Try again.');
      else toast('error', 'Not saved', toContractError(e).message);
    } finally {
      busy = false;
    }
  }
  async function discard() {
    busy = true;
    try {
      if (await discardDraft(view.shown)) ondone();
    } catch (e) {
      toast('error', 'Not discarded', toContractError(e).message);
    } finally {
      busy = false;
    }
  }
  const noReplace = $derived(off || !view.changes.length);
  const noAdd = $derived(off || view.cannotAdd || view.fileNewer);
</script>

{#if view.reading.ok}
  {#if over && !over.newer}<Button size="sm" {...state(noReplace)} onclick={go(noReplace, () => (over.stale ? (asking = true) : void run(true)))} title={tight ? `Replace ${over.name}` : undefined}><span class={tight ? 'max-w-36 truncate' : 'contents'}>Replace {over.name}</span></Button>{/if}
  <Button size="sm" variant={over && !over.newer ? 'outline' : 'default'} {...state(noAdd)} onclick={go(noAdd, () => void run(false))}>Save as new</Button>
{/if}
<ConfirmButton size="sm" variant="ghost" {...state(off)} confirmLabel="Discard it?" onconfirm={go(off, () => void discard())}>Discard</ConfirmButton>
{#if !tight && over && (view.shown.kind === 'design' || view.shown.kind === 'overlay')}<Button size="sm" variant="ghost" class="pointer-coarse:min-h-11" onclick={() => onedit(over.id, view.shown.kind)}>Open yours in the Designer</Button>{/if}
{#if view.cannotAdd && !tight}<span class="text-muted-foreground text-[12.5px]">No room for another {view.shown.kind === 'overlay' ? 'overlay' : 'design'}: delete one to save this as new.</span>{/if}

{#if over}
  <ActionDialog
    bind:open={asking}
    title="Replace {over.name}?"
    description="Your designs were saved after your assistant read this one, so the draft may not have your latest changes. {view.stays ? 'Your own version from before your assistant changed it stays kept.' : 'The version you have now can be brought back.'}"
    confirmLabel="Replace it"
    busyLabel="Replacing…"
    onconfirm={() => save(true)}
  />
{/if}
