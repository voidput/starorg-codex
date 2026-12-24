<script lang="ts">
  /**
   * One entry of the Backups timeline: time, a dot on the rail, and a card with what happened and
   * the backup that was made first (Restore, Delete). Details fold out under the card. Layout
   * follows the timeline's `@container/tl` width: below 48rem the time moves into the title.
   */
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import Archive from '@lucide/svelte/icons/archive';
  import History from '@lucide/svelte/icons/history';
  import Pin from '@lucide/svelte/icons/pin';
  import { Button } from '@/components/ui/button';
  import ConfirmButton from '@/components/common/ConfirmButton.svelte';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import type { BackupView, ChannelSummary } from '@/lib/contract/types';
  import type { TimelineEvent } from '@/lib/backups';
  import { BACKUP_REASON, buildText, fmtDateTime, fmtSize, sameBuild } from '@/lib/format';
  import { cn } from '@/lib/utils';

  let {
    event: e,
    channel: ch,
    time,
    open,
    last,
    internal,
    blocked,
    highlight = false,
    foreignBackup = null,
    ontoggle,
    onrestore,
    ondelete,
    onactivity,
  }: {
    event: TimelineEvent;
    channel: ChannelSummary;
    /** The time of day in words ("01:41 PM"). */
    time: string;
    open: boolean;
    /** Last entry of the whole list: the rail stops at its dot. */
    last: boolean;
    internal: boolean;
    /** Why restoring is not possible now (game running), or null. */
    blocked: string | null;
    /** The backup "Undo last apply" goes back to, while that button is hovered or focused. */
    highlight?: boolean;
    /** Id of the pinned file from another tool (its Restore opens that tool's confirm). */
    foreignBackup?: string | null;
    ontoggle: () => void;
    onrestore: (b: BackupView) => void;
    ondelete: (b: BackupView) => void;
    onactivity: () => void;
  } = $props();

  const uid = $props.id();
  const slim = $derived(e.kind === 'setup' || e.kind === 'noop');
  const b = $derived(e.backup);
  const mismatch = $derived(!!b && !sameBuild(b.build, ch.build));
  const older = $derived(!!b && ch.build.change != null && b.build.change != null && b.build.change < ch.build.change);
  const originLabel = (x: BackupView) => (x.origin === 'ours' ? 'Our file' : x.origin === 'foreign' ? `${x.foreign_tool ?? 'Another tool'}'s file` : 'No file (stock text)');
  const dot = $derived(
    e.failed
      ? 'border-destructive'
      : { apply: 'border-primary', restore: 'border-warning', remove: 'border-destructive', manual: 'border-info', setup: 'border-muted-foreground', noop: 'border-muted-foreground' }[e.kind],
  );
  const startedBy = $derived(e.by === 'hook' ? 'The launch hook' : e.by === 'you' ? 'You' : 'Not recorded');
</script>

<li class="grid grid-cols-[1.75rem_minmax(0,1fr)] @3xl/tl:grid-cols-[5.5rem_1.75rem_minmax(0,1fr)]">
  <div class="mono text-foreground/80 hidden pt-3 pr-2 text-right text-[12px] whitespace-nowrap @3xl/tl:block">{time}</div>
  <div class="relative" aria-hidden="true">
    <span class={cn('bg-border absolute left-[13px] w-0.5', last ? 'top-[-0.5rem] h-6' : '-top-2 -bottom-2')}></span>
    <span class={cn('bg-background absolute rounded-full border-2', slim ? 'top-[13px] left-[9px] size-2.5' : 'top-[13px] left-[7px] size-3.5', dot)}></span>
  </div>
  <article
    class={cn('bg-card min-w-0 rounded-lg border transition-colors', slim && 'border-dashed bg-transparent', open && 'border-primary/50')}
    aria-labelledby="{uid}-t"
  >
    <div class={cn('flex min-w-0 items-start gap-2.5', slim ? 'px-3.5 py-2' : 'px-3.5 py-2.5')}>
      <div class="min-w-0 flex-1">
        <h4 id="{uid}-t" class={cn('m-0 flex flex-wrap items-baseline gap-x-2', slim ? 'text-foreground/85 text-[12.5px] font-medium' : 'text-[13.5px] font-semibold')}>
          <span class="mono text-foreground/80 text-[11.5px] font-normal @3xl/tl:hidden">{time}</span>
          <span class={e.failed ? 'text-destructive' : ''}>{e.title}</span>
        </h4>
        {#if e.detail || e.warn}
          <p class="text-muted-foreground m-0 mt-0.5 text-[12px]">
            {#if e.detail}{e.detail}{/if}{#if e.detail && e.warn}{' · '}{/if}{#if e.warn}<span class="text-warning">{e.warn}</span>{/if}
          </p>
        {/if}
      </div>
      {#if !slim || internal}
        <Button variant="ghost" size="icon-sm" aria-expanded={open} aria-controls="{uid}-more" aria-label={open ? 'Hide details' : 'Show details'} onclick={ontoggle}>
          <ChevronDown class={cn('transition-transform', open && 'text-primary rotate-180')} aria-hidden="true" />
        </Button>
      {/if}
    </div>

    {#if b}
      <div class={cn('border-info/30 bg-info/5 mx-3.5 mb-3 flex flex-wrap items-center gap-x-2.5 gap-y-2 rounded-md border px-3 py-2 transition-shadow', highlight && 'border-warning ring-warning/25 ring-3')}>
        <span class="bg-info/15 text-info grid size-7 shrink-0 place-items-center rounded-md" aria-hidden="true"><Archive class="size-3.5" /></span>
        <div class="min-w-[12rem] flex-1">
          <div class="flex flex-wrap items-center gap-x-2 gap-y-1 text-[12.5px]">
            <span><span class="text-muted-foreground">{e.kind === 'manual' ? 'Backup' : 'Backup made first'}{' · '}</span><span class="font-semibold">{BACKUP_REASON[b.reason]}</span></span>
            {#if mismatch}<ToneBadge tone="warning" label={older ? 'Older game version' : 'Other game version'} hint="Made for game version {buildText(b.build)}" />{/if}
          </div>
          <div class="text-muted-foreground text-[12px]">
            {originLabel(b)}{' · '}game {buildText(b.build)}{#if b.size != null}{' · '}<span class="whitespace-nowrap">{fmtSize(b.size)}</span>{/if}
          </div>
        </div>
        <div class="ml-auto flex shrink-0 items-center gap-1.5">
          <Button variant="outline" size="sm" disabled={!!blocked} title={blocked ?? undefined} aria-label={`Restore the backup from ${fmtDateTime(b.created)}`} onclick={() => onrestore(b)}>
            <History aria-hidden="true" />{foreignBackup === b.id ? 'Restore it' : 'Restore'}
          </Button>
          {#if b.pinned}
            <ToneBadge tone="info" icon={Pin} label="Always kept" hint="The file from before StarOrg Codex is never deleted automatically" />
          {:else}
            <ConfirmButton size="sm" variant="ghost" confirmLabel="Delete? Click again" aria-label={`Delete the backup from ${fmtDateTime(b.created)}`} onconfirm={() => ondelete(b)}>Delete</ConfirmButton>
          {/if}
        </div>
      </div>
    {/if}

    {#if open}
      <div id="{uid}-more" class="border-t px-3.5 pt-2.5 pb-3">
        <dl class="m-0 grid grid-cols-[max-content_minmax(0,1fr)] gap-x-5 gap-y-1 text-[12.5px]">
          {#if !slim}<dt class="text-muted-foreground">Started by</dt><dd class="m-0">{startedBy}</dd>{/if}
          {#if e.restored}<dt class="text-muted-foreground">Put back</dt><dd class="m-0">{BACKUP_REASON[e.restored.reason]}, {fmtDateTime(e.restored.created)}: {originLabel(e.restored)}</dd>{/if}
          {#if b}
            <dt class="text-muted-foreground">Backup</dt><dd class="m-0">{BACKUP_REASON[b.reason]}, {fmtDateTime(b.created)}</dd>
            <dt class="text-muted-foreground">File</dt><dd class="m-0">{originLabel(b)}</dd>
            <dt class="text-muted-foreground">Made for</dt><dd class="m-0">game {buildText(b.build)}</dd>
            {#if mismatch}<dt class="text-muted-foreground">Game is now</dt><dd class="m-0">game {buildText(ch.build)}</dd>{/if}
            {#if b.size != null}<dt class="text-muted-foreground">Size</dt><dd class="m-0">{fmtSize(b.size)}</dd>{/if}
            {#if b.pinned}<dt class="text-muted-foreground">Kept</dt><dd class="m-0">Always: the file from before StarOrg Codex</dd>{/if}
            {#if internal}<dt class="text-muted-foreground">Backup id</dt><dd class="mono m-0 text-[11.5px] break-all">{b.id}</dd>{/if}
          {/if}
          {#if internal && e.log}<dt class="text-muted-foreground">Log line</dt><dd class="mono m-0 text-[11.5px] break-words">{e.log.message}</dd>{/if}
          {#if !b && !e.log && !e.restored}<dt class="text-muted-foreground">Details</dt><dd class="m-0">Nothing else was recorded.</dd>{/if}
        </dl>
        {#if e.log}
          <Button variant="link" size="sm" class="mt-1.5 h-auto px-0" onclick={onactivity}>Open Activity</Button>
        {/if}
      </div>
    {/if}
  </article>
</li>
