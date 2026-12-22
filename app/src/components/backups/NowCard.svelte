<script lang="ts">
  /**
   * Top of the Backups timeline: what is on the channel now, with "Undo last apply" and
   * "Remove StarOrg changes" (both open the same confirm dialogs as before). A disabled action
   * says why in one muted line, since a disabled button shows no tooltip.
   */
  import Undo2 from '@lucide/svelte/icons/undo-2';
  import Eraser from '@lucide/svelte/icons/eraser';
  import { Button } from '@/components/ui/button';
  import type { BackupView, ChannelSummary, RestoreOffers } from '@/lib/contract/types';
  import { buildText, fmtDateTime, statusView } from '@/lib/format';
  import { cn } from '@/lib/utils';

  let {
    channel: ch,
    offers: o,
    undoBackup,
    blocked,
    queued = false,
    onundo,
    onremove,
    onundohover,
  }: {
    channel: ChannelSummary;
    offers: RestoreOffers;
    undoBackup: BackupView | null;
    blocked: string | null;
    /** "Apply when game closes" is queued (the header's toggle): said under the title. */
    queued?: boolean;
    onundo: () => void;
    onremove: () => void;
    /** Hover or focus on Undo: the timeline marks the backup it goes back to. */
    onundohover: (on: boolean) => void;
  } = $props();

  const s = $derived(statusView(ch.status, ch.set_up));
  const view = $derived.by(() => {
    const st = ch.status;
    const when = ch.last_apply ? `Applied ${fmtDateTime(ch.last_apply.time)}` : null;
    const build = `game ${buildText(ch.applied_build ?? ch.build)}`;
    switch (st.state) {
      case 'applied':
        return { title: 'StarOrg text is in the game', line: when ? `${when} · ${build}` : build };
      case 'stale':
        return { title: s.label === 'Game updated' ? 'Game updated: re-apply needed' : 'Re-apply needed', line: s.hint };
      case 'changed-by-another-tool':
        return { title: `${st.tool ?? 'Another tool'}'s text is in the game`, line: 'StarOrg changes are not in place. Remove backs that file up first.' };
      case 'not-applied':
        return { title: 'Stock game text', line: 'StarOrg changes are not in the game.' };
    }
  });
  const tone = $derived(s.tone === 'success' ? 'success' : s.tone === 'warning' ? 'warning' : 'muted');
  const why = $derived.by(() => {
    const out: string[] = [];
    if (!o.undo_last_apply && ch.status.state !== 'not-applied') out.push('Undo: no earlier apply of this game version to go back to.');
    return out.join(' ');
  });
</script>

<div class="grid grid-cols-[1.75rem_minmax(0,1fr)] @3xl/tl:grid-cols-[5.5rem_1.75rem_minmax(0,1fr)]">
  <div class="hidden @3xl/tl:block"></div>
  <div class="relative" aria-hidden="true">
    <span class="bg-border absolute top-1/2 -bottom-2 left-[13px] w-0.5"></span>
    <span
      class={cn(
        'absolute top-1/2 left-[6px] size-4 -translate-y-1/2 rounded-full',
        tone === 'success' && 'bg-success ring-success/20 ring-4',
        tone === 'warning' && 'bg-warning ring-warning/20 ring-4',
        tone === 'muted' && 'bg-muted-foreground',
      )}
    ></span>
  </div>
  <section
    aria-labelledby="now-title"
    class={cn(
      'bg-card min-w-0 rounded-lg border',
      tone === 'success' && 'border-success/40 bg-[linear-gradient(90deg,color-mix(in_oklab,var(--success)_7%,var(--card)),var(--card)_60%)]',
      tone === 'warning' && 'border-warning/40 bg-[linear-gradient(90deg,color-mix(in_oklab,var(--warning)_7%,var(--card)),var(--card)_60%)]',
      tone === 'muted' && 'border-input',
    )}
  >
    <div class="flex flex-wrap items-center gap-x-4 gap-y-3 px-3.5 py-3">
      <div class="min-w-[14rem] flex-1">
        <p class={cn('eyebrow m-0', tone === 'success' ? 'text-success' : tone === 'warning' ? 'text-warning' : 'text-muted-foreground')}>On {ch.channel} now</p>
        <h3 id="now-title" class="m-0 mt-1 text-[14.5px] font-semibold">{view.title}</h3>
        <p class="text-muted-foreground m-0 text-[12px]">{view.line}</p>
        {#if queued}<p class="text-warning m-0 mt-0.5 text-[12px]" data-testid="now-queued">Apply is queued: it runs when the game on {ch.channel} has closed (cancel at the top right).</p>{/if}
      </div>
      <div class="flex flex-wrap gap-2">
        <Button
          variant="outline"
          disabled={!o.undo_last_apply || !!blocked}
          title={undoBackup ? `Goes back to the file from ${fmtDateTime(undoBackup.created)}` : undefined}
          onclick={onundo}
          onmouseenter={() => onundohover(true)}
          onmouseleave={() => onundohover(false)}
          onfocus={() => onundohover(true)}
          onblur={() => onundohover(false)}
          aria-describedby={why ? 'now-why' : undefined}
        >
          <Undo2 aria-hidden="true" /> Undo last apply
        </Button>
        <Button variant="outline" class="border-destructive/50 text-destructive hover:text-destructive" disabled={!o.remove || !!blocked} onclick={onremove}>
          <Eraser aria-hidden="true" /> Remove StarOrg changes
        </Button>
      </div>
    </div>
    {#if why}<p id="now-why" class="text-muted-foreground m-0 border-t px-3.5 py-1.5 text-[11.5px]">{why}</p>{/if}
  </section>
</div>
