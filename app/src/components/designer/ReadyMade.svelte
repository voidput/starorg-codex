<script lang="ts">
  /**
   * The ready-made screen designs (lib/designer/builtins/designs.ts): each drawn with synthetic
   * values on the screen shape picked above the list, with Open (shows it live in Cockpit view as
   * it is) and Duplicate (your own copy to change). Used by Designer > Screens and by Cockpit view
   * while you have no design of your own. A preview is built once its card comes near the window.
   */
  import Play from '@lucide/svelte/icons/play';
  import Copy from '@lucide/svelte/icons/copy';
  import MonitorUp from '@lucide/svelte/icons/monitor-up';
  import { Button } from '@/components/ui/button';
  import Segmented from '@/components/common/Segmented.svelte';
  import DesignPage from './DesignPage.svelte';
  import { BUILTIN_DESIGNS } from '@/lib/designer/builtins/designs';
  import { SHAPE_LABEL, SHAPE_SIZE, type Design } from '@/lib/designer/designs';
  import { BUILTIN_LOOKS } from '@/lib/designer/look';
  import { SHAPES, type Shape } from '@/lib/designer/shapes';
  import { PREVIEW_T, pageLook, panelFor, sampleValues } from '@/lib/designer/viewer';

  let { onopen, onduplicate, ondisplay, displayBusy = false, full = false, level = 2 }: { onopen: (d: Design) => void; onduplicate: (d: Design) => void; /** Show on the display window (the Screens page). */ ondisplay?: (d: Design) => void; displayBusy?: boolean; /** No room for another design of your own. */ full?: boolean; level?: 2 | 3 } = $props();

  const uid = $props.id();
  let shape = $state<Shape>('wide');
  let near = $state<Record<string, true>>({});
  /** A shape's screen fitted into the card's 320 by 190. */
  const fit = $derived(Math.min(320 / SHAPE_SIZE[shape][0], 190 / SHAPE_SIZE[shape][1]));

  function watch(node: HTMLElement, id: string) {
    if (typeof IntersectionObserver !== 'function') {
      near[id] = true;
      return;
    }
    const o = new IntersectionObserver((es) => {
      if (!es.some((e) => e.isIntersecting)) return;
      near[id] = true;
      o.disconnect();
    }, { rootMargin: '300px' });
    o.observe(node);
    return { destroy: () => o.disconnect() };
  }
</script>

<section class="grid gap-2" aria-labelledby="{uid}-h">
  <div class="flex flex-wrap items-end justify-between gap-2">
    <div>
      <svelte:element this={`h${level}`} id="{uid}-h" class="text-[15px] font-semibold">Ready-made <span class="text-muted-foreground text-[12.5px] font-normal">({BUILTIN_DESIGNS.length})</span></svelte:element>
      <p class="text-muted-foreground text-[12.5px]">Open one to use it now. Duplicate one to change it. Drawn with made-up values.</p>
    </div>
    <Segmented ariaLabel="Preview on" size="sm" bind:value={shape} options={SHAPES.map((s) => ({ id: s, label: SHAPE_LABEL[s].split(' ')[0]! }))} />
  </div>
  <ul class="grid grid-cols-[repeat(auto-fill,minmax(min(100%,340px),1fr))] gap-3">
    {#each BUILTIN_DESIGNS as b (b.design.id)}
      {@const d = b.design}
      <li class="dz-box grid min-w-0 grid-cols-[minmax(0,1fr)] gap-2 p-2.5" use:watch={d.id}>
        <div class="grid h-[190px] place-items-center">
          <div class="dz-frame" style:width="{SHAPE_SIZE[shape][0] * fit}px" style:height="{SHAPE_SIZE[shape][1] * fit}px">
            {#if near[d.id]}
              <div class="origin-top-left" inert aria-hidden="true" style:width="{SHAPE_SIZE[shape][0]}px" style:height="{SHAPE_SIZE[shape][1]}px" style:transform="scale({fit})">
                <DesignPage page={d.pages[0]!} look={pageLook(d, 0, {})} panelOf={(r) => panelFor(r, {})} sample={sampleValues(b.sample, PREVIEW_T)} context={b.sample} {shape} input="pointer" gap={8} preview />
              </div>
            {/if}
          </div>
        </div>
        <div class="min-w-0">
          <svelte:element this={`h${level + 1}`} class="truncate text-[13.5px] font-semibold">{d.name}</svelte:element>
          <p class="text-[12.5px]">{b.about}</p>
          <p class="text-muted-foreground text-[11.5px]">Made for {d.made_for ?? 'pointer'} · {BUILTIN_LOOKS[d.hints.look]?.name ?? 'HUD'} look{d.hints.follow_maker ? ", follows the ship's maker" : ''} · {d.pages.length} {d.pages.length === 1 ? 'page' : 'pages'}{d.logic?.on ? ' that follow what you do' : ''}</p>
        </div>
        <div class="flex flex-wrap items-center gap-1 self-end">
          <Button size="sm" class="pointer-coarse:min-h-11" aria-label="Open {d.name}" onclick={() => onopen(d)}><Play aria-hidden="true" /> Open</Button>
          <Button size="sm" class="pointer-coarse:min-h-11" variant="outline" aria-label="Duplicate {d.name}" disabled={full} onclick={() => onduplicate(d)}><Copy aria-hidden="true" /> Duplicate</Button>
          {#if ondisplay}<Button size="sm" class="pointer-coarse:min-h-11" variant="outline" aria-label="Show {d.name} on the display window" disabled={displayBusy} onclick={() => ondisplay(d)}><MonitorUp aria-hidden="true" /> Show on display</Button>{/if}
        </div>
      </li>
    {/each}
  </ul>
</section>
