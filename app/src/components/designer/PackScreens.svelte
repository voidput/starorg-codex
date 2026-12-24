<script lang="ts">
  /**
   * Designer > Screens: the whole screens of the content packs that are switched on (Settings >
   * Add-ons > Packs), grouped by pack, read-only. Open shows one live in Cockpit view (its buttons
   * press through Allow game actions, the dangerous ones are gone); Duplicate makes your own copy
   * with its panels and looks. Used by Designer > Screens and by the Screens page. One that does not read is listed with the reason.
   */
  import Copy from '@lucide/svelte/icons/copy';
  import Play from '@lucide/svelte/icons/play';
  import { Button } from '@/components/ui/button';
  import DesignSummary from './DesignSummary.svelte';
  import ShowOnDisplay from '@/components/telemetry/displays/ShowOnDisplay.svelte';
  import { packGroups, screenNotes, type PackItem } from '@/lib/designer/packItems';
  import { designer } from '@/lib/designer/store.svelte';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';

  let { sample, full, onopen, onduplicate, onDisplay = false }: { sample: TelemetrySignals; full: boolean; onopen: (it: PackItem) => void; onduplicate: (it: PackItem) => void; /** With "Show on display" (the Screens page). */ onDisplay?: boolean } = $props();
  const groups = $derived(packGroups(designer.packItems, 'screen'));
</script>

{#if designer.packError}<p class="text-warning text-[12.5px]" role="status">The packs' screens could not be read: {designer.packError}</p>{/if}
{#each groups as g (g.pack + g.local)}
  <section aria-label="Screens from the pack {g.name}" class="grid gap-2" data-pack-screens={g.pack}>
    <h2 class="text-[15px] font-semibold">Pack: {g.name} <span class="text-muted-foreground text-[12.5px] font-normal">{g.local ? 'local, ' : ''}read-only: Duplicate to change one</span></h2>
    <ul class="grid grid-cols-[repeat(auto-fill,minmax(min(100%,300px),1fr))] gap-3">
      {#each g.items as it, i (`${it.ref} ${i}`)}
        <li class="dz-box grid min-w-0 grid-cols-[minmax(0,1fr)] content-start gap-2 p-2.5">
          {#if it.screen}
            {@const notes = screenNotes(it.screen)}
            <DesignSummary design={it.screen.design} {sample} />
            {#if notes.length}<p class="text-warning text-[11.5px]">{notes.join('; ')}</p>{/if}
            <div class="flex flex-wrap items-center gap-1">
              <Button size="sm" variant="outline" class="pointer-coarse:min-h-11" aria-label="Open {it.name} from {g.name}" onclick={() => onopen(it)}><Play aria-hidden="true" /> Open</Button>
              {#if onDisplay}<ShowOnDisplay design={{ id: it.ref, name: it.name }} from={g.name} class="pointer-coarse:min-h-11" />{/if}
              <span class="flex-1"></span>
              <Button size="sm" variant="outline" class="pointer-coarse:min-h-11" disabled={full} aria-label="Duplicate {it.name} from {g.name}" onclick={() => onduplicate(it)}><Copy aria-hidden="true" /> Duplicate</Button>
            </div>
          {:else}
            <span class="truncate text-[13px] font-semibold">{it.name}</span>
            <p class="text-destructive text-[12.5px]">It cannot be used: {it.error}</p>
          {/if}
        </li>
      {/each}
    </ul>
  </section>
{/each}
