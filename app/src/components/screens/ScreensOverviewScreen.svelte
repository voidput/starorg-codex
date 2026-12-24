<script lang="ts">
  /**
   * Cockpit > Screens (docs/plans/specs/cockpit-group.md): every screen there is to show, where
   * players look first. In groups with short headings, each with its own empty state, so a group more
   * or less changes nothing in the others:
   * 1. Yours: your designs, with Open (Cockpit view), Edit (the Designer) and Show on display.
   * 2. Ready-made: the app's own (ReadyMade.svelte), with Open, Show on display and Duplicate (your
   *    own copy, opened in the Designer).
   * 3. From packs (PackScreens.svelte): read-only, "Pack: <name>", with Open, Show on display and
   *    Duplicate (your own copy, opened in the Designer).
   * Making, importing, sharing and deleting stay in the Designer.
   */
  import MonitorUp from '@lucide/svelte/icons/monitor-up';
  import Pencil from '@lucide/svelte/icons/pencil';
  import PencilRuler from '@lucide/svelte/icons/pencil-ruler';
  import Play from '@lucide/svelte/icons/play';
  import { Button } from '@/components/ui/button';
  import DesignSummary from '@/components/designer/DesignSummary.svelte';
  import ReadyMade from '@/components/designer/ReadyMade.svelte';
  import PackScreens from '@/components/designer/PackScreens.svelte';
  import DesignerFileNotice from '@/components/designer/DesignerFileNotice.svelte';
  import { showInView, showOnDisplay } from '@/lib/designer/show';
  import { duplicatePackScreen } from '@/lib/designer/addImport';
  import { MAX_DESIGNS, duplicateDesign, type Design } from '@/lib/designer/designs';
  import { copyName, freshId } from '@/lib/designer/editor';
  import { designsOf, putDesign } from '@/lib/designer/layouts';
  import { toContractError } from '@/lib/contract/client';
  import { toast } from '@/lib/stores/toast.svelte';
  import type { PackItem } from '@/lib/designer/packItems';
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
  const all = $derived(designsOf(designer.data));
  /** No room for another design of your own. */
  const full = $derived(all.designs.length + all.others.length >= MAX_DESIGNS);
  async function duplicate(it: PackItem) {
    const d = await duplicatePackScreen(it);
    if (d) edit(d.id);
  }
  /** A ready-made screen as your own; it opens for editing. */
  async function duplicateReady(d: Design) {
    const mine = duplicateDesign(d, freshId('design', designer.designs.map((x) => x.id)), copyName(d.name, designer.designs.map((x) => x.name)));
    try {
      await designer.change((l) => putDesign(l, mine));
      edit(mine.id);
    } catch (e) {
      toast('error', 'Not copied', toContractError(e).message);
    }
  }
</script>

<div class="dz grid gap-4">
  <div class="flex flex-wrap items-center gap-3">
    <p class="text-muted-foreground min-w-0 flex-1 text-[13px]">A screen is a set of panels for one display: a second monitor, a touch strip, a tablet.</p>
    <Button variant="outline" onclick={() => app.go('tele-designer')}><PencilRuler aria-hidden="true" /> Open the Designer</Button>
  </div>
  <DesignerFileNotice />
  {#if !designer.loaded}
    <p class="text-muted-foreground text-[13px]" role="status">Reading your designs…</p>
  {:else}
    <section class="grid gap-2" aria-labelledby="screens-yours">
      <h2 id="screens-yours" class="text-[15px] font-semibold">Yours{#if designer.designs.length}{' '}<span class="text-muted-foreground text-[12.5px] font-normal">({designer.designs.length})</span>{/if}</h2>
      {#if !designer.designs.length}
        <p class="text-muted-foreground text-[13px]">None yet. Open a ready-made one below to use it, duplicate it to change it, or make your own in the Designer.</p>
      {:else}
        <ul class="grid grid-cols-[repeat(auto-fill,minmax(min(100%,300px),1fr))] gap-3" aria-label="Your screens">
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
    </section>
    <ReadyMade full={full || designer.data.state === 'newer'} onopen={(d) => open(d.id)} ondisplay={(d) => void showOnDisplay(d)} displayBusy={displayWin.busy} onduplicate={(d) => void duplicateReady(d)} />
    <PackScreens {sample} {full} displayBusy={displayWin.busy} onopen={(it) => open(it.ref)} ondisplay={(it) => it.screen && void showOnDisplay(it.screen.design)} onduplicate={(it) => void duplicate(it)} />
  {/if}
</div>
