<script lang="ts">
  /**
   * Home (spec 9.4): the current channel's status card with one "what to do now" box (lib/home.ts
   * picks it: game running, not set up, interrupted apply, another tool's file, game updated, build
   * not read, or nothing to do), the other channels with their one step, and Recent activity from
   * the log, and under the readings what changed this patch for your ships and blueprints
 * (PatchNewsCard). Two columns on wide windows, capped width. The one filled Apply is in the header; the
   * box's button is the same action for the state at hand.
   */
  import RemoveDialog from '@/components/common/RemoveDialog.svelte';
  import ErrorState from '@/components/common/ErrorState.svelte';
  import { Skeleton } from '@/components/ui/skeleton';
  import ActionBox from '@/components/home/ActionBox.svelte';
  import WhatsNewCard from '@/components/home/WhatsNewCard.svelte';
  import SetupOfferCard from '@/components/home/SetupOfferCard.svelte';
  import PatchNewsCard from '@/components/home/PatchNewsCard.svelte';
  import StatusCard from '@/components/home/StatusCard.svelte';
  import OtherChannels from '@/components/home/OtherChannels.svelte';
  import RecentActivity from '@/components/home/RecentActivity.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import { LOADING_BOX, NO_INSTALL_BOX, type ActivityLine, type BoxAction } from '@/lib/home';
  import { fmtDate, fmtMs, int, statusView } from '@/lib/format';

  const ch = $derived(app.channel);
  const view = $derived(ch ? statusView(ch.status, ch.set_up) : { label: '', tone: 'muted', hint: '' });
  const others = $derived(app.channels.filter((c) => c.channel !== ch?.channel));
  // Settings > Look > "Show internal names" (ids, class names, paths, raw codes).
  const internal = $derived(app.internalNames);
  let removing = $state(false);

  function onaction(a: BoxAction) {
    if (a === 'apply' || a === 'replace') app.requestApply();
    else if (a === 'setup' || a === 'find-game') app.setUpText();
    else if (a === 'backups') app.go('backups');
    else if (a === 'refresh') void app.refresh();
    else if (a === 'queue' || a === 'unqueue') app.toggleQueue();
  }
  /** Switch to another channel, then (when the switch went through) apply to it or set it up. */
  function applyTo(name: string) {
    app.selectChannel(name);
    if (app.channelName === name) app.requestApply();
  }
  function setUp(name: string) {
    app.selectChannel(name);
    if (app.channelName === name) app.setUpText();
  }
  function onlineaction(a: NonNullable<ActivityLine['action']>, channel: string | null) {
    if (a.kind === 'setup' && channel) setUp(channel);
    else if (a.kind === 'apply' && channel) applyTo(channel);
    else app.go('activity');
  }
</script>

<div class="@container">
  <WhatsNewCard />
  <SetupOfferCard />
  {#if app.loading && !app.overview}
    <div class="mx-auto grid max-w-[1240px] items-start gap-4 @min-[1060px]:grid-cols-[minmax(0,1.55fr)_minmax(320px,1fr)] @min-[1060px]:gap-5">
      <article class="bg-card chamfer-md chamfer-edge relative border p-5" aria-labelledby="home-loading" aria-busy="true">
        <h2 id="home-loading" class="sr-only">Channel status</h2>
        <ActionBox boxes={[LOADING_BOX]} onaction={() => {}} />
        <div class="mt-4 grid gap-2" aria-hidden="true"><Skeleton class="h-4 w-2/3" /><Skeleton class="h-4 w-1/2" /><Skeleton class="h-4 w-3/5" /></div>
      </article>
      <Skeleton class="h-40 w-full" />
    </div>
  {:else if app.error}
    <div class="mx-auto max-w-[1240px]">
      <ErrorState title="Could not read your game channels" error={app.error} onretry={() => app.refresh()} />
    </div>
  {:else if !app.install}
    <div class="mx-auto max-w-[760px]">
      <article class="bg-card chamfer-md chamfer-edge shadow-glow-sm relative border p-5" aria-labelledby="no-install-title">
        <div class="eyebrow text-muted-foreground">Game</div>
        <h2 id="no-install-title" class="mt-1 mb-4 text-[18px] font-semibold">Star Citizen</h2>
        <ActionBox boxes={[NO_INSTALL_BOX]} {onaction} />
      </article>
    </div>
  {:else if ch}
    <!-- UI redesign mock: the channel at a glance, as four readings. -->
    <div class="mx-auto mb-4 grid max-w-[1240px] grid-cols-2 gap-3 @min-[860px]:grid-cols-4" aria-label="{ch.channel} at a glance" role="group">
      <div class="tile bg-card chamfer-md chamfer-edge relative border" data-tone={view.tone}>
        <div class="eyebrow text-muted-foreground">Channel</div>
        <div class="tile-value">{ch.channel}</div>
        <div class="tile-note">{view.label}</div>
      </div>
      <div class="tile bg-card chamfer-md chamfer-edge relative border">
        <div class="eyebrow text-muted-foreground">Strings changed</div>
        <div class="tile-value">{ch.last_apply ? int(ch.last_apply.changed) : '—'}</div>
        <div class="tile-note">{ch.last_apply ? `in ${fmtMs(ch.last_apply.duration_ms)}` : 'Nothing applied yet'}</div>
      </div>
      <div class="tile bg-card chamfer-md chamfer-edge relative border" data-tone={ch.last_apply?.warnings ? 'warning' : undefined}>
        <div class="eyebrow text-muted-foreground">Warnings</div>
        <div class="tile-value">{ch.last_apply ? ch.last_apply.warnings : '—'}</div>
        <div class="tile-note">{ch.last_apply?.warnings ? 'See Activity' : 'None in the last apply'}</div>
      </div>
      <div class="tile bg-card chamfer-md chamfer-edge relative border">
        <div class="eyebrow text-muted-foreground">Game build</div>
        <div class="tile-value">{ch.build.version ?? '—'}</div>
        <div class="tile-note">Game files {fmtDate(ch.p4k_time)}</div>
      </div>
    </div>
    <PatchNewsCard />
    <div class="mx-auto grid max-w-[1240px] items-start gap-4 @min-[1060px]:grid-cols-[minmax(0,1.55fr)_minmax(320px,1fr)] @min-[1060px]:gap-5">
      <StatusCard
        {ch}
        root={app.install.root}
        blocked={app.blocked}
        queued={app.queued}
        {internal}
        {onaction}
        onpreview={() => app.apply(true)}
        onremove={() => (removing = true)}
        onactivity={() => app.go('activity')}
      />
      <div class="flex min-w-0 flex-col gap-4">
        {#if others.length}
          <OtherChannels {others} busy={app.busy} onswitch={(n) => app.selectChannel(n)} onapply={applyTo} onsetup={setUp} />
        {/if}
        <RecentActivity channel={ch.channel} channels={app.channels} rev={app.rev} {internal} onaction={onlineaction} onall={() => app.go('activity')} />
      </div>
    </div>
  {/if}
</div>
{#if ch}
  <RemoveDialog bind:open={removing} channel={ch} />
{/if}
