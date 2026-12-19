<script lang="ts">
  /**
   * Diff's right pane: the picked record's field changes. Path (dataset › table › group) with
   * links back into the tree, the record's state, name and id, copy / Open in Datasets, a field
   * filter, then one row per changed field grouped by item: A, B and the change (number delta and
   * percent). An added or removed record shows its one side only. Used only by DiffScreen.
   */
  import GitCompare from '@lucide/svelte/icons/git-compare';
  import Sheet_ from '@lucide/svelte/icons/sheet';
  import Copy from '@lucide/svelte/icons/copy';
  import X from '@lucide/svelte/icons/x';
  import Search from '@lucide/svelte/icons/search';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import { Skeleton } from '@/components/ui/skeleton';
  import Empty from '@/components/common/Empty.svelte';
  import ErrorState from '@/components/common/ErrorState.svelte';
  import { changeMatches, changeTexts, groupChanges, linksAt, titled } from '@/lib/readable';
  import { dev } from '@/lib/stores/dev.svelte';
  import { toast } from '@/lib/stores/toast.svelte';
  import { int } from '@/lib/format';
  import { cn } from '@/lib/utils';
  import type { ContractError } from '@/lib/contract/client';
  import type { DevFieldDiff, RecordState, RowLink } from '@/lib/contract/dev';
  import StateTag from './DiffStateTag.svelte';

  let {
    field,
    loading,
    error,
    dataset,
    table,
    group,
    identity,
    listLabel,
    aLabel,
    bLabel,
    showClose,
    headingEl = $bindable(null),
    oncrumb,
    onopen,
    onlink,
    onclose,
  }: {
    field: DevFieldDiff | null;
    loading: boolean;
    error: ContractError | null;
    dataset: string;
    table: string;
    group: string | null;
    identity: string | null;
    /** The name the tree shows (it tells AI variants apart; the field reply alone cannot). */
    listLabel: string | null;
    aLabel: string;
    bLabel: string;
    showClose: boolean;
    headingEl?: HTMLElement | null;
    oncrumb: (level: 'dataset' | 'table') => void;
    onopen: () => void;
    onlink: (k: RowLink) => void;
    onclose: () => void;
  } = $props();

  /** Kept while moving between records. */
  let query = $state('');
  const one = $derived(field !== null && field.state !== 'changed');
  /** An added or removed record lists the values it has (its other side is empty throughout). */
  const base = $derived(!field ? [] : one ? field.changes.filter((c) => (field!.state === 'added' ? c.new : c.old) !== null) : field.changes);
  const shown = $derived(base.filter((c) => changeMatches(c, query, dev.showIds)));
  const cols = $derived(one ? 2 : 4);
  const pct = (p: number | null) => (p === null ? '' : ` (${p > 0 ? '+' : ''}${p.toFixed(1)} %)`);
  const delta = (d: number | null, unit: string | null) => (d === null ? '' : `${d > 0 ? '+' : ''}${Number.isInteger(d) ? d : Number(d.toFixed(3))}${unit && !dev.showIds ? ` ${unit}` : ''}`);
  const sideHead = (s: RecordState) => (s === 'added' ? bLabel : aLabel);

  async function copyId(text: string) {
    try {
      await navigator.clipboard.writeText(text);
      toast('success', 'Copied the id');
    } catch {
      toast('error', 'The clipboard is not available here');
    }
  }
</script>

<div class="@container/fp flex flex-col gap-1.5 border-b px-3.5 pt-2.5 pb-2">
  <div class="text-muted-foreground flex min-w-0 flex-wrap items-center gap-1.5 text-[11.5px]">
    <button type="button" class="mono hover:text-primary rounded hover:underline" title="Show this dataset in the tree" onclick={() => oncrumb('dataset')}>{dataset}</button>
    <span aria-hidden="true">›</span>
    <button type="button" class="mono hover:text-primary rounded hover:underline" title="Show this table in the tree" onclick={() => oncrumb('table')}>{table}</button>
    {#if group}<span aria-hidden="true">›</span><span class="truncate">{group}</span>{/if}
    {#if identity}<span class="ml-auto whitespace-nowrap">matched by <span class="mono">{identity}</span></span>{/if}
  </div>
  {#if field}
    {@const t = titled(field.id, listLabel ?? field.label, dev.showIds)}
    <div class="flex min-w-0 items-center gap-2">
      <StateTag state={field.state} />
      <h2 bind:this={headingEl} tabindex="-1" class="flex min-w-0 items-baseline gap-2 outline-none" title={t.secondary ? `${t.primary}\n${field.id}` : field.id}>
        <span class={cn('truncate text-[15px] font-bold', !t.secondary && 'mono text-[13px]')}>{t.primary}</span>
        {#if t.secondary}<span class="text-muted-foreground mono min-w-0 truncate text-[11.5px] font-normal">{t.secondary}</span>{/if}
      </h2>
      <span class="ml-auto flex shrink-0 items-center gap-1.5">
        <Button variant="outline" size="icon-sm" aria-label="Copy id {field.id}" title="Copy the id" onclick={() => void copyId(field!.id)}><Copy aria-hidden="true" /></Button>
        <Button variant="outline" size="sm" aria-label="Open in Datasets" title="This record's full row, in Datasets" onclick={onopen}><Sheet_ aria-hidden="true" /><span class="hidden @lg/fp:inline">Open in Datasets</span></Button>
        {#if showClose}<Button variant="outline" size="icon-sm" aria-label="Close" title="Close (Esc)" onclick={onclose}><X aria-hidden="true" /></Button>{/if}
      </span>
    </div>
    <div class="flex items-center gap-2">
      <div class="relative max-w-[340px] min-w-0 flex-1">
        <Search class="text-muted-foreground pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2" aria-hidden="true" />
        <Input type="search" aria-label="Filter changed fields" placeholder="Filter fields: shield, dps, speed" class="h-7 pl-8 text-[12px]" bind:value={query} onkeydown={(e: KeyboardEvent) => e.key === 'Escape' && query && ((query = ''), e.stopPropagation())} />
      </div>
      <span class="text-muted-foreground ml-auto text-[12px] whitespace-nowrap">{query.trim() ? `${int(shown.length)} of ` : ''}{int(base.length)} {base.length === 1 ? 'field' : 'fields'}</span>
    </div>
  {:else if showClose}
    <div class="flex justify-end"><Button variant="outline" size="icon-sm" aria-label="Close" title="Close (Esc)" onclick={onclose}><X aria-hidden="true" /></Button></div>
  {/if}
</div>

{#if error}
  <div class="p-3"><ErrorState title="Could not read this record's changes" {error} /></div>
{:else if !field}
  {#if loading}
    <div class="grid gap-2 p-3">{#each { length: 5 } as _, i (i)}<Skeleton class="h-7 w-full" />{/each}</div>
  {:else}
    <Empty class="px-4 text-[12.5px]">Pick a changed record on the left to see each field in {aLabel} and {bLabel}.</Empty>
  {/if}
{:else}
  {#if one}
    <p class={cn('mx-3.5 mt-2.5 mb-0 rounded-md border px-2.5 py-1.5 text-[12px]', field.state === 'added' ? 'border-success/30 bg-success/10' : 'border-destructive/30 bg-destructive/10')}>
      {field.state === 'added' ? `This record is new in ${bLabel}. Its values:` : `This record is gone in ${bLabel}. Its last values in ${aLabel}:`}
    </p>
  {/if}
  <div class="min-h-0 flex-1 overflow-auto" data-stop tabindex="-1">
    <table class="w-full border-collapse text-[12.5px]">
      <thead class="text-muted-foreground bg-card sticky top-0 z-[1] text-left text-[11.5px] shadow-[inset_0_-1px_0_var(--border)]">
        <tr>
          <th scope="col" class="px-3.5 py-1.5 font-medium">Field</th>
          {#if one}
            <th scope="col" class="px-3.5 py-1.5 font-medium">{sideHead(field.state)}</th>
          {:else}
            <th scope="col" class="px-3.5 py-1.5 font-medium">{aLabel}</th>
            <th scope="col" class="px-3.5 py-1.5 font-medium">{bLabel}</th>
            <th scope="col" class="px-3.5 py-1.5 font-medium">Change</th>
          {/if}
        </tr>
      </thead>
      {#if !shown.length}
        <tbody>
          {#if base.length}
            <Empty colspan={cols} class="px-3 text-[12px]">
              No changed field matches “{query.trim()}”.
              {#snippet action()}<Button variant="outline" size="sm" onclick={() => (query = '')}>Clear filter</Button>{/snippet}
            </Empty>
          {:else}
            <Empty colspan={cols} class="px-3 text-[12px]">No field differs (only envelope fields like _extracted, which never count).</Empty>
          {/if}
        </tbody>
      {/if}
      {#each groupChanges(shown) as g, gi (gi)}
        <tbody>
          {#if g.group && !dev.showIds}
            <tr class="bg-muted/40 border-t border-border/60"><th colspan={cols} scope="rowgroup" class="px-3.5 py-1 text-left text-[11.5px] font-semibold">{g.group}</th></tr>
          {/if}
          {#each g.items as c (c.path)}
            {@const [o, n] = changeTexts(c, dev.showIds)}
            {@const path = !dev.showIds && c.path_label ? c.path_label : c.path}
            <tr class="border-t border-border/60 align-top">
              <td class="px-3.5 py-1.5 break-words" title={c.path}>
                <span class={cn(path === c.path && 'mono text-[12px]')}>{path}</span>
                {#each linksAt(field.row_links, c.path) as k (k.table + '/' + k.row)}
                  <button
                    type="button"
                    class="text-primary hover:bg-accent/60 ml-1.5 inline-flex items-center gap-0.5 rounded px-1 align-baseline text-[11px] whitespace-nowrap"
                    title={`${k.title ?? k.value} (${k.table})\n${k.diff_id !== null ? 'Changed too: open its changes' : 'Same on both sides: open its row in Datasets'}`}
                    aria-label={`Open ${k.title ?? k.value} in ${k.table}`}
                    onclick={() => onlink(k)}
                  >
                    {#if k.diff_id !== null}<GitCompare class="size-3" aria-hidden="true" />{:else}<Sheet_ class="size-3" aria-hidden="true" />{/if}{k.table}
                  </button>
                {/each}
                {#if path !== c.path}<span class="text-muted-foreground mono block text-[10.5px] break-all">{c.path}</span>{/if}
              </td>
              {#if one}
                {@const v = field.state === 'added' ? n : o}
                <td class="px-3.5 py-1.5 break-words" title={v.title}>
                  <span class={cn(v.raw && 'mono text-[12px]')}>{v.primary}</span>{#if v.enhanced}<span class="text-primary ml-1 text-[10px] font-semibold uppercase">enh</span>{/if}
                  {#if v.secondary}<span class="text-muted-foreground mono block text-[10.5px]">{v.secondary}</span>{/if}
                </td>
              {:else}
                <td class="text-destructive px-3.5 py-1.5 break-words" title={o.title}>
                  <span class={cn(o.raw && 'mono text-[12px]')}>{o.primary}</span>{#if o.enhanced}<span class="text-primary ml-1 text-[10px] font-semibold uppercase">enh</span>{/if}
                  {#if o.secondary}<span class="text-muted-foreground mono block text-[10.5px]">{o.secondary}</span>{/if}
                </td>
                <td class="text-success px-3.5 py-1.5 break-words" title={n.title}>
                  <span class={cn(n.raw && 'mono text-[12px]')}>{n.primary}</span>{#if n.enhanced}<span class="text-primary ml-1 text-[10px] font-semibold uppercase">enh</span>{/if}
                  {#if n.secondary}<span class="text-muted-foreground mono block text-[10.5px]">{n.secondary}</span>{/if}
                </td>
                <td class="mono text-muted-foreground px-3.5 py-1.5 text-[12px] whitespace-nowrap">{delta(c.delta, c.unit)}{pct(c.percent)}</td>
              {/if}
            </tr>
          {/each}
        </tbody>
      {/each}
    </table>
  </div>
{/if}
