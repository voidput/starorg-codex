<script lang="ts">
  /**
   * "Referenced by" for the Explorer record: the records that name it, by type then name, each
   * with the field that does. Asked for only while the card is open; the first time per build the
   * dev worker reads every record once and keeps the links until it stops.
   */
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import { Button } from '@/components/ui/button';
  import { BACKLINKS_OPEN_KEY, BACKLINKS_PAGE, fieldPath } from '@/lib/backlinks';
  import { devApi, type ReferrerPage } from '@/lib/contract/dev';
  import { toContractError } from '@/lib/contract/client';
  import type { ChannelRef } from '@/lib/contract/types';
  import { int } from '@/lib/format';
  import { guard } from '@/lib/loadstate';
  import { dev } from '@/lib/stores/dev.svelte';
  import CollapsibleCard from './CollapsibleCard.svelte';

  let { target, guid, onopen, class: className = '' }: { target: ChannelRef | null; guid: string; onopen: (guid: string) => void; class?: string } = $props();

  let open = $state(false);
  let page = $state.raw<ReferrerPage | null>(null);
  let loading = $state(false);
  let error = $state<string | null>(null);

  // A newer record (or channel) wins over a reply still on its way.
  const seq = guard();
  let live = seq.next();
  const install = $derived(target?.install ?? '');
  const channel = $derived(target?.channel ?? '');

  async function load(more: boolean) {
    const still = live;
    const had = more && page ? page.items : [];
    loading = true;
    error = null;
    try {
      const r = await devApi.referencedBy({ target: { install, channel }, what: guid, offset: had.length, limit: BACKLINKS_PAGE });
      if (still()) page = { ...r, items: [...had, ...r.items] };
    } catch (e) {
      if (still()) error = toContractError(e).message;
    } finally {
      if (still()) loading = false;
    }
  }
  $effect(() => {
    const want = open && !!install && !!channel && !!guid;
    live = seq.next();
    page = null;
    error = null;
    loading = false;
    if (want) void load(false);
    return () => seq.drop();
  });
</script>

{#if target && guid}
  <CollapsibleCard
    id="backlinks"
    title="Referenced by"
    subtitle="The records that name this one"
    storageKey={BACKLINKS_OPEN_KEY}
    defaultOpen={false}
    bind:open
    class={className}
    bodyClass="flex flex-col gap-1.5 px-3 pt-0.5 pb-2.5 text-[12px]"
  >
    {#snippet aside(isOpen: boolean)}
      {#if isOpen && page}
        <span class="text-muted-foreground ml-auto shrink-0 text-[11px] tabular-nums">{page.partial ? 'at least ' : ''}{int(page.total)}</span>
      {/if}
    {/snippet}
    {#if error}
      <p class="text-destructive m-0 text-[11.5px]" role="alert">{error}</p>
      <Button variant="outline" size="xs" class="self-start" onclick={() => void load(false)}>Try again</Button>
    {:else if page && !page.items.length}
      <p class="text-muted-foreground m-0 text-[11.5px]">No record names this one.</p>
    {:else if page}
      <ul class="m-0 flex list-none flex-col p-0">
        {#each page.items as r (r.guid)}
          {@const where = fieldPath(r.pointer)}
          <li class="border-border/60 border-b last:border-b-0">
            <button
              type="button"
              class="hover:bg-accent/60 focus-visible:ring-ring/60 flex min-h-8 w-full min-w-0 flex-col justify-center gap-0.5 rounded-sm px-1.5 py-1 text-left outline-none focus-visible:ring-2 focus-visible:ring-inset"
              title="Open {r.name}{where ? `\nNamed in: ${where}` : ''}"
              onclick={() => onopen(r.guid)}
            >
              <span class="flex min-w-0 items-baseline gap-2">
                {#if r.label && !dev.showIds}<span class="truncate">{r.label}</span>{/if}
                <span class={r.label && !dev.showIds ? 'mono text-muted-foreground truncate text-[11px]' : 'mono truncate'}>{r.name}</span>
              </span>
              <span class="text-muted-foreground truncate text-[11px]">{r.type}{where ? ` · ${where}` : ''}{r.places > 1 ? ` · ${int(r.places)} places` : ''}</span>
            </button>
          </li>
        {/each}
      </ul>
      {#if page.items.length < page.total}
        <Button variant="outline" size="xs" class="self-start" disabled={loading} onclick={() => void load(true)}>Show {int(Math.min(BACKLINKS_PAGE, page.total - page.items.length))} more of {int(page.total)}</Button>
      {/if}
      {#if page.partial}<p class="text-muted-foreground m-0 text-[11.5px]">This build has more links than the Explorer keeps, so some may be missing.</p>{/if}
    {/if}
    {#if loading}
      <p class="text-muted-foreground m-0 flex items-center gap-1.5 text-[11.5px]" role="status">
        <LoaderCircle class="size-3.5 animate-spin motion-reduce:animate-none" aria-hidden="true" />
        {page ? 'Reading more…' : 'Looking for references. The first time per build reads every record.'}
      </p>
    {/if}
  </CollapsibleCard>
{/if}
