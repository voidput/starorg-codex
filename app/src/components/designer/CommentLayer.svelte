<script lang="ts">
  /**
   * What lies over a draft's drawing in the workspace (docs/plans/specs/mcp-cockpit-designs.md,
   * "The workspace"): it takes the clicks, so nothing in the draft is pressed, and shows the marks:
   * what the last round changed, the spot that is picked, and the player's comments as numbered
   * buttons. A click picks the smallest part under it, a drag of 8 px an area; by touch a drag
   * scrolls, unless an area is being drawn. With the keyboard the parts are in PartsList, and an
   * area is a box that the arrows move.
   */
  import { tick, untrack } from 'svelte';
  import { spotAt, type Rect, type Spot } from '@/lib/designer/draftSpots';

  export interface CommentMark {
    id: string;
    /** Its number in the list. */
    n: number;
    text: string;
    state: string;
    at: Rect;
  }

  let { spots, changed, picked, tint, comments, drawing, onpick, onarea, oncomment, oncancel, measure }: { spots: readonly Spot[]; /** Of the last round, for a moment. */ changed: readonly Rect[]; picked: Rect | null; /** `picked` is being pointed at or written about: tinted too. */ tint: boolean; comments: readonly CommentMark[]; /** An area is being drawn. */ drawing: boolean; /** Null: the bare page. */ onpick: (s: Spot | null) => void; onarea: (r: Rect) => void; oncomment: (id: string) => void; oncancel: () => void; /** Looks again where things are: a live value may have changed what is drawn. */ measure: () => readonly Spot[] } = $props();

  const DRAG = 8;
  let el = $state<HTMLElement | null>(null);
  let over = $state.raw<Spot | null>(null);
  let band = $state.raw<Rect | null>(null);
  /** Where a press ended that was a tap; the click after it picks. By touch the browser's own mouse
      events come between the two and would take the focus out of the comment box. */
  let tap: { x: number; y: number } | null = null;
  let from: { x: number; y: number; px: number; py: number; id: number } | null = null;

  const css = (r: Rect) => `left:${r.x * 100}%;top:${r.y * 100}%;width:${r.w * 100}%;height:${r.h * 100}%`;
  function at(e: PointerEvent) {
    const r = el!.getBoundingClientRect();
    return { x: Math.min(1, Math.max(0, (e.clientX - r.left) / (r.width || 1))), y: Math.min(1, Math.max(0, (e.clientY - r.top) / (r.height || 1))) };
  }
  const box = (a: { x: number; y: number }, b: { x: number; y: number }): Rect => ({ x: Math.min(a.x, b.x), y: Math.min(a.y, b.y), w: Math.abs(a.x - b.x), h: Math.abs(a.y - b.y) });

  function down(e: PointerEvent) {
    tap = null;
    if (e.button !== 0 || !e.isPrimary) return;
    const p = at(e);
    from = { ...p, px: e.clientX, py: e.clientY, id: e.pointerId };
    if (e.pointerType !== 'touch' || drawing) el?.setPointerCapture(e.pointerId);
  }
  function move(e: PointerEvent) {
    const p = at(e);
    if (!from) {
      over = e.pointerType === 'touch' ? null : spotAt(spots, p.x, p.y);
      return;
    }
    if (e.pointerId !== from.id || (e.pointerType === 'touch' && !drawing)) return;
    if (band || Math.hypot(e.clientX - from.px, e.clientY - from.py) >= DRAG) band = box(from, p);
  }
  function up(e: PointerEvent) {
    if (!from || e.pointerId !== from.id) return;
    const r = band;
    const still = Math.hypot(e.clientX - from.px, e.clientY - from.py) < DRAG;
    from = band = null;
    if (r) onarea(r);
    else if (still && !drawing) tap = at(e);
  }
  function click() {
    const p = tap;
    tap = null;
    if (p) onpick(spotAt(measure(), p.x, p.y));
  }
  const drop = () => {
    from = band = null;
  };

  // ---- An area with the keyboard ----------------------------------------------------------------
  let keyBox = $state.raw<Rect>({ x: 0.35, y: 0.35, w: 0.3, h: 0.3 });
  let boxEl = $state<HTMLButtonElement | null>(null);
  $effect(() => {
    if (!drawing) return;
    untrack(() => {
      keyBox = { x: 0.35, y: 0.35, w: 0.3, h: 0.3 };
      void tick().then(() => boxEl?.focus({ preventScroll: true }));
    });
  });
  const STEP = 0.02;
  function keys(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      oncancel();
      return;
    }
    const dx = e.key === 'ArrowRight' ? STEP : e.key === 'ArrowLeft' ? -STEP : 0;
    const dy = e.key === 'ArrowDown' ? STEP : e.key === 'ArrowUp' ? -STEP : 0;
    if (!dx && !dy) return;
    e.preventDefault();
    const b = keyBox;
    const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));
    keyBox = e.shiftKey ? { ...b, w: clamp(b.w + dx, STEP, 1 - b.x), h: clamp(b.h + dy, STEP, 1 - b.y) } : { ...b, x: clamp(b.x + dx, 0, 1 - b.w), y: clamp(b.y + dy, 0, 1 - b.h) };
  }
  const pct = (n: number) => `${Math.round(n * 100)}%`;

  /** Marks on one spot stand side by side. */
  const placed = $derived.by(() => {
    const seen = new Map<string, number>();
    return comments.map((c) => {
      const k = `${c.at.x.toFixed(3)} ${c.at.y.toFixed(3)}`;
      const i = seen.get(k) ?? 0;
      seen.set(k, i + 1);
      return { ...c, i };
    });
  });
</script>

<!-- The keyboard's way to the same is the list "Parts of this page" and "Draw an area". -->
<div bind:this={el} class={['dl-layer', drawing && 'dl-drawing']} role="presentation" data-draft-layer onclick={click} onpointerdown={down} onpointermove={move} onpointerup={up} onpointercancel={drop} onlostpointercapture={drop} onpointerleave={() => (over = null)}></div>
<div class="dl-marks">
  {#each changed as r, i (i)}<div class="dl-changed" data-draft-changed style={css(r)} aria-hidden="true"></div>{/each}
  {#if over && !band && !drawing}<div class="dl-over" style={css(over)} aria-hidden="true"><span class={['dl-name', over.y < 0.12 && 'dl-in']}>{over.label}</span></div>{/if}
  {#if picked && !band}<div class={['dl-picked', tint && 'dl-tint']} data-draft-picked style={css(picked)} aria-hidden="true"></div>{/if}
  {#if band}<div class="dl-picked dl-tint" style={css(band)} aria-hidden="true"></div>{/if}
  {#each placed as c (c.id)}
    <button type="button" class="dl-mark" data-state={c.state} data-draft-mark={c.id} style="left:min({c.at.x * 100}% + {c.i * 28}px, 100% - 28px);top:min({c.at.y * 100}%, 100% - 28px)" aria-label="Comment {c.n}: {c.text}" onclick={() => oncomment(c.id)}><span>{c.n}</span></button>
  {/each}
  {#if drawing && !band}
    <button bind:this={boxEl} type="button" class="dl-keybox" style={css(keyBox)} aria-label="Area: {pct(keyBox.x)} from the left, {pct(keyBox.y)} from the top, {pct(keyBox.w)} wide, {pct(keyBox.h)} high. Arrows move it, Shift and arrows size it, Enter takes it, Escape cancels." onkeydown={keys} onclick={(e) => e.detail === 0 && onarea(keyBox)}></button>
  {/if}
</div>

<style>
  .dl-layer {
    position: absolute;
    inset: 0;
    cursor: pointer;
    touch-action: pan-x pan-y;
  }
  .dl-drawing {
    cursor: crosshair;
    touch-action: none;
  }
  .dl-marks {
    position: absolute;
    inset: 0;
    pointer-events: none;
  }
  .dl-changed,
  .dl-over,
  .dl-picked,
  .dl-keybox {
    position: absolute;
    border-radius: 4px;
  }
  /* Two tones: a draft may have any colours under it. */
  .dl-changed {
    outline: 2px solid #ffd166;
    outline-offset: 1px;
    box-shadow: 0 0 0 5px rgb(0 0 0 / 0.55);
    animation: dl-come 0.2s ease-out;
  }
  .dl-over {
    outline: 1px dashed #fff;
    box-shadow: 0 0 0 1px rgb(0 0 0 / 0.7);
  }
  .dl-name {
    position: absolute;
    left: 0;
    bottom: 100%;
    max-width: 260px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    border-radius: 4px;
    background: rgb(0 0 0 / 0.85);
    padding: 1px 6px;
    font-size: 12px;
    color: #fff;
  }
  .dl-in {
    bottom: auto;
    top: 0;
  }
  .dl-picked,
  .dl-keybox {
    outline: 2px solid var(--primary);
    box-shadow:
      0 0 0 3px rgb(255 255 255 / 0.85),
      0 0 0 5px rgb(0 0 0 / 0.55);
  }
  /* Not once the box is closed: the player judges the draft's colours. */
  .dl-tint,
  .dl-keybox {
    background: color-mix(in srgb, var(--primary) 14%, transparent);
  }
  .dl-keybox:focus-visible {
    outline-width: 3px;
  }
  .dl-mark {
    position: absolute;
    display: grid;
    width: 28px;
    height: 28px;
    place-items: center;
    pointer-events: auto;
    outline: none;
  }
  .dl-mark span {
    display: grid;
    min-width: 22px;
    height: 22px;
    place-items: center;
    border-radius: 11px;
    border: 2px solid var(--background);
    background: var(--primary);
    padding: 0 4px;
    font-size: 12px;
    font-weight: 700;
    line-height: 1;
    color: var(--primary-foreground);
  }
  .dl-mark[data-state='answered'] span {
    background: var(--foreground);
    color: var(--background);
  }
  .dl-mark:focus-visible span {
    box-shadow: 0 0 0 3px var(--ring);
  }
  @media (pointer: coarse) {
    .dl-mark {
      width: 44px;
      height: 44px;
      margin: -8px 0 0 -8px;
    }
  }
  @keyframes dl-come {
    from {
      opacity: 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .dl-changed {
      animation: none;
    }
  }
</style>
