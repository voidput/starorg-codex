<script lang="ts">
  /**
   * Who owns a blueprint, as chips: a counted character's chip is green, one whose ownership is
   * not counted (another character is picked) is dimmed, and a maybe owner gets the one Maybe
   * badge. Past `max` chips the rest is a "+N" count.
   */
  import ChannelBadge from '@/components/common/ChannelBadge.svelte';
  import OwnMark from './OwnMark.svelte';
  import { initial, type CharOwner } from '@/lib/bpviews';
  import { sourceText } from '@/lib/bpfinder';
  import { cn } from '@/lib/utils';

  let { owners, scopeAll = false, max = 3 }: { owners: CharOwner[]; scopeAll?: boolean; max?: number } = $props();
  const shown = $derived(owners.slice(0, max));
  const more = $derived(owners.length - shown.length);
</script>

{#if !owners.length}
  <span class="text-muted-foreground/60" aria-label="Nobody">—</span>
{:else}
  <span class="flex min-w-0 items-center gap-1 overflow-hidden">
    {#each shown as o (o.id + (o.maybe ? '?' : ''))}
      {#if o.maybe}
        <OwnMark state="maybe" hint={`Maybe owned by ${o.name}: an owned name of theirs could be this blueprint or another one. Counts as not owned.`} />
      {:else}
        <span
          class={cn(
            'inline-flex h-5 min-w-0 shrink-0 items-center gap-1 rounded-full border pr-2 pl-0.5 text-[11px] font-semibold whitespace-nowrap',
            o.picked ? 'border-success/45 bg-success/8 text-success' : 'border-border text-muted-foreground',
          )}
          title={`${o.name}${o.sources.length ? ` · ${o.sources.map(sourceText).join(', ')}` : ''}${o.picked ? '' : ' · not counted (another character is picked)'}`}
        >
          <span class={cn('grid size-4 place-items-center rounded-full font-mono text-[9px]', o.picked ? 'bg-success/20' : 'bg-muted')} aria-hidden="true">{initial(o.name)}</span>
          <span class="truncate">{o.name}</span>
          {#if scopeAll}{#each o.channels as c (c)}<ChannelBadge channel={c} variant="dot" title={`Owned on ${c}`} />{/each}{/if}
          {#if !o.picked}<span class="sr-only">(not counted)</span>{/if}
        </span>
      {/if}
    {/each}
    {#if more > 0}<span class="text-muted-foreground shrink-0 font-mono text-[11px]" title={owners.slice(max).map((o) => o.name).join(', ')}>+{more}</span>{/if}
  </span>
{/if}
