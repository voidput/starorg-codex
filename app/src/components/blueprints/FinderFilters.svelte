<script lang="ts">
  /**
   * The one filter row every view shares: category chips and "where from" chips (how missions
   * award it), each with what it would give; then the sort (the Table's column names) and its
   * direction (or, in the Plan's Missions list, a note: that list has its own order), More
   * filters (type, maker, size, source, character, missing for, channel, reputation, new in,
   * mission new in) and Clear
   * filters. Whose ownership counts (Character) is not a filter: it is not counted or cleared.
   */
  import ArrowUp from '@lucide/svelte/icons/arrow-up';
  import ArrowDown from '@lucide/svelte/icons/arrow-down';
  import ListFilter from '@lucide/svelte/icons/list-filter';
  import X from '@lucide/svelte/icons/x';
  import { Button } from '@/components/ui/button';
  import SelectField from '@/components/common/SelectField.svelte';
  import ChannelBadge from '@/components/common/ChannelBadge.svelte';
  import { TONE_VAR } from './AwardBadge.svelte';
  import { FACETS, SORTS, firstDesc, type FacetId, type FinderPrefs, type FinderView } from '@/lib/bpfinder';
  import { filterCount } from '@/lib/bpdetail';
  import { WHERE_FROM } from '@/lib/bpviews';
  import type { BlueprintFinderCharacter } from '@/lib/contract/types';
  import { cn } from '@/lib/utils';

  let {
    v,
    prefs,
    set,
    flip,
    scopeAll,
    characters,
    nFilters,
    onclear,
    sortNote = null,
  }: {
    v: FinderView | null;
    prefs: FinderPrefs;
    set: (patch: Partial<FinderPrefs>) => void;
    flip: (f: FacetId, id: string) => void;
    scopeAll: boolean;
    characters: BlueprintFinderCharacter[];
    /** Every facet value picked (the chips' and More filters'). */
    nFilters: number;
    onclear: () => void;
    /** Instead of the sort: what orders the list (the Plan's Missions list). */
    sortNote?: string | null;
  } = $props();

  let showMore = $state(false);
  let more = $state<Record<string, boolean>>({});
  const MORE: FacetId[] = FACETS.filter((f) => f !== 'kind' && f !== 'earn');
  const nMore = $derived(filterCount(prefs, scopeAll, MORE));
  const FACET_LABEL: Record<FacetId, string> = {
    kind: 'Category',
    type: 'Type',
    manufacturer: 'Maker',
    size: 'Size',
    source: 'Source',
    character: 'Character',
    missing: 'Missing for',
    channel: 'Channel',
    earn: 'Where from',
    faction: 'Reputation',
    added: 'New in',
    mission_added: 'Mission new in',
  };
  const FACET_MAX = 8;
  const chips = (f: FacetId) => (v?.facets[f] ?? []).filter((x) => x.count > 0 || x.on);
  const shown = (f: FacetId) =>
    f === 'channel' && !scopeAll ? false : f === 'missing' ? prefs.missing.length > 0 || (characters.length > 1 && chips(f).length > 0) : f === 'type' ? chips('type').length > 1 : chips(f).length > 0;
  const earnOf = (id: string) => v?.facets.earn.find((x) => x.id === id);
  const chipCls = 'focus-visible:ring-ring/60 inline-flex h-[26px] items-center gap-1.5 rounded-full border px-2.5 text-[12px] whitespace-nowrap outline-none focus-visible:ring-2';
</script>

<div class="grid gap-2">
  <div class="flex flex-wrap items-center gap-x-1 gap-y-1.5">
    <span class="text-muted-foreground mr-1 font-mono text-[10.5px] font-semibold tracking-[0.08em] uppercase" id="bp-f-cat">Category</span>
    <div class="contents" role="group" aria-labelledby="bp-f-cat">
      {#each chips('kind') as x (x.id)}
        <button type="button" aria-pressed={x.on} class={cn(chipCls, x.on ? 'border-primary/70 bg-primary/14 text-foreground' : 'border-border text-foreground/80 hover:border-input hover:text-foreground', !x.count && !x.on && 'opacity-45')} onclick={() => flip('kind', x.id)}>
          {x.label}<span class={cn('font-mono text-[10.5px]', x.on ? 'text-primary' : 'text-muted-foreground')}>{x.count}</span>
        </button>
      {/each}
    </div>
    <span class="bg-border mx-1.5 h-[18px] w-px" aria-hidden="true"></span>
    <span class="text-muted-foreground mr-1 font-mono text-[10.5px] font-semibold tracking-[0.08em] uppercase" id="bp-f-from">Where from</span>
    <div class="contents" role="group" aria-labelledby="bp-f-from">
      {#each WHERE_FROM as w (w.id)}
        {@const x = earnOf(w.id)}
        {#if x && (x.count > 0 || x.on || w.id !== 'unknown')}
          <button
            type="button"
            aria-pressed={x.on}
            class={cn(chipCls, x.on ? 'border-[color-mix(in_srgb,var(--c)_70%,transparent)] bg-[color-mix(in_srgb,var(--c)_14%,var(--card))] text-foreground' : 'border-border text-foreground/80 hover:border-input hover:text-foreground', !x.count && !x.on && 'opacity-45')}
            style="--c: {TONE_VAR[w.tone]}"
            onclick={() => flip('earn', w.id)}
          >
            <span class={cn('size-[7px] rounded-full bg-(--c)', w.tone === 'unknown' && 'border border-dashed border-(--c) bg-transparent')} aria-hidden="true"></span>{w.label}<span class={cn('font-mono text-[10.5px]', x.on ? 'text-(--c)' : 'text-muted-foreground')}>{x.count}</span>
          </button>
        {/if}
      {/each}
    </div>

    <div class="ml-auto flex items-center gap-1.5 pl-2 text-[12px]">
      {#if sortNote}
        <span class="text-muted-foreground px-1 whitespace-nowrap">{sortNote}</span>
      {:else}
        <span class="text-muted-foreground" aria-hidden="true">Sort</span>
        <SelectField ariaLabel="Sort by" options={SORTS} value={prefs.sort} onchange={(s) => set({ sort: s, desc: firstDesc(s) })} class="w-44" />
        <Button variant="outline" size="icon-sm" aria-label={prefs.desc ? 'Reversed order, switch back' : 'Usual order, reverse it'} title={prefs.desc ? 'Reversed' : 'Reverse the order'} onclick={() => set({ desc: !prefs.desc })}>
          {#if prefs.desc}<ArrowUp aria-hidden="true" />{:else}<ArrowDown aria-hidden="true" />{/if}
        </Button>
      {/if}
      <Button variant="ghost" size="sm" aria-expanded={showMore} aria-controls="bp-facets" onclick={() => (showMore = !showMore)}>
        <ListFilter aria-hidden="true" /> More filters{nMore ? ` (${nMore})` : ''}
      </Button>
      {#if nFilters}<Button variant="ghost" size="sm" onclick={onclear}><X aria-hidden="true" /> Clear filters</Button>{/if}
    </div>
  </div>

  {#if showMore && v}
    <div id="bp-facets" class="bg-muted/30 grid gap-2 rounded-md border p-2.5">
      <p class="text-muted-foreground text-[11.5px]">
        A number is what the list gives with that value added. Character picks whose ownership counts (none picked: any of them). Missing for keeps only what none of its characters owns (any source): pick Owned, a character (an alt, or a guild list pulled into one) and yourself under Missing for to see what they have and you lack. Reputation comes from the builds' contracts. New in keeps the blueprints a game version added; Mission new in keeps the ones a mission a game version added awards (and, in the Plan's Missions list, only those missions). Both come from the published first-seen index, or from the builds this app has read.
      </p>
      {#each MORE.filter(shown) as f (f)}
        {@const list = chips(f)}
        {@const open = more[f] || list.length <= FACET_MAX + 1}
        <div class="grid grid-cols-[5.5rem_minmax(0,1fr)] items-start gap-2" role="group" aria-labelledby={`bp-f-${f}`}>
          <span id={`bp-f-${f}`} class="text-muted-foreground pt-1 text-[11.5px] font-medium">{FACET_LABEL[f]}</span>
          <div class="flex flex-wrap items-center gap-1.5">
            {#each open ? list : list.slice(0, FACET_MAX) as x (x.id)}
              <button
                type="button"
                aria-pressed={x.on}
                class={cn(
                  'focus-visible:ring-ring/60 inline-flex h-6 items-center gap-1.5 rounded-full border px-2 text-[12px] outline-none focus-visible:ring-2',
                  x.on ? 'border-primary bg-primary/15 text-foreground' : 'border-border hover:bg-muted text-muted-foreground hover:text-foreground',
                  !x.count && !x.on && 'opacity-60',
                )}
                onclick={() => flip(f, x.id)}
              >
                {#if f === 'channel'}<ChannelBadge channel={x.id} variant="swatch" />{/if}
                <span class={cn(x.on && 'font-medium')}>{x.label}</span>
                {#if f === 'character' && scopeAll}
                  {#each characters.find((c) => c.id === x.id)?.channels ?? [] as c (c)}<ChannelBadge channel={c} variant="dot" title={`Known on ${c}`} />{/each}
                {/if}
                <span class="text-muted-foreground font-mono text-[11px]">{x.count}</span>
              </button>
            {/each}
            {#if !open}
              <button type="button" class="text-primary text-[12px] underline-offset-2 hover:underline" onclick={() => (more = { ...more, [f]: true })}>+{list.length - FACET_MAX} more</button>
            {/if}
          </div>
        </div>
      {/each}
    </div>
  {/if}
</div>
