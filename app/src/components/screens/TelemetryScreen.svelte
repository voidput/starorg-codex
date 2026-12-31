<script lang="ts">
  /**
   * Live telemetry and Missions & stats (experimental; docs/user-guide.md#live-telemetry): the
   * game's own live data, read from its local service on 127.0.0.1 while either page is open.
   * One screen on two sidebar pages of the Live group (`page`; docs/plans/specs/cockpit-group.md):
   * App.svelte keeps it mounted while you switch between them, so the stream, the view state and
   * the badges' "seen" marks are one, never copied.
   *
   * Top (both pages): one status row, the states on the left (channel, link or Replay badge,
   * relay pill, the game context in one word, frame number, and "How this works": the privacy
   * note folded in a native disclosure) and the actions on the right (Mute, "Relay settings",
   * "Telemetry settings", "Pair a device", "Open cockpit" for the second window, Start/Stop); one
   * short live line (replay, recording), and the port notice when the game's log names a port
   * other than the one chosen in Settings (PortNotice.svelte). Then, on Live telemetry, the quick
   * bar (brief while nothing can be pressed: the cockpit says why by its buttons), and the page's tabs right above their content, each page's
   * last one remembered (`TELEMETRY_TAB_KEYS`; an old Live value naming a moved tab moves to
   * Missions & stats once, `loadPageTabs`), each with a badge when something new or alerting
   * happened there ([`tabBadges`]); while a tab of the other page has one, a link to that page
   * shows beside the tabs with the same dot ([`otherPageBadge`]).
   * Live telemetry is the control room: under the status row a "Connected" line says what receives
   * the live data now (cockpit windows, phones and tablets, the team relay, programs on this PC;
   * each links to its page, lib/liveRoom.ts `connectedParts`), then the tabs.
   * - Now: "Shown here" (the cockpit this page draws, its own pick, Full dashboard by default;
   *   "Open in window", "Open cockpit" and "All cockpits" beside it), the replay controls and the
   *   live data drawn by the one cockpit renderer (DesignViewer.svelte, in the theme picked on
   *   Cockpits) while there is a frame (`liveBody`), sized to the room under it on open
   *   (`liveFrameHeight`), its page tabs kept in a replay or with "Cockpit buttons" off
   *   (`embedded`), and above it the seat, and a note when the seat does not get the pilot's
   *   instruments (`seatView`); while there is none, the standby block
   *   (Cockpit.svelte: what the screen waits for, or, away from the PU, the game closed, the main
   *   menu or loading with a few long-term numbers). Then Alerts, History;
   * - Actions: every action the game lists (the cockpit and the quick bar carry a few).
   * Missions & stats:
   * - Missions: open contracts, cooldowns, earnings, server;
   * - Session (id `events`): this session, the server, Game.log events and People; Stats: Play
   *   time, Ships, Mission stats and Shard history;
   * - Recordings: recordings and the raw frame, then the endpoint and schema.
   * "Follow what I'm doing" (lib/follow.ts; the switch is on Cockpits > Display settings and in
   * Settings): on Live telemetry, once the window has been left alone for 10 s, a change of
   * what you do in game brings back Now with the Cockpit at the top. A tab you pick waits for
   * the next change; Missions & stats is never switched.
   * A link to a tab of the other page ("Open cockpit", "All runs in Stats") goes to that page.
   * A section with nothing to show is one row of the tab's "Not active" list
   * ([`sectionPlan`], [`rowsForTab`]). Above every tab but Now a glance bar keeps the
   * cockpit's key numbers in view. The tab list and the glance bar stick to the top.
   *
   * Relay settings open in a side drawer (RelayDrawer.svelte, `relay.panelOpen`): docked beside
   * the page when it is wide (the page makes room), over it when narrow. "Telemetry settings"
   * opens the quick settings the same way (QuickSettingsDrawer.svelte, `telePanels.quickOpen`):
   * notifications, sound, the bridge, and a link to all of Settings -> Add-ons -> Live telemetry. With LAN
   * view in the build (`lan.available`: every shipped one) "Pair a device" opens the pairing drawer the same way
   * (PairDrawer.svelte, `telePanels.pairOpen`). One drawer at a time: opening one closes the
   * others.
   *
   * The privacy note (`liveNote`) says where the live data goes: this PC only, the relay while
   * sharing, and the paired devices on the network while LAN view listens (`lan.sharing`).
   *
   * Replay: a recording plays into the same panels in place of the game (a "Replay" badge and
   * its controls replace the connection and Start/Stop); "Back to live" reads the game again.
   *
   * Lazy: the stream starts when the screen opens and stops when it closes (to a page outside
   * these two), unless the telemetry
   * display window still holds it (`telemetry.release`). The derived state
   * lives in `createTelemetryView` (lib/stores/telemetryView.svelte.ts). Frames come at most
   * 10 a second into one raw state; each panel reads only its values from it. Only the shown
   * tab's panels are mounted. With the mock backend the frames are synthetic.
   */
  import { onDestroy, onMount, setContext, untrack } from 'svelte';
  import Gauge from '@lucide/svelte/icons/gauge';
  import Play from '@lucide/svelte/icons/play';
  import Square from '@lucide/svelte/icons/square';
  import { Button } from '@/components/ui/button';
  import SetupLink from '@/components/common/SetupLink.svelte';
  import Empty from '@/components/common/Empty.svelte';
  import FullEmpty from '@/components/common/FullEmpty.svelte';
  import SelectField from '@/components/common/SelectField.svelte';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import ActionsPanel from '@/components/telemetry/ActionsPanel.svelte';
  import AlertsPanel from '@/components/telemetry/AlertsPanel.svelte';
  import Cockpit from '@/components/telemetry/Cockpit.svelte';
  import PortNotice from '@/components/telemetry/PortNotice.svelte';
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
  import RelayAskNotice from '@/components/telemetry/RelayAskNotice.svelte';
  import ReplayBar from '@/components/telemetry/ReplayBar.svelte';
  import TelemetryTabs from '@/components/telemetry/TelemetryTabs.svelte';
  import DesignerEntry from '@/components/designer/DesignerEntry.svelte';
  import { relay } from '@/lib/stores/relay.svelte';
  import { sharingNote } from '@/lib/relay';
  import { PAGE_SCREEN, PAGE_TABS, TELEMETRY_TAB_KEYS, liveNote, lastEventSeq, loadPageTabs, pageOfTab, rowsForTab, sectionPlan, tabBadges, type SectionId, type TelemetryPage, type TelemetryTab } from '@/lib/telemetry';
  import { swapIn } from '@/lib/motion';
  import { usageHeld as held } from '@/lib/usage';
  import { perfLineShown } from '@/lib/session';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import { createTelemetryView } from '@/lib/stores/telemetryView.svelte';
  import DisplayButton from '@/components/telemetry/displays/DisplayButton.svelte';
  import { telemetryAlerts } from '@/lib/stores/telemetryAlerts.svelte';
  import SoundMuteButton from '@/components/telemetry/SoundMuteButton.svelte';
  import QuickSettingsButton from '@/components/telemetry/QuickSettingsButton.svelte';
  import QuickSettingsDrawer from '@/components/telemetry/QuickSettingsDrawer.svelte';
  import { telePanels } from '@/lib/stores/telePanels.svelte';
  import { useFollow } from '@/lib/stores/follow.svelte';
  import { LIVE_FOLLOW } from '@/lib/follow';
  import PairButton from '@/components/telemetry/PairButton.svelte';
  import PairDrawer from '@/components/telemetry/PairDrawer.svelte';
  import { lan } from '@/lib/stores/lan.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import PressConfirm from '@/components/telemetry/controls/PressConfirm.svelte';
  import QuickBar from '@/components/telemetry/controls/QuickBar.svelte';
  import { controls } from '@/lib/stores/controls.svelte';
  import { localPad, mainReady } from '@/lib/actionsPad';
  import { DISPLAY_COCKPIT_BUTTONS_KEY, cockpitButtonsOn, parseCockpitButtons } from '@/lib/display';
  import { telemetryApi } from '@/lib/contract/telemetry';
  import { cn } from '@/lib/utils';
  import AppWindow from '@lucide/svelte/icons/app-window';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import DesignViewer from '@/components/designer/DesignViewer.svelte';
  import ShipModelCard from '@/components/telemetry/ShipModelCard.svelte';
  import { designer } from '@/lib/designer/store.svelte';
  import { screenGroups } from '@/lib/designer/screenGroups';
  import { readyDesigns } from '@/lib/stores/readyDesigns.svelte';
  import { viewHere } from '@/lib/designer/show';
  import { readTheme } from '@/lib/designer/themes';
  import { GALLERY_THEME_KEY } from '@/lib/designer/viewer';
  import { LIVE_DESIGN_KEY, LIVE_WIN, connectedParts, liveBody, liveDesign, liveDesignGone, liveFrameHeight, liveInput } from '@/lib/liveRoom';
  import { followPage } from '@/lib/followPage';
  import { displayWin } from '@/lib/stores/displayWin.svelte';
  import { bridge } from '@/lib/stores/bridge.svelte';
  import { shipModelWhat } from '@/lib/shipmodel';
  import { arenaChip } from '@/lib/usage';
  import { viewPlaces } from '@/lib/stores/viewPlaces.svelte';
  import { placeText, seatLine, seatView, shipLabel } from '@/lib/telemetry';
  import '@/components/designer/designer.css';

  /** Which sidebar page shows: Live telemetry or Missions & stats. */
  let { page = 'live' }: { page?: TelemetryPage } = $props();

  const uid = $props.id();
  const drawerId = `${uid}-relay`;
  const relayBtnId = `${uid}-relay-btn`;
  const quickId = `${uid}-quick`;
  const quickBtnId = `${uid}-quick-btn`;
  const pairId = `${uid}-pair`;
  const pairBtnId = `${uid}-pair-btn`;
  /** Room the docked drawers need on the right (px), from RelayDrawer, QuickSettingsDrawer and PairDrawer. */
  let relayReserve = $state(0);
  let quickReserve = $state(0);
  let pairReserve = $state(0);
  const reserve = $derived(Math.max(relay.on ? relayReserve : 0, quickReserve, pairReserve));
  // LAN view: whether this build has it ("Pair a device"), and whether it listens (the privacy note).
  onMount(() => lan.watch());
  // One side drawer at a time: the one opened last stays.
  $effect(() => {
    if (relay.panelOpen) untrack(() => ((telePanels.quickOpen = false), (telePanels.pairOpen = false)));
  });
  $effect(() => {
    if (telePanels.quickOpen) untrack(() => ((relay.panelOpen = false), (telePanels.pairOpen = false)));
  });
  $effect(() => {
    if (telePanels.pairOpen) untrack(() => ((relay.panelOpen = false), (telePanels.quickOpen = false)));
  });

  // ---- Tabs ----------------------------------------------------------------------------------
  function readTabs(): Record<TelemetryPage, TelemetryTab> {
    try {
      return loadPageTabs(localStorage);
    } catch {
      return { live: PAGE_TABS.live[0]!, missions: PAGE_TABS.missions[0]! };
    }
  }
  /** Each page's tab; the shown one is the page's. */
  const tabs = $state<Record<TelemetryPage, TelemetryTab>>(readTabs());
  // An open link (starorg-codex://open/missions?q=): Missions & stats has no search box, so
  // the link shows its Missions tab (not saved as your tab); the search text is not used.
  $effect(() => {
    if (page !== 'missions') return;
    if (app.takeOpenSearch('tele-missions') !== null) untrack(() => (tabs.missions = 'missions'));
  });
  const tab = $derived(tabs[page]);
  // A tab changed on this page: its content slides in from the side of the tab picked (no
  // remount; lib/motion.ts). Never on open or on a page change (spec 3.4).
  let tabPanel = $state<HTMLElement | null>(null);
  let shownTab = '';
  $effect(() => {
    const key = `${page}/${tab}`;
    untrack(() => {
      const [was, wasTab] = shownTab.split('/');
      shownTab = key;
      if (was !== page || !wasTab || wasTab === tab) return;
      const order = PAGE_TABS[page] as readonly string[];
      swapIn(tabPanel, order.indexOf(tab) > order.indexOf(wasTab) ? 1 : -1);
    });
  });
  // Following shows Now and the Cockpit without saving the tab: the remembered one stays yours.
  const follow = useFollow({
    active: () => page === 'live',
    go: (to) => {
      tabs.live = LIVE_FOLLOW[to];
      document.getElementById('main')?.scrollTo({ top: 0 });
    },
  });
  function selectTab(t: TelemetryTab) {
    follow.picked();
    const p = pageOfTab(t);
    tabs[p] = t;
    try {
      localStorage.setItem(TELEMETRY_TAB_KEYS[p], t);
    } catch {
      /* storage blocked: remembered for this session only */
    }
  }
  /**
   * "Open cockpit", "All runs in Stats", the Missions panel's session link: the tab, then the
   * page's top. A tab of the other page goes to that page (the navigation moves focus to the page).
   */
  function showTab(t: TelemetryTab) {
    selectTab(t);
    const p = pageOfTab(t);
    if (p !== page) {
      app.go(PAGE_SCREEN[p]);
      return;
    }
    document.getElementById('main')?.scrollTo({ top: 0 });
    document.getElementById(`${uid}-tab-${t}`)?.focus({ preventScroll: true });
  }

  // The page's derived state and its Start / Stop, shared with the telemetry display window.
  const v = createTelemetryView({ autoStart: true, missionsPollMs: () => (tab === 'missions' ? 0 : tab === 'events' ? 2000 : 5000) });
  const st = $derived(v.st);
  const offered = $derived(v.offered);
  const key = (c: { install: string; channel: string }) => `${c.install}/${c.channel}`;
  const target = $derived(v.target);
  const targetKey = $derived(v.targetKey);
  const running = $derived(v.running);
  const view = $derived(v.view);
  const replay = $derived(v.replay);

  const enabled = $derived(v.enabled);
  const gamelogOn = $derived(v.gamelogOn);
  const peopleOn = $derived(v.peopleOn);
  /** "Shard history": rows are kept and logbackups read in (its own switch under Game.log events). */
  const sessionsOn = $derived(v.sessionsOn);
  /** Rows of the join history kept from earlier (its panel shows with Game.log off too). */
  const savedSessions = $derived(Array.isArray(telemetry.sessions?.items) ? telemetry.sessions.items.length : 0);
  /** "Missions": open contracts, cooldowns, earnings and server health (its own switch under Game.log events). */
  const missionsOn = $derived(v.missionsOn);
  // The screen reads the alerts, the recordings and the history itself: whether each is a card
  // or a row of the "Not active" list depends on them.
  onMount(() => {
    void telemetry.loadSessions();
    void telemetry.loadUsage();
    void telemetryAlerts.load();
    void telemetry.loadRecordings();
    void telemetry.pollHistory();
  });
  /** The privacy note: this PC only, the relay (a build with it) and LAN view while they send. */
  const note = $derived(liveNote(sharingNote(relay.status), relay.status?.host ?? null, lan.sharing));
  /** Data leaves this PC (relay sending or LAN view on): the note is shown, never folded away. */
  const sending = $derived(sharingNote(relay.status) === 'sharing' || lan.sharing);
  const openSettings = () => ((app.settingsSection = 'telemetry'), app.go('settings'));

  // Leaving the screen lets go of the stream: it stops unless the telemetry display holds it.
  onDestroy(() => void telemetry.release());
  // A dangerous press's question still open when the page closes is dropped, never shown later.
  onDestroy(() => {
    controls.confirmOpen = false;
    controls.confirm = null;
  });

  const frame = $derived(v.frame);
  const hasFrame = $derived(v.hasFrame);
  const inReplay = $derived(v.inReplay);
  const hero = $derived(v.hero);
  const where = $derived(v.where);

  const alertsOn = $derived((telemetryAlerts.settings?.notifications ?? 'off') !== 'off');
  const alertCount = $derived(Array.isArray(telemetryAlerts.recent) ? telemetryAlerts.recent.length : 0);
  const connected = $derived(v.connected);
  const gameContext = $derived(v.gameContext);
  const perfNow = $derived(v.perfNow);
  const perfNote = $derived(v.perfNote);
  const pcItems = $derived(v.pcItems);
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

  // ---- Game controls: the Actions tab and the quick bar share one list, poller and press book
  // (lib/stores/controls.svelte.ts). The gate is the Actions tab's: "Allow game actions", and no
  // replay; the Rust gate behind telemetry_trigger decides each press.
  controls.configure({ transport: localPad(telemetryApi), listWhen: 'always' });
  const controlsReady = $derived(mainReady({ settings: st?.settings, replay: !!replay }));
  $effect(() => {
    const r = controlsReady;
    const up = connected;
    untrack(() => controls.sync(r, up));
  });
  // "Cockpit buttons" (Cockpits > Display settings; one switch for both PC windows, on by default):
  // the cockpit's lamps, gauges and pills press their game actions.
  function readCockpitButtons(): boolean {
    try {
      return cockpitButtonsOn(localStorage);
    } catch {
      return true;
    }
  }
  let cockpitButtons = $state(readCockpitButtons());
  onMount(() => {
    const onStorage = (e: StorageEvent) => {
      if (e.key === DISPLAY_COCKPIT_BUTTONS_KEY) cockpitButtons = parseCockpitButtons(e.newValue) ?? cockpitButtons;
    };
    window.addEventListener('storage', onStorage);
    return () => window.removeEventListener('storage', onStorage);
  });
  /** No new frame for 3 s (the frames' own age, or the control states say so), or the link went: the figures are old. */
  const linkStale = $derived(!inReplay && !!frame && (telemetry.link.state !== 'connected' || telemetry.frameStale || !!controls.states?.stale));
  const showAlerts = $derived(card('alerts'));
  const showActions = $derived(card('actions'));
  const showRecordings = $derived(card('recordings'));
  const showRaw = $derived(card('raw'));

  // ---- The telemetry display window (docs/plans/specs/telemetry-display-window.md) ----------

  const toggle = () => v.toggle();
  const startFresh = () => v.startFresh();
  const backToLive = () => v.backToLive();

  // ---- Badges --------------------------------------------------------------------------------
  const warnings = $derived(v.warnings);
  const events = $derived(gamelogOn && Array.isArray(telemetry.gamelog?.events) ? telemetry.gamelog.events : null);
  const lastSeq = $derived(lastEventSeq(events));
  /** The newest event seen on the Session tab (id `events`); the first read is the baseline (nothing is "new" on open). */
  let eventsSeen = $state<number | null>(null);
  $effect(() => {
    const last = lastSeq;
    if (last === null) return;
    if (tab === 'events' || untrack(() => eventsSeen) === null) eventsSeen = last;
  });
  /** Open contracts: the Missions panel's own count while shown, else read by the view every 5 s (2 s on the Session tab). */
  const openContracts = $derived(v.openContracts);
  /** The missions view read by the view (for the Session tab's session and server cards). */
  const missionsView = $derived(v.missionsView);
  const missionsLoaded = $derived(v.missionsLoaded);
  const missionsAt = $derived(v.missionsAt);
  let openSeen = $state<number | null>(null);
  $effect(() => {
    const n = openContracts;
    if (n === null) return;
    if (tab === 'missions' || untrack(() => openSeen) === null) openSeen = n;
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
  const savedRuns = $derived(v.savedRuns);
  const statsShown = $derived(gamelogOn || savedSessions > 0 || missionsOn || savedRuns > 0 || usageHeld);
  const usageRev = $derived(v.usageRev);
  const away = $derived(v.away);
  const arena = $derived(v.arena);

  // ---- The cockpit on Now: one renderer for the live data (lib/liveRoom.ts) -------------------
  // The page only draws it: the stream is the page's own (`createTelemetryView` above, held once and
  // let go on leaving); the viewer adds the window's counted signals poll (`signals.hold`), as in
  // Cockpit view, never a second start.
  designer.ensure();
  function readChoice(): string | null {
    try {
      return localStorage.getItem(LIVE_DESIGN_KEY);
    } catch {
      return null;
    }
  }
  let liveChoice = $state(readChoice());
  /** The look picked on Cockpits, as a cockpit opened from there has (read again each time the page opens). */
  const liveTheme = readTheme('gallery', GALLERY_THEME_KEY);
  const liveShown = $derived(liveDesign(designer.shown, liveChoice));
  const liveGone = $derived(liveDesignGone(designer.shown, liveChoice, designer.loaded));
  const liveGroups = $derived(screenGroups(designer.designs, designer.packItems, readyDesigns()));
  function pickLive(id: string) {
    liveChoice = id;
    try {
      localStorage.setItem(LIVE_DESIGN_KEY, id);
    } catch {
      /* storage blocked: for this visit only */
    }
  }
  const coarse = typeof matchMedia === 'function' && matchMedia('(pointer: coarse)').matches;
  const inShip = $derived(!!frame?.snapshot.ship);
  const body = $derived(liveBody({ hasFrame, hero: !!hero, away: away?.kind ?? null, inShip }));
  const liveIn = $derived(liveInput({ buttons: cockpitButtons, replay: inReplay, coarse }));
  const liveContext = $derived(followPage(inReplay ? null : telemetry.context, frame?.snapshot));
  /** The lines the standby block's live body had over the figures: where, the match, a stale link. */
  const places = viewPlaces(LIVE_WIN);
  const livePlace = $derived(places.on ? placeText(frame?.snapshot.place) : null);
  /** Game.log's line on it, where the frame names no place. */
  const liveWhere = $derived(places.on ? where : null);
  const liveCrime = $derived(frame?.snapshot.actor?.crime_stat ?? null);
  const liveArena = $derived(arenaChip(arena));
  const liveModel = $derived(inShip ? shipModelWhat(frame?.snapshot.ship?.class_name, inReplay ? null : telemetry.context?.ship) : null);
  const liveShipName = $derived(shipLabel(frame?.snapshot.ship?.name));
  /** The seat and operator mode, as the standby block's header has them (Cockpit.svelte). */
  const liveSeat = $derived(inShip ? seatLine(inReplay ? null : telemetry.context, frame?.snapshot.actor ?? null).seat : null);
  /** Another seat reads 0 for the pilot's instruments: the cockpit draws them raw, so the line says so (`seatView`). */
  const liveBlind = $derived(seatView(frame?.snapshot, inReplay ? null : (telemetry.context?.mode ?? null)).blind);
  // In a replay a value with no data is one the recording lacks, not a silent game (BannerElement.svelte).
  setContext('cockpit-replay', () => inReplay);
  /** The cockpit's height: the room under it with the page at its top (`liveFrameHeight`), so it shows whole on open. */
  let liveFrameH = $state<number | null>(null);
  function fitFrame(node: HTMLElement) {
    const area = document.getElementById('main');
    const root = node.closest<HTMLElement>('[data-tele-root]');
    if (!area || typeof ResizeObserver !== 'function') return;
    const fit = () => {
      // The viewer's page area (DesignPage.svelte): its width, and the frame's height around it.
      const pg = node.querySelector<HTMLElement>('.dz-scroll');
      const page = pg && pg.clientHeight > 0 ? { width: pg.clientWidth, chrome: node.clientHeight - pg.clientHeight } : null;
      const h = liveFrameHeight({ areaTop: area.getBoundingClientRect().top, areaHeight: area.clientHeight, scrollTop: area.scrollTop, frameTop: node.getBoundingClientRect().top, below: 12, page });
      if (h !== liveFrameH) liveFrameH = h;
    };
    fit();
    // The scroll area's size, and the page above the cockpit (a line coming or going).
    const o = new ResizeObserver(fit);
    o.observe(area);
    if (root) o.observe(root);
    // The viewer drawn (or another cockpit picked): its page area is measured then.
    const pages = new MutationObserver(fit);
    pages.observe(node, { childList: true });
    return { destroy: () => (o.disconnect(), pages.disconnect()) };
  }
  /** Why the embedded cockpit presses nothing, when the reason is this page's (the quick bar says the rest). */
  const liveViewWhy = $derived(liveIn !== 'view' ? null : inReplay ? 'Buttons off: a replay is playing, nothing is sent to the game.' : 'Buttons off: "Cockpit buttons" is off (Cockpits > Display settings).');

  // ---- Connected: what receives the live data now (Live telemetry only) ----------------------
  $effect(() => displayWin.watch());
  $effect(() => {
    if (page === 'live') return bridge.watch();
  });
  const connectedNow = $derived(
    connectedParts({
      windows: displayWin.openSlots.length,
      devices: lan.available && lan.status && Array.isArray(lan.status.devices) ? lan.status.devices : null,
      relay: relay.on && relay.status ? { sending: sharingNote(relay.status) === 'sharing', connected: relay.status.publisher?.state === 'connected' } : null,
      bridge: bridge.st ? { state: bridge.st.state, streams: bridge.st.streams } : null,
    }),
  );
</script>

{#if !st?.settings.enabled}
  <FullEmpty icon={Gauge} title="Live telemetry is off">
    Turn it on under Settings > Add-ons > Live telemetry. It reads the game's own local service on this computer, for 5.0 builds and newer.
    {#snippet actions()}<Button onclick={openSettings}>Open Settings</Button><SetupLink only="telemetry" label="Set it up step by step" />{/snippet}
  </FullEmpty>
{:else if offered.length === 0}
  <FullEmpty icon={Gauge} title="No 5.0 channel">None of your channels runs game version 5.0 or newer yet. Live telemetry is offered for those only.</FullEmpty>
{:else}
  <div class="@container/tele grid grid-cols-[minmax(0,1fr)] gap-3" data-tele-root style:padding-right={reserve ? `${reserve}px` : undefined}>
    <!-- One status row: the states on the left (with "How this works", the privacy note, folded
         while nothing leaves this PC and shown in full while the relay or LAN view sends),
         the page's actions on the right. -->
    <div class="flex flex-wrap items-center gap-x-4 gap-y-2" data-tele-status>
      <div class="flex min-w-0 flex-[1_1_22rem] flex-wrap items-center gap-2" role="group" aria-label="Status">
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
        <RelayIndicator part="pill" id={relayBtnId} controls={drawerId} />
        {#if gameContext}<span class="text-[12px]" title={gameContext.hint} aria-label={`Now: ${gameContext.hint}`}><span class="text-muted-foreground">Now:</span>{' '}<span class="font-medium">{gameContext.word}</span></span>{/if}
        {#if frame}<span class="mono text-muted-foreground text-[12px]">Frame {frame.seq}</span>{/if}
        {#if sending}
          <p class="basis-full max-w-[90ch] text-[12px]" role="note">{note}</p>
        {:else}
          <details class="tele-how text-[12px]">
            <summary class="text-muted-foreground hover:text-foreground focus-visible:ring-ring/60 cursor-pointer rounded-sm transition-colors duration-[120ms] outline-none focus-visible:ring-2 motion-reduce:transition-none">How this works</summary>
            <p class="mt-1 max-w-[90ch]" role="note">{note}</p>
          </details>
        {/if}
      </div>
      <div class="ml-auto flex flex-wrap items-center justify-end gap-2" role="group" aria-label="Live telemetry actions">
        <SoundMuteButton />
        <RelayIndicator part="button" id={relayBtnId} controls={drawerId} />
        <QuickSettingsButton id={quickBtnId} controls={quickId} />
        {#if lan.available}<PairButton id={pairBtnId} controls={pairId} />{/if}
        <!-- On Now it sits beside "Shown here", with the other ways to open a cockpit. -->
        {#if !(page === 'live' && tab === 'now')}<DisplayButton />{/if}
        {#if !replay}
          <Button size="sm" onclick={toggle} disabled={!target || telemetry.starting}>
            {#if running}<Square aria-hidden="true" /> Stop{:else if telemetry.starting}<Play aria-hidden="true" /> Starting…{:else}<Play aria-hidden="true" /> Start{/if}
          </Button>
        {/if}
      </div>
    </div>
    <p class={cn('text-muted-foreground -mt-1 max-w-[90ch] text-[12px]', !statusLine && 'sr-only')} aria-live="polite">{statusLine}</p>
    {#if !replay}<PortNotice />{/if}
    <!-- "Reconnect to the last room?" and the game-closed clock: a quiet notice, never a dialog. -->
    <RelayAskNotice />
    {#if page === 'live' && connectedNow.length}
      <!-- What receives the live data now: each part from its own store, linking to its page. -->
      <ul class="text-muted-foreground -mt-1 flex flex-wrap items-baseline gap-x-4 gap-y-1 text-[12px]" aria-label="Connected" data-tele-connected>
        <li class="text-foreground font-medium" aria-hidden="true">Connected</li>
        {#each connectedNow as c (c.id)}
          <li>
            <button type="button" class="hover:text-foreground focus-visible:ring-ring/60 cursor-pointer rounded-sm underline-offset-2 transition-colors duration-[120ms] outline-none hover:underline focus-visible:ring-2 motion-reduce:transition-none" onclick={() => app.go(c.screen)} data-connected={c.id}>
              {c.label}: <span class={c.active ? 'text-foreground font-medium' : ''}>{c.value}</span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}

    <!-- The quick bar, the tab list and the glance bar stay at the top while the page scrolls; the
         tabs sit right above their content. On the main window the bar is brief while nothing can be
         pressed: the cockpit and the Actions tab say why beside their own buttons. -->
    <div class="bg-background sticky -top-4 z-10 -mx-3 px-3 sm:-top-5 sm:-mx-6 sm:px-6">
      {#if page === 'live'}<QuickBar surface="main" brief class="-mx-1 border-x-0 border-t-0 border-b" />{/if}
      <TelemetryTabs {page} {tab} {badges} idBase={uid} onselect={selectTab} onother={(p) => app.go(PAGE_SCREEN[p])} />
      {#if tab !== 'now'}<GlanceBar {frame} mode={replay ? null : (telemetry.context?.mode ?? null)} {warnings} onopen={() => showTab('now')} />{/if}
    </div>

    <div bind:this={tabPanel} id="{uid}-panel" role="tabpanel" aria-labelledby="{uid}-tab-{tab}" tabindex="0" class="focus-visible:ring-ring/60 grid gap-3 rounded-xl outline-none focus-visible:ring-2">
      {#if tab === 'now'}
        <!-- "Shown here": the cockpit this page draws, and the ways to open one elsewhere. -->
        <div class="flex flex-wrap items-end gap-x-3 gap-y-2" role="group" aria-label="Cockpit on this page" data-live-picker>
          <div class="grid gap-1 @min-[860px]/tele:flex @min-[860px]/tele:items-center @min-[860px]/tele:gap-2">
            <label for="{uid}-shown" class="text-[12px] font-medium">Shown here</label>
            <select id="{uid}-shown" class="border-input bg-background focus-visible:ring-ring/60 h-8 max-w-[min(20rem,70vw)] rounded-md border px-2 text-[13px] outline-none focus-visible:ring-2" value={liveShown.id} onchange={(e) => pickLive(e.currentTarget.value)} aria-describedby={liveGone ? `${uid}-shown-gone` : undefined}>
              {#each liveGroups as g (g.key)}
                <optgroup label={g.label}>{#each g.screens as s (s.id)}<option value={s.id}>{s.name}</option>{/each}</optgroup>
              {/each}
            </select>
          </div>
          <Button size="sm" variant="outline" onclick={() => viewHere(liveShown.id, false, liveTheme)}><AppWindow aria-hidden="true" /> Open in window</Button>
          <DisplayButton />
          <Button size="sm" variant="link" class="px-1" onclick={() => app.go('tele-screens')}>All cockpits</Button>
          {#if liveGone}
            <p id="{uid}-shown-gone" class="text-muted-foreground flex basis-full flex-wrap items-baseline gap-x-2 text-[12px]" role="status">
              The cockpit picked here is gone. Full dashboard shows in its place.
              <Button size="sm" variant="link" class="h-auto px-0 py-0 text-[12px]" onclick={() => pickLive(liveShown.id)}>Keep Full dashboard</Button>
            </p>
          {/if}
        </div>
        <div class="grid">
          {#if replay}<ReplayBar class="rounded-t-xl rounded-b-none border-b-0" {replay} onlive={() => void backToLive()} />{/if}
          {#if body === 'standby'}
            <Cockpit class={replay ? 'rounded-t-none' : ''} buttons={cockpitButtons} replay={inReplay} stale={linkStale} {frame} context={replay ? null : telemetry.context} {hero} {where} starting={telemetry.starting} canStart={!!target} onstart={() => void startFresh()} onsettings={openSettings} {away} {arena} onstats={() => showTab('stats')} injuries={gamelogOn && !inReplay ? (telemetry.gamelog?.signals?.injuries ?? null) : null} />
          {:else}
            <section aria-label="Cockpit" class={cn('bg-card grid gap-2 rounded-xl border p-2', replay && 'rounded-t-none')} data-live-cockpit={liveShown.id} data-stale={linkStale || undefined}>
              {#if livePlace || liveWhere || liveArena || linkStale || liveViewWhy || liveSeat || liveBlind || (liveCrime !== null && liveCrime >= 1)}
                <div class="flex flex-wrap items-baseline gap-x-3 gap-y-1 px-1 text-[12px]">
                  {#if linkStale}<span class="text-foreground inline-flex items-center gap-1.5 font-semibold" role="status"><TriangleAlert class="text-warning size-[1.05em] shrink-0" aria-hidden="true" />Link stale: no new data, the values are the last ones.</span>{/if}
                  {#if liveSeat}<span class="text-foreground font-medium">{liveSeat}</span>{/if}
                  {#if liveBlind}<span class="text-foreground">Not the pilot's seat: fuel reads 0 here and is unknown, and so are speed, heading, vertical speed and G while they read 0.</span>{/if}
                  {#if livePlace}<span class="text-muted-foreground break-words"><span class="@max-[860px]/tele:hidden">{livePlace.full}</span><span class="@min-[860px]/tele:hidden">{livePlace.short}</span></span>{:else if liveWhere}<span class="text-muted-foreground break-words">{liveWhere}</span>{/if}
                  {#if frame?.snapshot.place?.armistice === true}<span class="border-info/40 text-info rounded-md border px-1.5 py-px text-[11.5px]">Armistice zone</span>{/if}
                  {#if liveCrime !== null && liveCrime >= 1}<span class="border-warning/50 bg-warning/10 text-warning rounded-md border px-1.5 py-px text-[11.5px] font-semibold">CrimeStat {liveCrime}</span>{/if}
                  {#if liveArena}<span><span class="text-info font-medium">{liveArena.text}</span> <span class="text-muted-foreground">This match: {liveArena.counts}</span></span>{/if}
                  {#if liveViewWhy}<span class="text-muted-foreground ml-auto">{liveViewWhy}</span>{/if}
                </div>
              {/if}
              <div class="dz dz-frame h-[clamp(18rem,62dvh,40rem)]" style:height={liveFrameH ? `${liveFrameH}px` : undefined} use:fitFrame>
                {#key liveShown.id}<DesignViewer design={liveShown} theme={liveTheme} win={LIVE_WIN} input={liveIn} context={liveContext} embedded />{/key}
              </div>
              {#if liveModel}<ShipModelCard what={liveModel} name={liveShipName} />{/if}
            </section>
          {/if}
        </div>
        {#if perfLineShown(card('missions'), pcItems.length, perfNote)}<ThisPcLine items={pcItems} note={perfNote} />{/if}
        {#if showAlerts}<AlertsPanel />{/if}
        {#if card('history')}<HistoryPanel />{/if}
        <DesignerEntry />
      {:else if tab === 'actions'}
        {#if showActions}<ActionsPanel />{/if}
      {:else if tab === 'missions'}
        {#if card('missions')}<MissionsPanel bind:historyRev={v.missionsRev} bind:openCount={v.openContracts} onsession={() => showTab('events')} />{/if}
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
            <MissionStatsPanel historyRev={missionsOn ? v.missionsRev : null} onruns={(c) => ((v.savedRuns = c.runs), (v.savedComplete = c.complete))} />
          {/if}
          {#if gamelogOn || savedSessions > 0}
            <SessionsPanel current={telemetry.gamelog?.stint ?? null} rev={telemetry.gamelog?.sessions_rev ?? null} reading={sessionsOn} />
          {/if}
        {:else}
          <Empty class="rounded-xl border border-dashed">
            Play time, ships, mission stats and the shard history fill in from Game.log and the live data. Turn on "Read Game.log events", then "Missions" and "Shard history", under Settings > Add-ons > Live telemetry.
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
  {#if relay.on}
    <RelayDrawer id={drawerId} returnTo={relayBtnId} bind:reserve={relayReserve} />
  {/if}
  <PressConfirm />
  <QuickSettingsDrawer id={quickId} returnTo={quickBtnId} bind:reserve={quickReserve} />
  {#if lan.available}
    <PairDrawer id={pairId} returnTo={pairBtnId} bind:reserve={pairReserve} />
  {/if}
{/if}

<style>
  /* "How this works" open: the note takes the row's full width under the states. */
  .tele-how[open] {
    flex-basis: 100%;
  }
</style>
