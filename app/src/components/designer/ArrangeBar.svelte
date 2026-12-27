<script lang="ts">
  /**
   * The bar of Build on screen (docs/plans/specs/game-overlay.md; it was Arrange on screen): save,
   * copy, cancel, undo, the parts drawer, Open in editor and the pages, in one small plate over the
   * game that its grip moves out of the way. What a selected part does is in the inspector
   * (ArrangeInspector.svelte), adding in the drawer (ArrangeDrawer.svelte). This page has no
   * Tailwind, so the bar brings its own style.
   */
  import { untrack } from 'svelte';
  import Copy from '@lucide/svelte/icons/copy';
  import GripVertical from '@lucide/svelte/icons/grip-vertical';
  import LayoutGrid from '@lucide/svelte/icons/layout-grid';
  import PanelsTopLeft from '@lucide/svelte/icons/panels-top-left';
  import Redo2 from '@lucide/svelte/icons/redo-2';
  import Save from '@lucide/svelte/icons/save';
  import Undo2 from '@lucide/svelte/icons/undo-2';
  import X from '@lucide/svelte/icons/x';
  import type { ArrangeKit } from '@/lib/contract/gameOverlay';
  import type { ArrangeRefused } from '@/lib/designer/gameOverlayPage';
  import type { OverlayPage } from '@/lib/designer/overlayDesigns';

  let {
    name,
    pages,
    page,
    look = '',
    lookChoices = [],
    drawer,
    changed,
    canUndo,
    canRedo,
    saving,
    say,
    idle,
    note,
    inObs,
    keys,
    bar = $bindable(null),
    onpage,
    onlook = undefined,
    onparts,
    onundo,
    onredo,
    onsave,
    oneditor,
    onkeep,
    oncancel,
  }: {
    name: string;
    pages: readonly OverlayPage[];
    page: number;
    /** Active look id, or 'maker' when follow_maker is on. */
    look?: string;
    lookChoices?: readonly { id: string; label: string }[];
    /** The parts drawer is open. */
    drawer: boolean;
    changed: boolean;
    canUndo: boolean;
    canRedo: boolean;
    saving: boolean;
    say: string;
    /** Seconds until it ends without input. */
    idle: number | null;
    /** Why the last save did not go through. */
    note: ArrangeRefused | null;
    /** What to say about OBS before a save (overlayArrange.ts). */
    inObs: ArrangeKit['in_obs'];
    /** Keys reach this window. */
    keys: boolean;
    bar?: HTMLDivElement | null;
    onpage: (i: number) => void;
    onlook?: (id: string) => void;
    onparts: () => void;
    onundo: () => void;
    onredo: () => void;
    /** `open`: the app opens the overlay editor after the save. */
    onsave: (copy: boolean, force: boolean, open: boolean) => void;
    /** Open in editor without a save: nothing changed, or the player chose to leave the changes. */
    oneditor: () => void;
    onkeep: () => void;
    oncancel: () => void;
  } = $props();

  /** Save was pressed and the overlay is on stream too: asked once a press. `open`: Save and open. */
  let asking = $state<{ open: boolean } | null>(null);
  /** Open in editor was pressed with changes: save them first? */
  let leaving = $state(false);

  function save(open = false) {
    leaving = false;
    if (inObs) asking = { open };
    else onsave(false, false, open);
  }
  function go(copy: boolean, force: boolean) {
    const open = asking?.open ?? false;
    asking = null;
    onsave(copy, force, open && !copy);
  }
  function editor() {
    if (changed) leaving = true;
    else oneditor();
  }

  // ---- The bar's own place: top centre, then where the player drags it, always on the screen.
  const EDGE = 8;
  let at = $state<{ x: number; y: number } | null>(null);
  let grab: { pid: number; dx: number; dy: number } | null = null;
  function put(x: number, y: number) {
    const r = bar?.getBoundingClientRect();
    if (!r) return;
    at = { x: Math.max(EDGE, Math.min(window.innerWidth - r.width - EDGE, x)), y: Math.max(EDGE, Math.min(window.innerHeight - r.height - EDGE, y)) };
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
    e.stopPropagation();
    put(r.left + step[0] * 40, r.top + step[1] * 40);
  }
  /** It grew (a question) or the screen shrank. */
  let h = $state(0);
  let w = $state(0);
  $effect(() => {
    if (h || w) untrack(() => at && put(at.x, at.y));
  });
</script>

<svelte:window onresize={() => at && put(at.x, at.y)} />

<div bind:this={bar} bind:offsetHeight={h} bind:offsetWidth={w} class={['bar', !at && 'first']} role="toolbar" aria-label="Build on screen" style:left={at ? `${at.x}px` : undefined} style:top={at ? `${at.y}px` : undefined}>
  <div class="row">
    <button type="button" class="grip" aria-label="Move this bar" title="Drag the bar out of the way" onpointerdown={down} onpointermove={move} onpointerup={() => (grab = null)} onpointercancel={() => (grab = null)} onkeydown={arrows}><GripVertical size={18} aria-hidden="true" /></button>
    <span class="name">{name}{#if changed}<small>not saved</small>{/if}</span>
    {#if pages.length > 1}
      <span class="pages" role="radiogroup" aria-label="Page">
        {#each pages as p, i (p.id)}<button type="button" role="radio" aria-checked={i === page} disabled={saving} onclick={() => onpage(i)}>{p.name}</button>{/each}
      </span>
    {/if}
    {#if onlook && lookChoices.length > 0}
      <select class="look-pick" aria-label="Overlay look" title="Switch overlay look live" value={look} disabled={saving} onchange={(e) => onlook(e.currentTarget.value)}>
        {#each lookChoices as c (c.id)}<option value={c.id}>{c.label}</option>{/each}
      </select>
    {/if}
    <span class="cut"></span>
    <button type="button" class="icon" aria-label="Undo" title="Undo (Ctrl+Z)" disabled={!canUndo || saving} onclick={onundo}><Undo2 size={16} aria-hidden="true" /></button>
    <button type="button" class="icon" aria-label="Redo" title="Redo (Ctrl+Shift+Z)" disabled={!canRedo || saving} onclick={onredo}><Redo2 size={16} aria-hidden="true" /></button>
    <button type="button" aria-expanded={drawer} aria-controls="arr-drawer" disabled={saving} title="Parts to add" onclick={onparts}><LayoutGrid size={16} aria-hidden="true" /> Parts</button>
    <span class="cut"></span>
    <button type="button" title={saving ? 'Ends it; what is being saved stays saved' : 'Ends it; nothing is changed'} onclick={oncancel}><X size={16} aria-hidden="true" /> Cancel</button>
    <button type="button" title="Pages, looks and rules are in the editor" disabled={saving} onclick={editor}><PanelsTopLeft size={16} aria-hidden="true" /> Open in editor</button>
    <button type="button" title="Leaves the overlay as it is, also in OBS" disabled={saving} onclick={() => ((asking = null), go(true, false))}><Copy size={16} aria-hidden="true" /> Save as a copy</button>
    <button type="button" class="main" disabled={saving} onclick={() => save()}><Save size={16} aria-hidden="true" /> Save</button>
  </div>

  {#if note}
    <div class="row ask" role="alert">
      <span class="words">{note.message}</span>
      {#if note.why === 'conflict'}<button type="button" onclick={() => go(false, true)}>Save over it</button>{/if}
      {#if note.why === 'conflict'}<button type="button" onclick={() => go(true, false)}>Save as a copy</button>{/if}
      <button type="button" onclick={onkeep}>Keep building</button>
    </div>
  {:else if asking}
    <div class="row ask" role="alert">
      <span class="words">{inObs === 'on' ? 'This overlay is also on your stream. Its shape changes there too.' : 'If this overlay is a source in OBS, its shape changes there too.'}</span>
      <button type="button" class="main" onclick={() => go(false, false)}>{inObs === 'on' ? 'Save for both' : 'Save anyway'}</button>
      <button type="button" onclick={() => go(true, false)}>Save as a copy</button>
      <button type="button" onclick={() => (asking = null)}>Keep building</button>
    </div>
  {:else if leaving}
    <div class="row ask" role="alert">
      <span class="words">Save what you changed before the editor opens?</span>
      <button type="button" class="main" onclick={() => save(true)}>Save and open</button>
      <button type="button" onclick={() => ((leaving = false), oneditor())}>Open without saving</button>
      <button type="button" onclick={() => (leaving = false)}>Keep building</button>
    </div>
  {:else}
    <div class="row">
      <span class="words" aria-live="polite">{#if say}{say}{:else}Drag a part to move it. A corner scales it, text too; a side sizes its box. <kbd>Shift</kbd> on a corner sizes the box only; <kbd>Alt</kbd> places freely. Click a part for its settings.{#if keys}{' '}<kbd>Del</kbd> removes it, <kbd>Ctrl</kbd>+<kbd>D</kbd> duplicates. <kbd>Esc</kbd> closes what is open, then ends and keeps what you changed.{/if}{/if}</span>
    </div>
  {/if}
  {#if idle !== null}
    <div class="row"><span class="words late" role="timer">No input: it ends in {idle} s, and what you changed is kept. Move the mouse to go on.</span></div>
  {/if}
</div>

<style>
  /* Values from ArrangeLayer.svelte's --arr-*: the arranging chrome's own, square, one cut corner. */
  .bar {
    position: absolute;
    z-index: 5;
    display: grid;
    gap: 8px;
    width: max-content;
    max-width: calc(100vw - 16px);
    padding: 8px;
    color: var(--arr-text);
    font-size: 13px;
    line-height: 1.35;
  }
  /* The plate is drawn behind, so its cut corner does not clip the list that opens out of it. */
  .bar::before {
    content: '';
    position: absolute;
    inset: 0;
    z-index: -1;
    border: 1px solid var(--arr-line-panel);
    background: var(--arr-fill);
    clip-path: polygon(0 0, calc(100% - 12px) 0, 100% 12px, 100% 100%, 0 100%);
    pointer-events: none;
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
    gap: 8px;
  }
  .cut {
    align-self: stretch;
    width: 1px;
    margin: 4px 0;
    background: var(--arr-line-panel);
  }
  .name {
    display: inline-flex;
    align-items: baseline;
    gap: 8px;
    max-width: 240px;
    overflow: hidden;
    font-weight: 600;
    white-space: nowrap;
  }
  .name small {
    color: var(--arr-warn);
    font-size: 12px;
    font-weight: 500;
  }
  button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    min-height: 44px;
    padding: 0 12px;
    border: 1px solid var(--arr-line-control);
    border-radius: 0;
    background: var(--arr-raised);
    color: inherit;
    font: inherit;
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    white-space: nowrap;
    cursor: pointer;
    clip-path: polygon(0 0, calc(100% - 4px) 0, 100% 4px, 100% 100%, 0 100%);
    transition:
      background-color var(--arr-fast) var(--arr-ease),
      border-color var(--arr-fast) var(--arr-ease),
      color var(--arr-fast) var(--arr-ease);
  }
  button:hover:not(:disabled) {
    border-color: var(--arr-line-hover);
    background: var(--arr-hover);
  }
  button:active:not(:disabled) {
    background: var(--arr-press);
  }
  button[aria-checked='true'],
  button[aria-expanded='true'] {
    border-color: var(--arr-accent);
    background: var(--arr-chosen);
  }
  button:focus-visible {
    outline: 2px solid var(--arr-focus);
    outline-offset: -2px;
  }
  button:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .icon {
    width: 44px;
    padding: 0;
  }
  .main {
    border-color: var(--arr-accent);
    background: var(--arr-accent);
    color: var(--arr-on-accent);
  }
  .main:hover:not(:disabled) {
    border-color: var(--arr-accent-hover);
    background: var(--arr-accent-hover);
  }
  .main:active:not(:disabled) {
    border-color: var(--arr-accent-press);
    background: var(--arr-accent-press);
  }
  .grip {
    width: 28px;
    padding: 0;
    border-color: transparent;
    background: none;
    color: var(--arr-key);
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
  .look-pick {
    min-height: 44px;
    max-width: 170px;
    padding: 0 10px;
    border: 1px solid var(--arr-line-control);
    border-radius: 0;
    background: var(--arr-raised);
    color: inherit;
    font: inherit;
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
    outline: none;
  }
  .look-pick:hover:not(:disabled) {
    border-color: var(--arr-line-hover);
    background: var(--arr-hover);
  }
  .look-pick:focus-visible {
    outline: 2px solid var(--arr-focus);
    outline-offset: -2px;
  }
  .look-pick option {
    background: var(--arr-raised);
    color: var(--arr-text);
  }
  .words {
    flex: 1 1 260px;
    min-width: 0;
    padding: 0 4px;
    color: var(--arr-text-2);
  }
  .ask .words {
    color: var(--arr-text);
  }
  kbd {
    padding: 0 4px;
    border: 1px solid var(--arr-line-control);
    color: var(--arr-key);
    font: inherit;
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }
  .late {
    color: var(--arr-warn);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
  @media (pointer: coarse) {
    .grip {
      width: 44px;
    }
  }
</style>
