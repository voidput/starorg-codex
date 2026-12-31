<script lang="ts">
  /** The options of an "Instruments" picker (inside a `<select>`): the theme's own, or one style drawn in any theme's colours. */
  import { INSTRUMENT_WORDS } from '@/lib/designer/instrumentStyle';
</script>

<option value="">From the theme</option>
{#each Object.entries(INSTRUMENT_WORDS) as [id, [name, what]] (id)}<option value={id}>{name}: {what}</option>{/each}
