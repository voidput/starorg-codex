<script lang="ts">
  /**
   * One plate of Build on screen's chrome (docs/plans/specs/game-overlay.md, Build on screen): the
   * parts drawer or the inspector. Its grip moves it (pointer, or arrow keys 40 px a press); it stays
   * whole on the screen and where the player put it while the app runs (arrangeFloat.ts). It never
   * covers the screen: `width` and at most 70 % of its height, the body scrolls. The arranging
   * chrome's own tokens (`--arr-*`, ArrangeLayer.svelte); this page has no Tailwind.
   */
  import { untrack, type Snippet } from 'svelte';
  import GripVertical from '@lucide/svelte/icons/grip-vertical';
  import { MOTION, rise, slide } from '@/lib/motion';
  import { clampAt, keepPlace, placeOf, type At } from '@/lib/designer/arrangeFloat';

  let {
    id,
    label,
    width,
    start,
    head,
    children,
    plate = $bindable(null),
  }: {
    /** Its memory's name, and the element's id. */
    id: string;
    label: string;
    width: number;
    /** Where it lies while it was never moved, for a screen of `vw` x `vh`. */
    start: (vw: number, vh: number, w: number) => At;
    head: Snippet;
    children?: Snippet;
    plate?: HTMLElement | null;
  } = $props();

  let vw = $state(typeof window === 'undefined' ? 1920 : window.innerWidth);
  let vh = $state(typeof window === 'undefined' ? 1080 : window.innerHeight);
  let h = $state(0);
  // A plate's id never changes while it is open.
  let moved = $state<At | null>(untrack(() => placeOf(id)));
  const w = $derived(Math.min(width, vw - 16));
  const at = $derived(clampAt(moved ?? start(vw, vh, w), w, h, vw, vh));

  let grab: { pid: number; dx: number; dy: number } | null = null;
  function put(x: number, y: number) {
    moved = clampAt({ x, y }, w, h, vw, vh);
    keepPlace(id, moved);
  }
  function down(e: PointerEvent) {
    if (e.pointerType === 'mouse' && e.button !== 0) return;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    grab = { pid: e.pointerId, dx: e.clientX - at.x, dy: e.clientY - at.y };
  }
  const move = (e: PointerEvent) => grab?.pid === e.pointerId && put(e.clientX - grab.dx, e.clientY - grab.dy);
  function arrows(e: KeyboardEvent) {
    const step = ({ ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] } as Record<string, [number, number]>)[e.key];
    if (!step) return;
    e.preventDefault();
    e.stopPropagation();
    put(at.x + step[0] * 40, at.y + step[1] * 40);
  }
</script>

<svelte:window bind:innerWidth={vw} bind:innerHeight={vh} />

<!-- Comes in rising 8 px and fading, goes by fading (lib/motion.ts; none under reduce motion). -->
<section bind:this={plate} bind:offsetHeight={h} {id} class="plate" in:slide={{ y: 8 }} out:rise={{ y: 0, duration: MOTION.fast }} aria-label={label} style:left="{at.x}px" style:top="{at.y}px" style:width="{w}px" style:max-height="{Math.round(vh * 0.7)}px">
  <div class="head">
    <button type="button" class="grip" aria-label="Move {label}" title="Drag it out of the way" onpointerdown={down} onpointermove={move} onpointerup={() => (grab = null)} onpointercancel={() => (grab = null)} onkeydown={arrows}><GripVertical size={18} aria-hidden="true" /></button>
    {@render head()}
  </div>
  {#if children}<div class="body">{@render children()}</div>{/if}
</section>

<style>
  .plate {
    position: absolute;
    z-index: 4;
    display: flex;
    flex-direction: column;
    min-height: 0;
    color: var(--arr-text);
    font-size: 13px;
    line-height: 1.35;
  }
  /* The plate is drawn behind, so its cut corner clips nothing inside. */
  .plate::before {
    content: '';
    position: absolute;
    inset: 0;
    z-index: -1;
    border: 1px solid var(--arr-line-panel);
    background: var(--arr-fill);
    clip-path: polygon(0 0, calc(100% - 12px) 0, 100% 12px, 100% 100%, 0 100%);
    pointer-events: none;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 8px 8px 8px 4px;
    border-bottom: 1px solid var(--arr-line-panel);
  }
  .body {
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    padding: 8px 12px 12px;
  }
  .grip {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex: none;
    width: 28px;
    min-height: 44px;
    padding: 0;
    border: 1px solid transparent;
    border-radius: 0;
    background: none;
    color: var(--arr-key);
    cursor: grab;
    touch-action: none;
  }
  .grip:active {
    cursor: grabbing;
  }
  .grip:focus-visible {
    outline: 2px solid var(--arr-focus);
    outline-offset: -2px;
  }
  @media (pointer: coarse) {
    .grip {
      width: 44px;
    }
  }
</style>
