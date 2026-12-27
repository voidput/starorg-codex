<script lang="ts">
  /**
   * A figure and its unit: the unit (the element's own, or one the format wrote on the end: "%",
   * "m", "km") drawn after it at half its size (`.cp-unit`), so every unit reads the same way.
   * `unit: false` when there is no room for an own unit; a written one stays, it is part of the value.
   */
  import { splitUnit } from '@/lib/designer/values';

  let { text, unit = '', showUnit = true }: { text: string; unit?: string; showUnit?: boolean } = $props();
  const s = $derived(splitUnit(text, unit));
  const shown = $derived(s.unit && (showUnit || !unit));
</script>

{s.figure}{#if shown}<span class="cp-unit">{s.unit}</span>{/if}
