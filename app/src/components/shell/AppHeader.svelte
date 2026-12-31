<script lang="ts">
  /**
   * Header (spec 9.3): title + description left; channel switcher, status pill and Apply right.
   * Why Apply is off is said in words beside the pill (game running); while a job runs its
   * progress and Stop sit next to the button. The controls stay on one right-aligned row: below
   * `lg` the description and the status pill are dropped (the sidebar says where you are, the
   * switcher marks each channel's status) and the reason Apply is off becomes its warning icon
   * (words in the tooltip and for screen readers). When the row still does not fit (a job bar in
   * a narrow window) the controls move, as one row, under the title and the job bar shrinks.
   *
   * While the game of the channel runs, Apply is not greyed out: it is the yellow "Apply when game
   * closes" toggle (spec apply-on-game-close); queued, it says "Will apply when LIVE closes" and a
   * second click cancels. An apply the app started by itself says so beside the progress.
   */
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import AlarmClockCheck from '@lucide/svelte/icons/alarm-clock-check';
  import ChannelSwitcher from './ChannelSwitcher.svelte';
  import ApplyStatusPill from './ApplyStatusPill.svelte';
  import SetupLink from '@/components/common/SetupLink.svelte';
  import ApplyButton from './ApplyButton.svelte';
  import JobProgress from '@/components/common/JobProgress.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import { TRIGGER_WORDS } from '@/lib/applyQueue';
  import { needsApply } from '@/lib/home';
  import { groupOf, titleOf, type NavItem } from '@/lib/nav';

  let { page }: { page: NavItem } = $props();
  const ch = $derived(app.channel);
  // Set up: Apply stays usable ("Apply when game closes"), so only say that the game runs.
  const why = $derived(ch?.game_running ? (ch.set_up && !app.busy ? `Game running on ${ch.channel}` : app.blocked) : null);
  /** "Apply when game closes": the game runs and something waits to be applied, or the queue waits for the exit to settle. */
  const waitMode = $derived(!!ch?.set_up && ((ch.game_running && needsApply(ch)) || app.queued));
  const auto = $derived(app.autoRun);
  // UI redesign mock: the header shows only what the open page uses. Apply (and its pill) is on the
  // pages that change what Apply writes: Home, Game text, My stuff (ship names, blueprint markers)
  // and Settings (game, UEX prices), and wherever a run or a queued one is under way. The channel
  // switch is also on the pages that read or act on one channel (game data, dev tools, devices).
  const group = $derived(groupOf(page.id));
  const applyPage = $derived(group === null || group === 'text' || group === 'mine' || page.id === 'settings');
  const channelPage = $derived(applyPage || group === 'data' || group === 'dev' || group === 'devices');
  const showApply = $derived(applyPage || app.busy || app.queued || !!auto);
</script>

<header class="flex flex-wrap items-center gap-x-4 gap-y-2 border-b px-3 py-2 sm:px-6 sm:py-3">
  <div class="flex-[1_1_0%]">
    <h1 id="page-title" class="text-h1 whitespace-nowrap">{titleOf(page)}</h1>
    <p class="text-muted-foreground max-w-[80ch] max-lg:hidden">{page.description}</p>
  </div>
  {#if ch && app.install}
    <!-- Wraps: with the sidebar wide or the window narrow the status row went off the left edge. -->
    <div class="ml-auto flex max-w-full min-w-0 flex-wrap items-center justify-end gap-x-2 gap-y-1.5">
      {#if page.id === 'home'}<SetupLink label="Setup" variant="ghost" />{/if}
      {#if channelPage}<ChannelSwitcher channels={app.channels} value={ch.channel} onchange={(c) => app.selectChannel(c)} />{/if}
      {#if applyPage}<ApplyStatusPill channel={ch} class="max-lg:hidden" />{/if}
      {#if why && showApply}
        <span id="apply-blocked" class="text-warning flex min-w-0 shrink-0 items-center gap-1 text-[12px]" title={why}><TriangleAlert class="size-3.5 shrink-0" aria-hidden="true" /><span class="max-lg:sr-only">{why}</span></span>
      {/if}
      <!-- Also for a game data read or a market data download a screen started: those do
           not set `busy` (they do not block Apply's button themselves), and ran with no bar. -->
      {#if auto}
        <!-- The channel is always in the visible words: the automatic run may write a channel
             other than the one selected (hidden older ones too). -->
        <span id="apply-auto" role="status" class="text-warning flex shrink-0 items-center gap-1 text-[12px] whitespace-nowrap" title={`Applying to ${auto.channel} automatically (${TRIGGER_WORDS[auto.trigger]})`}>
          <AlarmClockCheck class="size-3.5 shrink-0" aria-hidden="true" /><span class="sr-only">Applying to {auto.channel} automatically ({TRIGGER_WORDS[auto.trigger]})</span><span aria-hidden="true"><span class="max-lg:hidden">Automatic apply on{' '}</span>{auto.channel}<span class="max-lg:hidden">: {TRIGGER_WORDS[auto.trigger]}</span></span>
        </span>
      {/if}
      {#if app.job && (app.busy || app.job.kind === 'extract' || app.job.kind === 'uex')}
        <JobProgress job={app.job} compact class="min-w-28" />
      {/if}
      {#if !showApply}
        <!-- Nothing to apply from this page. -->
      {:else if waitMode}
        <ApplyButton
          label={app.queued ? `Will apply when ${ch.channel} closes` : 'Apply when game closes'}
          class="shrink-0 whitespace-nowrap"
          tone="warning"
          pressed={app.queued}
          ariaLabel={`Apply when ${ch.channel} closes`}
          disabled={app.busy && !app.queued}
          describedby={why ? 'apply-blocked' : undefined}
          title={app.queued ? `Queued: applies to ${ch.channel} once the game has closed. Click to cancel.` : `Apply to ${ch.channel} once the game has closed (click again to cancel)`}
          onclick={() => app.toggleQueue()}
        />
      {:else}
        <ApplyButton
          label={auto && auto.channel !== ch.channel ? `Applying to ${auto.channel}` : `Apply to ${ch.channel}`}
          class="shrink-0 whitespace-nowrap"
          busy={app.busy}
          disabled={!ch.set_up || !!app.blocked}
          describedby={why ? 'apply-blocked' : undefined}
          title={!ch.set_up ? `${ch.channel} is not set up` : (app.blocked ?? undefined)}
          onclick={() => app.requestApply()}
        />
      {/if}
    </div>
  {/if}
</header>
