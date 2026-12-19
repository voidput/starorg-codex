<script lang="ts">
  /** Activity (spec 9.4): the job log (applies, launch hooks, imports, syncs) with levels and filters, Copy, Export diagnostics. */
  import Info from '@lucide/svelte/icons/info';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import CircleX from '@lucide/svelte/icons/circle-x';
  import Copy from '@lucide/svelte/icons/copy';
  import RefreshCw from '@lucide/svelte/icons/refresh-cw';
  import FileDown from '@lucide/svelte/icons/file-down';
  import Search from '@lucide/svelte/icons/search';
  import Code from '@lucide/svelte/icons/code';
  import { Button } from '@/components/ui/button';
  import { Skeleton } from '@/components/ui/skeleton';
  import { Input } from '@/components/ui/input';
  import Empty from '@/components/common/Empty.svelte';
  import Segmented from '@/components/common/Segmented.svelte';
  import SelectField from '@/components/common/SelectField.svelte';
  import ErrorState from '@/components/common/ErrorState.svelte';
  import DiagnosticsDialog from '@/components/activity/DiagnosticsDialog.svelte';
  import McpPanel from '@/components/activity/McpPanel.svelte';
  import { api, toContractError, type ContractError } from '@/lib/contract/client';
  import type { JobKind, LogEntry, LogLevel } from '@/lib/contract/types';
  import { fmtDateTime, JOB_LABEL } from '@/lib/format';
  import { app } from '@/lib/stores/app.svelte';
  import { toast } from '@/lib/stores/toast.svelte';
  import { cn } from '@/lib/utils';

  let entries = $state<LogEntry[] | null>(null);
  let error = $state<ContractError | null>(null);
  let level = $state<'all' | 'warn' | 'error'>('all');
  let kind = $state<'all' | JobKind>('all');
  let diag = $state(false);
  let query = $state('');
  /** The raw log line under each message: hidden unless asked for. */
  let raw = $state(false);
  let tick = $state(0);

  $effect(() => {
    void app.rev;
    void tick;
    let stale = false;
    api
      .activity(500)
      .then((e) => !stale && ((entries = e), (error = null)))
      .catch((e) => !stale && (error = toContractError(e)));
    return () => (stale = true);
  });

  const rank: Record<LogLevel, number> = { info: 0, warn: 1, error: 2 };
  const words = $derived(query.trim().toLowerCase().split(/\s+/).filter(Boolean));
  const matches = (e: LogEntry) => {
    if (!words.length) return true;
    const hay = `${e.message} ${e.job ? JOB_LABEL[e.job] : 'App'} ${e.channel ?? ''}`.toLowerCase();
    return words.every((w) => hay.includes(w));
  };
  const all = $derived(Array.isArray(entries) ? entries : []);
  const shown = $derived(all.filter((e) => (level === 'all' || rank[e.level] >= rank[level]) && (kind === 'all' || e.job === kind) && matches(e)));
  const filtered = $derived(level !== 'all' || kind !== 'all' || words.length > 0);
  const clearFilters = () => {
    level = 'all';
    kind = 'all';
    query = '';
  };
  const kinds = $derived([
    { id: 'all' as const, label: 'All activity' },
    ...[...new Set((entries ?? []).map((e) => e.job).filter((j): j is JobKind => j !== null))].map((j) => ({ id: j, label: JOB_LABEL[j] })),
  ]);
  const lv = {
    info: { icon: Info, label: 'Info', cls: 'text-muted-foreground' },
    warn: { icon: TriangleAlert, label: 'Warning', cls: 'text-warning' },
    error: { icon: CircleX, label: 'Error', cls: 'text-destructive' },
  } as const;

  async function copy() {
    const text = shown.map((e) => `${e.time} ${e.level.toUpperCase()} ${e.job ?? '-'} ${e.channel ?? '-'} ${e.message}`).join('\n');
    try {
      await navigator.clipboard.writeText(text);
      toast('success', `Copied ${shown.length} log lines`, 'Folder names and paths are copied as they are. To share the log, use Export diagnostics.');
    } catch {
      toast('error', 'Copy failed', 'The clipboard is not available.');
    }
  }
  import { logText } from '@/lib/messages';
</script>

<div class="grid gap-3">
  <div class="flex flex-wrap items-center gap-2" role="toolbar" aria-label="Log filters">
    <div class="relative w-56 max-w-full">
      <Search class="text-muted-foreground pointer-events-none absolute top-1/2 left-2 size-3.5 -translate-y-1/2" aria-hidden="true" />
      <Input type="search" class="h-8 pl-7" placeholder="Search the log" aria-label="Search the log" bind:value={query} onkeydown={(e: KeyboardEvent) => e.key === 'Escape' && query && (e.preventDefault(), (query = ''))} />
    </div>
    <Segmented
      ariaLabel="Level"
      options={[{ id: 'all', label: 'All' }, { id: 'warn', label: 'Warnings and errors' }, { id: 'error', label: 'Errors' }]}
      value={level}
      onchange={(v) => (level = v as typeof level)}
    />
    <SelectField ariaLabel="Job" options={kinds} value={kind} onchange={(v) => (kind = v)} class="min-w-36" />
    {#if entries?.length}<span class="text-muted-foreground text-[12px] whitespace-nowrap" aria-live="polite">{filtered ? `${shown.length} of ${all.length}` : `${all.length} entries`}</span>{/if}
    <div class="ml-auto flex shrink-0 items-center gap-2">
      <Button variant="ghost" size="sm" aria-pressed={raw} title="Show the raw log line under each message" onclick={() => (raw = !raw)}><Code aria-hidden="true" /> {raw ? 'Hide raw lines' : 'Raw lines'}</Button>
      <Button variant="ghost" size="sm" onclick={() => tick++}><RefreshCw aria-hidden="true" /> Refresh</Button>
      <Button variant="outline" size="sm" disabled={!shown.length} onclick={copy}><Copy aria-hidden="true" /> Copy log</Button>
      <Button variant="outline" size="sm" onclick={() => (diag = true)}><FileDown aria-hidden="true" /> Export diagnostics</Button>
    </div>
  </div>
  <McpPanel {tick} />
  {#if error}
    <ErrorState title="Could not read the log" {error} onretry={() => tick++} />
  {:else if !entries}
    <Skeleton class="h-64 w-full" />
  {:else if !shown.length}
    {#if entries.length}
      <Empty class="bg-card rounded-lg border py-10">
        Nothing matches these filters.
        {#snippet action()}<Button variant="outline" size="sm" onclick={clearFilters}>Clear filters</Button>{/snippet}
      </Empty>
    {:else}
      <Empty class="bg-card rounded-lg border py-10">Nothing has happened yet. Applies, launch hooks and imports show here.</Empty>
    {/if}
  {:else}
    <ol class="bg-card divide-y rounded-lg border" aria-label="Log, newest first">
      {#each shown as e (e.id)}
        {@const l = lv[e.level]}
        {@const m = logText(e.message)}
        <li class="grid grid-cols-[176px_96px_minmax(0,1fr)] items-start gap-3 px-4 py-2 max-md:grid-cols-[auto_minmax(0,1fr)] max-md:gap-y-1 max-md:px-3 lg:grid-cols-[176px_84px_164px_minmax(0,1fr)]">
          <time class="mono text-muted-foreground text-[12px]" datetime={e.time}>{fmtDateTime(e.time)}</time>
          {#if e.level === 'info'}
            <span class="sr-only">{l.label}</span><span aria-hidden="true"></span>
          {:else}
            <span class={cn('inline-flex items-center gap-1 text-[12px] font-medium', l.cls)}><l.icon class="size-3.5" aria-hidden="true" />{l.label}</span>
          {/if}
          <span class="text-muted-foreground hidden text-[12px] lg:block">{e.job ? JOB_LABEL[e.job] : 'App'}{e.channel ? ` · ${e.channel}` : ''}</span>
          <span class="min-w-0 break-words max-md:col-span-2">
            <span class="text-muted-foreground text-[12px] lg:hidden">{e.job ? JOB_LABEL[e.job] : 'App'}{e.channel ? ` · ${e.channel}` : ''}{' — '}</span>{m.text}
            {#if raw && m.raw}<span class="mono text-muted-foreground block text-[11.5px]">{m.raw}</span>{/if}
          </span>
        </li>
      {/each}
    </ol>
  {/if}
</div>

<DiagnosticsDialog bind:open={diag} />
