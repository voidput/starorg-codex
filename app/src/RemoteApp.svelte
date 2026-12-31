<script lang="ts">
  /**
   * LAN view's paired page (docs/plans/specs/telemetry-lan-view.md): the telemetry display's
   * pages on the player's own phone or tablet, read from the PC over the home network.
   *
   * - Not paired: the pairing screen (RemotePair.svelte). Paired: the display's pages
   *   (DisplayShell.svelte) through the remote transport (lib/remote/transport.ts), which
   *   calls only the read-only views the PC serves.
   * - No Start, no window controls, no settings, no toast here (`quietAlerts`). Alerts show as
   *   banners (RemoteAlerts.svelte), visual only until the player turns on "Sound on this device"; then
   *   each new alert plays here what the PC chose for it, whatever the PC itself plays. Old and
   *   repeated alerts are dropped (`AlertGate`, lib/remote/sound.ts).
   * - Actions (stage 5, ActionsPad.svelte, shared with the PC's display window; `remotePad`): a tab only while the PC allows this device to
   *   press (`/api/me`, asked every 4 s); the PC's switch, its "Allow game actions" and a
   *   running game decide, and the page shows why a press cannot go through.
   * - The Helmet key where there is no air asks once more in this page (PressConfirm.svelte,
   *   lib/cockpit/helmetAir.ts); the PC gets one plain press, never a confirmation.
   * - Quick bar (QuickBar.svelte) pinned under the pages while the PC allows this device to
   *   press: this device's own bar (its own storage), dangerous actions inert ("On the PC only").
   * - Cockpit buttons (stage 1.5): the Cockpit page's lamps, gauges and pills press while the PC
   *   allows this device to press (its own "Allow actions", not the PC's "Cockpit buttons"); a
   *   tap is always a tap here (no hold is sent), dangerous lamps read "On the PC only", and a
   *   lost connection makes the cockpit read as stale (nothing presses).
   * - Screens (RemoteScreens.svelte, loaded when first needed): a tab only while the PC shows
   *   screens on this device (`/api/me`); an open screen takes the whole page (an alert is one
   *   line over it, AlertNow.svelte) and is opened again after a reload, until it is closed. The PC can set one
   *   for this device: it opens over the page once, each time it is set (`ScreenChoice`); after
   *   that Back or another pick here stands.
   * - "This device" (RemoteDevice.svelte): its name on the PC, the PC's address, "Sound on this
   *   device" with its own volumes, Mute and Critical only (RemoteSound.svelte, kept here), and "Forget this device",
   *   which deletes the key this browser keeps; removing the device on the PC ends it there,
   *   and the page says so ("Removed on the PC") with a way back to pairing.
   * - The PC dropped away: a banner says the page is trying again and the bar's link badge
   *   reads "Reconnecting", so the last frame is not taken for live data. The banner, "Connecting
   *   to your PC…" and the cockpit's standby draw the PC app to game link (LinkDiagram.svelte,
   *   lib/linkDiagram.ts); "Removed on the PC" keeps its own screen.
   * - Demo (`?backend=mock` only): `&link=lost` shows the banner, `&link=removed` the removed
   *   screen, `&pair=refused&reason=<reason>&via=qr|code` a pairing refusal's sentence,
   *   `&note=no_line|start_failed` the PC's reason for not streaming (lib/contract/mock.ts);
   *   `&actions=ready|game_actions_off|not_running` a device allowed to press (none: not
   *   allowed), `&screens=1` one that may show screens, `&view=actions|device|screens` opens that
   *   view, `&screen=<id>` that ready-made screen, `&alerts=1` shows alert banners (and the
   *   edge frame, critical), `&alerts=warn` a warning's banner and frame alone.
   *   `&sound=1` starts with "Sound on this device" on.
   * - Each alert that fires with a banner blinks the page's edge in its colour for a few seconds
   *   (AlertFrame.svelte; the most severe of an event's, a lesser one leaves a stronger frame).
   */
  import { onDestroy, onMount, untrack } from 'svelte';
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import Unlink from '@lucide/svelte/icons/unlink';
  import WifiOff from '@lucide/svelte/icons/wifi-off';
  import { leave, rise, slide } from '@/lib/motion';
  import DisplayShell, { type ShellBar } from '@/components/telemetry/display/DisplayShell.svelte';
  import ActionsPad from '@/components/telemetry/display/ActionsPad.svelte';
  import RemoteAlerts from '@/components/remote/RemoteAlerts.svelte';
  import RemoteBar from '@/components/remote/RemoteBar.svelte';
  import RemoteDevice from '@/components/remote/RemoteDevice.svelte';
  import AlertFrame from '@/components/telemetry/AlertFrame.svelte';
  import AlertNow from '@/components/telemetry/AlertNow.svelte';
  import { topFired, type NowFire } from '@/lib/alertFrame';
  import RemotePair from '@/components/remote/RemotePair.svelte';
  import { setTransport } from '@/lib/contract/client';
  import { telemetryApi, type TelemetryAlert } from '@/lib/contract/telemetry';
  import { DISPLAY_PAGES, DISPLAY_PAGE_KEY, parsePage, type DisplayPage } from '@/lib/display';
  import { remotePad } from '@/lib/actionsPad';
  import { demoActionsApi, parseReady, showActionsTab, type ActionsReady, type RemoteActionsApi } from '@/lib/remote/actions';
  import { forgetPaired, loadPaired, savePaired, forgetPending, loadSecret, saveSecret, secretFromHash, type Paired } from '@/lib/remote/protocol';
  import { createRemoteTransport, unpairedTransport, type RemoteTransport } from '@/lib/remote/transport';
  import { FILL_SCREEN, REMOTE_FILL_KEY, ScreenChoice, isScreenId, offersFill, type PcScreen, type RemoteScreensApi } from '@/lib/remote/screens';
  import { windowStore } from '@/lib/remote/windowStore';
  import { lanNoteOf, remoteHero, takeBanners, type AlertBanner } from '@/lib/remote/view';
  import LinkDiagram from '@/components/telemetry/LinkDiagram.svelte';
  import { LINK_DIAGRAM } from '@/lib/linkDiagram';
  import { AlertGate, forgetSound, loadSound, saveSound, SOUND_KEY, SOUND_OFF, type SoundPrefs } from '@/lib/remote/sound';
  import RemoteSound from '@/components/remote/RemoteSound.svelte';
  import { planOfAlert, playbackSteps } from '@/lib/soundPlan';
  import { canPlay, ensureRunning, keepAudioAlive, onAudioState, playSteps, setFileLoader, stopAll, unlock, warmVoices } from '@/lib/alertSound';
  import { AlertPlayer } from '@/lib/telemetryAlerts';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import { useMakerTheme } from '@/lib/makerThemeApply.svelte';
  import QuickBar from '@/components/telemetry/controls/QuickBar.svelte';
  import PressConfirm from '@/components/telemetry/controls/PressConfirm.svelte';
  import { controls } from '@/lib/stores/controls.svelte';

  telemetry.quietAlerts = true;
  // The ship maker theme as the PC applies it (its events' `maker`).
  useMakerTheme({ remote: true });

  const params = new URLSearchParams(window.location.search);
  const mock = params.get('backend') === 'mock';
  const demoPair = mock ? params.get('pair') : null;
  const demoLink = mock ? params.get('link') : null;
  // `&pair=refused&reason=locked&via=code`: a refusal's sentence (renders only).
  const demoReason = mock ? (params.get('reason') as import('@/lib/remote/view').PairReason | null) : null;
  const demoVia = mock ? (params.get('via') === 'code' ? 'code' : params.get('via') === 'qr' ? 'qr' : null) : null;
  const demoActions = mock && params.get('actions') ? parseReady(params.get('actions')) : null;
  const demoView = mock ? params.get('view') : null;
  const demoScreens = mock && params.get('screens') === '1';
  const demoAlerts = mock && (params.get('alerts') === '1' || params.get('alerts') === 'warn');
  const demoWarnOnly = mock && params.get('alerts') === 'warn';
  const base = window.location.origin;
  const storage = (() => {
    try {
      return window.localStorage;
    } catch {
      return null;
    }
  })();

  // The QR's secret: read at load, then taken out of the address bar (and so out of history).
  // A QR link opened again while this tab is open (a new code from the PC) reaches it as a
  // fragment change, without a reload: read it then too, or the page pairs with the old code.
  // Kept for this tab until it is used or refused, so a refresh does not lose it.
  const tab = (() => {
    try {
      return window.sessionStorage;
    } catch {
      return null;
    }
  })();
  /** This window's own first: two windows of one device each keep their screen and page. */
  const own = windowStore(tab, storage);
  const firstSecret = secretFromHash(window.location.hash);
  if (firstSecret) saveSecret(tab, firstSecret, Date.now());
  let secret = $state(firstSecret ?? loadSecret(tab, Date.now()));
  if (firstSecret) history.replaceState(null, '', window.location.pathname + window.location.search);
  function onHash() {
    const s = secretFromHash(window.location.hash);
    if (!s) return;
    history.replaceState(null, '', window.location.pathname + window.location.search);
    saveSecret(tab, s, Date.now());
    secret = s;
  }

  let paired = $state<Paired | null>(mock ? (demoPair ? null : { device: '0011223344556677', key: '00'.repeat(32) }) : loadPaired(storage));
  let ready = $state(false);
  // The event stream dropped and is being tried again.
  let lost = $state(demoLink === 'lost');
  // The PC no longer knows this device (removed there): the key is forgotten already.
  let removed = $state(demoLink === 'removed');
  const onLink = (up: boolean) => (lost = !up);

  // ---- alerts: banners, and a sound once the player turned it on here (kept on this device) --
  let banners = $state<AlertBanner[]>([]);
  let sound = $state.raw<SoundPrefs>(mock ? { ...SOUND_OFF, on: params.get('sound') === '1' } : loadSound(storage));
  /** The browser lets this page play now (it waits for a tap after a load). */
  let audible = $state(canPlay());
  const gate = new AlertGate(mock ? null : storage);
  /** The edge frame's latest alert (AlertFrame.svelte). */
  let frameFire = $state.raw<NowFire | null>(null);
  const onAlerts = (list: TelemetryAlert[], sent: number | null = null) => {
    // Removed on the PC: a late event from the old session shows nothing.
    if (removed) return;
    const fired = gate.take(list, sent, Date.now());
    if (!fired.length) return;
    banners = takeBanners(banners, fired, Date.now());
    const top = topFired(fired);
    if (top) frameFire = { ...top, seq: (frameFire?.seq ?? 0) + 1, at: Date.now() };
    // Only a page that can play claims an alert: another tab of this browser may be the one.
    if (sound.on) void ensureRunning().then((ok) => ok && sound.on && player.submit(gate.claim(fired, sent, (a) => stepsOf(a).length > 0)));
  };
  // One alert at a time, as in the app's windows: critical alerts and higher missile stages cut in.
  const stepsOf = (a: TelemetryAlert) => playbackSteps(planOfAlert(a), a.severity, sound).steps;
  const player = new AlertPlayer({
    steps: stepsOf,
    play: (steps, severity) => playSteps(steps, severity),
    stopAll,
  });
  // The user's own files, from the PC by id; what it does not send plays its tone.
  setFileLoader((id) => (remote && !removed ? remote.sound(id) : Promise.reject(new Error('no PC'))));
  function takeSound(p: SoundPrefs) {
    // Off or muted: what sounds stops now; critical only holds for the next alert.
    if (!p.on || p.muted) player.stop();
    sound = p;
  }
  function setSound(p: SoundPrefs) {
    if (p.on) unlock();
    takeSound(p);
    if (!mock) saveSound(storage, p);
  }
  /** Another tab of this browser changed them (or forgot the device): one set of choices per device. */
  const onSoundStored = (e: StorageEvent) => {
    if (!mock && !removed && (e.key === SOUND_KEY || e.key === null)) takeSound(loadSound(storage));
  };
  function testSound() {
    unlock();
    const plan = { tone: 'critical', speech: null, file: null, fallback_tone: 'critical', voice: null };
    void playSteps(playbackSteps(plan, 'critical', sound).steps, 'critical');
  }
  // Sound stays on once turned on, also after a reload: a tap, focus or the page coming back
  // resumes the audio (browsers start it only after a tap), and runs what a hidden page's late
  // timer held back.
  const stopAlive = keepAudioAlive({ wants: () => sound.on, onWake: () => player.wake() });
  const stopState = onAudioState((running) => (audible = running));
  onDestroy(() => {
    stopAlive();
    stopState();
    setFileLoader(null);
    player.stop();
  });
  const dismiss = (rule: string) => (banners = banners.filter((b) => b.rule !== rule));
  // Gone banners leave on their own.
  $effect(() => {
    if (!banners.length) return;
    const next = Math.min(...banners.map((b) => b.until)) - Date.now();
    const t = setTimeout(() => (banners = banners.filter((b) => b.until > Date.now())), Math.max(250, next));
    return () => clearTimeout(t);
  });

  // Before anything can call: the PC's transport, or one that calls nothing (never the mock
  // the client would pick outside the app window).
  let remote: RemoteTransport | null = null;
  const remoteFor = (p: Paired) => (remote = createRemoteTransport({ base, paired: p, onUnpaired: onRemoved, onLink, onAlerts, onMe: () => askMe() }));
  if (!mock) {
    const p = untrack(() => paired);
    setTransport(p ? remoteFor(p) : unpairedTransport());
  }

  // ---- this device and its actions ---------------------------------------------------------
  let actionsApi = $state.raw<RemoteActionsApi | null>(null);
  /** The Actions page's way to the PC: the signed API, never a confirmation. */
  const pad = $derived(actionsApi ? remotePad(actionsApi) : null);
  let deviceName = $state<string | null>(null);
  let actions = $state<ActionsReady | null>(null);
  /** Actions or "This device" in place of the display's pages; null: the pages. */
  let extra = $state<'actions' | 'device' | 'screens' | null>(demoView === 'actions' || demoView === 'device' || demoView === 'screens' ? demoView : null);
  const showActions = $derived(showActionsTab(actions));
  // One list, poller and press book for the Actions page and the quick bar
  // (lib/stores/controls.svelte.ts): the PC's signed API, never a confirmation; the list is read
  // only while the PC says presses can go through.
  $effect(() => {
    const p = pad;
    if (p) untrack(() => controls.configure({ transport: p, listWhen: 'ready', onOff: (r) => (actions = r) }));
  });
  $effect(() => {
    const r = actions ?? 'device_off';
    const up = !lost;
    if (pad) untrack(() => controls.sync(r, up));
  });
  // The PC turned this device's actions off while the Actions page was open: back to the
  // display's pages (the tab is gone, so nothing would be selected). Not before the PC answered.
  $effect(() => {
    if (actions === 'device_off' && extra === 'actions') extra = null;
  });

  // ---- screens ------------------------------------------------------------------------------
  let screensApi = $state.raw<RemoteScreensApi | null>(null);
  /** The PC shows screens on this device; null: not answered yet. */
  let screensOn = $state<boolean | null>(null);
  /** Kept for this window, so a reload opens the open screen again. */
  const choice = new ScreenChoice(mock ? null : own);
  if (mock && isScreenId(params.get('screen'))) choice.pick(params.get('screen'));
  let screen = $state<string | null>(choice.open);
  let lastScreen = $state<string | null>(choice.last);
  /** The screen set for this device on the PC; null: none. */
  let pcScreen = $state<string | null>(null);
  /** Counts the PC's choices followed: the same screen set again is read again. */
  let screenTurn = $state(0);
  let screenGone = $state(false);
  function showChoice() {
    screen = choice.open;
    lastScreen = choice.last;
    screenGone = false;
  }
  function openScreen(id: string | null) {
    choice.pick(id);
    showChoice();
  }
  function goneScreen() {
    openScreen(null);
    screenGone = true;
  }
  function onScreens(on: boolean, pc: PcScreen | null) {
    pcScreen = pc?.id ?? null;
    if (on && paired && choice.heard(pc, paired.device)) {
      // Set on the PC: over whatever page is open here.
      showChoice();
      screenTurn += 1;
      extra = 'screens';
    }
    // The first answer: the screen that was open is opened again.
    if (on && screensOn === null && screen && !extra) extra = 'screens';
    // Turned off on the PC: back to the display's pages (the choice is kept for when it is on again).
    if (!on && extra === 'screens') extra = null;
    screensOn = on;
  }
  // A large window (a second monitor) whose player never opened a screen: the Cockpit page offers
  // the one that fills it without scrolling. Asked, never opened by itself.
  let winW = $state(0);
  let winH = $state(0);
  let fillHidden = $state(readFillHidden());
  function readFillHidden(): boolean {
    try {
      return !mock && storage?.getItem(REMOTE_FILL_KEY) === '1';
    } catch {
      return false;
    }
  }
  function hideFill() {
    fillHidden = true;
    try {
      if (!mock) storage?.setItem(REMOTE_FILL_KEY, '1');
    } catch {
      /* put away while the page is open only */
    }
  }
  function openFill() {
    openScreen(FILL_SCREEN.id);
    extra = 'screens';
  }
  /** The tab's own part of the page, fetched when it is first shown. */
  let Screens = $state.raw<typeof import('@/components/remote/RemoteScreens.svelte').default | null>(null);
  let screensFailed = $state(false);
  function loadScreens() {
    screensFailed = false;
    import('@/components/remote/RemoteScreens.svelte').then(
      (m) => (Screens = m.default),
      () => (screensFailed = true),
    );
  }
  $effect(() => {
    if (extra === 'screens' && screensOn) untrack(() => !Screens && loadScreens());
  });

  // What the PC says about this device: every 4 s while the page is connected, and at once when the
  // PC says that something changed (`onMe`).
  let askMe = () => {};
  const connected = $derived(ready && !removed);
  $effect(() => {
    const api = actionsApi;
    if (!connected || !api) return;
    let alive = true;
    // An answer that arrives after a later one's is old: a followed choice must not come back.
    let asked = 0;
    let answered = 0;
    const ask = async () => {
      const n = ++asked;
      try {
        const m = await api.me();
        if (!alive || n < answered) return;
        answered = n;
        deviceName = m.name;
        actions = m.actions;
        if (m.ahead_ms !== undefined) gate.ahead = m.ahead_ms;
        onScreens(m.screens === true, m.screen ?? null);
      } catch {
        /* asked again below */
      }
    };
    askMe = () => void ask();
    void ask();
    const t = setInterval(ask, 4000);
    return () => {
      alive = false;
      askMe = () => {};
      clearInterval(t);
    };
  });

  function readPage(): DisplayPage {
    try {
      return parsePage(own.getItem(DISPLAY_PAGE_KEY), DISPLAY_PAGES);
    } catch {
      return 'cockpit';
    }
  }
  let page = $state<DisplayPage>(readPage());
  const fillOffer = $derived(page === 'cockpit' && extra === null && offersFill({ on: screensOn, last: lastScreen, hidden: fillHidden, width: winW, height: winH }));
  function selectTab(p: DisplayPage | 'actions' | 'screens') {
    screenGone = false;
    if (p === 'actions' || p === 'screens') {
      extra = p;
      return;
    }
    selectPage(p);
  }
  function selectPage(p: DisplayPage) {
    extra = null;
    page = p;
    try {
      own.setItem(DISPLAY_PAGE_KEY, p);
    } catch {
      /* remembered while open only */
    }
  }

  async function connect(p: Paired) {
    if (mock) {
      const { createMockTransport } = await import('@/lib/contract/mock');
      // The mock reads its own query (`&telemetry=missions` and the rest).
      setTransport(createMockTransport({ ready: true }));
      actionsApi = await demoApi();
      // The demo's PC has no screen of its own; the ready-made ones are in the page. `&header`: with a header row set.
      screensApi = { list: async () => [], one: async () => null, header: async () => (new URLSearchParams(location.search).has('header') ? { header: 'builtin-header', panel: null } : null), want: () => {} };
      if (demoAlerts) onAlerts(demoWarnOnly ? DEMO_ALERTS.filter((a) => a.severity === 'warn') : DEMO_ALERTS);
    } else {
      const t = remoteFor(p);
      setTransport(t);
      actionsApi = t.actions;
      screensApi = t.screens;
    }
    ready = true;
    telemetry.follow();
    void telemetry.load();
    void telemetry.loadSessions();
    void telemetry.loadUsage();
  }

  function onPaired(p: Paired) {
    // A new pairing starts clean: no old alert replays on its edge.
    frameFire = null;
    savePaired(storage, p);
    forgetPending(tab);
    secret = null;
    paired = p;
    void connect(p);
  }

  function unpair() {
    forgetPaired(storage);
    forgetSound(storage);
    // A fresh page: no store keeps the old device's data.
    window.location.replace(window.location.pathname);
  }

  /** The PC answered the session open with 401: forget the key now, say why, then pair. */
  function onRemoved() {
    forgetPaired(storage);
    removed = true;
    // Its alerts go with it: no banner, and no old edge to replay when a pairing mounts the
    // frame again ("Pair again" also reloads the page).
    frameFire = null;
    banners = [];
    // And its sounds: nothing plays on, and what was read from the PC is dropped.
    player.stop();
    setFileLoader(null);
    forgetSound(storage);
    sound = { ...SOUND_OFF };
  }

  /** The demo's PC (renders): the mock's own action list, or a few made-up ones. */
  async function demoApi(): Promise<RemoteActionsApi> {
    let list = { actions: [] as { action_name: string; category: string }[], pc_only: [] as string[] };
    try {
      const a = await telemetryApi.actions();
      // As the PC serves it: the dangerous ones named, not offered.
      const pcOnly = (n: string) => a.dangerous.includes(n);
      list = {
        actions: a.actions.filter((x) => !pcOnly(x.action_name)).map((x) => ({ action_name: x.action_name, category: x.category })),
        pc_only: a.actions.filter((x) => pcOnly(x.action_name)).map((x) => x.action_name),
      };
    } catch {
      /* the made-up list below */
    }
    if (!list.actions.length) {
      list = {
        actions: [
          { action_name: 'v_lights', category: 'vehicle_general' },
          { action_name: 'v_toggle_landing_system', category: 'vehicle_general' },
          { action_name: 'v_toggle_quantum_mode', category: 'vehicle_quantum' },
        ],
        pc_only: ['v_self_destruct'],
      };
    }
    return demoActionsApi('Test phone', demoActions ?? 'device_off', list, demoScreens);
  }

  const DEMO_ALERTS: TelemetryAlert[] = [
    { rule: 'demo-fuel', severity: 'warn', text: 'Quantum fuel below 25 %', speech: null, sound: null, value: 24, at_ms: 0, test: false, plan: null, pc_sound: false, sound_only: false },
    { rule: 'demo-shields', severity: 'critical', text: 'Shields down', speech: null, sound: null, value: 0, at_ms: 0, test: false, plan: null, pc_sound: false, sound_only: false },
  ];

  /** No context menu on a long press: nothing here offers one. */
  const noMenu = (e: Event) => e.preventDefault();
  onMount(() => {
    // This device's speech voices load late in Chromium: ask now, before the first alert.
    warmVoices();
    window.addEventListener('hashchange', onHash);
    window.addEventListener('storage', onSoundStored);
    if (paired) void connect(paired);
    document.addEventListener('contextmenu', noMenu);
  });
  onDestroy(() => {
    if (typeof document !== 'undefined') document.removeEventListener('contextmenu', noMenu);
    if (typeof window !== 'undefined') {
      window.removeEventListener('hashchange', onHash);
      window.removeEventListener('storage', onSoundStored);
    }
  });
</script>

{#snippet bar(b: ShellBar)}
  <RemoteBar page={extra ?? page} {showActions} showScreens={screensOn === true} bar={lost ? { ...b, link: { tone: 'warning', label: 'Reconnecting' } } : b} onpage={selectTab} ondevice={() => (extra = extra === 'device' ? null : 'device')} />
  {#if lost}
    <!-- Drops in under the bar when the PC goes, fades when it is back (lib/motion.ts). -->
    <div class="bg-warning/15 border-warning/40 flex flex-wrap items-center gap-x-4 gap-y-1 border-b px-4 py-2" in:slide={{ y: -8 }} out:leave={{ y: -8 }}>
      <p class="text-foreground flex min-w-0 flex-1 basis-[24ch] items-start gap-2 text-[14px]" role="status"><WifiOff class="text-warning mt-0.5 size-4 shrink-0" aria-hidden="true" /><span>Lost the connection to your PC. Trying again… What is shown is from before.</span></p>
      {#if LINK_DIAGRAM.pc_lost}<LinkDiagram view={LINK_DIAGRAM.pc_lost} compact />{/if}
    </div>
  {/if}
{/snippet}

{#snippet band()}
  {#if banners.length}<RemoteAlerts {banners} {sound} ondismiss={dismiss} onsound={setSound} />{/if}
  {#if fillOffer}
    <div class="bg-card/60 flex flex-wrap items-center gap-x-4 gap-y-1 border-b px-4 py-1.5" role="region" aria-label="Fill this screen" data-fill-offer>
      <p class="text-foreground min-w-0 flex-1 basis-[24ch] text-[14px]">{FILL_SCREEN.name} shows it all on this screen, without scrolling. More under Screens.</p>
      <div class="flex shrink-0 gap-2">
        <button type="button" class="bg-primary text-primary-foreground focus-visible:ring-ring/60 inline-flex h-11 items-center rounded-lg px-4 text-[14px] font-medium outline-none focus-visible:ring-2" onclick={openFill}>Fill this screen</button>
        <button type="button" class="text-muted-foreground focus-visible:ring-ring/60 inline-flex h-11 items-center rounded-lg px-3 text-[14px] outline-none focus-visible:ring-2" onclick={hideFill}>Not now</button>
      </div>
    </div>
  {/if}
{/snippet}

{#snippet actionsPage()}
  <div id="td-panel-actions" role="tabpanel" aria-labelledby="td-tab-actions">
    {#if pad}<ActionsPad />{/if}
  </div>
{/snippet}

{#snippet screensPart()}
  {#if Screens && screensApi}
    <Screens api={screensApi} open={screen} turn={screenTurn} set={pcScreen} last={lastScreen} gone={screenGone} {lost} onopen={openScreen} ongone={goneScreen} />
  {:else}
    <p class="text-muted-foreground p-4 text-[15px]" role="status">
      {#if screensFailed}The PC did not send the Screens tab. <button type="button" class="focus-visible:ring-ring/60 inline-flex min-h-11 items-center rounded-md px-2 font-medium underline outline-none focus-visible:ring-2" onclick={loadScreens}>Try again</button>{:else}Loading screens…{/if}
    </p>
  {/if}
{/snippet}

{#snippet screensPage()}
  <div id="td-panel-screens" role="tabpanel" aria-labelledby="td-tab-screens">{@render screensPart()}</div>
{/snippet}

{#snippet quickBar()}
  {#if pad && showActions}<QuickBar surface="phone" touch />{/if}
{/snippet}

{#snippet deviceSound()}
  <RemoteSound prefs={sound} waiting={sound.on && !audible} onchange={setSound} ontest={testSound} />
{/snippet}

{#snippet devicePage()}
  <RemoteDevice name={deviceName} pc={base.replace(/^https?:\/\//, '')} {actions} sound={deviceSound} onforget={unpair} onclose={() => (extra = null)} />
{/snippet}

<svelte:window bind:innerWidth={winW} bind:innerHeight={winH} />

<div class="remote-root bg-background text-foreground h-full">
  {#if removed}
    <div class="grid h-full place-items-center p-4" in:rise>
      <div class="grid max-w-[44ch] justify-items-center gap-3 text-center" role="alert">
        <Unlink class="text-muted-foreground size-8" aria-hidden="true" />
        <h1 class="text-[20px] font-semibold">Removed on the PC</h1>
        <p class="text-muted-foreground text-[15px]">Your PC no longer knows this device. Pair it again to keep watching.</p>
        <button type="button" class="press bg-primary text-primary-foreground focus-visible:ring-ring/60 focus-visible:ring-offset-background inline-flex h-11 items-center rounded-lg px-5 text-[15px] font-medium outline-none focus-visible:ring-2 focus-visible:ring-offset-2" onclick={unpair}>Pair again</button>
      </div>
    </div>
  {:else if !paired}
    <RemotePair {base} {secret} {tab} onpaired={onPaired} demo={demoPair === 'waiting' ? 'waiting' : demoPair === 'refused' ? 'refused' : null} {demoReason} {demoVia} />
  {:else if ready && extra === 'screens' && screen && Screens}
    <!-- An open screen keeps its size: the alert is one line over it, so no key moves under a finger. -->
    <div class="h-full">{@render screensPart()}</div>
    <AlertNow fire={frameFire} />
  {:else if ready}
    <DisplayShell {page} onpage={selectPage} {bar} buttons={!!pad && showActions} {lost} lanNote={lanNoteOf(telemetry.status)} hero={(h) => remoteHero(h, lanNoteOf(telemetry.status))} where="on the PC" above={banners.length || fillOffer ? band : null} extra={extra === 'actions' ? actionsPage : extra === 'screens' ? screensPage : extra === 'device' ? devicePage : null} below={quickBar} belowOn={extra !== 'actions' && extra !== 'screens'} />
  {:else}
    <div class="grid justify-items-start gap-2 p-4" in:rise>
      <p class="text-muted-foreground inline-flex items-center gap-2 text-[15px]" role="status"><LoaderCircle class="size-4 shrink-0 motion-safe:animate-spin" aria-hidden="true" />Connecting to your PC…</p>
      {#if LINK_DIAGRAM.pc_connecting}<LinkDiagram view={LINK_DIAGRAM.pc_connecting} />{/if}
    </div>
  {/if}
  <!-- The helmet where there is no air asks here; no confirmation is ever sent. -->
  {#if paired && !removed}<PressConfirm />{/if}
  {#if paired && !removed}<AlertFrame fire={frameFire} />{/if}
</div>

<style>
  /* The whole visible height (dvh: a phone's browser bars come and go) and the notch's insets. */
  .remote-root {
    height: 100dvh;
    padding-bottom: env(safe-area-inset-bottom);
    padding-left: env(safe-area-inset-left);
    padding-right: env(safe-area-inset-right);
  }
</style>
