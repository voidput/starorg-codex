<script lang="ts">
  /**
   * Live telemetry (experimental; docs/user-guide.md#live-telemetry): the game's own live data,
   * read from its local service on 127.0.0.1 while this screen is open. After sc-telemetry's
   * dashboard (same owner, MIT) in this app's style.
   *
   * Top: the status strip (channel, link or Replay badge, relay pill and the "Relay settings"
   * button, the game context in one word, frame number, Start/Stop), the privacy note and one
   * short live line (replay, recording). Then six tabs, the last one remembered
   * (`TELEMETRY_TAB_KEY`), each with a badge when something new or alerting happened there
   * ([`tabBadges`]):
   * - Now: the replay controls and the Cockpit (always there: while there is no frame it says
   *   what the screen waits for, or, away from the PU, the game closed, the main menu or loading
   *   with a few long-term numbers), Alerts, History;
   * - Actions: the game's actions; Missions: open contracts, cooldowns, earnings, server;
   * - Events: Game.log events and People; Stats: Play time, Ships, Mission stats and Shard
   *   history;
   * - Recordings: recordings and the raw frame, then the endpoint and schema.
   * A section with nothing to show is one row of the tab's "Not active" list
   * ([`sectionPlan`], [`rowsForTab`]). Above every tab but Now a glance bar keeps the
   * cockpit's key numbers in view. The tab list and the glance bar stick to the top.
   *
   * Relay settings open in a side drawer (RelayDrawer.svelte, `relay.panelOpen`): docked beside
   * the page when it is wide (the page makes room), over it when narrow.
   *
   * Replay: a recording plays into the same panels in place of the game (a "Replay" badge and
   * its controls replace the connection and Start/Stop); "Back to live" reads the game again.
   *
   * Lazy: the stream starts when the screen opens and stops when it closes. Frames come at most
   * 10 a second into one raw state; each panel reads only its values from it. Only the shown
   * tab's panels are mounted. With the mock backend the frames are synthetic.
   */
  import { onDestroy, onMount, untrack } from 'svelte';
  import Gauge from '@lucide/svelte/icons/gauge';
  import Play from '@lucide/svelte/icons/play';
  import Square from '@lucide/svelte/icons/square';
  import { Button } from '@/components/ui/button';
  import Empty from '@/components/common/Empty.svelte';
  import FullEmpty from '@/components/common/FullEmpty.svelte';
  import SelectField from '@/components/common/SelectField.svelte';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import ActionsPanel from '@/components/telemetry/ActionsPanel.svelte';
  import AlertsPanel from '@/components/telemetry/AlertsPanel.svelte';
  import Cockpit from '@/components/telemetry/Cockpit.svelte';
  import EventsPanel from '@/components/telemetry/EventsPanel.svelte';
  import GlanceBar from '@/components/telemetry/GlanceBar.svelte';
  import HistoryPanel from '@/components/telemetry/HistoryPanel.svelte';
  import InactiveList from '@/components/telemetry/InactiveList.svelte';
  import MissionsPanel from '@/components/telemetry/MissionsPanel.svelte';
  import MissionStatsPanel from '@/components/telemetry/MissionStatsPanel.svelte';
  import PlaytimePanel from '@/components/telemetry/PlaytimePanel.svelte';
  import ShipsPanel from '@/components/telemetry/ShipsPanel.svelte';
  import PeoplePanel from '@/components/telemetry/PeoplePanel.svelte';
  import SessionsPanel from '@/components/telemetry/SessionsPanel.svelte';
  import SessionPanel from '@/components/telemetry/SessionPanel.svelte';
  import ServerPanel from '@/components/telemetry/ServerPanel.svelte';
  import ThisPcLine from '@/components/telemetry/ThisPcLine.svelte';
  import RawFramePanel from '@/components/telemetry/RawFramePanel.svelte';
  import RecordingsPanel from '@/components/telemetry/RecordingsPanel.svelte';
  import RelayDrawer from '@/components/telemetry/RelayDrawer.svelte';
  import RelayIndicator from '@/components/telemetry/RelayIndicator.svelte';
  import ReplayBar from '@/components/telemetry/ReplayBar.svelte';
  import TelemetryTabs from '@/components/telemetry/TelemetryTabs.svelte';
  import { relay } from '@/lib/stores/relay.svelte';
  import { sharingNote } from '@/lib/relay';
  import { telemetryApi, type MissionsView, type TelemetryChannel } from '@/lib/contract/telemetry';
  import {
    TELEMETRY_LOCAL,
    TELEMETRY_TAB_KEY,
    annunciators,
    contextWord,
    lastEventSeq,
    linkView,
    pagePhase,
    parseTab,
    rowsForTab,
    sectionPlan,
    statusHero,
    tabBadges,
    telemetryTarget,
    whereText,
    type SectionId,
    type TelemetryTab,
  } from '@/lib/telemetry';
  import { awayBlock, awayShown, awayView, historyCounts, historyReadKey, usageHeld as held } from '@/lib/usage';
  import { PERF_HOLD_MS, perfItems, perfLineShown, perfMissingNote } from '@/lib/session';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import { telemetryAlerts } from '@/lib/stores/telemetryAlerts.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import { cn } from '@/lib/utils';

  const uid = $props.id();
  const drawerId = `${uid}-relay`;
  const relayBtnId = `${uid}-relay-btn`;
  /** Room the docked drawer needs on the right (px), from RelayDrawer. */
  let reserve = $state(0);

  // ---- Tabs ----------------------------------------------------------------------------------
  function readTab(): TelemetryTab {
    try {
      return parseTab(localStorage.getItem(TELEMETRY_TAB_KEY));
    } catch {
      return 'now';
    }
  }
  let tab = $state<TelemetryTab>(readTab());
  function selectTab(t: TelemetryTab) {
    tab = t;
    try {
      localStorage.setItem(TELEMETRY_TAB_KEY, t);
    } catch {
      /* storage blocked: remembered for this session only */
    }
  }
  /** "Open cockpit" and "All runs in Stats": the tab, then the page's top. */
  function showTab(t: TelemetryTab) {
    selectTab(t);
    document.getElementById('main')?.scrollTo({ top: 0 });
    document.getElementById(`${uid}-tab-${t}`)?.focus({ preventScroll: true });
  }

  const st = $derived(telemetry.status);
  const offered = $derived(st?.channels.filter((c) => c.offered) ?? []);
  const key = (c: { install: string; channel: string }) => `${c.install}/${c.channel}`;
  const target = $derived<TelemetryChannel | null>(telemetryTarget(offered, telemetry.picked, st?.streaming ?? null, app.targetKey));
  const targetKey = $derived(target ? key(target) : '');
  const running = $derived(!!st?.streaming);
  const view = $derived(linkView(telemetry.link, running));
  const replay = $derived(telemetry.replay ?? st?.replay ?? null);

  const enabled = $derived(!!st?.settings.enabled);
  const gamelogOn = $derived(enabled && !!st?.settings.gamelog);
  const peopleOn = $derived(gamelogOn && !!st?.settings.people);
  /** "Shard history": rows are kept and logbackups read in (its own switch under Game.log events). */
  const sessionsOn = $derived(gamelogOn && !!st?.settings.sessions);
  /** Rows of the join history kept from earlier (its panel shows with Game.log off too). */
  const savedSessions = $derived(Array.isArray(telemetry.sessions?.items) ? telemetry.sessions.items.length : 0);
  /** "Missions": open contracts, cooldowns, earnings and server health (its own switch under Game.log events). */
  const missionsOn = $derived(gamelogOn && !!st?.settings.missions);
  /** Rows of the mission run history (read here, and kept current by the stats panel too). */
  let savedRuns = $state(0);
  /** Completed runs in that history (the away block; null until read). */
  let savedComplete = $state<number | null>(null);
  /** The run history's revision as the Missions panel last read it. */
  let missionsRev = $state<number | null>(null);
  // The screen reads the alerts, the recordings and the history itself: whether each is a card
  // or a row of the "Not active" list depends on them.
  onMount(() => {
    void telemetry.loadSessions();
    void telemetry.loadUsage();
    void telemetryAlerts.load();
    void telemetry.loadRecordings();
    void telemetry.pollHistory();
  });
  /** What the privacy note says about the relay (always `local` in a build without it). */
  const note = $derived(sharingNote(relay.status));
  const openSettings = () => ((app.settingsSection = 'experimental'), app.go('settings'));

  // Start for the chosen channel when the screen opens or the channel changes; keyed on
  // primitives only, so a Stop (a new status) does not start it again.
  $effect(() => {
    const k = targetKey;
    if (!k || !enabled) return;
    untrack(() => {
      const t = offered.find((c) => key(c) === k);
      if (t && (!st?.streaming || key(st.streaming) !== k)) void telemetry.start({ install: t.install, channel: t.channel });
    });
  });
  onDestroy(() => void telemetry.stop());

  const frame = $derived(telemetry.frame);
  const hasFrame = $derived(!!frame);
  const inShip = $derived(!!frame?.snapshot.ship);
  const inReplay = $derived(!!replay);
  const linkReason = $derived(telemetry.link.state === 'unreachable' || telemetry.link.state === 'no_schema' ? telemetry.link.reason : undefined);
  const lineState = $derived(target?.telemetry_line.state ?? null);
  const phase = $derived(pagePhase({ link: telemetry.link, running, starting: telemetry.starting, replay: inReplay, hasFrame, inShip }));
  const hero = $derived(statusHero(phase, lineState, linkReason, target?.displayinfo_line.state ?? null));
  const where = $derived(gamelogOn && telemetry.gamelog ? whereText(telemetry.gamelog) : null);

  const alertsOn = $derived((telemetryAlerts.settings?.notifications ?? 'off') !== 'off');
  const alertCount = $derived(Array.isArray(telemetryAlerts.recent) ? telemetryAlerts.recent.length : 0);
  const connected = $derived(!inReplay && telemetry.link.state === 'connected');
  /** This PC's game.debug values (the displayinfo line), held a while after the last frame that had them; the frame's arrival is the clock. */
  const perfNow = $derived(telemetry.perf && frame && frame.received_ms - telemetry.perf.at < PERF_HOLD_MS ? telemetry.perf.v : null);
  const perfNote = $derived(perfMissingNote(!!perfNow, connected && hasFrame, target?.displayinfo_line.state));
  /** The same values for the Now tab's line when the Server card is not shown (Game.log's shard wins, as on the card). */
  const pcItems = $derived(perfItems(perfNow, gamelogOn ? telemetry.gamelog?.session.shard : null));
  const gameContext = $derived(contextWord(telemetry.context, connected));
  const historySamples = $derived(telemetry.history?.t_ms.length ?? 0);
  const recordOn = $derived(enabled && !!st?.settings.record);
  const recordingCount = $derived(Array.isArray(telemetry.recordings?.items) ? telemetry.recordings.items.length : 0);
  const recordingNow = $derived(!!st?.recording);
  const recordError = $derived(!!st?.record_error);
  const plan = $derived(sectionPlan({ alertsOn, alertCount, connected, replay: inReplay, hasFrame, historySamples, gamelogOn, missionsOn, recordOn, recordingCount, recordingNow, recordError }));
  const schemaText = $derived(
    st?.schema ? `Schema ${st.schema.key} (${st.schema.origin === 'cache' ? 'cached' : st.schema.origin === 'extracted' ? 'read from StarCitizen.exe just now' : 'synthetic'}).` : '',
  );
  /** The one live status line: the replay sentence, or whether this is recorded (the schema is on Recordings). */
  const statusLine = $derived(inReplay ? 'Replaying a recording from this computer. The game is not read; actions are off.' : recordingNow ? 'Recording this session.' : '');
  const card = (id: SectionId) => plan.cards.includes(id);
  const showAlerts = $derived(card('alerts'));
  const showActions = $derived(card('actions'));
  const showRecordings = $derived(card('recordings'));
  const showRaw = $derived(card('raw'));

  function toggle() {
    if (running) {
      // Keep the channel that was streaming: without the pin, Stop would fall back to
      // another channel and the effect above would start that one.
      if (targetKey) telemetry.picked = targetKey;
      void telemetry.stop();
    } else if (target) void telemetry.start({ install: target.install, channel: target.channel });
  }

  /**
   * The cockpit's Start: always (re)starts the channel. A stream that is set but not reading
   * (no schema, a link that dropped) is stopped first, so this never lands on "Stopped".
   */
  async function startFresh() {
    const t = target;
    if (!t) return;
    if (running) {
      // Pinned, so the effect above does not pick another channel between stop and start.
      telemetry.picked = key(t);
      await telemetry.stop();
    }
    void telemetry.start({ install: t.install, channel: t.channel });
  }

  async function backToLive() {
    await telemetry.stop();
    if (target) void telemetry.start({ install: target.install, channel: target.channel });
  }

  // ---- Badges --------------------------------------------------------------------------------
  const warnings = $derived(frame ? annunciators(frame.snapshot, frame.raw, telemetry.context?.mode ?? null).length : 0);
  const events = $derived(gamelogOn && Array.isArray(telemetry.gamelog?.events) ? telemetry.gamelog.events : null);
  const lastSeq = $derived(lastEventSeq(events));
  /** The newest event seen on the Session tab (id `events`); the first read is the baseline (nothing is "new" on open). */
  let eventsSeen = $state<number | null>(null);
  $effect(() => {
    const last = lastSeq;
    if (last === null) return;
    if (tab === 'events' || untrack(() => eventsSeen) === null) eventsSeen = last;
  });
  /** Open contracts: the Missions panel's own count while shown, else read here every 5 s. */
  let openContracts = $state<number | null>(null);
  /** The missions view read here (every 2 s on the Session tab, for its session and server cards; every 5 s elsewhere but Missions). */
  let missionsView = $state.raw<MissionsView | null>(null);
  let missionsLoaded = $state(false);
  let missionsAt = $state(Date.now());
  let openSeen = $state<number | null>(null);
  $effect(() => {
    const n = openContracts;
    if (n === null) return;
    if (tab === 'missions' || untrack(() => openSeen) === null) openSeen = n;
  });
  $effect(() => {
    if (!missionsOn || tab === 'missions') return;
    let alive = true;
    const poll = () =>
      telemetryApi
        .missions()
        .then((v) => {
          if (!alive) return;
          openContracts = v && Array.isArray(v.active) ? v.active.length : null;
          if (v) missionsRev = v.history_rev ?? missionsRev;
          missionsView = v;
          missionsLoaded = true;
          missionsAt = Date.now();
        })
        .catch(() => {
          if (alive) missionsLoaded = true;
        });
    void poll();
    const t = setInterval(poll, tab === 'events' ? 2000 : 5000);
    return () => {
      alive = false;
      clearInterval(t);
    };
  });
  const badges = $derived(
    tabBadges({
      tab,
      warnings,
      events,
      eventsSeen,
      openContracts: missionsOn ? openContracts : null,
      openSeen: openSeen ?? 0,
      recordings: recordingCount,
      recordingNow,
      recordError,
    }),
  );
  const tabRows = $derived(rowsForTab(plan.rows, tab));
  // The Server card's visit count reads the saved shard history (when Shard history is on).
  const sessionsRev = $derived(telemetry.gamelog?.sessions_rev ?? null);
  $effect(() => {
    if (tab === 'events' && missionsOn && sessionsOn) telemetry.sessionsChanged(sessionsRev);
  });
  /** The long-term totals hold something (they show with Game.log off too). */
  const usageHeld = $derived(held(telemetry.usage?.usage));
  const statsShown = $derived(gamelogOn || savedSessions > 0 || missionsOn || savedRuns > 0 || usageHeld);
  /** The long-term totals' revision: read again when it moves (the away block and the Stats tab). */
  const usageRev = $derived(telemetry.gamelog?.usage_rev ?? null);
  $effect(() => {
    telemetry.usageChanged(usageRev);
  });

  // ---- Away (package D) ----------------------------------------------------------------------
  /** A slow clock for "the game is closed" (the log's age) and "for how long". */
  let awayNow = $state(Date.now());
  $effect(() => {
    const t = setInterval(() => (awayNow = Date.now()), 15_000);
    return () => clearInterval(t);
  });
  const awayKind = $derived(
    inReplay
      ? null
      : awayView({
          context: telemetry.context,
          place: missionsOn ? (missionsView?.place ?? null) : null,
          gamelog: gamelogOn ? telemetry.gamelog : null,
          liveFrame: connected && hasFrame,
          now: awayNow,
        }),
  );
  // The run history's counts: on open, when its revision moves (a run ended, a Clear) and when
  // you go away; a primitive key, so no reload loop.
  const historyKey = $derived(historyReadKey(missionsRev, awayKind));
  $effect(() => {
    void historyKey;
    let alive = true;
    telemetryApi
      .missionHistory()
      .then((h) => {
        if (!alive) return;
        const c = historyCounts(h);
        savedRuns = c.runs;
        savedComplete = c.complete;
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  });
  const away = $derived.by(() => {
    const k = awayKind;
    if (k === null || k === 'arena' || !awayShown(k, { phase, hero, inShip })) return null;
    const since = k === 'closed' ? (telemetry.gamelog?.log_written_ms ?? null) : telemetry.context?.since != null ? telemetry.context.since * 1000 : null;
    const block = awayBlock(k, {
      since_ms: since,
      summary: missionsOn ? (missionsView?.summary ?? null) : null,
      wallet: missionsOn ? (missionsView?.wallet ?? null) : null,
      stints: telemetry.sessions?.items ?? null,
      complete: savedComplete,
      usage: telemetry.usage?.usage ?? null,
      now: awayNow,
    });
    return { kind: k, block };
  });
  const arena = $derived(awayKind === 'arena' ? (missionsView?.summary.arena ?? null) : null);
</script>

{#if !st?.settings.enabled}
  <FullEmpty icon={Gauge} title="Live telemetry is off">
    Turn it on under Settings → Advanced → Experimental. It reads the game's own local service on this computer, for 5.0 builds and newer.
    {#snippet actions()}<Button onclick={openSettings}>Open Settings</Button>{/snippet}
  </FullEmpty>
{:else if offered.length === 0}
  <FullEmpty icon={Gauge} title="No 5.0 channel">None of your channels runs game version 5.0 or newer yet. Live telemetry is offered for those only.</FullEmpty>
{:else}
  <div class="@container/tele grid grid-cols-[minmax(0,1fr)] gap-3" style:padding-right={reserve ? `${reserve}px` : undefined}>
    <div class="flex flex-wrap items-center gap-2">
      <ToneBadge tone="warning" label="Experimental" />
      {#if replay}
        <ToneBadge tone="info" label="Replay" hint="A recording plays instead of the game" />
      {:else}
        <ToneBadge tone={view.tone} label={view.label} />
      {/if}
      {#if offered.length > 1 && target}
        <span class="text-muted-foreground text-[12px]">Channel</span>
        <SelectField ariaLabel="Channel" options={offered.map((c) => ({ id: key(c), label: c.channel }))} value={targetKey} onchange={(v) => (telemetry.picked = v)} />
      {:else if target}
        <span class="text-[12px]"><span class="text-muted-foreground">Channel</span>{' '}<span class="font-medium">{target.channel}</span></span>
      {/if}
      <RelayIndicator id={relayBtnId} controls={drawerId} />
      <span class="flex-1"></span>
      {#if gameContext}<span class="text-[12px]" title={gameContext.hint} aria-label={`Now: ${gameContext.hint}`}><span class="text-muted-foreground">Now:</span>{' '}<span class="font-medium">{gameContext.word}</span></span>{/if}
      {#if frame}<span class="mono text-muted-foreground text-[12px]">Frame {frame.seq}</span>{/if}
      {#if !replay}
        <Button size="sm" variant="outline" onclick={toggle} disabled={!target || telemetry.starting}>
          {#if running}<Square aria-hidden="true" /> Stop{:else if telemetry.starting}<Play aria-hidden="true" /> Starting…{:else}<Play aria-hidden="true" /> Start{/if}
        </Button>
      {/if}
    </div>
    <p class="max-w-[90ch] text-[12px]" role="note">
      {#if note === 'sharing'}
        Live data comes from your own game on this PC. Relay sharing is on: the kinds of data you chose under Relay settings go to {relay.status?.host ?? 'your relay'}, and nothing else leaves this PC.
      {:else if note === 'nothing_chosen'}
        Live data comes from your own game on this PC. Relay sharing is on, but no kind of data is chosen yet, so nothing leaves this PC.
      {:else}
        {TELEMETRY_LOCAL}
      {/if}
    </p>
    <p class={cn('text-muted-foreground -mt-1 max-w-[90ch] text-[12px]', !statusLine && 'sr-only')} aria-live="polite">{statusLine}</p>

    <!-- The tab list and the glance bar stay at the top while the page scrolls. -->
    <div class="bg-background sticky -top-4 z-10 -mx-3 px-3 sm:-top-5 sm:-mx-6 sm:px-6">
      <TelemetryTabs {tab} {badges} idBase={uid} onselect={selectTab} />
      {#if tab !== 'now'}<GlanceBar {frame} mode={replay ? null : (telemetry.context?.mode ?? null)} {warnings} onopen={() => showTab('now')} />{/if}
    </div>

    <div id="{uid}-panel" role="tabpanel" aria-labelledby="{uid}-tab-{tab}" tabindex="0" class="focus-visible:ring-ring/60 grid gap-3 rounded-xl outline-none focus-visible:ring-2">
      {#if tab === 'now'}
        <div class="grid">
          {#if replay}<ReplayBar class="rounded-t-xl rounded-b-none border-b-0" {replay} onlive={() => void backToLive()} />{/if}
          <Cockpit class={replay ? 'rounded-t-none' : ''} {frame} context={replay ? null : telemetry.context} {hero} {where} starting={telemetry.starting} canStart={!!target} onstart={() => void startFresh()} onsettings={openSettings} {away} {arena} onstats={() => showTab('stats')} />
        </div>
        {#if perfLineShown(card('missions'), pcItems.length, perfNote)}<ThisPcLine items={pcItems} note={perfNote} />{/if}
        {#if showAlerts}<AlertsPanel />{/if}
        {#if card('history')}<HistoryPanel />{/if}
      {:else if tab === 'actions'}
        {#if showActions}<ActionsPanel raw={frame?.raw ?? null} {connected} />{/if}
      {:else if tab === 'missions'}
        {#if card('missions')}<MissionsPanel bind:historyRev={missionsRev} bind:openCount={openContracts} onsession={() => showTab('events')} />{/if}
      {:else if tab === 'events'}
        {#if card('missions')}
          <div class="grid items-start gap-3 @min-[860px]/tele:grid-cols-2">
            <SessionPanel view={missionsView} loaded={missionsLoaded} />
            <ServerPanel view={missionsView} log={telemetry.gamelog} stints={sessionsOn ? (telemetry.sessions?.items ?? null) : null} framePlace={!!frame?.snapshot.place?.name} now={missionsAt} perf={perfNow} {perfNote} />
          </div>
        {/if}
        {#if card('gamelog')}
          <div class={cn('grid gap-3', peopleOn && '@min-[860px]/tele:grid-cols-[minmax(0,3fr)_minmax(0,2fr)] @min-[1500px]/tele:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]')}>
            <EventsPanel view={telemetry.gamelog} summary={card('missions') ? (missionsView?.summary ?? null) : null} />
            {#if peopleOn}<PeoplePanel people={telemetry.gamelog?.people ?? null} onclear={() => void telemetry.clearPeople()} />{/if}
          </div>
        {/if}
      {:else if tab === 'stats'}
        {#if statsShown}
          {#if sessionsOn || savedSessions > 0 || usageHeld}
            <div class="grid items-start gap-3 @min-[860px]/tele:grid-cols-2">
              <PlaytimePanel rev={usageRev} />
              <ShipsPanel />
            </div>
          {/if}
          {#if missionsOn || savedRuns > 0}
            <MissionStatsPanel historyRev={missionsOn ? missionsRev : null} onruns={(c) => ((savedRuns = c.runs), (savedComplete = c.complete))} />
          {/if}
          {#if gamelogOn || savedSessions > 0}
            <SessionsPanel current={telemetry.gamelog?.stint ?? null} rev={telemetry.gamelog?.sessions_rev ?? null} reading={sessionsOn} />
          {/if}
        {:else}
          <Empty class="rounded-xl border border-dashed">
            Play time, ships, mission stats and the shard history fill in from Game.log and the live data. Turn on "Read Game.log events", then "Missions" and "Shard history", under Settings → Advanced → Experimental.
            {#snippet action()}<Button size="sm" variant="outline" onclick={openSettings}>Open Settings</Button>{/snippet}
          </Empty>
        {/if}
      {:else if tab === 'recordings'}
        {#if showRecordings || showRaw}
          <div class={cn('grid items-start gap-3', showRecordings && showRaw && '@min-[860px]/tele:grid-cols-2')}>
            {#if showRecordings}<RecordingsPanel />{/if}
            {#if showRaw}<RawFramePanel {frame} />{/if}
          </div>
        {/if}
      {/if}

      <InactiveList rows={tabRows} onsettings={openSettings} />

      {#if tab === 'recordings'}
        <div class="text-muted-foreground flex flex-wrap gap-x-3 gap-y-1 text-[12px]">
          <span class="mono [overflow-wrap:anywhere]">{st.endpoint}</span>
          {#if st.mock}<span>synthetic frames (mock)</span>{/if}
          {#if schemaText}<span>{schemaText}</span>{/if}
        </div>
      {/if}
    </div>
  </div>
  {#if relay.available}
    <RelayDrawer id={drawerId} returnTo={relayBtnId} bind:reserve />
  {/if}
{/if}
