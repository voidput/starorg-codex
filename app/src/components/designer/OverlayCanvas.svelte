<script lang="ts">
  /**
   * The canvas of the overlay design editor (docs/plans/specs/overlay-designer.md): one page at the
   * stream's proportions over a checkerboard, or over a picture the player picked, with a box over
   * each part. Drag a box to move it, a side or corner to size it; both snap to the canvas's edges,
   * centre and safe margin and to the other parts (hold Alt to place freely). Arrows move the part
   * 10 px, with Alt 1 px; with Shift they size it; Delete takes it off. A drag is one step to undo.
   */
  import OverlayFace from './OverlayFace.svelte';
  import './OverlayBackdrop.css';
  import { fitRect, safePx, snapMove, snapResize, type Guides, type OverlayDesign, type OverlayPart, type PartRect, type Sides } from '@/lib/designer/overlayDesigns';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';

  let {
    design: d,
    page,
    names,
    sample,
    hidden,
    selected,
    picture = null,
    maxHeight = 520,
    onselect,
    onplace,
    onremove,
  }: {
    design: OverlayDesign;
    page: number;
    names: (p: OverlayPart) => string;
    sample: TelemetrySignals | null;
    hidden: 'gone' | 'faint';
    selected: string | null;
    /** A picture behind it, as a data URL. */
    picture?: string | null;
    maxHeight?: number;
    onselect: (id: string | null) => void;
    onplace: (id: string, r: PartRect, how: 'move' | 'size') => void;
    onremove: (id: string) => void;
  } = $props();

  /** How near a line a dragged side snaps, in CSS px. */
  const SNAP = 7;
  const NO_GUIDES: Guides = { x: null, y: null };
  let stageW = $state(0);
  let area = $state<HTMLDivElement | null>(null);
  const width = $derived(stageW > 0 ? Math.min(stageW, (maxHeight * d.w) / d.h) : 480);
  const parts = $derived(d.pages[page]?.parts ?? []);

  type Drag = { id: string; pid: number; px: number; py: number; from: PartRect; sides: Sides | null; moved: boolean };
  let drag: Drag | null = null;
  let live = $state.raw<{ id: string; rect: PartRect; guides: Guides } | null>(null);
  const shown = $derived(live ? { ...d, pages: d.pages.map((p, k) => (k === page ? { ...p, parts: p.parts.map((x) => (x.id === live!.id ? { ...x, ...live!.rect } : x)) } : p)) } : d);
  const guides = $derived(live?.guides ?? NO_GUIDES);
  const mx = $derived((safePx(d) / d.w) * 100);
  const my = $derived((safePx(d) / d.h) * 100);

  const HANDLES: { sides: Sides; x: number; y: number; cursor: string }[] = [
    { sides: { x: 'left', y: 'top' }, x: 0, y: 0, cursor: 'nwse-resize' },
    { sides: { x: null, y: 'top' }, x: 50, y: 0, cursor: 'ns-resize' },
    { sides: { x: 'right', y: 'top' }, x: 100, y: 0, cursor: 'nesw-resize' },
    { sides: { x: 'right', y: null }, x: 100, y: 50, cursor: 'ew-resize' },
    { sides: { x: 'right', y: 'bottom' }, x: 100, y: 100, cursor: 'nwse-resize' },
    { sides: { x: null, y: 'bottom' }, x: 50, y: 100, cursor: 'ns-resize' },
    { sides: { x: 'left', y: 'bottom' }, x: 0, y: 100, cursor: 'nesw-resize' },
    { sides: { x: 'left', y: null }, x: 0, y: 50, cursor: 'ew-resize' },
  ];

  function down(e: PointerEvent, p: OverlayPart, sides: Sides | null) {
    if (e.pointerType === 'mouse' && e.button !== 0) return;
    e.stopPropagation();
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    drag = { id: p.id, pid: e.pointerId, px: e.clientX, py: e.clientY, from: { x: p.x, y: p.y, w: p.w, h: p.h }, sides, moved: false };
    if (selected !== p.id) onselect(p.id);
  }
  function move(e: PointerEvent) {
    const g = drag;
    if (!g || g.pid !== e.pointerId || !area) return;
    if (!g.moved && Math.abs(e.clientX - g.px) + Math.abs(e.clientY - g.py) < 4) return;
    g.moved = true;
    const box = area.getBoundingClientRect();
    const dx = (e.clientX - g.px) / box.width;
    const dy = (e.clientY - g.py) / box.height;
    const px = e.altKey ? 0 : (SNAP * d.w) / box.width;
    const others = parts.filter((x) => x.id !== g.id);
    const r = g.sides ? snapResize(d, g.from, g.sides, dx, dy, others, px) : snapMove(d, fitRect({ ...g.from, x: g.from.x + dx, y: g.from.y + dy }), others, px);
    live = { id: g.id, ...r };
  }
  function up(e: PointerEvent) {
    const g = drag;
    if (!g || g.pid !== e.pointerId) return;
    drag = null;
    const l = live;
    live = null;
    if (g.moved && l && e.type === 'pointerup') onplace(l.id, l.rect, g.sides ? 'size' : 'move');
  }
  function key(e: KeyboardEvent, p: OverlayPart) {
    const step: Record<string, [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
    const s = step[e.key];
    if (s) {
      e.preventDefault();
      if (selected !== p.id) onselect(p.id);
      const by = e.altKey ? 1 : 10;
      const dx = (s[0] * by) / d.w;
      const dy = (s[1] * by) / d.h;
      if (e.shiftKey) onplace(p.id, { x: p.x, y: p.y, w: Math.min(1 - p.x, p.w + dx), h: Math.min(1 - p.y, p.h + dy) }, 'size');
      else onplace(p.id, { x: p.x + dx, y: p.y + dy, w: p.w, h: p.h }, 'move');
    } else if (e.key === 'Delete' || e.key === 'Backspace') {
      e.preventDefault();
      onremove(p.id);
    } else if (e.key === 'Escape' && selected) {
      e.preventDefault();
      e.stopPropagation();
      onselect(null);
    }
  }

  /** Where a point of the window is on the canvas, as fractions; null outside. */
  export function pointAt(cx: number, cy: number): { x: number; y: number } | null {
    const r = area?.getBoundingClientRect();
    if (!r || cx < r.left || cy < r.top || cx > r.right || cy > r.bottom) return null;
    return { x: (cx - r.left) / r.width, y: (cy - r.top) / r.height };
  }
</script>

<div bind:clientWidth={stageW} class="min-w-0">
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div
    bind:this={area}
    class="dz-see-through relative mx-auto overflow-hidden rounded-md border"
    style:width="{width}px"
    style:height="{(width * d.h) / d.w}px"
    data-overlay-canvas
    onclick={(e) => e.target === e.currentTarget && onselect(null)}
  >
    {#if picture}<img src={picture} alt="" class="pointer-events-none absolute inset-0 h-full w-full object-cover" draggable="false" />{/if}
    <div class="pointer-events-none absolute inset-0"><OverlayFace design={shown} {page} {width} {sample} {hidden} /></div>
    <div class="oc-safe" style:left="{mx}%" style:right="{mx}%" style:top="{my}%" style:bottom="{my}%" aria-hidden="true"></div>
    {#each shown.pages[page]?.parts ?? [] as p, i (p.id)}
      {@const src = parts[i] ?? p}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <div
        class="oc-part"
        role="group"
        tabindex="0"
        data-selected={selected === p.id || undefined}
        data-part={p.id}
        aria-label="{names(p)}, {Math.round(p.x * d.w)} from the left, {Math.round(p.y * d.h)} from the top, {Math.round(p.w * d.w)} by {Math.round(p.h * d.h)} pixels"
        style:left="{p.x * 100}%"
        style:top="{p.y * 100}%"
        style:width="{p.w * 100}%"
        style:height="{p.h * 100}%"
        onpointerdown={(e) => down(e, src, null)}
        onpointermove={move}
        onpointerup={up}
        onpointercancel={up}
        onkeydown={(e) => key(e, src)}
        onfocus={() => selected !== p.id && onselect(p.id)}
      >
        <span class="oc-tag">{names(p)}</span>
        {#if selected === p.id}
          {#each HANDLES as h (h.cursor + h.x + h.y)}
            <span
              class="oc-handle"
              aria-hidden="true"
              style:left="{h.x}%"
              style:top="{h.y}%"
              style:cursor={h.cursor}
              onpointerdown={(e) => down(e, src, h.sides)}
              onpointermove={move}
              onpointerup={up}
              onpointercancel={up}
            ></span>
          {/each}
        {/if}
      </div>
    {/each}
    {#if guides.x !== null}<div class="oc-guide" style:left="{guides.x * 100}%" style:top="0" style:bottom="0" aria-hidden="true"></div>{/if}
    {#if guides.y !== null}<div class="oc-guide" style:top="{guides.y * 100}%" style:left="0" style:right="0" aria-hidden="true"></div>{/if}
  </div>
</div>

<style>
  .oc-safe {
    position: absolute;
    border: 1px dashed rgb(255 255 255 / 0.18);
    pointer-events: none;
  }
  .oc-part {
    position: absolute;
    border: 1px solid transparent;
    outline: none;
    cursor: move;
    touch-action: none;
  }
  .oc-part:hover,
  .oc-part:focus-visible {
    border-color: rgb(255 255 255 / 0.7);
  }
  .oc-part[data-selected] {
    border: 2px solid var(--primary);
    z-index: 1;
  }
  .oc-part:focus-visible {
    box-shadow: 0 0 0 2px color-mix(in oklab, var(--ring) 70%, transparent);
  }
  .oc-tag {
    position: absolute;
    left: 0;
    top: 0;
    max-width: 100%;
    overflow: hidden;
    padding: 0 5px;
    background: rgb(10 14 20 / 0.85);
    color: #f2f6fa;
    font-size: 11px;
    line-height: 17px;
    white-space: nowrap;
    text-overflow: ellipsis;
    pointer-events: none;
    opacity: 0;
  }
  .oc-part:hover .oc-tag,
  .oc-part:focus-visible .oc-tag,
  .oc-part[data-selected] .oc-tag {
    opacity: 1;
  }
  .oc-handle {
    position: absolute;
    width: 12px;
    height: 12px;
    margin: -6px 0 0 -6px;
    border: 1px solid var(--background);
    border-radius: 3px;
    background: var(--primary);
    touch-action: none;
  }
  @media (pointer: coarse) {
    .oc-handle {
      width: 28px;
      height: 28px;
      margin: -14px 0 0 -14px;
    }
  }
  .oc-guide {
    position: absolute;
    width: 0;
    height: 0;
    border-left: 1px solid #ff4fd8;
    border-top: 1px solid #ff4fd8;
    pointer-events: none;
    z-index: 2;
  }
</style>
