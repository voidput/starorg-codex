<script lang="ts">
  /**
   * The borderless display window's resize edges (docs/plans/specs/telemetry-display-window.md):
   * invisible 6 px strips along each side and 8 px corners (no more than the bar's padding, so
   * the top-right corner never covers Close), with the matching resize cursor. A press with a
   * mouse's main button or a pen starts the OS resize (`startResizeDragging`). The strips take
   * no pointer at all until a mouse or pen hovers over one (`armed`), so a touch screen's taps
   * and swipes reach the page under them: the pages still swipe from the very edge. Shown only
   * while borderless (windowed the OS has its own edges; fullscreen has none).
   */
  import { RESIZE_CORNER_PX, RESIZE_EDGES, RESIZE_EDGE_PX, edgeAt, resizeStarts, type ResizeDir } from '@/lib/display';

  let { onresize }: { onresize: (dir: ResizeDir) => void } = $props();

  const E = RESIZE_EDGE_PX;
  const C = RESIZE_CORNER_PX;
  /** Each edge's box: the sides between the corners, the corners on top. */
  const BOX: Record<ResizeDir, string> = {
    North: `top:0;left:${C}px;right:${C}px;height:${E}px`,
    South: `bottom:0;left:${C}px;right:${C}px;height:${E}px`,
    East: `right:0;top:${C}px;bottom:${C}px;width:${E}px`,
    West: `left:0;top:${C}px;bottom:${C}px;width:${E}px`,
    NorthEast: `top:0;right:0;width:${C}px;height:${C}px`,
    SouthWest: `bottom:0;left:0;width:${C}px;height:${C}px`,
    NorthWest: `top:0;left:0;width:${C}px;height:${C}px`,
    SouthEast: `bottom:0;right:0;width:${C}px;height:${C}px`,
  };

  /** True while a mouse or pen is over an edge: only then do the strips take the pointer. */
  let armed = $state(false);

  $effect(() => {
    const move = (e: PointerEvent) => {
      armed = e.pointerType !== 'touch' && edgeAt(e.clientX, e.clientY, window.innerWidth, window.innerHeight) !== null;
    };
    const touch = (e: PointerEvent) => {
      if (e.pointerType === 'touch') armed = false;
    };
    const leave = () => (armed = false);
    window.addEventListener('pointermove', move, { capture: true, passive: true });
    window.addEventListener('pointerdown', touch, { capture: true, passive: true });
    document.documentElement.addEventListener('pointerleave', leave);
    return () => {
      window.removeEventListener('pointermove', move, { capture: true });
      window.removeEventListener('pointerdown', touch, { capture: true });
      document.documentElement.removeEventListener('pointerleave', leave);
    };
  });

  function down(e: PointerEvent, dir: ResizeDir) {
    if (!resizeStarts(e.pointerType, e.button)) return;
    e.preventDefault();
    e.stopPropagation();
    onresize(dir);
  }
</script>

{#each RESIZE_EDGES as edge (edge.dir)}
  <div class="td-resize" class:armed data-resize={edge.dir} style="{BOX[edge.dir]};cursor:{edge.cursor}" aria-hidden="true" onpointerdown={(e) => down(e, edge.dir)}></div>
{/each}

<style>
  .td-resize {
    position: fixed;
    z-index: 60;
    background: transparent;
    pointer-events: none;
  }
  .td-resize.armed {
    pointer-events: auto;
  }
</style>
