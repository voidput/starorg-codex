<script lang="ts">
  /**
   * The borderless display window's resize edges (docs/plans/specs/telemetry-display-window.md):
   * invisible 6 px strips along each side and 12 px corners, with the matching resize cursor. A
   * press with a mouse's main button or a pen starts the OS resize (`startResizeDragging`); a
   * touch does nothing here, so a touch screen taps and scrolls as before. Shown only while
   * borderless (windowed the OS has its own edges; fullscreen has none).
   */
  import { RESIZE_EDGES, RESIZE_EDGE_PX, resizeStarts, type ResizeDir } from '@/lib/display';

  let { onresize }: { onresize: (dir: ResizeDir) => void } = $props();

  const E = RESIZE_EDGE_PX;
  const C = RESIZE_EDGE_PX * 2;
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

  function down(e: PointerEvent, dir: ResizeDir) {
    if (!resizeStarts(e.pointerType, e.button)) return;
    e.preventDefault();
    e.stopPropagation();
    onresize(dir);
  }
</script>

{#each RESIZE_EDGES as edge (edge.dir)}
  <div class="td-resize" data-resize={edge.dir} style="{BOX[edge.dir]};cursor:{edge.cursor}" aria-hidden="true" onpointerdown={(e) => down(e, edge.dir)}></div>
{/each}

<style>
  .td-resize {
    position: fixed;
    z-index: 60;
    background: transparent;
  }
</style>
