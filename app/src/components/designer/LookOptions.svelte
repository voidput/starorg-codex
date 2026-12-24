<script lang="ts">
  /**
   * The options of a look picker (inside a `<select>`): built-in looks, yours, then each content
   * pack's under its name. A chosen look that is not there (deleted, or its pack removed or
   * switched off) stays chosen and reads "missing: <pack>: <look>"; it is drawn in the HUD look.
   */
  import type { Design } from '@/lib/designer/designs';
  import { lookOptions, lookThere, missingLabel } from '@/lib/designer/packItems';
  import { designer } from '@/lib/designer/store.svelte';

  let { current = '', design = null }: { current?: string; design?: Design | null } = $props();
  const groups = $derived(lookOptions(designer.data.looks, designer.packItems));
</script>

{#if current && !lookThere(current, designer.looks)}<option value={current}>{missingLabel(design, current)}</option>{/if}
{#each groups as g (g.label)}
  <optgroup label={g.label}>
    {#each g.options as o (o.id)}<option value={o.id}>{o.name}</option>{/each}
  </optgroup>
{/each}
