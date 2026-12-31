<script lang="ts">
  /**
   * Designer > Looks: the looks of the content packs that are switched on (Settings > Add-ons >
   * Packs), grouped by pack, read-only: open to look, Duplicate for a copy of your own
   * (PackItemCard.svelte). Designer > Panels lists the packs' panels among the others (PanelsTab.svelte).
   */
  import PackItemCard from './PackItemCard.svelte';
  import { groupKey, groupLabel, packGroups, type PackItem } from '@/lib/designer/packItems';
  import { designer } from '@/lib/designer/store.svelte';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';

  let { kind, sample, onopen, onduplicate }: { kind: 'look'; sample: TelemetrySignals; onopen: (it: PackItem) => void; onduplicate: (it: PackItem) => void } = $props();
  const groups = $derived(packGroups(designer.packItems, kind));
</script>

{#if designer.packError}<p class="text-warning text-[12.5px]" role="status">The packs' and plugins' {kind}s could not be read: {designer.packError}</p>{/if}
{#each groups as g (groupKey(g))}
  <section aria-label="Looks from the {g.plugin ? 'plugin' : 'pack'} {g.name}" class="grid gap-2">
    <h2 class="text-[15px] font-semibold">{groupLabel(g)} <span class="text-muted-foreground text-[12.5px] font-normal">{g.local ? 'local, ' : ''}read-only: Duplicate to change one</span></h2>
    <ul class="grid grid-cols-[repeat(auto-fill,minmax(280px,1fr))] gap-3">
      {#each g.items as it, i (`${it.ref} ${i}`)}
        <li class="dz-box grid min-w-0 grid-cols-[minmax(0,1fr)] content-start gap-2 p-2.5">
          <PackItemCard {it} from={g.name} {sample} {onopen} {onduplicate} />
        </li>
      {/each}
    </ul>
  </section>
{/each}
