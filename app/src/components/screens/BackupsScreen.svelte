<script lang="ts">
  /**
   * Backups (spec 7.6, 9.4; UI pass C8 "timeline as the page"): what changed the game text on
   * this channel, newest first, each backup attached to the apply, restore or removal that made
   * it (lib/backups.ts joins `list_backups` with the Activity log and the channel's last apply).
   * On top, "Now" with Undo last apply and Remove StarOrg changes. Every write still goes through
   * the same confirm dialogs as before (ActionDialog / RemoveDialog); Delete stays two clicks.
   */
  import HardDriveDownload from '@lucide/svelte/icons/hard-drive-download';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import * as Alert from '@/components/ui/alert';
  import { Button } from '@/components/ui/button';
  import { Checkbox } from '@/components/ui/checkbox';
  import { Label } from '@/components/ui/label';
  import { Skeleton } from '@/components/ui/skeleton';
  import ActionDialog from '@/components/common/ActionDialog.svelte';
  import RemoveDialog from '@/components/common/RemoveDialog.svelte';
  import ErrorState from '@/components/common/ErrorState.svelte';
  import Empty from '@/components/common/Empty.svelte';
  import Segmented from '@/components/common/Segmented.svelte';
  import NowCard from '@/components/backups/NowCard.svelte';
  import TimelineEntry from '@/components/backups/TimelineEntry.svelte';
  import BackupsAside from '@/components/backups/BackupsAside.svelte';
  import { api, toContractError, type ContractError } from '@/lib/contract/client';
  import type { BackupList, BackupView, LogEntry } from '@/lib/contract/types';
  import { buildTimeline, filterTimeline, groupByDay, timelineCounts, type TimelineFilter } from '@/lib/backups';
  import { BACKUP_REASON, buildText, fmtDateTime, sameBuild } from '@/lib/format';
  import { app } from '@/lib/stores/app.svelte';
  import { toast } from '@/lib/stores/toast.svelte';

  /** Entries shown at first and added per "Show older". */
  const PAGE = 40;
  /** Day headings: label in the time column on wide timelines, before the line on narrow ones. */
  const DAY_ROW = 'flex items-center gap-2.5 pl-7 @3xl/tl:grid @3xl/tl:grid-cols-[5.5rem_1.75rem_minmax(0,1fr)] @3xl/tl:gap-0 @3xl/tl:pl-0';
  const DAY_LABEL = 'eyebrow text-muted-foreground text-[10.5px] whitespace-nowrap @3xl/tl:pr-2 @3xl/tl:text-right';
  const DAY_LINE = 'bg-border h-px flex-1 @3xl/tl:col-start-3';

  let list = $state<BackupList | null>(null);
  let log = $state.raw<LogEntry[]>([]);
  let error = $state<ContractError | null>(null);
  let dialog = $state<'remove' | 'undo' | 'foreign' | 'restore' | null>(null);
  let picked = $state<BackupView | null>(null);
  let tick = $state(0);
  let filter = $state<TimelineFilter>('all');
  let showNoop = $state(false);
  let openKeys = $state<Record<string, boolean>>({});
  let undoHover = $state(false);
  let shown = $state(PAGE);
  let heading = $state<HTMLElement | null>(null);
  const key = $derived(app.target ? `${app.target.install}/${app.target.channel}/${app.rev}/${tick}` : '');

  $effect(() => {
    if (!key || !app.target) return;
    const t = $state.snapshot(app.target);
    let stale = false;
    // The Activity log only adds detail: when it cannot be read the backups still make the timeline.
    Promise.all([api.listBackups(t), api.activity(500).catch(() => [] as LogEntry[])])
      .then(([l, a]) => {
        if (stale) return;
        list = l;
        log = a;
        error = null;
      })
      .catch((e) => !stale && (error = toContractError(e)));
    return () => (stale = true);
  });
  // A new channel starts at the top with everything shown.
  $effect(() => {
    void app.targetKey;
    filter = 'all';
    shown = PAGE;
    openKeys = {};
  });

  const ch = $derived(app.channel);
  // Settings > Look > "Show internal names" (ids, class names, paths, raw codes).
  const internal = $derived(app.internalNames);
  const mismatch = (b: BackupView) => !!ch && !sameBuild(b.build, ch.build);
  const originLabel = (b: BackupView) => (b.origin === 'ours' ? 'Our file' : b.origin === 'foreign' ? `${b.foreign_tool ?? 'Another tool'}'s file` : 'No file (stock text)');

  const events = $derived(list && ch && list.channel === ch.channel ? buildTimeline({ channel: ch.channel, backups: list.backups, log, lastApply: ch.last_apply, fmt: fmtDateTime }) : []);
  const counts = $derived(timelineCounts(events, showNoop));
  const visible = $derived(filterTimeline(events, filter, showNoop));
  const thisYear = new Date().getFullYear();
  const dayOf = (iso: string) => {
    const d = new Date(iso);
    return Number.isNaN(d.getTime()) ? iso : d.toLocaleDateString(undefined, { month: 'short', day: 'numeric', ...(d.getFullYear() === thisYear ? {} : { year: 'numeric' }) });
  };
  const timeOf = (iso: string) => {
    const d = new Date(iso);
    return Number.isNaN(d.getTime()) ? '' : d.toLocaleTimeString(undefined, { hour: '2-digit', minute: '2-digit' });
  };
  const days = $derived(groupByDay(visible.slice(0, shown), dayOf));
  const lastKey = $derived(visible.slice(0, shown).at(-1)?.key ?? null);

  const open = (d: typeof dialog, b: BackupView | null = null) => {
    picked = b;
    dialog = d;
  };
  const isOpen = (d: typeof dialog) => () => dialog === d;
  const setOpen = (d: typeof dialog) => (v: boolean) => {
    dialog = v ? d : null;
  };
  const restore = (b: BackupView) => (list?.offers.restore_foreign?.backup === b.id ? open('foreign') : open('restore', b));

  // From setup's "Restore the original": open the confirm for the pinned pre-existing file.
  $effect(() => {
    if (!list || !ch || app.restoreForeignFor !== ch.channel || list.channel !== ch.channel) return;
    app.restoreForeignFor = null;
    if (list.offers.restore_foreign) open('foreign');
    else toast('info', `No file from another tool is kept for ${ch.channel}`);
  });

  const running = $derived(ch?.game_running ? `Game running: close it to change the file on ${ch.channel}. You can still look through the timeline.` : null);
  const blocked = $derived(ch?.game_running ? 'Close the game first' : null);
  const undoBackup = $derived(list?.offers.undo_last_apply ? (list.backups.find((b) => b.id === list!.offers.undo_last_apply) ?? null) : null);

  async function doUndo() {
    const target = app.target!;
    await app.write('undo', () => api.undoLastApply(target), { inline: true, target });
    tick++;
  }
  async function doRestore(id: string, allow: boolean) {
    const target = app.target!;
    await app.write('restore', () => api.restoreBackup({ target, backup: id, allow_build_mismatch: allow }), { inline: true, target });
    tick++;
  }
  async function backupNow() {
    if (!app.target) return;
    try {
      const b = await api.backupNow(app.target);
      toast('success', 'Backed up', internal ? `${originLabel(b)} saved as ${b.id}.` : `${originLabel(b)} saved. It shows at the top of the timeline.`);
      filter = filter === 'applies' ? 'all' : filter;
      tick++;
    } catch (e) {
      toast('error', 'Backup failed', toContractError(e).message);
    }
  }
  async function copyFolder() {
    if (!list) return;
    try {
      await navigator.clipboard.writeText(list.folder);
      toast('success', 'Folder location copied', 'Paste it into your file manager to open the backups folder.');
    } catch {
      toast('error', 'Copy failed', 'The clipboard is not available.');
    }
  }
  async function del(b: BackupView) {
    if (!app.target) return;
    try {
      list = await api.deleteBackup({ target: app.target, backup: b.id });
      toast('success', 'Backup deleted', internal ? b.id : `${BACKUP_REASON[b.reason]}, ${fmtDateTime(b.created)}`);
      // The row is gone: keep focus on the page instead of the document body.
      heading?.focus();
    } catch (e) {
      toast('error', 'Not deleted', toContractError(e).message);
    }
  }
</script>

{#if error}
  <ErrorState title="Could not read the backups" {error} onretry={() => tick++} />
{:else if !list || !ch}
  <Skeleton class="h-64 w-full" />
{:else}
  {@const o = list.offers}
  <div class="@container/bk">
    <div class="grid max-w-[1400px] items-start gap-5 @5xl/bk:grid-cols-[minmax(0,1fr)_18.75rem]">
      <div class="@container/tl grid min-w-0 gap-3.5">
        {#if running}
          <Alert.Root variant="warning"><TriangleAlert aria-hidden="true" /><Alert.Description>{running}</Alert.Description></Alert.Root>
        {/if}
        <div class="flex flex-wrap items-center gap-2">
          <Segmented
            ariaLabel="Show"
            bind:value={filter}
            onchange={() => (shown = PAGE)}
            options={[
              { id: 'all', label: `Everything ${counts.all}` },
              { id: 'backups', label: `Backups ${counts.backups}`, hint: 'Only entries with a backup to go back to' },
              { id: 'applies', label: `Applies ${counts.applies}` },
            ]}
          />
          <div class="flex h-8 items-center gap-2 rounded-lg border px-2.5">
            <Checkbox id="bk-noop" bind:checked={showNoop} />
            <Label for="bk-noop" class="text-[12.5px] font-normal whitespace-nowrap">Runs that changed nothing</Label>
          </div>
          <span class="flex-1"></span>
          <Button variant="outline" onclick={backupNow}><HardDriveDownload aria-hidden="true" /> Back up now</Button>
        </div>

        <section aria-labelledby="tl-title" class="grid gap-2">
          <h2 id="tl-title" bind:this={heading} tabindex="-1" class="sr-only">Timeline of {list.channel}</h2>
          <div class={DAY_ROW}>
            <span class={DAY_LABEL}>Now</span>
            <i class={DAY_LINE} aria-hidden="true"></i>
          </div>
          <NowCard channel={ch} offers={o} {undoBackup} blocked={running} queued={app.queued} onundo={() => open('undo')} onremove={() => open('remove')} onundohover={(v) => (undoHover = v)} />

          {#if !events.length}
            <Empty class="bg-card mt-2 rounded-lg border border-dashed py-8">
              No backups yet. The first apply keeps the file that was there before, so you can always go back.
            </Empty>
          {:else if !visible.length}
            <Empty class="mt-2 rounded-lg border border-dashed py-8">
              Nothing here with this filter.
              {#snippet action()}<Button variant="outline" size="sm" onclick={() => ((filter = 'all'), (showNoop = true))}>Show everything</Button>{/snippet}
            </Empty>
          {:else}
            {#each days as g (g.day)}
              <div class="mt-2 {DAY_ROW}">
                <h3 class="m-0 {DAY_LABEL}">{g.day}</h3>
                <i class={DAY_LINE} aria-hidden="true"></i>
              </div>
              <ol class="m-0 grid list-none gap-2 p-0" aria-label={g.day}>
                {#each g.items as e (e.key)}
                  <TimelineEntry
                    event={e}
                    channel={ch}
                    time={timeOf(e.time)}
                    open={!!openKeys[e.key]}
                    last={e.key === lastKey}
                    {internal}
                    {blocked}
                    highlight={undoHover && !!e.backup && e.backup.id === o.undo_last_apply}
                    foreignBackup={o.restore_foreign?.backup ?? null}
                    ontoggle={() => (openKeys = { ...openKeys, [e.key]: !openKeys[e.key] })}
                    onrestore={restore}
                    ondelete={del}
                    onactivity={() => app.go('activity')}
                  />
                {/each}
              </ol>
            {/each}
            {#if visible.length > shown}
              <div class="grid grid-cols-[1.75rem_minmax(0,1fr)] @3xl/tl:grid-cols-[5.5rem_1.75rem_minmax(0,1fr)]">
                <Button variant="outline" size="sm" class="col-start-2 justify-self-start @3xl/tl:col-start-3" onclick={() => (shown += PAGE)}>
                  Show older ({visible.length - shown} more)
                </Button>
              </div>
            {:else if filter === 'all'}
              {@const first = visible.at(-1)}
              <p class="text-muted-foreground m-0 mt-1 pl-7 text-[12px] @3xl/tl:pl-[7.25rem]">
                {#if first && (first.kind === 'setup' || first.backup?.pinned)}Start of {list.channel}'s history in StarOrg Codex.{:else}Older entries show only through their backups: the app keeps its activity until it closes.{/if}
              </p>
            {/if}
          {/if}
        </section>
      </div>

      <BackupsAside {list} channels={app.channels} current={ch.channel} {internal} oncopy={copyFolder} />
    </div>
  </div>

  <RemoveDialog bind:open={isOpen('remove'), setOpen('remove')} channel={ch} ondone={() => tick++} />

  <ActionDialog
    bind:open={isOpen('undo'), setOpen('undo')}
    title={`Undo the last apply on ${ch.channel}?`}
    description={undoBackup ? `Puts back the file from ${fmtDateTime(undoBackup.created)}, before the last apply.` : 'Puts back the file from before the last apply.'}
    confirmLabel="Undo last apply"
    busyLabel="Restoring…"
    disabledReason={running}
    onconfirm={doUndo}
  >
    <p>{#if internal}Backup <span class="mono">{o.undo_last_apply}</span>. {/if}Settings that changed since stay changed; the channel shows “Re-apply needed”.</p>
  </ActionDialog>

  {#if o.restore_foreign}
    {@const f = o.restore_foreign}
    <ActionDialog
      bind:open={isOpen('foreign'), setOpen('foreign')}
      title="Restore the file from before StarOrg Codex?"
      description={`Puts ${f.tool ?? 'the other tool'}'s file back in place of ours.`}
      confirmLabel={`Restore ${f.tool ?? 'the old'} file`}
      busyLabel="Restoring…"
      destructive
      disabledReason={running}
      ack={f.build_mismatch ? 'I understand that text added since that build will show as raw @keys until the other tool updates it.' : null}
      onconfirm={() => doRestore(f.backup, f.build_mismatch)}
    >
      <p>Our text is backed up first. Run only one text tool per channel.</p>
      {#if f.build_mismatch}
        <dl class="grid grid-cols-[max-content_1fr] gap-x-4 gap-y-1">
          <dt class="text-muted-foreground">Made for</dt><dd>{buildText(f.made_for)}</dd>
          <dt class="text-muted-foreground">Game is now</dt><dd>{buildText(f.current)}</dd>
        </dl>
      {:else}
        <p>Made for the game version you have now, {buildText(f.current)}.</p>
      {/if}
      {#if f.build_mismatch}
        <Alert.Root variant="warning"><TriangleAlert aria-hidden="true" /><Alert.Title>Made for another game build</Alert.Title><Alert.Description>Keys the game added since then are missing from this file and show as raw @keys in game.</Alert.Description></Alert.Root>
      {/if}
    </ActionDialog>
  {/if}

  {#if picked}
    {@const b = picked}
    <ActionDialog
      bind:open={isOpen('restore'), setOpen('restore')}
      title="Restore this backup?"
      description={`${BACKUP_REASON[b.reason]}, ${fmtDateTime(b.created)}: ${originLabel(b)}.`}
      confirmLabel="Restore backup"
      busyLabel="Restoring…"
      destructive={b.origin === 'foreign'}
      disabledReason={running}
      ack={mismatch(b) ? 'I understand that this file was made for another build and new text may show as raw @keys.' : b.origin === 'foreign' ? `Put ${b.foreign_tool ?? 'the other tool'}'s file back instead of ours.` : null}
      onconfirm={() => doRestore(b.id, mismatch(b))}
    >
      {#if mismatch(b)}
        <dl class="grid grid-cols-[max-content_1fr] gap-x-4 gap-y-1">
          <dt class="text-muted-foreground">Made for</dt><dd>{buildText(b.build)}</dd>
          <dt class="text-muted-foreground">Game is now</dt><dd>{buildText(ch.build)}</dd>
        </dl>
      {:else}
        <p>Made for the game version you have now, {buildText(ch.build)}.</p>
      {/if}
      {#if mismatch(b)}
        <Alert.Root variant="warning"><TriangleAlert aria-hidden="true" /><Alert.Description>Made for another game build: keys added since then show as raw @keys.</Alert.Description></Alert.Root>
      {/if}
      <p class="text-muted-foreground text-[12px]">The file in place now is backed up first.</p>
    </ActionDialog>
  {/if}
{/if}
