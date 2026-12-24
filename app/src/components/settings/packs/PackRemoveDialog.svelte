<script lang="ts">
  /**
   * Remove a pack (v2-content-packs.md section 4): what goes, and what will point at nothing
   * afterwards (a setting or a saved layout that names the pack or one of its items) and how it
   * falls back. Copies the user made from the pack stay. No setting changes.
   */
  import ActionDialog from '@/components/common/ActionDialog.svelte';
  import { removeText } from '@/lib/packs';
  import { packs } from '@/lib/stores/packs.svelte';
  import type { PackRemovePlan } from '@/lib/contract/packs';

  let { plan = $bindable(null) }: { plan: PackRemovePlan | null } = $props();
  const text = $derived(plan ? removeText(plan) : null);
  const id = $derived(plan?.id ?? '');
</script>

{#if plan && text}
  <ActionDialog
    bind:open={() => plan !== null, (v) => { if (!v) plan = null; }}
    title="Remove {plan.name}?"
    description={text.description}
    confirmLabel="Remove"
    busyLabel="Removing…"
    destructive
    onconfirm={() => packs.remove(id)}
  >
    {#if text.dangling.length}
      <div class="grid gap-1 text-[12.5px]">
        <p class="font-medium">These will point at nothing:</p>
        <ul class="grid list-disc gap-0.5 pl-5">
          {#each text.dangling as d, i (i)}<li>{d}</li>{/each}
        </ul>
      </div>
    {:else}
      <p class="text-muted-foreground text-[12.5px]">Nothing you use names this pack.</p>
    {/if}
  </ActionDialog>
{/if}
