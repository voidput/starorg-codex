<script lang="ts">
  /**
   * Build on screen's parts drawer (docs/plans/specs/game-overlay.md, Build on screen): the overlay
   * editor's parts list over the game, from the same helper (lib/designer/partList.ts): the same
   * groups, the same folded groups kept on this computer, the same search. A click adds a part; a
   * press that moves carries it, and the layer puts it where it is let go. The search is the one
   * text field over the game, and only where keys reach the window. It folds to its title row.
   * Parts that cannot work now are not in `catalogue` (lib/designer/partConditions.ts); `foot` says
   * when they come.
   */
  import { untrack } from 'svelte';
  import Bell from '@lucide/svelte/icons/bell';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import ChevronsDownUp from '@lucide/svelte/icons/chevrons-down-up';
  import ChevronsUpDown from '@lucide/svelte/icons/chevrons-up-down';
  import Search from '@lucide/svelte/icons/search';
  import X from '@lucide/svelte/icons/x';
  import ArrangePlate from './ArrangePlate.svelte';
  import './arrange.css';
  import { flagOf, keepFlag, type At } from '@/lib/designer/arrangeFloat';
  import { MAX_PARTS } from '@/lib/designer/overlayDesigns';
  import type { PartOffer } from '@/lib/designer/overlayEdit';
  import { PARTS_FOLDED_KEY, parseFolded, partGroups, searchParts, toggleFolded } from '@/lib/designer/partList';

  type Row = PartOffer & { from: string };
  let {
    catalogue,
    foot = [],
    count,
    keys,
    start,
    plate = $bindable(null),
    onadd,
    ongrab,
    onclose,
  }: {
    catalogue: readonly Row[];
    /** One line per kind of part left out for now, and when it comes back. */
    foot?: readonly string[];
    /** Parts on the page shown. */
    count: number;
    /** Keys reach this window: the search is there. */
    keys: boolean;
    start: (vw: number, vh: number, w: number) => At;
    plate?: HTMLElement | null;
    onadd: (it: Row) => void;
    /** A press on a row: it may become a drag onto the screen. */
    ongrab: (e: PointerEvent, it: Row) => void;
    onclose: () => void;
  } = $props();

  const uid = $props.id();
  const full = $derived(count >= MAX_PARTS);
  let small = $state(flagOf('drawer-folded', false));
  let query = $state('');
  let search = $state<HTMLInputElement | null>(null);
  const groups = $derived(partGroups(catalogue));
  const found = $derived(searchParts(groups, query));

  function load(): string[] {
    try {
      return parseFolded(localStorage.getItem(PARTS_FOLDED_KEY));
    } catch {
      return [];
    }
  }
  let folded = $state<string[]>(load());
  function fold(id: string) {
    folded = toggleFolded(folded, id);
    try {
      localStorage.setItem(PARTS_FOLDED_KEY, JSON.stringify(folded));
    } catch {
      /* storage blocked: remembered while the window lives */
    }
  }
  const open = (id: string) => found.searching || !folded.includes(id);

  function shrink() {
    small = !small;
    keepFlag('drawer-folded', small);
  }
  // Opened or unfolded: the search takes the keys at once.
  $effect(() => {
    if (!small) untrack(() => search?.focus());
  });
  function clear() {
    query = '';
    search?.focus();
  }
  /** Esc with words clears them (ArrangeLayer.svelte lets Esc through while there are words). */
  function searchKey(e: KeyboardEvent) {
    if (e.key !== 'Escape' || !query) return;
    e.preventDefault();
    query = '';
  }
</script>

<ArrangePlate id="arr-drawer" label="Parts" width={340} {start} bind:plate>
  {#snippet head()}
    <h2 class="arr-title" id="{uid}-h">Parts <small>{count} of {MAX_PARTS} on this page</small></h2>
    <button type="button" class="arr-btn arr-icon arr-ghost" aria-expanded={!small} aria-controls="{uid}-list" aria-label={small ? 'Unfold the parts list' : 'Fold the parts list'} title={small ? 'Unfold' : 'Fold to this row'} onclick={shrink}>{#if small}<ChevronsUpDown size={16} aria-hidden="true" />{:else}<ChevronsDownUp size={16} aria-hidden="true" />{/if}</button>
    <button type="button" class="arr-btn arr-icon arr-ghost" aria-label="Close the parts" title="Close (Esc)" onclick={onclose}><X size={16} aria-hidden="true" /></button>
  {/snippet}
  {#if !small}
    <div id="{uid}-list" data-parts-drawer>
      <p class="arr-p">Click to add, or drag onto the screen. It lands away from the middle of the screen.</p>
      {#if keys}
        <div class="find">
          <label for="{uid}-q" class="arr-hide">Search parts</label>
          <Search size={16} aria-hidden="true" />
          <input bind:this={search} id="{uid}-q" class="arr-field" type="search" placeholder="Search parts" autocomplete="off" spellcheck="false" bind:value={query} onkeydown={searchKey} data-parts-search />
          {#if query}<button type="button" class="arr-btn arr-icon" aria-label="Clear search" onclick={clear}><X size={16} aria-hidden="true" /></button>{/if}
        </div>
        <p class="arr-hide" aria-live="polite">{found.searching ? `${found.hits} ${found.hits === 1 ? 'part' : 'parts'} found` : ''}</p>
      {/if}
      {#if full}<p class="arr-p late" role="status">A page holds {MAX_PARTS} parts at most. Remove one first.</p>{/if}
      {#each found.groups as g, gi (g.id)}
        <section class="group" data-group={g.id}>
          <h3 class="gh">
            <button type="button" class="fold" aria-expanded={open(g.id)} aria-controls="{uid}-g{gi}" aria-disabled={found.searching || undefined} title={found.searching ? 'Open while searching' : undefined} onclick={() => !found.searching && fold(g.id)}>
              <ChevronRight size={14} class="chev" aria-hidden="true" />
              <span class="gname">{g.name}</span>
              <span class="count">{g.rows.length}</span>
            </button>
          </h3>
          <ul id="{uid}-g{gi}" hidden={!open(g.id)}>
            {#each g.rows as r (r.it.ref ?? 'alerts')}
              <li>
                <button type="button" class="arr-btn arr-name offer" disabled={full} data-part-offer={r.it.ref ?? 'alerts'} onpointerdown={(e) => ongrab(e, r.it)} onclick={() => onadd(r.it)}>
                  {#if r.it.ref === null}<Bell size={14} aria-hidden="true" />{/if}<span class="nm">{r.it.name}</span>
                  {#if r.note}<small>{r.note}</small>{/if}
                </button>
              </li>
            {/each}
          </ul>
        </section>
      {:else}
        <div class="none" data-parts-none>
          <p class="arr-p">No part matches “{query.trim()}”.</p>
          <button type="button" class="arr-btn" onclick={clear}>Clear search</button>
        </div>
      {/each}
      {#if foot.length}
        <div class="foot" data-parts-foot>
          {#each foot as line (line)}<p class="arr-p">{line}</p>{/each}
        </div>
      {/if}
    </div>
  {/if}
</ArrangePlate>

<style>
  .find {
    position: sticky;
    top: -8px;
    z-index: 1;
    display: flex;
    align-items: center;
    gap: 8px;
    margin: -8px -12px 8px;
    padding: 8px 12px;
    background: var(--arr-fill);
    color: var(--arr-key);
  }
  .find input::-webkit-search-cancel-button {
    display: none;
  }
  .late {
    color: var(--arr-warn);
  }
  .group + .group {
    margin-top: 4px;
    padding-top: 4px;
    border-top: 1px solid var(--arr-line-panel);
  }
  .gh {
    margin: 0;
  }
  .fold {
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    min-height: 36px;
    padding: 0 4px;
    border: 0;
    background: none;
    color: var(--arr-key);
    font: inherit;
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.08em;
    text-align: left;
    text-transform: uppercase;
    cursor: pointer;
  }
  .fold[aria-disabled='true'] {
    cursor: default;
  }
  .fold:hover:not([aria-disabled='true']) {
    background: var(--arr-hover);
  }
  .fold:focus-visible {
    outline: 2px solid var(--arr-focus);
    outline-offset: -2px;
  }
  .fold :global(.chev) {
    flex: none;
    transition: transform var(--arr-fast) var(--arr-ease);
  }
  .fold[aria-expanded='true'] :global(.chev) {
    transform: rotate(90deg);
  }
  .gname {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .count {
    color: var(--arr-text-2);
    font-variant-numeric: tabular-nums;
    letter-spacing: normal;
  }
  ul {
    display: grid;
    gap: 4px;
    margin: 0 0 4px;
    padding: 0;
    list-style: none;
  }
  ul[hidden] {
    display: none;
  }
  .offer {
    touch-action: pan-y;
    -webkit-user-select: none;
    user-select: none;
  }
  .offer .nm {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .offer small {
    margin-left: auto;
    overflow: hidden;
    color: var(--arr-text-2);
    font-size: 11.5px;
    text-overflow: ellipsis;
  }
  .foot {
    display: grid;
    gap: 2px;
    margin-top: 4px;
    padding-top: 6px;
    border-top: 1px solid var(--arr-line-panel);
  }
  .foot .arr-p {
    margin: 0;
  }
  .none {
    display: grid;
    justify-items: start;
    gap: 8px;
  }
  @media (prefers-reduced-motion: reduce) {
    .fold :global(.chev) {
      transition: none;
    }
  }
</style>
