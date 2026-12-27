<script lang="ts">
  /**
   * The telemetry display window's root (`?window=display`, and
   * `&slot=2` or `3` for the second and third one; docs/plans/specs/telemetry-display-window.md):
   * a second window for a touch panel such as the Corsair Xeneon Edge. No sidebar, header,
   * palette or relay: its bar (drag handle, pages, Start / Stop telemetry, Follow, Mute,
   * Windowed / Borderless / Fullscreen, Close) and three pages (Cockpit, Missions, Session) of
   * the Live telemetry page's own panels, plus Actions while "Actions page" is on.
   * - Modes: Windowed has the OS title bar and edges (the bar hides its handle and Close),
   *   Borderless is the touch panel's look with invisible resize edges (ResizeEdges.svelte,
   *   never by touch), Fullscreen covers the screen. Picked in the bar or in Settings (Live
   *   telemetry); Rust switches the frame (`telemetry_display_mode`) and tells both windows.
   *
   * - Live data: the same events as the main window (no second reader). It takes the stream's
   *   events from the start (`telemetry.follow`), so a replay the main window plays shows too.
   *   It does not need the main window on Live telemetry: opened with no stream (the main window
   *   on another page, or hidden to the tray) it starts the chosen channel itself and holds it
   *   (DisplayShell's `join`, `displayStartStep`), once per channel, never during a replay or
   *   with telemetry off; a stream already running is joined, and the channel the main window
   *   switches to is followed (`joinStep`). No channel picker: the bar's Start telemetry (the
   *   cockpit's Start) starts the channel the main window would, its Stop telemetry stops the
   *   stream for both windows and it stays stopped. Its close lets go (Rust does it when the
   *   window is closed without JS running).
   * - Quick bar (QuickBar.svelte) pinned under the pages: the actions for what you do now, with
   *   their states; the same gate and dialog as the Actions page (lib/stores/controls.svelte.ts).
   * - Actions (ActionsPad.svelte, `localPad`: the app's own commands and Rust gate, the same as
   *   the Live telemetry screen's Actions tab; the page also waits for a stream connected to the
   *   game, which that tab does not: "Allow game actions", then a live stream).
   *   Dangerous actions ask every time, as on the Actions tab. Shown while "Actions page" is on
   *   (Cockpits > Display settings; on by default, `actionsPageOn`).
   * - Cockpit buttons (stage 1.5, CockpitButton.svelte): the Cockpit page's lamps, gauges and
   *   pills press their actions while "Cockpit buttons" is on (Cockpits > Display settings, one
   *   switch with the Live telemetry page; on by default, `cockpitButtonsOn`, followed live).
   * - Alerts toast in the main window only (`quietAlerts`); warnings still show in the cockpit, and
   *   each alert that fires blinks the window's edge in its colour for a few seconds
   *   (AlertFrame.svelte, from the alert store's `fire`; the mock's `&fire=critical|warn|info`
   *   shows one at open).
   *   Their sounds play here instead of the main window while "Play sounds in the display
   *   window" is on (docs/plans/specs/alert-sounds.md); a tap starts audio, the bar has Mute.
   * - Touch: every control 44x44 CSS px at least, 8 px apart; no selection, callout or context
   *   menu on long press; nothing needs hover. Type reads at 16 px and more on the Edge through
   *   the webview zoom Rust sets from the window's size (display.rs `zoom_for`).
   * - Keyboard: Esc leaves fullscreen, F11 toggles it (back to the frame it had); the tabs take
   *   Left, Right, Home, End, the modes Left and Right.
   * - Size, place, fullscreen, monitor and frame are saved for the next open (displayWindow.ts);
   *   Cockpits > Display settings in the main window can pick the monitor and the page shown (the
   *   page follows at once through the `storage` event).
   * - "Follow what I'm doing" (lib/follow.ts, off by default; the bar's Follow switch and Cockpits >
   *   Display settings): the Cockpit page comes back by itself when what you do in game changes,
   *   once the window has been left alone for 10 s. A page you pick waits for the next change.
   *   The Actions page pauses following until it is left (`followActive`): it never switches
   *   away from buttons you are pressing.
   *
   * The pages and the state around them are DisplayShell.svelte (shared with LAN view's paired
   * page); this root adds the bar's window controls, the theme and the stream it joins.
   */
  import { onDestroy, onMount, untrack } from 'svelte';
  import DisplayBar from '@/components/telemetry/display/DisplayBar.svelte';
  import DisplayShell, { type ShellBar } from '@/components/telemetry/display/DisplayShell.svelte';
  import ResizeEdges from '@/components/telemetry/display/ResizeEdges.svelte';
  import ActionsPad from '@/components/telemetry/display/ActionsPad.svelte';
  import { DISPLAY_ACTIONS_KEY, DISPLAY_COCKPIT_BUTTONS_KEY, actionsPageOn, barFor, cockpitButtonsOn, displayKeys, parseCockpitButtons, pageWithActions, frameOf, modeOf, pagesFor, parseActionsPage, parseFrame, parsePage, type DisplayFrame, type DisplayMode, type DisplayPage } from '@/lib/display';
  import { closeWindow, currentFrame, isFullscreen, publishShown, saveGeometry, savedFrame, mySlot, setMode, startDragging, startResizing, watchGeometry } from '@/lib/displayWindow';
  import { api, inTauri } from '@/lib/contract/client';
  import { applyAppearance } from '@/lib/theme';
  import type { Appearance } from '@/lib/contract/types';
  import { app } from '@/lib/stores/app.svelte';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import { telemetryAlerts } from '@/lib/stores/telemetryAlerts.svelte';
  import '@/lib/stores/contractMap.svelte';
  import { followSetting, useFollow } from '@/lib/stores/follow.svelte';
  import { DISPLAY_FOLLOW, followActive } from '@/lib/follow';
  import { telemetryApi, type DisplayStatus } from '@/lib/contract/telemetry';
  import { localPad, localReady } from '@/lib/actionsPad';
  import { useMakerTheme } from '@/lib/makerThemeApply.svelte';
  import PressConfirm from '@/components/telemetry/controls/PressConfirm.svelte';
  import AlertFrame from '@/components/telemetry/AlertFrame.svelte';
  import AlertNow from '@/components/telemetry/AlertNow.svelte';
  import type { NowFire } from '@/lib/alertFrame';
  import QuickBar from '@/components/telemetry/controls/QuickBar.svelte';
  import { controls } from '@/lib/stores/controls.svelte';
  import DesignViewer from '@/components/designer/DesignViewer.svelte';
  import { missingScreen, writeScreen } from '@/lib/designer/screenChoice';
  import { readTheme } from '@/lib/designer/themes';
  import DisplayDesignShell from '@/components/telemetry/display/DisplayDesignShell.svelte';
  import { designer } from '@/lib/designer/store.svelte';
  import { builtinDesignOf } from '@/lib/designer/builtins/designs';
  import { VIEW_DESIGN_KEY, VIEW_INPUT_KEY, VIEW_THEME_KEY, parseTheme, screenInput, viewWin } from '@/lib/designer/viewer';
  import { followPage } from '@/lib/followPage';
  import LayoutGrid from '@lucide/svelte/icons/layout-grid';
  import '@/components/designer/designer.css';

  // The ship maker theme, as the main window's setting says (it comes with the appearance).
  useMakerTheme();

  /** Which display this is: up to three run this page, each with its own saved page, frame and screen. */
  const slot = mySlot();
  const keys = displayKeys(slot);
  const win = viewWin(slot);

  // The main window shows alerts; this one stays quiet, but may play their sounds.
  telemetry.quietAlerts = true;
  onMount(() => telemetryAlerts.followInDisplay());
  // A demo alert for the edge frame, for renders and screenshots: only when the URL asks for it
  // (`?backend=mock&fire=<severity>`), once at open. Cosmetic (the frame and its words: no
  // sound, no store) and local to whoever opens that URL; the real window's URL never has it.
  const demoFire: NowFire | null = (() => {
    const q = new URLSearchParams(window.location.search);
    const f = q.get('fire');
    return q.get('backend') === 'mock' && (f === 'critical' || f === 'warn' || f === 'info') ? { seq: 1_000_000, rule: 'demo', severity: f, text: f === 'critical' ? 'Missile incoming' : f === 'warn' ? 'Shield face down: front' : 'Quantum drive ready', at: Date.now() } : null;
  })();

  // ---- Pages: the telemetry pages, and Actions while "Actions page" is on -------------------
  function readActions(): boolean {
    try {
      return actionsPageOn(localStorage);
    } catch {
      // Storage blocked: the default (on).
      return true;
    }
  }
  let actionsOn = $state(readActions());
  // "Cockpit buttons" (Cockpits > Display settings, on by default): the cockpit page's elements press.
  function readButtons(): boolean {
    try {
      return cockpitButtonsOn(localStorage);
    } catch {
      return true;
    }
  }
  let buttonsOn = $state(readButtons());
  const pages = $derived(pagesFor(actionsOn));
  function readPage(): DisplayPage {
    try {
      return parsePage(localStorage.getItem(keys.page), pagesFor(actionsOn));
    } catch {
      return 'cockpit';
    }
  }
  let page = $state<DisplayPage>(readPage());
  // Following shows the context's page without saving it: the remembered page stays yours. It
  // pauses on the Actions page until that is left.
  const follow = useFollow({ active: () => followActive(page), go: (to) => (page = DISPLAY_FOLLOW[to]) });
  // The Actions page turned off (Cockpits > Display settings) while shown: back to the cockpit.
  $effect(() => {
    const p = pageWithActions(page, actionsOn);
    if (p !== page) page = p;
  });

  // ---- Actions: the app's own commands, the Live Actions tab's gate -----------------------------
  const pad = localPad(telemetryApi);
  const ready = $derived(
    localReady({ settings: telemetry.status?.settings, streaming: !!telemetry.status?.streaming, link: telemetry.link, replay: !!(telemetry.replay ?? telemetry.status?.replay) }),
  );
  // One list, poller and press book for the Actions page and the quick bar
  // (lib/stores/controls.svelte.ts); the list is read only while presses can go through.
  controls.configure({ transport: pad, listWhen: 'ready' });
  $effect(() => {
    const r = ready;
    const up = telemetry.link.state === 'connected';
    untrack(() => controls.sync(r, up));
  });
  // What it shows now, following included, for Cockpits > Display settings's "Page it shows".
  $effect(() => publishShown(page));
  function selectPage(p: DisplayPage) {
    follow.picked();
    page = p;
    try {
      localStorage.setItem(keys.page, p);
    } catch {
      /* storage blocked: remembered while open only */
    }
  }

  // ---- A screen design (Cockpits: Open) ----------------
  // Chosen in the main window, shared through localStorage (no Rust command): while set and found,
  // the design fills the window in place of the classic pages; "Classic pages" goes back.
  function readKey(k: string): string | null {
    try {
      return localStorage.getItem(k);
    } catch {
      return null;
    }
  }
  let designId = $state(readKey(VIEW_DESIGN_KEY(win)));
  let designTheme = $state(readTheme(win));
  let designInput = $state(readKey(VIEW_INPUT_KEY(win)));
  const coarse = typeof matchMedia === 'function' && matchMedia('(pointer: coarse)').matches;
  $effect(() => {
    if (designId) designer.ensure();
  });
  const shownDesign = $derived(designId ? (designer.shown.find((d) => d.id === designId) ?? builtinDesignOf(designId)) : null);
  /** A screen that is gone (deleted, or its pack removed or switched off): said in its place. */
  const goneScreen = $derived(missingScreen(win, designId));
  const designContext = $derived(followPage(telemetry.context, telemetry.frame?.snapshot));
  function classicPages() {
    designId = null;
    writeScreen(win, null);
  }

  // ---- Window controls -----------------------------------------------------------------------
  let fullscreen = $state(false);
  /** The frame (title bar or none), kept while fullscreen for when it is left. */
  let frame = $state<DisplayFrame>(savedFrame());
  const mode = $derived(modeOf(frame, fullscreen));
  const shows = $derived(barFor(mode));
  const syncFullscreen = () => void isFullscreen().then((f) => (fullscreen = f)).catch(() => {});
  async function pickMode(m: DisplayMode) {
    const was = { frame, fullscreen };
    frame = frameOf(m, frame);
    fullscreen = m === 'fullscreen';
    try {
      await setMode(m);
    } catch {
      ({ frame, fullscreen } = was);
    } finally {
      syncFullscreen();
      void saveGeometry();
    }
  }
  function onKey(e: KeyboardEvent) {
    if (e.key === 'F11') {
      e.preventDefault();
      void pickMode(fullscreen ? frame : 'fullscreen');
    } else if (e.key === 'Escape' && fullscreen) {
      e.preventDefault();
      void pickMode(frame);
    }
  }
  /** The mode changed from the other window (Settings) or by Rust: follow it. */
  function onDisplay(d: DisplayStatus) {
    if (d.slot !== slot || !d.open || !d.mode) return;
    fullscreen = d.mode === 'fullscreen';
    frame = frameOf(d.mode, frame);
  }
  /** No context menu on a long press (or a right click): nothing here offers one. */
  const noMenu = (e: Event) => e.preventDefault();

  // ---- Appearance: follows the main window's theme -------------------------------------------
  function onStorage(e: StorageEvent) {
    if (e.key === VIEW_DESIGN_KEY(win)) {
      designId = e.newValue;
      return;
    }
    if (e.key === VIEW_THEME_KEY(win)) {
      designTheme = parseTheme(e.newValue);
      return;
    }
    if (e.key === VIEW_INPUT_KEY(win)) {
      designInput = e.newValue;
      return;
    }
    // The page picked on Cockpits > Display settings in the main window (the same key).
    if (e.key === keys.page) {
      if (e.newValue) {
        follow.picked();
        page = parsePage(e.newValue, pages);
      }
      return;
    }
    // "Actions page" turned on or off on Cockpits > Display settings.
    if (e.key === DISPLAY_ACTIONS_KEY) {
      const on = parseActionsPage(e.newValue);
      if (on !== null) actionsOn = on;
      return;
    }
    if (e.key === DISPLAY_COCKPIT_BUTTONS_KEY) {
      const on = parseCockpitButtons(e.newValue);
      if (on !== null) buttonsOn = on;
      return;
    }
    // The preview has no Rust to switch the frame: Settings' choice shows through storage.
    if (e.key === keys.frame && !inTauri()) {
      const f = parseFrame(e.newValue);
      if (f) frame = f;
      return;
    }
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
  let stopDisplay: (() => void) | null = null;
  let gone = false;
  onMount(() => {
    void currentFrame()
      .then((f) => (frame = f))
      .catch(() => {});
    void api.onTelemetryDisplay(onDisplay).then((stop) => {
      if (gone) stop();
      else stopDisplay = stop;
    });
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
    stopDisplay?.();
    if (typeof window === 'undefined') return;
    window.removeEventListener('storage', onStorage);
    window.removeEventListener('focus', onShow);
    document.removeEventListener('visibilitychange', onShow);
    document.removeEventListener('contextmenu', noMenu);
    void telemetry.release();
  });
</script>

<svelte:window onkeydown={onKey} />

{#snippet bar(b: ShellBar)}
  <DisplayBar
    {page}
    link={b.link}
    channel={b.channel}
    now={b.now}
    place={b.place}
    {mode}
    {pages}
    toggle={b.toggle}
    ontoggle={b.ontoggle}
    follow={followSetting.on}
    onfollow={(on) => followSetting.set(on)}
    onpage={selectPage}
    onmode={(m) => void pickMode(m)}
    onclose={() => void closeWindow()}
    ondrag={() => void startDragging()}
  />
{/snippet}

{#snippet actionsPage()}
  <ActionsPad />
{/snippet}

{#snippet quickBar()}
  <QuickBar surface="display" touch />
{/snippet}

{#snippet designBar(b: ShellBar)}
  <!-- The same bar in design mode (handle, Start / Stop, Follow, Mute, mode, Close); the design's own page tabs are under it. -->
  <DisplayBar
    page="cockpit"
    link={b.link}
    channel={b.channel}
    now={b.now}
    place={b.place}
    {mode}
    pages={[]}
    toggle={b.toggle}
    ontoggle={b.ontoggle}
    follow={followSetting.on}
    onfollow={(on) => followSetting.set(on)}
    onpage={() => {}}
    onmode={(m) => void pickMode(m)}
    onclose={() => void closeWindow()}
    ondrag={() => void startDragging()}
  />
{/snippet}

{#if shownDesign}
  <div class="fixed inset-0 flex flex-col bg-black">
    <DisplayDesignShell bar={designBar}>
      {#key shownDesign.id}
        <DesignViewer design={shownDesign} {win} theme={designTheme} input={screenInput(designInput, coarse)} context={designContext}>
          {#snippet bar()}
            <button type="button" class="flex min-h-11 items-center gap-1.5 rounded-md border border-white/20 px-3 text-[13px] text-white/90 outline-none focus-visible:ring-2 focus-visible:ring-white/70" onclick={classicPages}><LayoutGrid class="size-4" aria-hidden="true" /> Classic pages</button>
          {/snippet}
        </DesignViewer>
      {/key}
    </DisplayDesignShell>
  </div>
{:else if goneScreen}
  <div class="fixed inset-0 grid place-content-center gap-3 bg-black p-6 text-center text-white" role="status" data-screen-missing>
    <p class="text-[18px] font-semibold">{goneScreen}</p>
    <p class="text-white/75">It was deleted, or its pack was removed or switched off. Pick another cockpit in the main window, or go back to Classic pages.</p>
    <div><button type="button" class="min-h-11 rounded-md border border-white/30 px-4 text-[14px] outline-none focus-visible:ring-2 focus-visible:ring-white/70" onclick={classicPages}>Classic pages</button></div>
  </div>
{:else}
  <DisplayShell {page} onpage={selectPage} {bar} join {pages} buttons={buttonsOn} actions={actionsOn ? actionsPage : null} below={quickBar} belowOn={page !== 'actions' || !actionsOn} />
{/if}
<PressConfirm />
<AlertFrame fire={telemetryAlerts.fire ?? demoFire} />
<AlertNow fire={telemetryAlerts.fire ?? demoFire} />
{#if shows.edges}<ResizeEdges onresize={(d) => void startResizing(d)} />{/if}
