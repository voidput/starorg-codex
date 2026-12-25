<script lang="ts">
  /**
   * The panel editor's canvas (docs/plans/specs/v2-panel-designer.md 5.1, centre; cockpit 4.3):
   * the panel drawn at its real size in the chosen frame, scaled to fit, with an overlay of the
   * 24 by 24 inner grid on its body. Each element of the layer being edited is a focusable box:
   *
   * - pointer (mouse, pen, touch; pointer events, never HTML5 drag and drop): drag a box to move
   *   it, drag its corner handle to resize, snapping to cells with a ghost outline that turns red
   *   where it would overlap (the drop then snaps back);
   * - keyboard: arrows move one cell, Shift + arrows resize, Delete removes, Escape lets go of
   *   the selection; the editor's live region says where it is;
   * - buttons in the drawing press nothing (the drawing is inert).
   *
   * Coordinates going up are inner-grid cells (0-23), absolute (not relative to a stack).
   */
  import { untrack } from 'svelte';
  import CustomPanel from './CustomPanel.svelte';
  import type { Look } from '@/lib/designer/look';
  import type { Element, Panel, Rect } from '@/lib/designer/panel';
  import type { InputKind } from '@/lib/designer/shapes';
  import { elementName } from '@/lib/designer/editor';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';

  let {
    draw,
    look,
    sample,
    input,
    tile,
    elements,
    within,
    selected,
    issues,
    frame = 'screen',
    maxHeight = 520,
    textScale = 1,
    onselect,
    onmove,
    onresize,
    onremove,
  }: {
    /** The panel as drawn under the overlay. */
    draw: Panel;
    look: Look;
    /** Fixed values (sample data), or undefined for the live store. */
    sample: TelemetrySignals | null | undefined;
    input: InputKind;
    /** The tile's real size, CSS px. */
    tile: { w: number; h: number };
    elements: readonly Element[];
    within: Rect;
    selected: number | null;
    /** Indexes with an issue that blocks Save. */
    issues: ReadonlySet<number>;
    frame?: 'screen' | 'overlay';
    maxHeight?: number;
    /** The screen's type scale (lib/designer/fit.ts `surfaceScale`). */
    textScale?: number;
    onselect: (i: number | null) => void;
    onmove: (i: number, x: number, y: number) => boolean;
    onresize: (i: number, w: number, h: number) => boolean;
    onremove: (i: number) => void;
  } = $props();

  let stageW = $state(0);
  let render = $state<HTMLDivElement | null>(null);
  let overlay = $state<HTMLDivElement | null>(null);
  let body = $state({ x: 0, y: 0, w: 0, h: 0 });

  const scale = $derived(stageW > 0 ? Math.min(1, (stageW - 32) / tile.w, maxHeight / tile.h) : 1);

  // Where the drawn panel's body (its 24 by 24 grid) sits, in unscaled px. `measure` reads and
  // writes outside any effect's tracking (untrack), so measuring never re-runs itself.
  function measure() {
    untrack(() => {
      const r = render;
      const b = r?.querySelector<HTMLElement>('.cp-body');
      if (!r || !b) return;
      const s = scale || 1;
      const rr = r.getBoundingClientRect();
      const br = b.getBoundingClientRect();
      const next = { x: (br.left - rr.left) / s, y: (br.top - rr.top) / s, w: br.width / s, h: br.height / s };
      if (Math.abs(next.x - body.x) + Math.abs(next.y - body.y) + Math.abs(next.w - body.w) + Math.abs(next.h - body.h) > 0.5) body = next;
    });
  }
  // One observer for the canvas's life: the drawing's own size changes.
  $effect(() => {
    const r = render;
    if (!r) return;
    const ro = new ResizeObserver(measure);
    ro.observe(r);
    return () => ro.disconnect();
  });
  // A new drawing, look or tile: measure again once it has drawn.
  $effect(() => {
    void draw;
    void look;
    void tile.w;
    void tile.h;
    void scale;
    measure();
    const t = setTimeout(measure, 60);
    return () => clearTimeout(t);
  });

  const pct = (v: number) => `${(v / 24) * 100}%`;

  type Drag = { kind: 'move' | 'resize'; i: number; px: number; py: number; at: Rect; moved: boolean; id: number };
  let drag = $state<Drag | null>(null);
  let ghost = $state<{ at: Rect; bad: boolean } | null>(null);

  function cellSize(): { cw: number; ch: number } {
    const r = overlay?.getBoundingClientRect();
    return { cw: (r?.width ?? 1) / 24, ch: (r?.height ?? 1) / 24 };
  }

  function overlaps(a: Rect, b: Rect) {
    return a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3];
  }
  function clampRect(at: Rect): Rect {
    const [wx, wy, ww, wh] = within;
    const w = Math.max(1, Math.min(ww, at[2]));
    const h = Math.max(1, Math.min(wh, at[3]));
    return [Math.max(wx, Math.min(wx + ww - w, at[0])), Math.max(wy, Math.min(wy + wh - h, at[1])), w, h];
  }
  const badAt = (i: number, at: Rect) => elements.some((e, k) => k !== i && overlaps(e.at, at));

  function down(e: PointerEvent, i: number, kind: Drag['kind']) {
    if (e.button !== 0 && e.pointerType === 'mouse') return;
    e.stopPropagation();
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    drag = { kind, i, px: e.clientX, py: e.clientY, at: elements[i]!.at, moved: false, id: e.pointerId };
    if (selected !== i) onselect(i);
  }
  function moveP(e: PointerEvent) {
    const d = drag;
    if (!d || e.pointerId !== d.id) return;
    const { cw, ch } = cellSize();
    const dx = Math.round((e.clientX - d.px) / cw);
    const dy = Math.round((e.clientY - d.py) / ch);
    if (!d.moved && Math.abs(e.clientX - d.px) + Math.abs(e.clientY - d.py) < 4) return;
    d.moved = true;
    const at: Rect = d.kind === 'move' ? clampRect([d.at[0] + dx, d.at[1] + dy, d.at[2], d.at[3]]) : clampRect([d.at[0], d.at[1], d.at[2] + dx, d.at[3] + dy]);
    ghost = { at, bad: badAt(d.i, at) };
  }
  function up(e: PointerEvent) {
    const d = drag;
    if (!d || e.pointerId !== d.id) return;
    drag = null;
    const g = ghost;
    ghost = null;
    if (!d.moved || !g) return;
    if (d.kind === 'move') onmove(d.i, g.at[0], g.at[1]);
    else onresize(d.i, g.at[2], g.at[3]);
  }
  function cancel() {
    drag = null;
    ghost = null;
  }

  function key(e: KeyboardEvent, i: number) {
    const el = elements[i];
    if (!el) return;
    const step: Record<string, [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
    const s = step[e.key];
    if (s) {
      e.preventDefault();
      if (selected !== i) onselect(i);
      if (e.shiftKey) onresize(i, el.at[2] + s[0], el.at[3] + s[1]);
      else onmove(i, el.at[0] + s[0], el.at[1] + s[1]);
      return;
    }
    if (e.key === 'Delete' || e.key === 'Backspace') {
      e.preventDefault();
      onremove(i);
    } else if (e.key === 'Escape' && selected !== null) {
      e.preventDefault();
      e.stopPropagation();
      onselect(null);
    } else if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      onselect(i);
    }
  }

  /** The inner-grid cell under a point of the window, inside the layer; null outside. */
  export function cellAt(clientX: number, clientY: number): { x: number; y: number } | null {
    const r = overlay?.getBoundingClientRect();
    if (!r || clientX < r.left || clientY < r.top || clientX > r.right || clientY > r.bottom) return null;
    const x = Math.floor(((clientX - r.left) / r.width) * 24);
    const y = Math.floor(((clientY - r.top) / r.height) * 24);
    const [wx, wy, ww, wh] = within;
    if (x < wx || y < wy || x >= wx + ww || y >= wy + wh) return null;
    return { x, y };
  }

  const sub = $derived(within[0] !== 0 || within[1] !== 0 || within[2] !== 24 || within[3] !== 24);
</script>

<div class="dz-stage" data-frame={frame} bind:clientWidth={stageW}>
  <div class="dz-tile" style:width="{tile.w * scale}px" style:height="{tile.h * scale}px">
    <div class="dz-tile-render" bind:this={render} inert style:width="{tile.w}px" style:height="{tile.h}px" style:transform="scale({scale})">
      <CustomPanel panel={draw} {look} {sample} {input} preview scale={textScale} />
    </div>
    <div
      class="dz-overlay"
      bind:this={overlay}
      data-dz-drop=""
      role="group"
      aria-label="Canvas: {elements.length} elements"
      style:left="{body.x * scale}px"
      style:top="{body.y * scale}px"
      style:width="{body.w * scale}px"
      style:height="{body.h * scale}px"
      onpointerdown={(e) => {
        if (e.target === e.currentTarget) onselect(null);
      }}
    >
      {#if sub}
        <div class="dz-ghost" style:left={pct(within[0])} style:top={pct(within[1])} style:width={pct(within[2])} style:height={pct(within[3])} style:border-style="solid" style:background="transparent" aria-hidden="true"></div>
      {/if}
      {#each elements as el, i (i)}
        <button
          type="button"
          class="dz-el"
          data-selected={selected === i || undefined}
          data-issue={issues.has(i) || undefined}
          aria-pressed={selected === i}
          aria-label="{elementName(el)}{issues.has(i) ? ', has an issue' : ''}. Arrows move, Shift and arrows resize, Delete removes"
          style:left={pct(el.at[0])}
          style:top={pct(el.at[1])}
          style:width={pct(el.at[2])}
          style:height={pct(el.at[3])}
          onpointerdown={(e) => down(e, i, 'move')}
          onpointermove={moveP}
          onpointerup={up}
          onpointercancel={cancel}
          onkeydown={(e) => key(e, i)}
          onclick={() => onselect(i)}
        >
          <span class="dz-el-tag" aria-hidden="true">{elementName(el)}</span>
          {#if selected === i}
            <span
              class="dz-handle"
              data-dz-handle=""
              role="presentation"
              aria-hidden="true"
              onpointerdown={(e) => down(e, i, 'resize')}
              onpointermove={moveP}
              onpointerup={up}
              onpointercancel={cancel}
            >
              <svg viewBox="0 0 10 10" width="8" height="8" aria-hidden="true"><path d="M9 1 1 9M9 5 5 9" stroke="currentColor" stroke-width="1.4" /></svg>
            </span>
          {/if}
        </button>
      {/each}
      {#if ghost}
        <div class="dz-ghost" data-bad={ghost.bad || undefined} style:left={pct(ghost.at[0])} style:top={pct(ghost.at[1])} style:width={pct(ghost.at[2])} style:height={pct(ghost.at[3])} aria-hidden="true"></div>
      {/if}
    </div>
  </div>
</div>
