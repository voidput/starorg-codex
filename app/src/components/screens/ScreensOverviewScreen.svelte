<script lang="ts">
  /**
   * Cockpit > Screens (docs/plans/specs/cockpit-group.md): the user's screen designs, each drawn
   * small, with Open (Cockpit view), Edit (the Designer) and Show on the display window. Making,
   * importing, sharing and deleting stay in the Designer.
   */
  import MonitorUp from '@lucide/svelte/icons/monitor-up';
  import Pencil from '@lucide/svelte/icons/pencil';
  import PencilRuler from '@lucide/svelte/icons/pencil-ruler';
  import Play from '@lucide/svelte/icons/play';
  import { Button } from '@/components/ui/button';
  import DesignSummary from '@/components/designer/DesignSummary.svelte';
  import DesignerFileNotice from '@/components/designer/DesignerFileNotice.svelte';
  import { showInView, showOnDisplay } from '@/lib/designer/show';
  import { designer } from '@/lib/designer/store.svelte';
  import { sampleValues } from '@/lib/designer/viewer';
  import { displayWin } from '@/lib/stores/displayWin.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import '@/components/designer/designer.css';

  designer.ensure();
  $effect(() => displayWin.watch());
  const sample = sampleValues('ship', 40);

  function open(id: string) {
    showInView(id);
    app.go('tele-view');
  }
  function edit(id: string) {
    designer.editNext = id;
    app.go('tele-designer');
  }
</script>

<div class="dz grid gap-4">
  <div class="flex flex-wrap items-center gap-3">
    <p class="text-muted-foreground min-w-0 flex-1 text-[13px]">A screen is a set of your panels for one display: a second monitor, a touch strip, a tablet.</p>
    <Button variant="outline" onclick={() => app.go('tele-designer')}><PencilRuler aria-hidden="true" /> Open the Designer</Button>
  </div>
  <DesignerFileNotice />
  {#if !designer.loaded}
    <p class="text-muted-foreground text-[13px]" role="status">Reading your designs…</p>
  {:else if !designer.designs.length}
    <p class="text-[13px]">No screen yet. Make one in the Designer, under Screens.</p>
  {:else}
    <ul class="grid grid-cols-[repeat(auto-fill,minmax(300px,1fr))] gap-3" aria-label="Your screens">
      {#each designer.designs as d (d.id)}
        <li class="dz-box grid min-w-0 grid-cols-[minmax(0,1fr)] gap-2 p-2.5">
          <DesignSummary design={d} {sample} />
          <div class="flex flex-wrap items-center gap-1">
            <Button size="sm" class="pointer-coarse:min-h-11" aria-label="Open {d.name}" onclick={() => open(d.id)}><Play aria-hidden="true" /> Open</Button>
            <Button size="sm" variant="outline" class="pointer-coarse:min-h-11" aria-label="Edit {d.name}" onclick={() => edit(d.id)}><Pencil aria-hidden="true" /> Edit</Button>
            <Button size="sm" variant="outline" class="pointer-coarse:min-h-11" aria-label="Show {d.name} on the display window" disabled={displayWin.busy} onclick={() => void showOnDisplay(d)}><MonitorUp aria-hidden="true" /> Show on display</Button>
          </div>
        </li>
      {/each}
    </ul>
  {/if}
</div>
