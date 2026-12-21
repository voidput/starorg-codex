<script lang="ts">
  /**
   * The telemetry display window's root (`?window=display`; docs/plans/specs/telemetry-display-window.md):
   * a second, borderless window for a touch panel such as the Corsair Xeneon Edge. No sidebar,
   * header, palette or relay: its bar (drag handle, pages, Fullscreen, Close) and three pages
   * (Cockpit, Missions, Session) of the Live telemetry page's own panels.
   *
   * - Live data: the same events as the main window (no second reader). It takes the stream's
   *   events from the start (`telemetry.follow`), so a replay the main window plays shows too;
   *   it joins the stream the main window runs, and follows the channel it switches to
   *   (`joinStep`). No Stop and no channel picker: only the cockpit's Start, shown while the
   *   stream does not read, restarts it, for both windows. Its close lets go (Rust does it when
   *   the window is closed without JS running).
   * - Alerts toast in the main window only (`quietAlerts`); warnings still show in the cockpit.
   *   Their sounds play here instead of the main window while "Play sounds in the display
   *   window" is on (docs/plans/specs/alert-sounds.md); a tap starts audio, the bar has Mute.
   * - Touch: every control 44x44 CSS px at least, 8 px apart; no selection, callout or context
   *   menu on long press; nothing needs hover. Type reads at 16 px and more on the Edge through
   *   the webview zoom Rust sets from the window's size (display.rs `zoom_for`).
   * - Keyboard: Esc leaves fullscreen, F11 toggles it; the tabs take Left, Right, Home, End.
   * - Size, place, fullscreen and monitor are saved for the next open (displayWindow.ts).
   */
  import { onDestroy, onMount, untrack } from 'svelte';
  import Gauge from '@lucide/svelte/icons/gauge';
  import Toaster from '@/components/shell/Toaster.svelte';
  import Cockpit from '@/components/telemetry/Cockpit.svelte';
  import MissionsPanel from '@/components/telemetry/MissionsPanel.svelte';
  import SessionPanel from '@/components/telemetry/SessionPanel.svelte';
  import ServerPanel from '@/components/telemetry/ServerPanel.svelte';
  import DisplayBar from '@/components/telemetry/display/DisplayBar.svelte';
  import DisplayPages from '@/components/telemetry/display/DisplayPages.svelte';
  import { DISPLAY_PAGE_KEY, joinStep, parsePage, type DisplayPage } from '@/lib/display';
  import { closeWindow, isFullscreen, saveGeometry, setFullscreen, startDragging, watchGeometry } from '@/lib/displayWindow';
  import { placeText } from '@/lib/telemetry';
  import { applyAppearance } from '@/lib/theme';
  import type { Appearance } from '@/lib/contract/types';
  import { app } from '@/lib/stores/app.svelte';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import { createTelemetryView } from '@/lib/stores/telemetryView.svelte';
  import { telemetryAlerts } from '@/lib/stores/telemetryAlerts.svelte';

  // The main window shows alerts; this one stays quiet, but may play their sounds.
  telemetry.quietAlerts = true;
  onMount(() => telemetryAlerts.followInDisplay());

  function readPage(): DisplayPage {
    try {
      return parsePage(localStorage.getItem(DISPLAY_PAGE_KEY));
    } catch {
      return 'cockpit';
    }
  }
  let page = $state<DisplayPage>(readPage());
  function selectPage(p: DisplayPage) {
    page = p;
    try {
      localStorage.setItem(DISPLAY_PAGE_KEY, p);
    } catch {
      /* storage blocked: remembered while open only */
    }
  }

  const v = createTelemetryView({ autoStart: false, missionsPollMs: () => (page === 'session' ? 2000 : 5000) });
  const st = $derived(v.st);
  const frame = $derived(v.frame);

  // Join the stream the main window runs, and the channel it switches to; a primitive key, so
  // a Stop in the main window (no stream) never starts one here.
  const streamKey = $derived(st?.streaming ? `${st.streaming.install}/${st.streaming.channel}` : '');
  let joined = '';
  $effect(() => {
    void streamKey;
    untrack(() => {
      const step = joinStep(joined, st?.streaming);
      joined = step.joined;
      if (step.join) void telemetry.start(step.join);
    });
  });

  // The Session page's Server card counts visits from the saved shard history.
  const sessionsRev = $derived(telemetry.gamelog?.sessions_rev ?? null);
  $effect(() => {
    if (page === 'session' && v.missionsOn && v.sessionsOn) telemetry.sessionsChanged(sessionsRev);
  });

  const link = $derived(v.replay ? { tone: 'info' as const, label: 'Replay' } : st ? { tone: v.view.tone, label: v.view.label } : null);
  const shortPlace = $derived(placeText(frame?.snapshot.place ?? null)?.short ?? v.where);

  // ---- Window controls -----------------------------------------------------------------------
  let fullscreen = $state(false);
  const syncFullscreen = () => void isFullscreen().then((f) => (fullscreen = f)).catch(() => {});
  async function toggleFullscreen(on = !fullscreen) {
    try {
      await setFullscreen(on);
      fullscreen = on;
    } finally {
      syncFullscreen();
      void saveGeometry();
    }
  }
  function onKey(e: KeyboardEvent) {
    if (e.key === 'F11') {
      e.preventDefault();
      void toggleFullscreen();
    } else if (e.key === 'Escape' && fullscreen) {
      e.preventDefault();
      void toggleFullscreen(false);
    }
  }
  /** No context menu on a long press (or a right click): nothing here offers one. */
  const noMenu = (e: Event) => e.preventDefault();

  // ---- Appearance: follows the main window's theme -------------------------------------------
  function onStorage(e: StorageEvent) {
    if (e.key !== 'starorg:appearance' || !e.newValue) return;
    try {
      applyAppearance(JSON.parse(e.newValue) as Appearance);
    } catch {
      /* a value from elsewhere: the next settings read corrects it */
    }
  }
  /** Back in view: read the settings again (theme, developer mode), in case the storage event did not come. */
  function onShow() {
    if (document.visibilityState === 'visible') void app.loadSettings();
  }

  let stopWatch: (() => void) | null = null;
  let gone = false;
  onMount(() => {
    void app.loadSettings();
    telemetry.follow();
    void telemetry.load();
    void telemetry.loadSessions();
    void telemetry.loadUsage();
    syncFullscreen();
    void watchGeometry(syncFullscreen).then((stop) => {
      if (gone) stop();
      else stopWatch = stop;
    });
    window.addEventListener('storage', onStorage);
    window.addEventListener('focus', onShow);
    document.addEventListener('visibilitychange', onShow);
    document.addEventListener('contextmenu', noMenu);
  });
  onDestroy(() => {
    gone = true;
    stopWatch?.();
    if (typeof window === 'undefined') return;
    window.removeEventListener('storage', onStorage);
    window.removeEventListener('focus', onShow);
    document.removeEventListener('visibilitychange', onShow);
    document.removeEventListener('contextmenu', noMenu);
    void telemetry.release();
  });

  const offLine = $derived(
    !v.gamelogOn
      ? 'Read Game.log events is off. Turn it on, then Missions, in the main window: Settings > Live telemetry > Data and recording.'
      : 'Missions is off. Turn it on in the main window: Settings > Live telemetry > Data and recording.',
  );
</script>

<svelte:window onkeydown={onKey} />

{#snippet off(text: string)}
  <p class="bg-card text-muted-foreground rounded-xl border border-dashed px-4 py-6 text-[14px]">{text}</p>
{/snippet}

{#snippet cockpitPage()}
  {#if v.replay}<p class="text-info mb-2 text-[13px]">Replaying a recording from this computer. The game is not read.</p>{/if}
  <Cockpit layout="strip" {frame} context={v.replay ? null : telemetry.context} hero={v.hero} where={v.where} starting={telemetry.starting} canStart={!!v.target} onstart={() => void v.startFresh()} away={v.away} arena={v.arena} />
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

<div class="td-root bg-background text-foreground flex h-full flex-col" oncontextmenu={noMenu} role="presentation">
  <DisplayBar
    {page}
    {link}
    channel={v.target?.channel ?? null}
    now={v.gameContext?.word ?? null}
    place={shortPlace}
    {fullscreen}
    onpage={selectPage}
    onfullscreen={() => void toggleFullscreen()}
    onclose={() => void closeWindow()}
    ondrag={() => void startDragging()}
  />
  <main class="min-h-0 flex-1" aria-label="Telemetry display">
    {#if !st}
      <p class="text-muted-foreground p-4 text-[14px]" role="status">Reading the live telemetry state…</p>
    {:else if !st.settings.enabled || v.offered.length === 0}
      <div class="grid h-full place-items-center p-4">
        <div class="grid max-w-[60ch] justify-items-center gap-2 text-center">
          <Gauge class="text-muted-foreground size-8" aria-hidden="true" />
          <h1 class="text-[20px] font-semibold">{!st.settings.enabled ? 'Live telemetry is off' : 'No 5.0 channel'}</h1>
          <p class="text-muted-foreground text-[14px]">
            {!st.settings.enabled ? 'Turn it on in the main window: Settings > Live telemetry.' : 'None of your channels runs game version 5.0 or newer yet. Live telemetry is offered for those only.'}
          </p>
        </div>
      </div>
    {:else}
      <DisplayPages {page} onpage={selectPage} pages={{ cockpit: cockpitPage, missions: missionsPage, session: sessionPage }} />
    {/if}
  </main>
  <Toaster />
</div>

<style>
  /* Touch rules, for this window only (the main window is unchanged). */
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
  .td-root :global(:is(.flex, .grid, .inline-flex):has(> :is(button, [role='tab'], a[href], summary))) {
    gap: max(8px, var(--td-gap, 8px));
  }
  /* A hint only in a tooltip (title) is shown as text here: there is no hover. */
  .td-root :global([data-hint]::after) {
    content: ' · ' attr(data-hint);
    font-weight: 400;
  }
  /* The gauges' small LOW tag, readable here. */
  .td-root :global(.gauge-low) {
    font-size: 11.5px;
  }
</style>
