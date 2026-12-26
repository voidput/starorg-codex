<script lang="ts">
  /**
   * Home's status card of the current channel: name and state, the "what to do now" box, the
   * facts (builds, last apply, game files), the install folder behind a disclosure, and the two
   * outline actions (Preview, Remove). The one filled Apply stays in the header.
   */
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import Copy from '@lucide/svelte/icons/copy';
  import FlaskConical from '@lucide/svelte/icons/flask-conical';
  import Eraser from '@lucide/svelte/icons/eraser';
  import { Button } from '@/components/ui/button';
  import ChannelBadge from '@/components/common/ChannelBadge.svelte';
  import PathText from '@/components/common/PathText.svelte';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import ApplyStatusPill from '@/components/shell/ApplyStatusPill.svelte';
  import ActionBox from './ActionBox.svelte';
  import type { ChannelSummary } from '@/lib/contract/types';
  import { appliedBadge, homeBoxes, type BoxAction } from '@/lib/home';
  import { buildText, fmtDateTime, fmtMs, int, statusView } from '@/lib/format';
  import { toast } from '@/lib/stores/toast.svelte';

  let {
    ch,
    root,
    blocked = null,
    queued = false,
    internal = false,
    onaction,
    onpreview,
    onremove,
    onactivity,
  }: {
    ch: ChannelSummary;
    root: string;
    blocked?: string | null;
    /** "Apply when game closes" is queued for this channel. */
    queued?: boolean;
    internal?: boolean;
    onaction: (a: BoxAction) => void;
    onpreview: () => void;
    onremove: () => void;
    onactivity: () => void;
  } = $props();

  const s = $derived(statusView(ch.status, ch.set_up));
  const boxes = $derived(homeBoxes(ch, queued));
  const badge = $derived(appliedBadge(ch));
  const fullBuild = (b: ChannelSummary['build']) => [b.branch, b.version, b.change].filter((x) => x != null).join(' · ');

  async function copyPath() {
    try {
      await navigator.clipboard.writeText(root);
      toast('success', 'Folder copied');
    } catch {
      toast('error', 'Copy failed', 'The clipboard is not available.');
    }
  }
</script>

<article class="bg-card chamfer-md chamfer-edge shadow-glow-sm relative border" aria-labelledby="status-title">
  <div class="flex flex-wrap items-start justify-between gap-3 px-5 pt-4 pb-4">
    <div class="min-w-0">
      <div class="eyebrow text-muted-foreground">Channel status</div>
      <h2 id="status-title" class="mt-1 flex items-center gap-2 text-[18px] font-semibold"><ChannelBadge channel={ch.channel} variant="swatch" />{ch.channel}</h2>
      <p class="text-muted-foreground text-[13px]">{s.hint}</p>
    </div>
    <ApplyStatusPill channel={ch} />
  </div>

  <ActionBox {boxes} {blocked} {internal} {onaction} class="mx-5 mb-4" />

  <dl class="grid grid-cols-[max-content_minmax(0,1fr)] items-center gap-x-6 gap-y-2 border-t px-5 py-4">
    <dt class="text-muted-foreground">Game build</dt>
    <dd class="mono">{buildText(ch.build)}</dd>
    <dt class="text-muted-foreground">Applied build</dt>
    <dd class="flex flex-wrap items-center gap-x-2 gap-y-1">
      {#if ch.applied_build}
        <span class="mono">{buildText(ch.applied_build)}</span>
        {#if badge}<ToneBadge tone={badge.tone} label={badge.label} hint={badge.hint} />{/if}
      {:else}
        <span class="text-muted-foreground">Nothing of ours is in place</span>
      {/if}
    </dd>
    <dt class="text-muted-foreground">Last apply</dt>
    <dd>
      {#if ch.last_apply}
        {fmtDateTime(ch.last_apply.time)}{' · '}{int(ch.last_apply.changed)} strings{' · '}{fmtMs(ch.last_apply.duration_ms)}
        {#if ch.last_apply.warnings}{' · '}<button type="button" class="text-warning decoration-warning/45 rounded-sm underline underline-offset-2 hover:decoration-warning" onclick={onactivity}>{ch.last_apply.warnings} warning{ch.last_apply.warnings === 1 ? '' : 's'}</button>{/if}
        {#if ch.last_apply.dropped}{' · '}<span class="text-warning" title="Your edits that broke a game text rule were left out">{int(ch.last_apply.dropped)} edit{ch.last_apply.dropped === 1 ? '' : 's'} left out</span>{/if}
      {:else}
        <span class="text-muted-foreground">Never</span>
      {/if}
    </dd>
    <dt class="text-muted-foreground">Game files updated</dt>
    <dd>{fmtDateTime(ch.p4k_time)}</dd>
  </dl>

  <details class="group border-t px-5 py-2.5">
    <summary class="text-muted-foreground hover:text-foreground flex w-fit cursor-pointer list-none items-center gap-1.5 rounded-sm text-[12.5px] [&::-webkit-details-marker]:hidden">
      <ChevronRight class="size-3.5 transition-transform group-open:rotate-90 motion-reduce:transition-none" aria-hidden="true" />Install location
    </summary>
    <div class="bg-background mt-2 flex items-start gap-2 rounded-md border px-2.5 py-2">
      <PathText path={root} class="flex-1 text-[12px] leading-relaxed" />
      <Button variant="ghost" size="icon-sm" class="shrink-0" title="Copy folder" aria-label="Copy folder" onclick={copyPath}><Copy aria-hidden="true" /></Button>
    </div>
    {#if internal}
      <p class="text-muted-foreground mt-1.5 text-[11.5px]">Game build id: <span class="mono">{fullBuild(ch.build)}</span>{#if ch.applied_build}{' · '}applied: <span class="mono">{fullBuild(ch.applied_build)}</span>{/if}</p>
    {/if}
  </details>

  {#if ch.set_up}
    <div class="flex flex-wrap items-center gap-2 border-t px-5 py-3">
      <Button variant="outline" size="sm" disabled={!!blocked} title={blocked ?? undefined} onclick={onpreview}><FlaskConical aria-hidden="true" /> Preview changes</Button>
      {#if ch.status.state !== 'not-applied'}
        <Button variant="outline" size="sm" disabled={!!blocked} title={blocked ?? undefined} onclick={onremove}><Eraser aria-hidden="true" /> Remove changes</Button>
      {/if}
      <span class="text-muted-foreground ml-auto text-[12px]">A backup of the game file is kept in Backups</span>
    </div>
  {/if}
</article>
