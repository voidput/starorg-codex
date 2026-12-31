<script lang="ts">
  /**
   * The bar under a designer's canvas: drag it (or arrows on it) to make the canvas taller or lower,
   * double-click for the size that fits the window; the button gives the canvas the whole width,
   * with the lists under it. `height`: what the canvas may take now.
   */
  import Maximize2 from '@lucide/svelte/icons/maximize-2';
  import Minimize2 from '@lucide/svelte/icons/minimize-2';
  import { Button } from '@/components/ui/button';
  import { STAGE_MAX, STAGE_MIN, stage } from '@/lib/designer/stageSize.svelte';

  let { height }: { height: number } = $props();
  let from: { y: number; h: number; pid: number } | null = null;

  /** The canvas as it is drawn: lower than it may be where its width decides. A drag starts from there, so it has no dead way. */
  const drawn = (el: Element) => el.closest('.dz-main')?.querySelector('.dz-tile, [data-overlay-canvas]')?.getBoundingClientRect().height || height;

  function down(e: PointerEvent) {
    if (e.pointerType === 'mouse' && e.button !== 0) return;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    from = { y: e.clientY, h: Math.min(height, drawn(e.currentTarget as Element)), pid: e.pointerId };
  }
  function move(e: PointerEvent) {
    if (from?.pid === e.pointerId && Math.abs(e.clientY - from.y) > 2) stage.set({ h: from.h + e.clientY - from.y });
  }
  function key(e: KeyboardEvent) {
    const by = { ArrowDown: 20, ArrowUp: -20, PageDown: 100, PageUp: -100 }[e.key];
    if (by) stage.set({ h: Math.min(height, drawn(e.currentTarget as Element)) + by });
    else if (e.key === 'Home') stage.set({ h: null });
    else return;
    e.preventDefault();
  }
</script>

<div class="flex items-center gap-2">
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
  <div
    class="dz-stage-grip"
    role="separator"
    tabindex="0"
    aria-orientation="horizontal"
    aria-label="Canvas height. Arrows change it, Home fits the window"
    aria-valuenow={Math.round(height)}
    aria-valuemin={STAGE_MIN}
    aria-valuemax={STAGE_MAX}
    title="Drag to resize the canvas. Double-click: fit the window"
    data-stage-grip
    onpointerdown={down}
    onpointermove={move}
    onpointerup={() => (from = null)}
    onpointercancel={() => (from = null)}
    ondblclick={() => stage.set({ h: null })}
    onkeydown={key}
  ></div>
  <Button size="sm" variant="outline" aria-pressed={stage.wide} data-stage-wide onclick={() => stage.set({ wide: !stage.wide })}>
    {#if stage.wide}<Minimize2 aria-hidden="true" /> Lists beside{:else}<Maximize2 aria-hidden="true" /> Wide canvas{/if}
  </Button>
</div>
