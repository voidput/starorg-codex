<script lang="ts">
  /**
   * The Callout voice select's entries for voice packs added in Settings -> Add-ons (installed,
   * sounds switched on), after the bundled ones, and the saved pick when it is an added pack that
   * is gone or switched off: "missing: <name>" (this computer's voice speaks meanwhile).
   */
  import { installedVoices, packNameOf, soundIndex } from '@/lib/packSounds';
  import { packs } from '@/lib/stores/packs.svelte';

  let { shown, effective }: { shown: string; effective: string } = $props();
  packs.ensure();
  const idx = $derived(soundIndex(packs.status));
  const added = $derived(installedVoices(idx));
  const missing = $derived(shown !== effective ? shown : null);
</script>

{#if added.length}
  <optgroup label="Added packs">
    {#each added as v (v.id)}<option value={v.id}>{v.name}</option>{/each}
  </optgroup>
{/if}
{#if missing}<option value={missing}>missing: {packNameOf(packs.status, missing)} (this computer's voice speaks)</option>{/if}
