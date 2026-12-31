<script lang="ts">
  /**
   * The canvas of the overlay design editor (docs/plans/specs/overlay-designer.md): one page at the
   * stream's proportions over a checkerboard, or over a picture the player picked, with a box over
   * each part. Drag a box to move it, a side to size its box (the panel lays itself out again in it),
   * a corner to scale the part (box and type together, its shape kept; with Shift a corner sizes the
   * box only). All snap to the canvas's edges, centre and safe margin and to the other parts (hold
   * Alt to place freely). Arrows move the part 10 px, with Alt 1 px; with Shift they size it; Delete
   * takes it off. A drag is one step to undo.
   *
   * `bare`: over the game itself (ArrangeLayer.svelte): see-through, a frame and a name on every part,
   * larger corners. That page has no Tailwind, so the canvas draws without its classes.
   */
  import OverlayFace from './OverlayFace.svelte';
  import { EASE_OUT, MOTION, reducedMotion } from '@/lib/motion';
  import './OverlayBackdrop.css';
  import { fitRect, isCorner, safePx, snapMove, snapResize, snapScale, type Guides, type OverlayDesign, type OverlayPart, type PartRect, type Sides } from '@/lib/designer/overlayDesigns';
  import type { Look } from '@/lib/designer/look';
  import type { Panel } from '@/lib/designer/panel';
  import type { TeamFeed } from '@/lib/designer/team';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';

  let {
    design: d,
    page,
    names,
    sample,
    hidden,
    selected,
    picture = null,
    backdrop = 'checker',
    zones = [],
    maxHeight = 520,
    panels = undefined,
    looks = undefined,
    team = undefined,
    bare = false,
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
    /** Synthetic canvas backdrop behind transparent parts when no picture is picked. */
    backdrop?: 'checker' | 'space' | 'split';
    /** Where a cockpit's own instruments are (lib/designer/cockpitZones.ts): guides to keep clear of. */
    zones?: readonly PartRect[];
    maxHeight?: number;
    /** The panels and looks the design may name; the designer's own when not given. */
    panels?: Readonly<Record<string, { panel: Panel }>>;
    looks?: Readonly<Record<string, Look>>;
    team?: TeamFeed;
    /** No checkerboard, border or rounding. */
    bare?: boolean;
    onselect: (id: string | null) => void;
    /** `scale`: the part's own size, given when a corner scaled it. */
    onplace: (id: string, r: PartRect, how: 'move' | 'size', scale?: number) => void;
    onremove: (id: string) => void;
  } = $props();

  /** How near a line a dragged side snaps, in CSS px. */
  const SNAP = 7;
  const NO_GUIDES: Guides = { x: null, y: null };
  let stageW = $state(0);
  let area = $state<HTMLDivElement | null>(null);
  const width = $derived(stageW > 0 ? Math.min(stageW, (maxHeight * d.w) / d.h) : 480);
  const parts = $derived(d.pages[page]?.parts ?? []);

  type Drag = { id: string; pid: number; px: number; py: number; from: PartRect; scale: number; sides: Sides | null; moved: boolean };
  let drag: Drag | null = null;
  let live = $state.raw<{ id: string; rect: PartRect; scale?: number; guides: Guides } | null>(null);
  const shown = $derived(live ? { ...d, pages: d.pages.map((p, k) => (k === page ? { ...p, parts: p.parts.map((x) => (x.id === live!.id ? { ...x, ...live!.rect, ...(live!.scale !== undefined ? { scale: live!.scale } : {}) } : x)) } : p)) } : d);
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
    drag = { id: p.id, pid: e.pointerId, px: e.clientX, py: e.clientY, from: { x: p.x, y: p.y, w: p.w, h: p.h }, scale: p.scale ?? 1, sides, moved: false };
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
    // A corner scales the whole part, Shift on it sizes the box alone.
    const r = !g.sides
      ? snapMove(d, fitRect({ ...g.from, x: g.from.x + dx, y: g.from.y + dy }), others, px)
      : isCorner(g.sides) && !e.shiftKey
        ? snapScale(d, g.from, g.scale, g.sides, dx, dy, others, px)
        : snapResize(d, g.from, g.sides, dx, dy, others, px);
    live = { id: g.id, ...r };
  }
  function up(e: PointerEvent) {
    const g = drag;
    if (!g || g.pid !== e.pointerId) return;
    drag = null;
    const l = live;
    live = null;
    if (g.moved && l && e.type === 'pointerup') {
      onplace(l.id, l.rect, g.sides ? 'size' : 'move', l.scale);
      // Over the game, a dropped part settles: it lands from 1 % larger (transform, 200 ms).
      const el = bare ? (e.currentTarget as HTMLElement | null)?.closest<HTMLElement>('.oc-part') : null;
      if (el && !reducedMotion() && typeof el.animate === 'function') el.animate([{ transform: 'scale(1.012)' }, { transform: 'scale(1)' }], { duration: MOTION.base, easing: EASE_OUT });
    }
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
  /** A box on the screen (Build on screen's bar or drawer) as fractions of the canvas, cut to it; null: off it. */
  export function boxOf(b: { left: number; top: number; right: number; bottom: number }): { x: number; y: number; w: number; h: number } | null {
    const r = area?.getBoundingClientRect();
    if (!r || !r.width || !r.height) return null;
    const x0 = Math.max(0, (b.left - r.left) / r.width);
    const y0 = Math.max(0, (b.top - r.top) / r.height);
    const x1 = Math.min(1, (b.right - r.left) / r.width);
    const y1 = Math.min(1, (b.bottom - r.top) / r.height);
    return x1 > x0 && y1 > y0 ? { x: x0, y: y0, w: x1 - x0, h: y1 - y0 } : null;
  }
</script>

<div bind:clientWidth={stageW} class="oc-stage">
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div
    bind:this={area}
    class="oc-area {bare ? '' : `${backdrop === 'space' ? 'dz-backdrop-space' : backdrop === 'split' ? 'dz-backdrop-split' : 'dz-see-through'} rounded-md border`}"
    data-bare={bare || undefined}
    style:width="{width}px"
    style:height="{(width * d.h) / d.w}px"
    data-overlay-canvas
    onclick={(e) => e.target === e.currentTarget && onselect(null)}
  >
    {#if picture}<img src={picture} alt="" class="oc-layer" draggable="false" />{/if}
    <div class="oc-layer"><OverlayFace design={shown} {page} {width} {sample} {hidden} {panels} {looks} {team} /></div>
    {#each zones as z, i (i)}<div class="oc-zone" style:left="{z.x * 100}%" style:top="{z.y * 100}%" style:width="{z.w * 100}%" style:height="{z.h * 100}%" aria-hidden="true"></div>{/each}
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
        aria-label="{names(p)}, {Math.round(p.x * d.w)} from the left, {Math.round(p.y * d.h)} from the top, {Math.round(p.w * d.w)} by {Math.round(p.h * d.h)} pixels, size {Math.round((p.scale ?? 1) * 100)} %"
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
        <span class="oc-tag" data-in={(p.y * width * d.h) / d.w < 20 || undefined}>{names(p)}</span>
        {#if bare && selected === p.id}
          <span class="oc-size" data-up={p.y + p.h > 1 - 40 / ((width * d.h) / d.w) || undefined} aria-hidden="true"><b>X</b> {Math.round(p.x * d.w)} <b>Y</b> {Math.round(p.y * d.h)} <b>W</b> {Math.round(p.w * d.w)} <b>H</b> {Math.round(p.h * d.h)} <span data-size>{Math.round((p.scale ?? 1) * 100)}%</span></span>
        {/if}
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
  .oc-stage {
    min-width: 0;
  }
  .oc-area {
    position: relative;
    margin: 0 auto;
    overflow: hidden;
  }
  .oc-layer {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    pointer-events: none;
  }
  .oc-safe {
    position: absolute;
    border: 1px dashed rgb(255 255 255 / 0.18);
    pointer-events: none;
  }
  /* A light line beside a dark one, so it shows on any picture; no more than that. */
  .oc-zone {
    position: absolute;
    border: 1px solid rgb(255 209 102 / 0.5);
    outline: 1px solid rgb(4 8 13 / 0.35);
    background: rgb(255 209 102 / 0.07);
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
  /* Held larger than drawn. */
  .oc-handle::before {
    content: '';
    position: absolute;
    inset: -6px;
  }
  @media (pointer: coarse) {
    .oc-handle::before {
      inset: -14px;
    }
  }
  /* Over the game (Arrange on screen): the arranging chrome's --arr-* values of ArrangeLayer.svelte,
     an accent line beside a dark one so a frame shows on any picture, square handles. */
  [data-bare] .oc-part {
    border: 1px dashed var(--arr-line-control);
    outline: 1px solid var(--arr-shadow);
    transition: border-color var(--arr-fast) var(--arr-ease);
  }
  [data-bare] .oc-part:hover {
    border-style: solid;
    border-color: var(--arr-line-hover);
  }
  [data-bare] .oc-part[data-selected] {
    border: 1px solid var(--arr-accent);
  }
  [data-bare] .oc-part:focus-visible {
    outline: 2px solid var(--arr-focus);
    outline-offset: -2px;
    box-shadow: none;
  }
  [data-bare] .oc-safe {
    border-color: var(--arr-line-panel);
  }
  [data-bare] .oc-tag {
    opacity: 1;
    background: var(--arr-fill);
    color: var(--arr-text);
    font-size: 12px;
    font-weight: 600;
    line-height: 20px;
    padding: 0 6px;
  }
  /* Above the part, not over its own title; inside where the screen ends. */
  [data-bare] .oc-tag:not([data-in]) {
    top: auto;
    bottom: 100%;
  }
  /* Where the picked part is and how large, in the canvas's pixels: label beside value. */
  .oc-size {
    position: absolute;
    left: 0;
    /* Clear of the lower handles. */
    top: calc(100% + 12px);
    padding: 0 6px;
    background: var(--arr-fill);
    color: var(--arr-text);
    font-size: 12px;
    line-height: 20px;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    pointer-events: none;
    z-index: 2;
  }
  .oc-size[data-up] {
    top: auto;
    bottom: 12px;
    left: 12px;
  }
  .oc-size b {
    margin-left: 6px;
    color: var(--arr-key);
    font-weight: 600;
  }
  .oc-size b:first-child {
    margin-left: 0;
  }
  /* The part's own size: set apart from the box's pixels. */
  .oc-size [data-size] {
    margin-left: 6px;
    padding-left: 6px;
    border-left: 1px solid var(--arr-line-control);
    color: var(--arr-accent);
    font-weight: 600;
  }
  [data-bare] .oc-handle {
    width: 16px;
    height: 16px;
    margin: -8px 0 0 -8px;
    border: 1px solid var(--arr-on-accent);
    border-radius: 0;
    background: var(--arr-accent);
  }
  [data-bare] .oc-handle:hover {
    background: var(--arr-accent-hover);
  }
  /* 44 px to hit, 16 px drawn. */
  [data-bare] .oc-handle::before {
    content: '';
    position: absolute;
    inset: -15px;
  }
  .oc-guide {
    position: absolute;
    border-left: 1px solid #ff4fd8;
    border-top: 1px solid #ff4fd8;
    pointer-events: none;
    z-index: 2;
  }
  [data-bare] .oc-guide {
    border-width: 2px;
    border-color: var(--arr-accent-hover);
    animation: oc-in var(--arr-fast, 0ms) var(--arr-ease, ease-out) both;
  }
  /* Over the game: a picked part's handles and a snapping guide fade in where they stand (opacity
     and scale only, 120 ms; --arr-fast is 0 under reduce motion). */
  [data-bare] .oc-handle {
    animation: oc-in var(--arr-fast, 0ms) var(--arr-ease, ease-out) both;
  }
  @keyframes oc-in {
    from {
      opacity: 0;
      transform: scale(0.6);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    [data-bare] .oc-part {
      transition: none;
    }
  }
  @media (pointer: coarse) {
    .oc-handle,
    [data-bare] .oc-handle {
      width: 28px;
      height: 28px;
      margin: -14px 0 0 -14px;
    }
  }
</style>
