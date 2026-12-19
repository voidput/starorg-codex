<script lang="ts">
  /**
   * Live telemetry (experimental; docs/user-guide.md#live-telemetry): the game's own live data,
   * read from its local service on 127.0.0.1 while this screen is open. After sc-telemetry's
   * dashboard (same owner, MIT) in this app's style. One fixed order in every state, so nothing
   * remounts when the state changes:
   * - the status strip (channel, link or Replay badge, the game context in one word, frame
   *   number, Start/Stop), the privacy
   *   note, one live status line;
   * - the Cockpit, always there: while there is no frame it says what the screen waits for, with
   *   the three setup steps; on foot the pilot; in a ship the flight, ship and pilot values and
   *   the systems (the replay's controls sit joined on top of it in replay);
   * - Alerts and Actions, History, Events and People, Missions, Sessions, Recordings and the
   *   raw frame, each a card only when it has something to show ([`sectionPlan`]); Mission
   *   stats beside Sessions while "Missions" is on or a history file holds rows;
   * - one "Not active" list with a short row for each of the others (a Settings button where a
   *   switch turns it on), then the endpoint.
   * Every card folds to its title (CollapsibleCard, remembered). Layout follows the screen's
   * width (`@container/tele`: 520px, 860px and 1500px), not the window's; the cockpit also
   * stacks for a tall (portrait) window. Text lines are capped so they stay readable when wide.
   *
   * Replay: a recording plays into the same panels in place of the game (a "Replay" badge and
   * its controls replace the connection and Start/Stop); "Back to live" reads the game again.
   *
   * Lazy: the stream starts when the screen opens and stops when it closes. Frames come at most
   * 10 a second into one raw state; each panel reads only its values from it, so nothing heavier
   * than a few text nodes changes per frame. With the mock backend the frames are synthetic.
   */
  import { onDestroy, onMount, untrack } from 'svelte';
  import Gauge from '@lucide/svelte/icons/gauge';
  import Play from '@lucide/svelte/icons/play';
  import Square from '@lucide/svelte/icons/square';
  import { Button } from '@/components/ui/button';
  import FullEmpty from '@/components/common/FullEmpty.svelte';
  import SelectField from '@/components/common/SelectField.svelte';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import CollapsibleCard from '@/components/common/CollapsibleCard.svelte';
  import ActionsPanel from '@/components/telemetry/ActionsPanel.svelte';
  import AlertsPanel from '@/components/telemetry/AlertsPanel.svelte';
  import Cockpit from '@/components/telemetry/Cockpit.svelte';
  import EventsPanel from '@/components/telemetry/EventsPanel.svelte';
  import HistoryPanel from '@/components/telemetry/HistoryPanel.svelte';
  import InactiveList from '@/components/telemetry/InactiveList.svelte';
  import MissionsPanel from '@/components/telemetry/MissionsPanel.svelte';
  import MissionStatsPanel from '@/components/telemetry/MissionStatsPanel.svelte';
  import PeoplePanel from '@/components/telemetry/PeoplePanel.svelte';
  import SessionsPanel from '@/components/telemetry/SessionsPanel.svelte';
  import RawFramePanel from '@/components/telemetry/RawFramePanel.svelte';
  import RecordingsPanel from '@/components/telemetry/RecordingsPanel.svelte';
  import ReplayBar from '@/components/telemetry/ReplayBar.svelte';
  import RelayIndicator from '@/components/telemetry/RelayIndicator.svelte';
  import RelaySection from '@/components/settings/RelaySection.svelte';
  import { relay } from '@/lib/stores/relay.svelte';
  import { telemetryApi, type TelemetryChannel } from '@/lib/contract/telemetry';
  import { contextWord, linkView, pagePhase, sectionPlan, statusHero, telemetryTarget, whereText, TELEMETRY_LOCAL, type SectionId } from '@/lib/telemetry';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import { telemetryAlerts } from '@/lib/stores/telemetryAlerts.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import { cn } from '@/lib/utils';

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
  /** Rows of the mission run history (read once here; the stats panel keeps it current). */
  let savedRuns = $state(0);
  /** The run history's revision as the Missions panel last read it. */
  let missionsRev = $state<number | null>(null);
  // The screen reads the alerts, the recordings and the history itself: whether each is a card
  // or a row of the "Not active" list depends on them.
  onMount(() => {
    void telemetry.loadSessions();
    void telemetryAlerts.load();
    void telemetry.loadRecordings();
    void telemetry.pollHistory();
    telemetryApi
      .missionHistory()
      .then((h) => (savedRuns = Array.isArray(h.items) ? h.items.length : 0))
      .catch(() => {});
  });
  /** At least one relay data group that sends something is on. */
  const relayGroupsOn = $derived(Array.isArray(relay.status?.groups) && relay.status.groups.some((g) => g.sends));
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
  const hero = $derived(statusHero(phase, lineState, linkReason));
  const where = $derived(gamelogOn && telemetry.gamelog ? whereText(telemetry.gamelog) : null);

  const alertsOn = $derived((telemetryAlerts.settings?.notifications ?? 'off') !== 'off');
  const alertCount = $derived(Array.isArray(telemetryAlerts.recent) ? telemetryAlerts.recent.length : 0);
  const connected = $derived(!inReplay && telemetry.link.state === 'connected');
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
  /** The one live status line: the replay sentence, or the schema and whether this is recorded. */
  const statusLine = $derived(inReplay ? 'Replaying a recording from this computer. The game is not read; actions are off.' : [schemaText, recordingNow ? 'Recording this session.' : ''].filter(Boolean).join(' '));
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
</script>

{#if !st?.settings.enabled}
  <FullEmpty icon={Gauge} title="Live telemetry is off">
    Turn it on under Settings → Experimental. It reads the game's own local service on this computer, for 5.0 builds and newer.
    {#snippet actions()}<Button onclick={openSettings}>Open Settings</Button>{/snippet}
  </FullEmpty>
{:else if offered.length === 0}
  <FullEmpty icon={Gauge} title="No 5.0 channel">None of your channels runs game version 5.0 or newer yet. Live telemetry is offered for those only.</FullEmpty>
{:else}
  <div class="@container/tele grid gap-3">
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
      <RelayIndicator />
      <span class="flex-1"></span>
      {#if gameContext}<span class="text-[12px]" title={gameContext.hint} aria-label={`Seat: ${gameContext.hint}`}><span class="text-muted-foreground">Seat:</span>{' '}<span class="font-medium">{gameContext.word}</span></span>{/if}
      {#if frame}<span class="mono text-muted-foreground text-[12px]">Frame {frame.seq}</span>{/if}
      {#if !replay}
        <Button size="sm" variant="outline" onclick={toggle} disabled={!target || telemetry.starting}>
          {#if running}<Square aria-hidden="true" /> Stop{:else if telemetry.starting}<Play aria-hidden="true" /> Starting…{:else}<Play aria-hidden="true" /> Start{/if}
        </Button>
      {/if}
    </div>
    <p class="max-w-[90ch] text-[12px]" role="note">
      {#if relay.status?.settings.enabled}
        {#if relayGroupsOn}
          Live data comes from your own game on this PC. Relay sharing is on: the kinds of data you chose under Relay settings go to {relay.status.host ?? 'your relay'}, and nothing else leaves this PC.
        {:else}
          Live data comes from your own game on this PC. Relay sharing is on, but no kind of data is chosen yet, so nothing leaves this PC.
        {/if}
      {:else}
        {TELEMETRY_LOCAL}
      {/if}
    </p>
    {#if relay.panelOpen}
      <div class="bg-card rounded-xl border px-4 pb-4">
        <RelaySection onpage />
      </div>
    {/if}
    <p class={cn('text-muted-foreground max-w-[90ch] text-[12px]', !statusLine && 'sr-only')} aria-live="polite">{statusLine}</p>

    <div class="grid">
      {#if replay}<ReplayBar class="rounded-t-xl rounded-b-none border-b-0" {replay} onlive={() => void backToLive()} />{/if}
      <Cockpit class={replay ? 'rounded-t-none' : ''} {frame} {hero} {where} starting={telemetry.starting} canStart={!!target} onstart={() => void startFresh()} onsettings={openSettings} />
    </div>

    {#if showAlerts || showActions}
      <div class={cn('grid gap-3', showAlerts && showActions && '@min-[860px]/tele:grid-cols-2 @min-[1500px]/tele:grid-cols-[minmax(0,1fr)_minmax(0,2fr)]')}>
        {#if showAlerts}<CollapsibleCard key="telemetry.alerts" bare><AlertsPanel /></CollapsibleCard>{/if}
        {#if showActions}<CollapsibleCard key="telemetry.actions" bare><ActionsPanel raw={frame?.raw ?? null} {connected} /></CollapsibleCard>{/if}
      </div>
    {/if}
    {#if card('history')}<CollapsibleCard key="telemetry.history" bare><HistoryPanel /></CollapsibleCard>{/if}

    {#if card('gamelog')}
      <div class={cn('grid gap-3', peopleOn && '@min-[860px]/tele:grid-cols-[minmax(0,3fr)_minmax(0,2fr)] @min-[1500px]/tele:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]')}>
        <CollapsibleCard key="telemetry.events" bare><EventsPanel view={telemetry.gamelog} /></CollapsibleCard>
        {#if peopleOn}<CollapsibleCard key="telemetry.people" bare><PeoplePanel people={telemetry.gamelog?.people ?? null} onclear={() => void telemetry.clearPeople()} /></CollapsibleCard>{/if}
      </div>
    {/if}
    {#if card('missions')}<CollapsibleCard key="telemetry.missions" bare><MissionsPanel bind:historyRev={missionsRev} /></CollapsibleCard>{/if}
    {#if gamelogOn || savedSessions > 0 || savedRuns > 0}
      <div class={cn('grid gap-3', (gamelogOn || savedSessions > 0) && (missionsOn || savedRuns > 0) && '@min-[1500px]/tele:grid-cols-2')}>
        {#if gamelogOn || savedSessions > 0}
          <CollapsibleCard key="telemetry.sessions" bare><SessionsPanel current={telemetry.gamelog?.stint ?? null} rev={telemetry.gamelog?.sessions_rev ?? null} reading={sessionsOn} /></CollapsibleCard>
        {/if}
        {#if missionsOn || savedRuns > 0}
          <CollapsibleCard key="telemetry.mission-stats" bare><MissionStatsPanel historyRev={missionsOn ? missionsRev : null} onruns={(n) => (savedRuns = n)} /></CollapsibleCard>
        {/if}
      </div>
    {/if}

    {#if showRecordings || showRaw}
      <div class={cn('grid gap-3', showRecordings && showRaw && '@min-[860px]/tele:grid-cols-2')}>
        {#if showRecordings}<CollapsibleCard key="telemetry.recordings" bare><RecordingsPanel /></CollapsibleCard>{/if}
        {#if showRaw}<RawFramePanel {frame} />{/if}
      </div>
    {/if}

    <InactiveList rows={plan.rows} onsettings={openSettings} />

    <div class="text-muted-foreground flex flex-wrap gap-x-3 gap-y-1 text-[12px]">
      <span class="mono [overflow-wrap:anywhere]">{st.endpoint}</span>
      {#if st.mock}<span>synthetic frames (mock)</span>{/if}
    </div>
  </div>
{/if}
