<script lang="ts">
  /**
   * The bar of Arrange on screen (docs/plans/specs/game-overlay.md): save, copy, cancel, undo, add,
   * remove and the pages, in one small plate over the game that its grip moves out of the way. One
   * text field only, the search of Add panel, and only where keys reach this window. This page has
   * no Tailwind, so the bar brings its own style.
   */
  import { untrack } from 'svelte';
  import Copy from '@lucide/svelte/icons/copy';
  import GripVertical from '@lucide/svelte/icons/grip-vertical';
  import Minus from '@lucide/svelte/icons/minus';
  import Plus from '@lucide/svelte/icons/plus';
  import Redo2 from '@lucide/svelte/icons/redo-2';
  import Save from '@lucide/svelte/icons/save';
  import Trash2 from '@lucide/svelte/icons/trash-2';
  import Undo2 from '@lucide/svelte/icons/undo-2';
  import X from '@lucide/svelte/icons/x';
  import type { ArrangeKit } from '@/lib/contract/gameOverlay';
  import type { ArrangeRefused } from '@/lib/designer/gameOverlayPage';
  import Search from '@lucide/svelte/icons/search';
  import { partGroups, searchParts } from '@/lib/designer/partList';
  import { MAX_PARTS, PART_SCALE, PART_SCALE_STEP, type OverlayPage } from '@/lib/designer/overlayDesigns';
  import type { PartOffer } from '@/lib/designer/overlayEdit';

  let {
    name,
    pages,
    page,
    catalogue,
    chosen,
    size,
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
    onsize,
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
    /** The selected part's own size; null: none picked. */
    size: number | null;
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
    onpage: (i: number) => void;
    onadd: (it: PartOffer) => void;
    onremove: () => void;
    onsize: (to: number) => void;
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
  // Headings without folding: the list is a short pick, and the search narrows it.
  const groups = $derived(partGroups(catalogue));
  let query = $state('');
  let search = $state<HTMLInputElement | null>(null);
  const found = $derived(searchParts(groups, query));
  // Opened: the search takes the keys at once; closed: it starts empty next time.
  $effect(() => {
    if (adding) search?.focus();
    else untrack(() => (query = ''));
  });
  function clearSearch() {
    query = '';
    search?.focus();
  }
  /** Esc in the search clears it first (ArrangeLayer.svelte lets it through while there is text). */
  function searchKey(e: KeyboardEvent) {
    if (e.key !== 'Escape' || !query) return;
    e.preventDefault();
    query = '';
  }
  const full = $derived((pages[page]?.parts.length ?? 0) >= MAX_PARTS);
  const pct = $derived(size === null ? 0 : Math.round(size * 100));
  /** The next 5 % step up or down from where it is (a corner drag leaves it between steps). */
  const stepTo = (by: 1 | -1) => (size === null ? 1 : (by > 0 ? Math.floor(size / PART_SCALE_STEP + 1e-6) + 1 : Math.ceil(size / PART_SCALE_STEP - 1e-6) - 1) * PART_SCALE_STEP);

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
    {#if chosen && size !== null}
      <span class="size" role="group" aria-label="Size of {chosen}">
        <span class="size-name" aria-hidden="true">Size</span>
        <button type="button" class="icon" aria-label="Smaller" title="Smaller, 5 %" disabled={saving || size <= PART_SCALE[0] + 1e-6} onclick={() => onsize(stepTo(-1))}><Minus size={16} aria-hidden="true" /></button>
        <output class="size-pct" aria-live="polite" aria-label="Size {pct} %">{pct}%</output>
        <button type="button" class="icon" aria-label="Larger" title="Larger, 5 %" disabled={saving || size >= PART_SCALE[1] - 1e-6} onclick={() => onsize(stepTo(1))}><Plus size={16} aria-hidden="true" /></button>
      </span>
    {/if}
    <button type="button" class="danger" aria-label={chosen ? `Remove ${chosen}` : 'Remove'} title={chosen ? `Remove ${chosen}` : 'Click a part first'} disabled={!chosen || saving} onclick={onremove}><Trash2 size={16} aria-hidden="true" /> Remove</button>
    <span class="cut"></span>
    <button type="button" title={saving ? 'Ends it; what is being saved stays saved' : 'Ends it; nothing is changed'} onclick={oncancel}><X size={16} aria-hidden="true" /> Cancel</button>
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
      <span class="words">{inObs === 'on' ? 'This overlay is also on your stream. Its shape changes there too.' : 'If this overlay is a source in OBS, its shape changes there too.'}</span>
      <button type="button" class="main" onclick={() => go(false, false)}>{inObs === 'on' ? 'Save for both' : 'Save anyway'}</button>
      <button type="button" onclick={() => go(true, false)}>Save as a copy</button>
      <button type="button" onclick={() => (asking = false)}>Keep arranging</button>
    </div>
  {:else}
    <div class="row">
      <span class="words" aria-live="polite">{#if say}{say}{:else}Drag a part to move it. A corner scales it, text too; a side sizes its box. <kbd>Shift</kbd> on a corner sizes the box only; <kbd>Alt</kbd> places freely.{#if keys}{' '}<kbd>Esc</kbd> ends it and keeps what you moved.{/if}{/if}</span>
    </div>
  {/if}
  {#if idle !== null}
    <div class="row"><span class="words late" role="timer">No input: it ends in {idle} s, and what you moved is kept. Move the mouse to go on.</span></div>
  {/if}

  {#if adding}
    <div id="{uid}-add" class={['list', !below && 'up']} role="group" aria-label="Panels to add">
      {#if keys}
        <div class="find">
          <label for="{uid}-q" class="hide">Search parts</label>
          <Search size={16} aria-hidden="true" />
          <input bind:this={search} id="{uid}-q" type="search" placeholder="Search parts" autocomplete="off" spellcheck="false" bind:value={query} onkeydown={searchKey} data-parts-search />
          {#if query}<button type="button" class="icon" aria-label="Clear search" onclick={clearSearch}><X size={16} aria-hidden="true" /></button>{/if}
        </div>
        <p class="hide" aria-live="polite">{found.searching ? `${found.hits} ${found.hits === 1 ? 'part' : 'parts'} found` : ''}</p>
      {/if}
      {#if full}<p>A page holds {MAX_PARTS} parts at most. Remove one first.</p>{/if}
      {#each found.groups as g (g.id)}
        <h3>{g.name} <span class="count">{g.rows.length}</span></h3>
        <div class="offers">
          {#each g.rows as r, i (`${r.it.ref} ${i}`)}<button type="button" disabled={full} data-part-offer={r.it.ref ?? 'alerts'} onclick={() => ((adding = false), (query = ''), onadd(r.it))}>{r.it.name}</button>{/each}
        </div>
      {:else}
        <div class="none" data-parts-none>
          <p>No part matches “{query.trim()}”.</p>
          <button type="button" onclick={clearSearch}>Clear search</button>
        </div>
      {/each}
    </div>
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
  /* Red only while the pointer is on it, and the word says what it does. */
  .danger:hover:not(:disabled) {
    border-color: var(--arr-danger);
    color: var(--arr-danger);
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
  .size {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .size-name {
    padding: 0 4px;
    color: var(--arr-key);
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
  }
  .size-pct {
    min-width: 4.5ch;
    color: var(--arr-text);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    text-align: center;
  }
  .pages {
    display: inline-flex;
    flex-wrap: wrap;
    gap: 4px;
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
  .list {
    position: absolute;
    left: 0;
    right: 0;
    top: calc(100% + 8px);
    max-height: min(46vh, 460px);
    overflow-y: auto;
    padding: 12px;
    border: 1px solid var(--arr-line-panel);
    background: var(--arr-fill);
    clip-path: polygon(0 0, calc(100% - 12px) 0, 100% 12px, 100% 100%, 0 100%);
  }
  .list.up {
    top: auto;
    bottom: calc(100% + 8px);
  }
  .list h3 {
    margin: 12px 0 4px;
    color: var(--arr-key);
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
  }
  .list h3:first-child,
  .find + .hide + h3,
  .find + .hide + p {
    margin-top: 0;
  }
  .list h3 .count {
    margin-left: 4px;
    color: var(--arr-text-2);
    font-variant-numeric: tabular-nums;
    letter-spacing: normal;
  }
  /* The search stays at the top while the list scrolls. */
  .find {
    position: sticky;
    top: -12px;
    z-index: 1;
    display: flex;
    align-items: center;
    gap: 8px;
    margin: -12px -12px 8px;
    padding: 12px 12px 8px;
    background: var(--arr-fill);
    color: var(--arr-key);
  }
  .find input {
    flex: 1;
    min-width: 0;
    min-height: 44px;
    padding: 0 12px;
    border: 1px solid var(--arr-line-control);
    border-radius: 0;
    background: var(--arr-raised);
    color: var(--arr-text);
    font: inherit;
    font-size: 13px;
    outline: none;
    transition: border-color var(--arr-fast) var(--arr-ease);
  }
  .find input::placeholder {
    color: var(--arr-key);
  }
  .find input::-webkit-search-cancel-button {
    display: none;
  }
  .find input:hover {
    border-color: var(--arr-line-hover);
  }
  .find input:focus-visible {
    outline: 2px solid var(--arr-focus);
    outline-offset: -2px;
  }
  .hide {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
  .none {
    display: grid;
    justify-items: start;
    gap: 8px;
  }
  .list p {
    margin: 0 0 8px;
    color: var(--arr-text-2);
  }
  .offers {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  /* The panels to add are names, not commands: in their own case. */
  .offers button {
    letter-spacing: normal;
    text-transform: none;
    font-size: 13px;
    font-weight: 500;
  }
  @media (pointer: coarse) {
    .grip {
      width: 44px;
    }
  }
</style>
