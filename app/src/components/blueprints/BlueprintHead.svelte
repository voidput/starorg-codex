<script lang="ts">
  /**
   * A blueprint's heading in the Plan pane and the Collection slide-over: name, whether it is
   * owned (the one Owned / Maybe / Not owned badge), when it was added to the game (with the
   * details as text, so they need no tooltip), what it is and its record. The Table's
   * expanded row shows the same badge and text on one line (`inline`). `actions` sit on the right.
   */
  import type { Snippet } from 'svelte';
  import Star from '@lucide/svelte/icons/star';
  import ChannelBadge from '@/components/common/ChannelBadge.svelte';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import Hl from './Hl.svelte';
  import AddedChip from './AddedChip.svelte';
  import { addedLines } from '@/lib/addedin';
  import OwnMark from './OwnMark.svelte';
  import { rowMeta } from '@/lib/bpdetail';
  import { ownState, ownersOf, type FinderCtx } from '@/lib/bpviews';
  import type { BlueprintRow } from '@/lib/contract/types';
  import { cn } from '@/lib/utils';

  let { ctx, row: r, id = undefined, inline = false, actions = undefined }: { ctx: FinderCtx; row: BlueprintRow; id?: string; inline?: boolean; actions?: Snippet } = $props();

  const state = $derived(ownState(r, ctx));
  const owners = $derived(ownersOf(r, ctx));
  /** "Missing for" characters who maybe own it. */
  const lacking = $derived(ctx.missing.length ? owners.filter((o) => o.maybe && ctx.missing.includes(o.id)) : []);
  const fav = $derived(owners.some((o) => o.favorite && !o.maybe));
  const onlyIn = $derived(ctx.scopeAll && r.channels.length && r.channels.length < ctx.readChannels.length ? r.channels : []);
</script>

{#snippet badges()}
  <OwnMark {state} variant="badge" />
  {#each lacking as o (o.id)}<ToneBadge tone="muted" label={`Maybe owned by ${o.name}`} hint={`Missing for ${o.name}, but an owned name of theirs could be this blueprint or another one`} />{/each}
  {#if r.record === null && r.candidates.length}<ToneBadge tone="warning" label="Ambiguous" hint={`This name could be ${r.candidates.length} blueprints; none is marked owned`} />{/if}
  {#if r.record === null && !r.candidates.length}<ToneBadge tone="muted" label="Not in build" hint="No blueprint of the read builds has this name" />{/if}
  {#each onlyIn as c (c)}<ChannelBadge channel={c} variant="badge" title={`Only in ${c}'s build`} />{/each}
  <AddedChip added={r.added} baseline />
{/snippet}

{#if inline}
  <div class="flex flex-wrap items-center gap-x-2.5 gap-y-1 text-[12px]">
    {#if fav}<Star class="text-accent-2 size-3.5" aria-label="Favourite" />{/if}
    {@render badges()}
    <span class="text-muted-foreground min-w-0"><Hl text={rowMeta(r)} q={ctx.search} /></span>
    {#if r.record}<span class="text-muted-foreground/70 min-w-0 truncate font-mono text-[10.5px]" title={r.record}>{r.record}</span>{/if}
    {#if r.added}<span class="text-muted-foreground min-w-0 text-[11.5px]">{addedLines(r.added).join(' ')}</span>{/if}
    {#if actions}<span class="ml-auto flex max-w-full flex-wrap items-center justify-end gap-1.5" data-head-actions>{@render actions()}</span>{/if}
  </div>
{:else}
  <header class="flex flex-wrap items-start gap-x-3 gap-y-2">
    <div class="grid min-w-[min(100%,17rem)] flex-1 gap-1">
      <div class="flex flex-wrap items-center gap-2">
        {#if fav}<Star class="text-accent-2 size-4" aria-label="Favourite" />{/if}
        <h2 {id} class={cn('text-[17px] leading-tight font-bold')}><Hl text={r.name} q={ctx.search} /></h2>
        {@render badges()}
      </div>
      <p class="text-muted-foreground text-[12.5px]"><Hl text={rowMeta(r)} q={ctx.search} /></p>
      {#if r.record}<p class="text-muted-foreground/70 truncate font-mono text-[10.5px]" title={r.record}>{r.record}</p>{/if}
      {#if r.added}<p class="text-muted-foreground text-[11.5px]">{addedLines(r.added).join(' ')}</p>{/if}
    </div>
    {#if actions}<div class="ml-auto flex max-w-full flex-wrap items-center justify-end gap-1.5" data-head-actions>{@render actions()}</div>{/if}
  </header>
{/if}
