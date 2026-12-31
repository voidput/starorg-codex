<script lang="ts">
  /**
   * The search, grouping, order and filters over a list of panels (lib/designer/partList.ts), for a
   * narrow column (the editors: the search, then one row, the filter chips behind its button) or a
   * whole page (`wide`: Designer > Panels, everything in sight). Where there are filters a line says
   * how many panels are left, with the button that shows them all again: a filter never hides
   * panels without a word. The view itself is kept by lib/designer/partView.svelte.ts.
   */
  import ListFilter from '@lucide/svelte/icons/list-filter';
  import Search from '@lucide/svelte/icons/search';
  import X from '@lucide/svelte/icons/x';
  import FilterChip from '@/components/common/FilterChip.svelte';
  import { GROUPINGS, GROUPING_LABEL, SORTS, SORT_LABEL, SOURCE_LABEL, sourcesIn, sourcesOn, type Grouping, type Listed, type PartsShown, type Sort, type Source } from '@/lib/designer/partList';
  import type { PartViewState } from '@/lib/designer/partView.svelte';
  import { cn } from '@/lib/utils';

  let {
    list,
    shown,
    view,
    query = $bindable(''),
    noun,
    filters = false,
    page = false,
    wide = false,
  }: {
    list: readonly Listed[];
    shown: Pick<PartsShown<unknown>, 'hits' | 'total' | 'searching' | 'filtering'>;
    view: PartViewState;
    query?: string;
    /** One and many: "panel", "panels". */
    noun: readonly [string, string];
    /** The chips, and the line that counts. */
    filters?: boolean;
    /** The list belongs to a page: "Not on this page". */
    page?: boolean;
    wide?: boolean;
  } = $props();

  const uid = $props.id();
  let input = $state<HTMLInputElement | null>(null);
  const sources = $derived(sourcesIn(list));
  const pressed = $derived(sourcesOn(list, view.now));
  const active = $derived(pressed.length + (page && view.now.unused ? 1 : 0));
  // svelte-ignore state_referenced_locally
  let open = $state(active > 0);
  const narrowed = $derived(shown.searching || shown.filtering);
  const count = $derived(narrowed ? `${shown.hits} of ${shown.total} ${noun[1]}` : `${shown.total} ${shown.total === 1 ? noun[0] : noun[1]}`);

  export function focus() {
    input?.focus();
  }
  /** Every panel again, with the keys on the search. */
  export function clear() {
    query = '';
    if (filters) view.showAll();
    input?.focus();
  }
  function toggle(s: Source) {
    view.set({ sources: pressed.includes(s) ? pressed.filter((x) => x !== s) : [...pressed, s] });
  }
  function key(e: KeyboardEvent) {
    if (e.key !== 'Escape' || !query) return;
    e.preventDefault();
    e.stopPropagation();
    query = '';
  }
  const sel = 'border-input bg-background focus-visible:ring-ring/50 h-7 min-w-0 cursor-pointer rounded-md border text-[11.5px] text-ellipsis outline-none focus-visible:ring-2';
</script>

{#snippet chips()}
  <div class="flex flex-wrap items-center gap-1" role="group" aria-label="Show only" data-parts-chips>
    {#each sources as s (s)}<FilterChip pressed={pressed.includes(s)} label={SOURCE_LABEL[s]} title={s === 'pack' ? 'From content packs and plugins' : undefined} onclick={() => toggle(s)} />{/each}
    {#if page}<FilterChip pressed={view.now.unused} label="Not on this page" onclick={() => view.set({ unused: !view.now.unused })} />{/if}
  </div>
{/snippet}

<div class={wide ? 'flex flex-wrap items-center gap-x-3 gap-y-2' : 'grid grid-cols-[minmax(0,1fr)] gap-1.5'} data-parts-controls>
  <div class={cn('relative', wide && 'w-full max-w-[20rem] min-w-[12rem] flex-1')}>
    <label for="{uid}-q" class="sr-only">Search {noun[1]}</label>
    <Search class="text-muted-foreground pointer-events-none absolute top-1/2 left-2 size-3.5 -translate-y-1/2" aria-hidden="true" />
    <input
      bind:this={input}
      id="{uid}-q"
      type="search"
      placeholder="Search {noun[1]}"
      autocomplete="off"
      spellcheck="false"
      class="pl-search border-input bg-background focus-visible:ring-ring/50 h-8 w-full rounded-md border pr-8 pl-7 text-[12.5px] outline-none focus-visible:ring-2"
      bind:value={query}
      onkeydown={key}
      data-parts-search
    />
    {#if query}
      <button type="button" class="pl-clear text-muted-foreground hover:text-foreground focus-visible:ring-ring/60 absolute top-1/2 right-1 grid size-6 -translate-y-1/2 cursor-pointer place-items-center rounded outline-none focus-visible:ring-2" aria-label="Clear search" onclick={() => ((query = ''), focus())}><X class="size-3.5" aria-hidden="true" /></button>
    {/if}
  </div>
  <div class={cn('flex items-center', wide ? 'flex-wrap gap-x-3 gap-y-2' : 'gap-1')}>
    <label for="{uid}-g" class={wide ? 'text-muted-foreground -mr-1.5 text-[12px]' : 'sr-only'}>Group by</label>
    <select id="{uid}-g" class={cn(sel, wide ? 'pl-1' : 'flex-auto')} title="Group by" value={view.now.group} onchange={(e) => view.set({ group: e.currentTarget.value as Grouping })} data-parts-group>
      {#each GROUPINGS as g (g)}<option value={g}>{GROUPING_LABEL[g]}</option>{/each}
    </select>
    <label for="{uid}-s" class={wide ? 'text-muted-foreground -mr-1.5 text-[12px]' : 'sr-only'}>Sort by</label>
    <select id="{uid}-s" class={cn(sel, wide ? 'pl-1' : 'flex-auto')} title="Sort by" value={view.now.sort} onchange={(e) => view.set({ sort: e.currentTarget.value as Sort })} data-parts-sort>
      {#each SORTS as s (s)}<option value={s}>{SORT_LABEL[s]}</option>{/each}
    </select>
    {#if filters && !wide}
      <button
        type="button"
        class={cn('focus-visible:ring-ring/60 inline-flex h-7 w-7 shrink-0 cursor-pointer items-center justify-center rounded-md border text-[10.5px] tabular-nums outline-none focus-visible:ring-2', active ? 'border-primary bg-primary/15' : 'hover:bg-accent/50')}
        aria-expanded={open}
        aria-controls="{uid}-f"
        aria-label={active ? `Filters, ${active} on` : 'Filters'}
        title="Filters"
        onclick={() => (open = !open)}
        data-parts-filters
      ><ListFilter class="size-3 shrink-0" aria-hidden="true" />{#if active}{active}{/if}</button>
    {/if}
  </div>
  {#if filters && wide}{@render chips()}{:else if filters}<div id="{uid}-f" hidden={!open}>{@render chips()}</div>{/if}
  {#if filters}
    <div class="flex min-h-5 items-center gap-2 text-[11.5px]" data-parts-count>
      <p class="text-muted-foreground min-w-0 flex-1 tabular-nums" role="status">{count}</p>
      <!-- Nothing left: the list has the button, larger and with the reason. -->
      {#if narrowed && shown.hits}<button type="button" class="pl-all text-primary focus-visible:ring-ring/60 shrink-0 cursor-pointer rounded px-1 font-medium underline-offset-2 outline-none hover:underline focus-visible:ring-2" onclick={clear}>Show all</button>{/if}
    </div>
  {:else}
    <p class="sr-only" aria-live="polite">{shown.searching ? `${shown.hits} ${shown.hits === 1 ? noun[0] : noun[1]} found` : ''}</p>
  {/if}
</div>

<style>
  .pl-clear {
    transition: color 120ms ease;
  }
  .pl-search::-webkit-search-cancel-button {
    display: none;
  }
  @media (prefers-reduced-motion: reduce) {
    .pl-clear {
      transition: none;
    }
  }
</style>
