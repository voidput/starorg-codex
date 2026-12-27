<script lang="ts">
  /**
   * The overlay editor's Parts column (docs/plans/specs/overlay-designer.md, "Parts list"): a search
   * and the parts to add in groups that fold (lib/designer/partList.ts). The heading and the search
   * stay in view while the list scrolls. Folded groups are remembered on this computer; while a
   * search runs every group with a hit shows open, without changing what is folded. Parts that
   * cannot work now are not in `list` (lib/designer/partConditions.ts); `foot` says when they come.
   */
  import Bell from '@lucide/svelte/icons/bell';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import Search from '@lucide/svelte/icons/search';
  import X from '@lucide/svelte/icons/x';
  import { Button } from '@/components/ui/button';
  import { PARTS_FOLDED_KEY, parseFolded, partGroups, searchParts, toggleFolded } from '@/lib/designer/partList';
  import type { PartOffer } from '@/lib/designer/overlayEdit';

  type Row = PartOffer & { from: string };
  let {
    list,
    foot = [],
    headingId,
    ongrab,
    onpick,
  }: {
    list: readonly Row[];
    /** One line per kind of part left out for now, and when it comes back. */
    foot?: readonly string[];
    /** The id of the Parts heading, for the column's label. */
    headingId: string;
    /** A press on a row: it may become a drag onto the canvas. */
    ongrab: (e: PointerEvent, it: Row) => void;
    /** A click on a row. */
    onpick: (it: Row) => void;
  } = $props();

  const uid = $props.id();
  let query = $state('');
  let input = $state<HTMLInputElement | null>(null);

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
      /* storage blocked: remembered while the app runs */
    }
  }

  const groups = $derived(partGroups(list));
  const found = $derived(searchParts(groups, query));
  const open = (id: string) => found.searching || !folded.includes(id);

  function clear() {
    query = '';
    input?.focus();
  }
  function key(e: KeyboardEvent) {
    if (e.key !== 'Escape' || !query) return;
    e.preventDefault();
    e.stopPropagation();
    query = '';
  }
</script>

<div class="op-head bg-card sticky top-0 z-[1] grid gap-1.5 p-2 pb-1.5">
  <h3 id={headingId} class="text-[13px] font-semibold">Parts</h3>
  <p class="text-muted-foreground text-[11.5px]">Click to add, or drag onto the canvas. A button draws as its lamp: nothing on a stream presses.</p>
  <div class="relative">
    <label for="{uid}-q" class="sr-only">Search parts</label>
    <Search class="text-muted-foreground pointer-events-none absolute top-1/2 left-2 size-3.5 -translate-y-1/2" aria-hidden="true" />
    <input
      bind:this={input}
      id="{uid}-q"
      type="search"
      placeholder="Search parts"
      autocomplete="off"
      spellcheck="false"
      class="op-search border-input bg-background focus-visible:ring-ring/50 h-8 w-full rounded-md border pr-8 pl-7 text-[12.5px] outline-none focus-visible:ring-2"
      bind:value={query}
      onkeydown={key}
      data-parts-search
    />
    {#if query}
      <button type="button" class="op-clear text-muted-foreground hover:text-foreground focus-visible:ring-ring/60 absolute top-1/2 right-1 grid size-6 -translate-y-1/2 cursor-pointer place-items-center rounded outline-none focus-visible:ring-2" aria-label="Clear search" onclick={clear}><X class="size-3.5" aria-hidden="true" /></button>
    {/if}
  </div>
  <p class="sr-only" aria-live="polite">{found.searching ? `${found.hits} ${found.hits === 1 ? 'part' : 'parts'} found` : ''}</p>
</div>

<div class="grid gap-1 px-2 pb-2" data-parts-list>
  {#each found.groups as g, gi (g.id)}
    <section class="op-group" data-group={g.id}>
      <h4 class="m-0">
        <button
          type="button"
          class="op-fold hover:bg-accent/50 focus-visible:ring-ring/60 flex w-full cursor-pointer items-center gap-1.5 rounded-md px-1.5 py-1 text-left text-[12px] font-semibold outline-none focus-visible:ring-2 aria-disabled:cursor-default aria-disabled:hover:bg-transparent"
          aria-expanded={open(g.id)}
          aria-controls="{uid}-g{gi}"
          aria-disabled={found.searching || undefined}
          title={found.searching ? 'Open while searching' : undefined}
          onclick={() => !found.searching && fold(g.id)}
        >
          <ChevronRight class="op-chev text-muted-foreground size-3.5 shrink-0" aria-hidden="true" />
          <span class="min-w-0 flex-1 truncate">{g.name}</span>
          <span class="text-muted-foreground text-[11px] font-medium tabular-nums">{g.rows.length}</span>
        </button>
      </h4>
      <ul id="{uid}-g{gi}" class="grid grid-cols-[minmax(0,1fr)]" hidden={!open(g.id)}>
        {#each g.rows as r (r.it.ref ?? 'alerts')}
          <li>
            <button
              type="button"
              class="op-row hover:bg-accent/50 focus-visible:ring-ring/60 w-full cursor-pointer touch-pan-y rounded-md py-1 pr-1.5 pl-6 text-left outline-none select-none focus-visible:ring-2"
              data-part-offer={r.it.ref ?? 'alerts'}
              onpointerdown={(e) => ongrab(e, r.it)}
              onclick={() => onpick(r.it)}
            >
              <span class="flex items-center gap-1.5 text-[12.5px] font-medium">{#if r.it.ref === null}<Bell class="size-3.5 shrink-0" aria-hidden="true" />{/if}<span class="truncate">{r.it.name}</span></span>
              {#if r.note}<span class="text-muted-foreground block truncate text-[10.5px]">{r.note}</span>{/if}
            </button>
          </li>
        {/each}
      </ul>
    </section>
  {:else}
    <div class="grid justify-items-start gap-1.5 px-1 py-2 text-[12px]" data-parts-none>
      <p class="text-muted-foreground">No part matches “{query.trim()}”.</p>
      <Button size="sm" variant="outline" onclick={clear}>Clear search</Button>
    </div>
  {/each}
  {#if foot.length}
    <div class="op-foot grid gap-0.5 px-1.5 pt-1.5" data-parts-foot>
      {#each foot as line (line)}<p class="text-muted-foreground text-[11.5px]">{line}</p>{/each}
    </div>
  {/if}
</div>

<style>
  .op-fold,
  .op-row,
  .op-clear {
    transition: background-color 120ms ease, color 120ms ease;
  }
  .op-fold :global(.op-chev) {
    transition: transform 120ms ease;
  }
  .op-fold[aria-expanded='true'] :global(.op-chev) {
    transform: rotate(90deg);
  }
  /* Rows within a group: a hairline between groups, none around the rows. */
  .op-group + .op-group {
    border-top: 1px solid var(--border);
    padding-top: 4px;
  }
  .op-foot {
    border-top: 1px solid var(--border);
    margin-top: 4px;
  }
  .op-search::-webkit-search-cancel-button {
    display: none;
  }
  @media (prefers-reduced-motion: reduce) {
    .op-fold,
    .op-row,
    .op-clear,
    .op-fold :global(.op-chev) {
      transition: none;
    }
  }
</style>
