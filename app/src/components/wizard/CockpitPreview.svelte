<script lang="ts">
  /** A cockpit's first page drawn small with made-up values, on a screen shape. Decorative: inert, hidden from screen readers, built once it comes near the window. */
  import DesignPage from '@/components/designer/DesignPage.svelte';
  import '@/components/designer/designer.css';
  import { BUILTIN_DESIGNS } from '@/lib/designer/builtins/designs';
  import { SHAPE_SIZE } from '@/lib/designer/designs';
  import type { Shape } from '@/lib/designer/shapes';
  import { designer } from '@/lib/designer/store.svelte';
  import { PREVIEW_T, pageLook, panelFor, sampleValues } from '@/lib/designer/viewer';

  let { id, shape, boxW, boxH }: { id: string; shape: Shape; boxW: number; boxH: number } = $props();

  const ready = $derived(BUILTIN_DESIGNS.find((b) => b.design.id === id));
  const design = $derived(ready?.design ?? designer.shown.find((d) => d.id === id) ?? null);
  const step = $derived(ready?.sample ?? 'ship');
  const [w, h] = $derived(SHAPE_SIZE[shape]);
  const fit = $derived(Math.min(boxW / w, boxH / h));

  let near = $state(false);
  function watch(node: HTMLElement) {
    if (typeof IntersectionObserver !== 'function') {
      near = true;
      return;
    }
    const o = new IntersectionObserver((es) => {
      if (!es.some((e) => e.isIntersecting)) return;
      near = true;
      o.disconnect();
    }, { rootMargin: '200px' });
    o.observe(node);
    return { destroy: () => o.disconnect() };
  }
</script>

<div class="dz-frame shrink-0" style:width="{w * fit}px" style:height="{h * fit}px" aria-hidden="true" inert use:watch>
  {#if near && design?.pages[0]}
    <div class="origin-top-left" style:width="{w}px" style:height="{h}px" style:transform="scale({fit})">
      <DesignPage page={design.pages[0]} look={pageLook(design, 0, designer.looks)} panelOf={(r) => panelFor(r, designer.panels)} sample={sampleValues(step, PREVIEW_T)} context={step} {shape} input="pointer" gap={8} preview />
    </div>
  {/if}
</div>
