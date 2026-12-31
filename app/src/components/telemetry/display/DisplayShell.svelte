<script lang="ts" module>
  import type { StatusTone } from '@/lib/format';
  import type { TelemetryToggle } from '@/lib/display';

  /** What the shell's bar shows: the link badge, channel, "Now" word and short place. */
  export interface ShellBar {
    link: { tone: StatusTone; label: string } | null;
    channel: string | null;
    now: string | null;
    place: string | null;
    /** Start / Stop telemetry (the display window's bar; null for none, as on a paired page). */
    toggle: TelemetryToggle;
    /** Run the toggle: the cockpit's Start, or Stop for both windows. */
    ontoggle: () => void;
  }
</script>

<script lang="ts">
  /**
   * The paired page's telemetry pages and the state around them (RemoteApp.svelte, LAN view): the
   * telemetry view, the Cockpit / Missions / Session pages, the "off" and "no channel" screens, and
   * the touch rules. The caller draws the bar (`bar` gets what it shows). A device never starts, joins
   * or stops a stream, so there is no Start here, no dialling note and no passphrase field. The PC's
   * own displays show a cockpit instead (DisplayDesignShell.svelte).
   *
   * - `hero`: changes the cockpit's standby (no button, no setup steps).
   * - `where`: how to reach the settings named in the "off" screens.
   * - `above`: drawn between the bar and the pages (the alert banners).
   * - `extra`: shown instead of the pages while set (Actions, Screens and "This device"); the
   *   telemetry view and the bar stay as they are.
   * - `below`: pinned under the pages (the quick bar), shown while the pages are and `belowOn`
   *   (false on the Actions page, which holds every button of the bar already).
   * - `buttons`: the cockpit's elements press their game actions (while the PC lets it press). `lost`:
   *   the page lost its PC: the cockpit reads as stale, as it does with no new frame for 3 s.
   * - The cockpit's standby draws the PC app to game link (lib/linkDiagram.ts) by the page phase and
   *   the PC's `lanNote`; none while `lost` (the page's reconnect banner draws it then).
   */
  import type { Snippet } from 'svelte';
  import Gauge from '@lucide/svelte/icons/gauge';
  import Toaster from '@/components/shell/Toaster.svelte';
  import Cockpit from '@/components/telemetry/Cockpit.svelte';
  import MissionsPanel from '@/components/telemetry/MissionsPanel.svelte';
  import SessionPanel from '@/components/telemetry/SessionPanel.svelte';
  import ServerPanel from '@/components/telemetry/ServerPanel.svelte';
  import DisplayPages from '@/components/telemetry/display/DisplayPages.svelte';
  import { DISPLAY_PAGES, type DisplayPage } from '@/lib/display';
  import { placeText, type StatusHero } from '@/lib/telemetry';
  import { linkDiagram } from '@/lib/linkDiagram';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import { controls } from '@/lib/stores/controls.svelte';
  import { createTelemetryView } from '@/lib/stores/telemetryView.svelte';

  let {
    page,
    onpage,
    bar,
    hero = (h) => h,
    where = 'in the main window',
    above = null,
    extra = null,
    below = null,
    belowOn = true,
    buttons = false,
    lost = false,
    lanNote = null,
  }: {
    page: DisplayPage;
    onpage: (p: DisplayPage) => void;
    bar: Snippet<[ShellBar]>;
    hero?: (h: StatusHero | null) => StatusHero | null;
    where?: string;
    above?: Snippet | null;
    extra?: Snippet | null;
    below?: Snippet | null;
    belowOn?: boolean;
    buttons?: boolean;
    lost?: boolean;
    /** The PC's reason for not streaming to a paired device (`lan_note`). */
    lanNote?: string | null;
  } = $props();

  const v = createTelemetryView({ autoStart: false, missionsPollMs: () => (page === 'session' ? 2000 : 5000) });
  const st = $derived(v.st);
  const frame = $derived(v.frame);

  // The Session page's Server card counts visits from the saved shard history.
  const sessionsRev = $derived(telemetry.gamelog?.sessions_rev ?? null);
  $effect(() => {
    if (page === 'session' && v.missionsOn && v.sessionsOn) telemetry.sessionsChanged(sessionsRev);
  });

  const link = $derived(v.replay ? { tone: 'info' as const, label: 'Replay' } : st ? { tone: v.view.tone, label: v.view.label } : null);
  const shortPlace = $derived(placeText(frame?.snapshot.place ?? null)?.short ?? v.where);

  /** No context menu on a long press (or a right click): nothing here offers one. */
  const noMenu = (e: Event) => e.preventDefault();

  /** The figures are old: the PC is gone, the link dropped, or no new frame for 3 s. */
  const stale = $derived(!v.replay && !!frame && (lost || telemetry.link.state !== 'connected' || telemetry.frameStale || !!controls.states?.stale));

  // Lost (a paired device): the reconnect banner draws the link, not the standby again.
  // The USER.cfg line missing: as the hero (lib/telemetry.ts statusHero), unknown is not missing.
  const lineMissing = $derived(!!v.target && v.target.telemetry_line.state !== 'set');
  const diagram = $derived(lost ? null : linkDiagram({ phase: v.phase, device: true, note: lanNote, lineMissing }));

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
  <Cockpit layout="strip" {buttons} replay={!!v.replay} {stale} {frame} context={v.replay ? null : telemetry.context} hero={hero(v.hero)} where={v.where} starting={telemetry.starting} canStart={false} dialNotes={false} onstart={() => {}} away={v.away} arena={v.arena} {diagram} injuries={v.replay ? null : (telemetry.gamelog?.signals?.injuries ?? null)} />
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
  {@render bar({ link, channel: v.target?.channel ?? null, now: v.gameContext?.word ?? null, place: shortPlace, toggle: null, ontoggle: () => {} })}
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
      <DisplayPages {page} {onpage} order={DISPLAY_PAGES} pages={{ cockpit: cockpitPage, missions: missionsPage, session: sessionPage }} />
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
