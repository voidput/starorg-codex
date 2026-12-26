<script lang="ts">
  /**
   * The bar of Arrange on screen (docs/plans/specs/game-overlay.md): save, copy, cancel, undo, add,
   * remove and the pages, in one small plate over the game that its grip moves out of the way. No
   * text field: typing stays in the app. This page has no Tailwind, so the bar brings its own style.
   */
  import { untrack } from 'svelte';
  import Copy from '@lucide/svelte/icons/copy';
  import GripVertical from '@lucide/svelte/icons/grip-vertical';
  import Plus from '@lucide/svelte/icons/plus';
  import Redo2 from '@lucide/svelte/icons/redo-2';
  import Save from '@lucide/svelte/icons/save';
  import Trash2 from '@lucide/svelte/icons/trash-2';
  import Undo2 from '@lucide/svelte/icons/undo-2';
  import X from '@lucide/svelte/icons/x';
  import type { ArrangeRefused } from '@/lib/designer/gameOverlayPage';
  import { offerGroups } from '@/lib/designer/overlayArrange';
  import { MAX_PARTS, type OverlayPage } from '@/lib/designer/overlayDesigns';
  import type { PartOffer } from '@/lib/designer/overlayEdit';

  let {
    name,
    pages,
    page,
    catalogue,
    chosen,
    changed,
    canUndo,
    canRedo,
    saving,
    say,
    idle,
    note,
    inObs,
    keys,
    onpage,
    onadd,
    onremove,
    onundo,
    onredo,
    onsave,
    onkeep,
    oncancel,
  }: {
    name: string;
    pages: readonly OverlayPage[];
    page: number;
    catalogue: readonly (PartOffer & { from: string })[];
    /** The selected part's name. */
    chosen: string | null;
    changed: boolean;
    canUndo: boolean;
    canRedo: boolean;
    saving: boolean;
    say: string;
    /** Seconds until it ends without input. */
    idle: number | null;
    /** Why the last save did not go through. */
    note: ArrangeRefused | null;
    /** The stream overlay is on, so OBS shows what is saved. */
    inObs: boolean;
    /** Keys reach this window. */
    keys: boolean;
    onpage: (i: number) => void;
    onadd: (it: PartOffer) => void;
    onremove: () => void;
    onundo: () => void;
    onredo: () => void;
    onsave: (copy: boolean, force: boolean) => void;
    onkeep: () => void;
    oncancel: () => void;
  } = $props();

  const uid = $props.id();
  let bar = $state<HTMLDivElement | null>(null);
  let adding = $state(false);
  /** Save was pressed and the overlay is on stream too: asked once a press. */
  let asking = $state(false);
  const groups = $derived(offerGroups(catalogue));
  const full = $derived((pages[page]?.parts.length ?? 0) >= MAX_PARTS);
  const hint = $derived(`Drag a part to move it, its sides and corners to size it. Alt places freely.${keys ? ' Esc ends it and keeps what you moved.' : ''}`);

  function save() {
    adding = false;
    if (inObs) asking = true;
    else onsave(false, false);
  }
  function go(copy: boolean, force: boolean) {
    asking = false;
    onsave(copy, force);
  }

  // ---- The bar's own place: top centre, then where the player drags it, always on the screen.
  const EDGE = 8;
  let at = $state<{ x: number; y: number } | null>(null);
  let grab: { pid: number; dx: number; dy: number } | null = null;
  let below = $state(true);
  function put(x: number, y: number) {
    const r = bar?.getBoundingClientRect();
    if (!r) return;
    at = { x: Math.max(EDGE, Math.min(window.innerWidth - r.width - EDGE, x)), y: Math.max(EDGE, Math.min(window.innerHeight - r.height - EDGE, y)) };
    below = at.y + r.height / 2 < window.innerHeight / 2;
  }
  function down(e: PointerEvent) {
    const r = bar?.getBoundingClientRect();
    if (!r || (e.pointerType === 'mouse' && e.button !== 0)) return;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    grab = { pid: e.pointerId, dx: e.clientX - r.left, dy: e.clientY - r.top };
  }
  const move = (e: PointerEvent) => grab?.pid === e.pointerId && put(e.clientX - grab.dx, e.clientY - grab.dy);
  function arrows(e: KeyboardEvent) {
    const step = ({ ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] } as Record<string, [number, number]>)[e.key];
    const r = bar?.getBoundingClientRect();
    if (!step || !r) return;
    e.preventDefault();
    put(r.left + step[0] * 40, r.top + step[1] * 40);
  }
  /** It grew (a question) or the screen shrank. */
  let h = $state(0);
  let w = $state(0);
  $effect(() => {
    if (h || w) untrack(() => at && put(at.x, at.y));
  });
  function outside(e: PointerEvent) {
    if (adding && !bar?.contains(e.target as Node)) adding = false;
  }
</script>

<svelte:window onpointerdown={outside} onresize={() => at && put(at.x, at.y)} />

<div bind:this={bar} bind:offsetHeight={h} bind:offsetWidth={w} class={['bar', !at && 'first']} role="toolbar" aria-label="Arrange on screen" style:left={at ? `${at.x}px` : undefined} style:top={at ? `${at.y}px` : undefined}>
  <div class="row">
    <button type="button" class="grip" aria-label="Move this bar" title="Drag the bar out of the way" onpointerdown={down} onpointermove={move} onpointerup={() => (grab = null)} onpointercancel={() => (grab = null)} onkeydown={arrows}><GripVertical size={18} aria-hidden="true" /></button>
    <span class="name">{name}{#if changed}<small>not saved</small>{/if}</span>
    {#if pages.length > 1}
      <span class="pages" role="radiogroup" aria-label="Page">
        {#each pages as p, i (p.id)}<button type="button" role="radio" aria-checked={i === page} disabled={saving} onclick={() => onpage(i)}>{p.name}</button>{/each}
      </span>
    {/if}
    <span class="cut"></span>
    <button type="button" class="icon" aria-label="Undo" title="Undo" disabled={!canUndo || saving} onclick={onundo}><Undo2 size={16} aria-hidden="true" /></button>
    <button type="button" class="icon" aria-label="Redo" title="Redo" disabled={!canRedo || saving} onclick={onredo}><Redo2 size={16} aria-hidden="true" /></button>
    <button type="button" aria-expanded={adding} aria-controls="{uid}-add" disabled={saving} title={full ? `A page holds ${MAX_PARTS} parts at most` : undefined} onclick={() => (adding = !adding)}><Plus size={16} aria-hidden="true" /> Add panel</button>
    <button type="button" aria-label={chosen ? `Remove ${chosen}` : 'Remove'} title={chosen ? `Remove ${chosen}` : 'Click a part first'} disabled={!chosen || saving} onclick={onremove}><Trash2 size={16} aria-hidden="true" /> Remove</button>
    <span class="cut"></span>
    <button type="button" title="Ends it; nothing is changed" onclick={oncancel}><X size={16} aria-hidden="true" /> Cancel</button>
    <button type="button" title="Leaves the overlay as it is, also in OBS" disabled={saving} onclick={() => go(true, false)}><Copy size={16} aria-hidden="true" /> Save as a copy</button>
    <button type="button" class="main" disabled={saving} onclick={save}><Save size={16} aria-hidden="true" /> Save</button>
  </div>

  {#if note}
    <div class="row ask" role="alert">
      <span class="words">{note.message}</span>
      {#if note.why === 'conflict'}<button type="button" onclick={() => go(false, true)}>Save over it</button>{/if}
      {#if note.why === 'conflict'}<button type="button" onclick={() => go(true, false)}>Save as a copy</button>{/if}
      <button type="button" onclick={onkeep}>Keep arranging</button>
    </div>
  {:else if asking}
    <div class="row ask" role="alert">
      <span class="words">This overlay is also on your stream. Its shape changes there too.</span>
      <button type="button" class="main" onclick={() => go(false, false)}>Save for both</button>
      <button type="button" onclick={() => go(true, false)}>Save as a copy</button>
      <button type="button" onclick={() => (asking = false)}>Keep arranging</button>
    </div>
  {:else}
    <div class="row">
      <span class="words" aria-live="polite">{say || hint}</span>
    </div>
  {/if}
  {#if idle !== null}
    <div class="row"><span class="words late" role="timer">No input: it ends in {idle} s, and what you moved is kept. Move the mouse to go on.</span></div>
  {/if}

  {#if adding}
    <div id="{uid}-add" class={['list', !below && 'up']} role="group" aria-label="Panels to add">
      {#if full}<p>A page holds {MAX_PARTS} parts at most. Remove one first.</p>{/if}
      {#each groups as g (g.from)}
        <h3>{g.from}</h3>
        <div class="offers">
          {#each g.items as it, i (`${it.ref} ${i}`)}<button type="button" disabled={full} onclick={() => ((adding = false), onadd(it))}>{it.name}</button>{/each}
        </div>
      {/each}
    </div>
  {/if}
</div>

<style>
  .bar {
    position: absolute;
    z-index: 5;
    display: grid;
    gap: 6px;
    width: max-content;
    max-width: calc(100vw - 16px);
    padding: 8px;
    border: 1px solid rgb(82 214 255 / 0.55);
    border-radius: 8px;
    background: rgb(10 14 20 / 0.94);
    color: #f2f6fa;
    font-size: 13px;
    line-height: 1.35;
  }
  .bar.first {
    left: 50%;
    top: 16px;
    transform: translateX(-50%);
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }
  .cut {
    align-self: stretch;
    width: 1px;
    margin: 2px 2px;
    background: rgb(255 255 255 / 0.2);
  }
  .name {
    display: inline-flex;
    align-items: baseline;
    gap: 8px;
    max-width: 240px;
    overflow: hidden;
    font-weight: 650;
    white-space: nowrap;
  }
  .name small {
    color: #ffc83d;
    font-size: 12px;
    font-weight: 500;
  }
  button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    min-height: 32px;
    padding: 0 10px;
    border: 1px solid rgb(255 255 255 / 0.22);
    border-radius: 6px;
    background: rgb(255 255 255 / 0.06);
    color: inherit;
    font: inherit;
    font-weight: 550;
    white-space: nowrap;
    cursor: pointer;
  }
  button:hover:not(:disabled) {
    background: rgb(255 255 255 / 0.16);
  }
  button:focus-visible {
    outline: 2px solid #52d6ff;
    outline-offset: 1px;
  }
  button:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .icon {
    width: 32px;
    padding: 0;
  }
  .main {
    border-color: #52d6ff;
    background: #52d6ff;
    color: #04121a;
  }
  .main:hover:not(:disabled) {
    background: #8be4ff;
  }
  .grip {
    width: 24px;
    padding: 0;
    border-color: transparent;
    background: none;
    cursor: grab;
    touch-action: none;
  }
  .grip:active {
    cursor: grabbing;
  }
  .pages {
    display: inline-flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .pages button[aria-checked='true'] {
    border-color: #52d6ff;
    background: rgb(82 214 255 / 0.2);
  }
  .words {
    flex: 1 1 260px;
    min-width: 0;
    padding: 0 4px;
    color: #c4d8e6;
  }
  .ask .words {
    color: #fff;
  }
  .late {
    color: #ffc83d;
    font-weight: 600;
  }
  .list {
    position: absolute;
    left: 0;
    right: 0;
    top: calc(100% + 6px);
    max-height: min(46vh, 460px);
    overflow-y: auto;
    padding: 10px 12px 12px;
    border: 1px solid rgb(82 214 255 / 0.55);
    border-radius: 8px;
    background: rgb(10 14 20 / 0.96);
  }
  .list.up {
    top: auto;
    bottom: calc(100% + 6px);
  }
  .list h3 {
    margin: 10px 0 5px;
    color: #c4d8e6;
    font-size: 12px;
    font-weight: 550;
  }
  .list h3:first-child {
    margin-top: 0;
  }
  .list p {
    margin: 0 0 8px;
  }
  .offers {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
  }
  @media (pointer: coarse) {
    button {
      min-height: 44px;
    }
    .icon,
    .grip {
      width: 44px;
    }
  }
</style>
