<script lang="ts" module>
  import type { StatusTone } from '@/lib/format';
  import type { TelemetryToggle } from '@/lib/display';

  /** What the shell's bar shows: the link badge, channel, "Now" word and short place. */
  export interface ShellBar {
    link: { tone: StatusTone; label: string } | null;
    channel: string | null;
    now: string | null;
    place: string | null;
    /** Start / Stop telemetry (`canStart` only: the display window's bar; null for none). */
    toggle: TelemetryToggle;
    /** Run the toggle: the cockpit's Start, or Stop for both windows. */
    ontoggle: () => void;
  }
</script>

<script lang="ts">
  /**
   * The telemetry display's pages and the state around them, shared by the display window
   * (DisplayApp.svelte) and the LAN view's paired page (RemoteApp.svelte): the telemetry view,
   * the Cockpit / Missions / Session pages, the "off" and "no channel" screens, and the touch
   * rules. The caller draws the bar (`bar` gets what it shows) and owns the window controls.
   *
   * - `join`: the display window: follow the stream the main window runs and the channel it
   *   switches to, and start the chosen channel itself when it opens with no stream (or a
   *   channel turns up later), once per channel (`displayStartStep`): a Stop in either window
   *   keeps it stopped, a replay is never interrupted. A paired device never starts or joins
   *   anything.
   * - `canStart`: the cockpit's Start, shown while the stream does not read; false (a paired
   *   device) also leaves out the dialling notes and the passphrase field.
   * - `hero`: changes the cockpit's standby (the paired page: no button, no setup steps).
   * - `where`: how to reach the settings named in the "off" screens.
   * - `above`: drawn between the bar and the pages (the paired page's alert banners).
   * - `extra`: shown instead of the pages while set (the paired page's Actions and "This
   *   device"); the telemetry view and the bar stay as they are.
   * - `below`: pinned under the pages (the quick bar), shown while the pages are and `belowOn`
   *   (false on the Actions page, which holds every button of the bar already).
   * - `actions`: the display window's Actions page (ActionsPad.svelte), last in the swipe strip
   *   while set; `pages` is the order the bar shows (pagesFor).
   * - `buttons`: the cockpit's elements press their game actions (the display window: "Cockpit
   *   buttons"; a paired device: while the PC lets it press). `lost`: the page lost its PC (a
   *   paired device): the cockpit reads as stale, as it does with no new frame for 3 s.
   * - The cockpit's standby draws the PC app to game link (lib/linkDiagram.ts) by the page phase;
   *   on a paired device (`canStart` false) also by the PC's `lanNote`; none while `lost` (the
   *   page's reconnect banner draws it then).
   */
  import { untrack, type Snippet } from 'svelte';
  import Gauge from '@lucide/svelte/icons/gauge';
  import Toaster from '@/components/shell/Toaster.svelte';
  import Cockpit from '@/components/telemetry/Cockpit.svelte';
  import MissionsPanel from '@/components/telemetry/MissionsPanel.svelte';
  import SessionPanel from '@/components/telemetry/SessionPanel.svelte';
  import ServerPanel from '@/components/telemetry/ServerPanel.svelte';
  import DisplayPages from '@/components/telemetry/display/DisplayPages.svelte';
  import { DISPLAY_PAGES, displayStartStep, joinStep, telemetryToggle, type DisplayPage } from '@/lib/display';
  import { placeText, type StatusHero } from '@/lib/telemetry';
  import { linkDiagram } from '@/lib/linkDiagram';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import { controls } from '@/lib/stores/controls.svelte';
  import { createTelemetryView } from '@/lib/stores/telemetryView.svelte';

  let {
    page,
    onpage,
    bar,
    join = false,
    canStart = true,
    hero = (h) => h,
    where = 'in the main window',
    above = null,
    extra = null,
    actions = null,
    below = null,
    belowOn = true,
    pages = DISPLAY_PAGES,
    buttons = false,
    lost = false,
    lanNote = null,
  }: {
    page: DisplayPage;
    onpage: (p: DisplayPage) => void;
    bar: Snippet<[ShellBar]>;
    join?: boolean;
    canStart?: boolean;
    hero?: (h: StatusHero | null) => StatusHero | null;
    where?: string;
    above?: Snippet | null;
    extra?: Snippet | null;
    actions?: Snippet | null;
    below?: Snippet | null;
    belowOn?: boolean;
    pages?: readonly DisplayPage[];
    buttons?: boolean;
    lost?: boolean;
    /** The PC's reason for not streaming to a paired device (`lan_note`). */
    lanNote?: string | null;
  } = $props();

  const v = createTelemetryView({ autoStart: false, missionsPollMs: () => (page === 'session' ? 2000 : 5000) });
  const st = $derived(v.st);
  const frame = $derived(v.frame);

  // Join the stream the main window runs, and the channel it switches to; a primitive key, so
  // a Stop in the main window (no stream) never starts one here.
  const streamKey = $derived(st?.streaming ? `${st.streaming.install}/${st.streaming.channel}` : '');
  let joined = '';
  $effect(() => {
    void streamKey;
    if (!join) return;
    untrack(() => {
      const step = joinStep(joined, st?.streaming);
      joined = step.joined;
      if (step.join) void telemetry.start(step.join);
    });
  });

  // Opened alone (the main window on another page, or in the tray): start the chosen channel
  // and hold it, as the Live screen does when it opens. Primitives only, once per channel, so a
  // Stop in either window never starts it again; never during a replay.
  const enabledNow = $derived(!!st?.settings.enabled);
  const replayNow = $derived(!!v.replay);
  const targetNow = $derived(v.targetKey);
  let started = '';
  $effect(() => {
    const o = { canStart: join && canStart, enabled: enabledNow, target: targetNow, replay: replayNow };
    untrack(() => {
      const step = displayStartStep({ ...o, streaming: streamKey, started });
      started = step.started;
      const t = v.target;
      if (step.start && t) {
        // Its own start is its join: the stream it answers with is not joined (restarted) again.
        joined = step.started;
        void telemetry.start({ install: t.install, channel: t.channel });
      }
    });
  });

  // The Session page's Server card counts visits from the saved shard history.
  const sessionsRev = $derived(telemetry.gamelog?.sessions_rev ?? null);
  $effect(() => {
    if (page === 'session' && v.missionsOn && v.sessionsOn) telemetry.sessionsChanged(sessionsRev);
  });

  const link = $derived(v.replay ? { tone: 'info' as const, label: 'Replay' } : st ? { tone: v.view.tone, label: v.view.label } : null);
  const shortPlace = $derived(placeText(frame?.snapshot.place ?? null)?.short ?? v.where);

  /** No context menu on a long press (or a right click): nothing here offers one. */
  const noMenu = (e: Event) => e.preventDefault();

  // The bar's Start / Stop telemetry: only where the cockpit can start (the display window).
  const toggle = $derived(canStart ? telemetryToggle({ enabled: !!st?.settings.enabled && v.offered.length > 0, streaming: !!st?.streaming, replay: !!v.replay, starting: telemetry.starting, canStart: !!v.target, offersStart: v.hero?.action === 'start' }) : null);
  function ontoggle() {
    if (!toggle || toggle.disabled) return;
    if (toggle.kind === 'stop') void telemetry.stop();
    else void v.startFresh();
  }
  const shown = $derived(actions ? pages : pages.filter((p) => p !== 'actions'));
  /** The figures are old: the PC is gone, the link dropped, or no new frame for 3 s. */
  const stale = $derived(!v.replay && !!frame && (lost || telemetry.link.state !== 'connected' || telemetry.frameStale || !!controls.states?.stale));

  // Lost (a paired device): the reconnect banner draws the link, not the standby again.
  // The USER.cfg line missing: as the hero (lib/telemetry.ts statusHero), unknown is not missing.
  const lineMissing = $derived(!!v.target && v.target.telemetry_line.state !== 'set');
  const diagram = $derived(lost ? null : linkDiagram({ phase: v.phase, device: !canStart, note: lanNote, lineMissing }));

  const offLine = $derived(
    !v.gamelogOn
      ? `Read Game.log events is off. Turn it on, then Missions, ${where}: Settings > Add-ons > Live telemetry > Data and recording.`
      : `Missions is off. Turn it on ${where}: Settings > Add-ons > Live telemetry > Data and recording.`,
  );
</script>

{#snippet off(text: string)}
  <p class="bg-card text-muted-foreground rounded-xl border border-dashed px-4 py-6 text-[14px]">{text}</p>
{/snippet}

{#snippet cockpitPage()}
  {#if v.replay}<p class="text-info mb-2 text-[13px]">Replaying a recording from this computer. The game is not read.</p>{/if}
  <Cockpit layout="strip" {buttons} replay={!!v.replay} {stale} {frame} context={v.replay ? null : telemetry.context} hero={hero(v.hero)} where={v.where} starting={telemetry.starting} canStart={canStart && !!v.target} dialNotes={canStart} onstart={() => void v.startFresh()} away={v.away} arena={v.arena} {diagram} injuries={v.replay ? null : (telemetry.gamelog?.signals?.injuries ?? null)} />
{/snippet}

{#snippet missionsPage()}
  {#if v.missionsOn}
    <MissionsPanel wide bind:historyRev={v.missionsRev} bind:openCount={v.openContracts} />
  {:else}
    {@render off(offLine)}
  {/if}
{/snippet}

{#snippet sessionPage()}
  {#if v.missionsOn}
    <div class="grid items-start gap-3 @min-[860px]/tele:grid-cols-2">
      <SessionPanel wide view={v.missionsView} loaded={v.missionsLoaded} />
      <ServerPanel view={v.missionsView} log={telemetry.gamelog} stints={v.sessionsOn ? (telemetry.sessions?.items ?? null) : null} framePlace={!!frame?.snapshot.place?.name} now={v.missionsAt} perf={v.perfNow} perfNote={v.perfNote} />
    </div>
  {:else}
    {@render off(offLine)}
  {/if}
{/snippet}

<div class={['td-root bg-background text-foreground flex h-full flex-col', below && belowOn && 'td-with-bar']} oncontextmenu={noMenu} role="presentation">
  {@render bar({ link, channel: v.target?.channel ?? null, now: v.gameContext?.word ?? null, place: shortPlace, toggle, ontoggle })}
  {#if above}{@render above()}{/if}
  <main class="min-h-0 flex-1" aria-label="Cockpit display">
    {#if extra}
      <div class="h-full overflow-y-auto">{@render extra()}</div>
    {:else if !st}
      <p class="text-muted-foreground p-4 text-[14px]" role="status">Reading the live telemetry state…</p>
    {:else if !st.settings.enabled || v.offered.length === 0}
      <div class="grid h-full place-items-center p-4">
        <div class="grid max-w-[60ch] justify-items-center gap-2 text-center">
          <Gauge class="text-muted-foreground size-8" aria-hidden="true" />
          <h1 class="text-[20px] font-semibold">{!st.settings.enabled ? 'Live telemetry is off' : 'No 5.0 channel'}</h1>
          <p class="text-muted-foreground text-[14px]">
            {!st.settings.enabled ? `Turn it on ${where}: Settings > Add-ons > Live telemetry.` : 'None of your channels runs game version 5.0 or newer yet. Live telemetry is offered for those only.'}
          </p>
        </div>
      </div>
    {:else}
      <DisplayPages {page} {onpage} order={shown} pages={{ cockpit: cockpitPage, missions: missionsPage, session: sessionPage, actions: actions ?? cockpitPage }} />
    {/if}
  </main>
  {#if below && belowOn && st?.settings.enabled && v.offered.length > 0}{@render below()}{/if}
  <Toaster />
</div>

<style>
  /* Touch rules, for the display pages only (the main window is unchanged). */
  .td-root {
    user-select: none;
    -webkit-user-select: none;
    -webkit-touch-callout: none;
    -webkit-tap-highlight-color: transparent;
  }
  .td-root :global(:is(button, [role='tab'], [role='button'], a[href], summary, select, input:not([type='hidden']))) {
    min-height: 44px;
    min-width: 44px;
  }
  /* (A gauge's overlay button covers its card, out of the flow: it spaces nothing.) */
  .td-root :global(:is(.flex, .grid, .inline-flex):has(> :is(button:not(.cb-overlay), [role='tab'], a[href], summary))) {
    gap: max(8px, var(--td-gap, 8px));
  }
  /* A hint only in a tooltip (title) is shown as text here: there is no hover. */
  .td-root :global([data-hint]::after) {
    content: ' · ' attr(data-hint);
    font-weight: 400;
  }
  /* The quick bar pinned under the pages takes about 60 px: on a short window (the Edge lying
     down, 1920x540) the cockpit strip gives that back, so it still fits without scrolling. */
  .td-with-bar :global(.td-page) {
    padding-bottom: 0.25rem;
  }
  @media (max-height: 600px) {
    .td-with-bar :global(.ck-strip .ck-body) {
      padding: 0.625rem 0.875rem;
      row-gap: 0.5rem;
    }
    .td-with-bar :global(.ck-strip .ck-gauges),
    .td-with-bar :global(.ck-strip .ck-shipgrp),
    .td-with-bar :global(.ck-strip .ck-flight) {
      gap: 0.5rem;
    }
    .td-with-bar :global(.ck-strip .ck-readouts-btn .ck-lab) {
      line-height: 13px;
    }
  }
  /* The gauges' small LOW tag, readable here. */
  .td-root :global(.gauge-low) {
    font-size: 11.5px;
  }
</style>
