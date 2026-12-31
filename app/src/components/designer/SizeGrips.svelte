<script lang="ts">
  /**
   * The eight grips of a selected box on a designer canvas: a side sizes one way, a corner both.
   * Drawn small, held large (24 px with a mouse, 40 px by touch). For the pointer only: the box
   * itself takes the arrows with Shift.
   */
  import type { Sides } from '@/lib/cockpit/grid';

  let { left, top, width, height, ondown, onmove, onup, oncancel }: { left: string; top: string; width: string; height: string; ondown: (e: PointerEvent, s: Sides) => void; onmove: (e: PointerEvent) => void; onup: (e: PointerEvent) => void; oncancel: () => void } = $props();
  const GRIPS: { s: Sides; cursor: string }[] = [
    { s: { x: 0, y: -1 }, cursor: 'ns-resize' },
    { s: { x: 0, y: 1 }, cursor: 'ns-resize' },
    { s: { x: -1, y: 0 }, cursor: 'ew-resize' },
    { s: { x: 1, y: 0 }, cursor: 'ew-resize' },
    { s: { x: -1, y: -1 }, cursor: 'nwse-resize' },
    { s: { x: 1, y: 1 }, cursor: 'nwse-resize' },
    { s: { x: 1, y: -1 }, cursor: 'nesw-resize' },
    { s: { x: -1, y: 1 }, cursor: 'nesw-resize' },
  ];
</script>

<div class="dz-grips" style:left style:top style:width style:height aria-hidden="true">
  {#each GRIPS as g (`${g.s.x} ${g.s.y}`)}
    <span
      class="dz-grip"
      role="presentation"
      data-side={g.s.x === 0 ? 'y' : g.s.y === 0 ? 'x' : undefined}
      data-grip="{g.s.x},{g.s.y}"
      style:left="{(g.s.x + 1) * 50}%"
      style:top="{(g.s.y + 1) * 50}%"
      style:cursor={g.cursor}
      onpointerdown={(e) => ondown(e, g.s)}
      onpointermove={onmove}
      onpointerup={onup}
      onpointercancel={oncancel}
    ></span>
  {/each}
</div>
