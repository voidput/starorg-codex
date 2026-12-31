<script lang="ts">
  /**
   * The design editor's page canvas (docs/plans/specs/v2-panel-designer.md 5.4; cockpit 4.3): one
   * page in one shape's arrangement at that shape's representative size, scaled to fit, with an
   * overlay of the 24-column, 12-row page grid. Each placed panel is a focusable box: drag to
   * move, drag a side or corner to resize: its neighbours make room, and it stops at its own limit; a move
   * onto another panel shows red and snaps back (pointer events), arrows move one cell, Shift + arrows resize, Delete takes it off the page.
   * The drawing under it is inert: nothing presses.
   */
  import DesignPage from './DesignPage.svelte';
  import SizeGrips from './SizeGrips.svelte';
  import { stretch, type GridItem, type Sides, type SizeRange } from '@/lib/cockpit/grid';
  import { PAGE_GRID, PAGE_ROWS, SHAPE_SIZE, type DesignPage as Page } from '@/lib/designer/designs';
  import type { Look } from '@/lib/designer/look';
  import type { Panel } from '@/lib/designer/panel';
  import type { InputKind, Shape } from '@/lib/designer/shapes';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';

  let {
    page,
    shape,
    items,
    names,
    look,
    panelOf,
    missing,
    input,
    sample,
    selected,
    ranges = {},
    maxHeight = 460,
    tabsOf = undefined,
    onselect,
    onmove,
    onresize,
    onremove,
  }: {
    page: Page;
    shape: Shape;
    items: readonly GridItem[];
    names: (id: string) => string;
    look: Look;
    panelOf: (ref: string) => Panel | null;
    /** What to call a panel that is not there. */
    missing: (ref: string) => string;
    input: InputKind;
    sample: TelemetrySignals | null | undefined;
    selected: string | null;
    /** Each panel's least and largest size, cells. */
    ranges?: Record<string, SizeRange>;
    maxHeight?: number;
    /** Where the open tabs are kept (DesignPage.svelte). */
    tabsOf?: string;
    onselect: (id: string | null) => void;
    onmove: (id: string, x: number, y: number) => boolean;
    /** Sized by its sides; the neighbours make room (cockpit/grid.ts `stretch`). */
    onresize: (id: string, sides: Sides, dx: number, dy: number) => boolean;
    onremove: (id: string) => void;
  } = $props();

  let stageW = $state(0);
  let overlay = $state<HTMLDivElement | null>(null);
  const size = $derived(SHAPE_SIZE[shape]);
  const scale = $derived(stageW > 0 ? Math.min((stageW - 24) / size[0], maxHeight / size[1]) : 0.3);
  const COLS = 24;

  type Drag = { sides: Sides | null; id: string; px: number; py: number; it: GridItem; moved: boolean; pid: number };
  let drag = $state<Drag | null>(null);
  let ghost = $state<{ it: GridItem; bad: boolean; dx: number; dy: number; limited: boolean; others: GridItem[] } | null>(null);
  const chosen = $derived(items.find((it) => it.p === selected) ?? null);

  const pctX = (v: number) => `${(v / COLS) * 100}%`;
  const pctY = (v: number) => `${(v / PAGE_ROWS) * 100}%`;
  const hit = (a: GridItem, b: GridItem) => a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
  function clampIt(it: GridItem): GridItem {
    const w = Math.max(1, Math.min(COLS, it.w));
    const h = Math.max(1, Math.min(PAGE_ROWS, it.h));
    return { ...it, w, h, x: Math.max(0, Math.min(COLS - w, it.x)), y: Math.max(0, Math.min(PAGE_ROWS - h, it.y)) };
  }

  function down(e: PointerEvent, it: GridItem, sides: Sides | null) {
    if (e.pointerType === 'mouse' && e.button !== 0) return;
    e.stopPropagation();
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    drag = { sides, id: it.p, px: e.clientX, py: e.clientY, it, moved: false, pid: e.pointerId };
    if (selected !== it.p) onselect(it.p);
  }
  function movePtr(e: PointerEvent) {
    const d = drag;
    if (!d || d.pid !== e.pointerId) return;
    const r = overlay?.getBoundingClientRect();
    if (!r) return;
    if (!d.moved && Math.abs(e.clientX - d.px) + Math.abs(e.clientY - d.py) < 4) return;
    d.moved = true;
    const dx = Math.round(((e.clientX - d.px) / r.width) * COLS);
    const dy = Math.round(((e.clientY - d.py) / r.height) * PAGE_ROWS);
    if (d.sides) {
      const r = stretch(items, d.id, d.sides, dx, dy, { ...PAGE_GRID, ranges });
      const others = r.items.filter((o, i) => o.p !== d.id && (o.x !== items[i]!.x || o.y !== items[i]!.y || o.w !== items[i]!.w || o.h !== items[i]!.h));
      ghost = { it: r.items.find((o) => o.p === d.id)!, bad: false, dx, dy, limited: r.limited, others };
      return;
    }
    const it = clampIt({ ...d.it, x: d.it.x + dx, y: d.it.y + dy });
    ghost = { it, bad: items.some((o) => o.p !== d.id && hit(o, it)), dx, dy, limited: false, others: [] };
  }
  function up(e: PointerEvent) {
    const d = drag;
    if (!d || d.pid !== e.pointerId) return;
    drag = null;
    const g = ghost;
    ghost = null;
    if (!d.moved || !g) return;
    if (d.sides) onresize(d.id, d.sides, g.dx, g.dy);
    else onmove(d.id, g.it.x, g.it.y);
  }
  function key(e: KeyboardEvent, it: GridItem) {
    const step: Record<string, [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
    const s = step[e.key];
    if (s) {
      e.preventDefault();
      if (selected !== it.p) onselect(it.p);
      if (e.shiftKey) onresize(it.p, { x: s[0] ? 1 : 0, y: s[1] ? 1 : 0 }, s[0], s[1]);
      else onmove(it.p, it.x + s[0], it.y + s[1]);
    } else if (e.key === 'Delete' || e.key === 'Backspace') {
      e.preventDefault();
      onremove(it.p);
    } else if (e.key === 'Escape' && selected) {
      e.preventDefault();
      e.stopPropagation();
      onselect(null);
    }
  }

  /** The page cell under a point of the window; null outside. */
  export function cellAt(clientX: number, clientY: number): { x: number; y: number } | null {
    const r = overlay?.getBoundingClientRect();
    if (!r || clientX < r.left || clientY < r.top || clientX > r.right || clientY > r.bottom) return null;
    return { x: Math.min(COLS - 1, Math.floor(((clientX - r.left) / r.width) * COLS)), y: Math.min(PAGE_ROWS - 1, Math.floor(((clientY - r.top) / r.height) * PAGE_ROWS)) };
  }
</script>

<div class="dz-stage !p-3" bind:clientWidth={stageW}>
  <div class="dz-tile" style:width="{size[0] * scale}px" style:height="{size[1] * scale}px">
    <div class="dz-tile-render" inert style:width="{size[0]}px" style:height="{size[1]}px" style:transform="scale({scale})">
      <div class="dz-frame h-full w-full !rounded-none"><DesignPage {page} {look} {panelOf} {input} {sample} {shape} gap={8} preview {missing} {tabsOf} /></div>
    </div>
    <div
      class="dz-overlay"
      bind:this={overlay}
      data-dz-drop=""
      role="group"
      aria-label="Page canvas, {items.length} panels"
      style="inset: 0; background-size: calc(100% / 24) calc(100% / 12);"
      onpointerdown={(e) => {
        if (e.target === e.currentTarget) onselect(null);
      }}
    >
      {#each items as it (it.p)}
        <button
          type="button"
          class="dz-el"
          data-selected={selected === it.p || undefined}
          aria-pressed={selected === it.p}
          aria-label="{names(it.p)}: column {it.x + 1}, row {it.y + 1}, {it.w} wide, {it.h} tall. Arrows move, Shift and arrows resize, Delete removes"
          style:left={pctX(it.x)}
          style:top={pctY(it.y)}
          style:width={pctX(it.w)}
          style:height={pctY(it.h)}
          onpointerdown={(e) => down(e, it, null)}
          onpointermove={movePtr}
          onpointerup={up}
          onpointercancel={() => ((drag = null), (ghost = null))}
          onkeydown={(e) => key(e, it)}
          onclick={() => onselect(it.p)}
        >
          <span class="dz-el-tag" aria-hidden="true">{names(it.p)}</span>
        </button>
      {/each}
      {#if chosen}
        {@const it = chosen}
        <SizeGrips dragging={!!ghost} left={pctX(it.x)} top={pctY(it.y)} width={pctX(it.w)} height={pctY(it.h)} ondown={(e, s) => down(e, it, s)} onmove={movePtr} onup={up} oncancel={() => ((drag = null), (ghost = null))} />
      {/if}
      {#each ghost?.others ?? [] as o (o.p)}
        <div class="dz-ghost" data-other style:left={pctX(o.x)} style:top={pctY(o.y)} style:width={pctX(o.w)} style:height={pctY(o.h)} aria-hidden="true"></div>
      {/each}
      {#if ghost}
        <div class="dz-ghost" data-bad={ghost.bad || undefined} style:left={pctX(ghost.it.x)} style:top={pctY(ghost.it.y)} style:width={pctX(ghost.it.w)} style:height={pctY(ghost.it.h)} aria-hidden="true">{#if drag?.sides}<span class="dz-ghost-size" data-limit={ghost.limited || undefined}>{ghost.it.w} by {ghost.it.h}{ghost.limited ? ', the limit' : ''}</span>{/if}</div>
      {/if}
    </div>
  </div>
</div>
