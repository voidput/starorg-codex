<script lang="ts">
  /**
   * The telemetry display window's root (`?window=display`, and
   * `&slot=2` and so on for the others; docs/plans/specs/telemetry-display-window.md):
   * a second window for a touch panel such as the Corsair Xeneon Edge. No sidebar, header,
   * palette or relay: its bar (drag handle, Start / Stop telemetry, Mute, Windowed /
   * Borderless / Fullscreen, Close) and a cockpit (a screen design, DesignViewer.svelte) under it.
   * - What it shows: the cockpit picked in the main window (`VIEW_DESIGN_KEY`, followed at once
   *   through the `storage` event); with none stored, or storage blocked, Full dashboard
   *   (`FIRST_SCREEN`), held in memory: nothing is written for it. A cockpit that is gone says so,
   *   with a button for Full dashboard.
   * - Modes: Windowed has the OS title bar and edges (the bar hides its handle and Close),
   *   Borderless is the touch panel's look with invisible resize edges (ResizeEdges.svelte,
   *   never by touch), Fullscreen covers the screen. Picked in the bar or in Settings (Live
   *   telemetry); Rust switches the frame (`telemetry_display_mode`) and tells both windows.
   * - Live data: the same events as the main window (no second reader). It takes the stream's
   *   events from the start (`telemetry.follow`), so a replay the main window plays shows too.
   *   It does not need the main window on Live telemetry: opened with no stream it starts the
   *   chosen channel itself and holds it, once per channel, never during a replay or with
   *   telemetry off; a stream already running is joined (DisplayDesignShell.svelte). The bar's
   *   Stop telemetry stops the stream for both windows and it stays stopped. Its close lets go
   *   (Rust does it when the window is closed without JS running).
   * - Keys on a cockpit: `localPad`, the app's own commands and Rust gate, the same as the Live
   *   telemetry screen's Actions tab (lib/stores/controls.svelte.ts); they also wait for a stream
   *   connected to the game. Dangerous actions ask every time (PressConfirm).
   * - Alerts toast in the main window only (`quietAlerts`); warnings still show in the cockpit, and
   *   each alert that fires blinks the window's edge in its colour for a few seconds
   *   (AlertFrame.svelte, from the alert store's `fire`; the mock's `&fire=critical|warn|info`
   *   shows one at open).
   *   Their sounds play here instead of the main window while "Play sounds in the display
   *   window" is on (docs/plans/specs/alert-sounds.md); a tap starts audio, the bar has Mute.
   * - Touch: every control 44x44 CSS px at least, 8 px apart; no context menu on long press;
   *   nothing needs hover. Type reads at 16 px and more on the Edge through
   *   the webview zoom Rust sets from the window's size (display.rs `zoom_for`).
   * - Keyboard: Esc leaves fullscreen, F11 toggles it (back to the frame it had); the cockpit's page
   *   tabs take Left, Right, Home, End, the modes Left and Right.
   * - Size, place, fullscreen, monitor and frame are saved for the next open (displayWindow.ts).
   * - An assistant's draft that the player shows here (DraftOnDisplay.svelte) stands over the
   *   cockpit with dead keys. It changes nothing this display remembers: the cockpit stays as it
   *   was under it, or, in a display opened for the draft, is not started at all.
   * - Which page a cockpit shows follows the cockpit's own page rules (pageLogic.ts); nothing
   *   in the bar changes that. "Follow what I'm doing" is the Live telemetry page's own (lib/follow.ts).
   */
  import { onDestroy, onMount, untrack } from 'svelte';
  import DisplayBar from '@/components/telemetry/display/DisplayBar.svelte';
  import type { ShellBar } from '@/components/telemetry/display/DisplayShell.svelte';
  import ResizeEdges from '@/components/telemetry/display/ResizeEdges.svelte';
  import { barFor, displayKeys, frameOf, modeOf, parseFrame, type DisplayFrame, type DisplayMode } from '@/lib/display';
  import { closeWindow, currentFrame, isFullscreen, publishUsed, saveGeometry, savedFrame, mySlot, setMode, startDragging, startResizing, watchGeometry } from '@/lib/displayWindow';
  import { api, inTauri } from '@/lib/contract/client';
  import { applyAppearance } from '@/lib/theme';
  import type { Appearance } from '@/lib/contract/types';
  import { app } from '@/lib/stores/app.svelte';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import { telemetryAlerts } from '@/lib/stores/telemetryAlerts.svelte';
  import '@/lib/stores/contractMap.svelte';
  import '@/lib/stores/appSwitches.svelte';
  import '@/lib/stores/logbook.svelte';
  import { telemetryApi, type DisplayStatus } from '@/lib/contract/telemetry';
  import { localPad, localReady } from '@/lib/actionsPad';
  import { useMakerTheme } from '@/lib/makerThemeApply.svelte';
  import PressConfirm from '@/components/telemetry/controls/PressConfirm.svelte';
  import AlertFrame from '@/components/telemetry/AlertFrame.svelte';
  import AlertNow from '@/components/telemetry/AlertNow.svelte';
  import type { NowFire } from '@/lib/alertFrame';
  import { controls } from '@/lib/stores/controls.svelte';
  import DesignViewer from '@/components/designer/DesignViewer.svelte';
  import { missingScreen, writeScreen } from '@/lib/designer/screenChoice';
  import { FIRST_SCREEN } from '@/lib/displaySets';
  import { readTheme } from '@/lib/designer/themes';
  import DisplayDesignShell from '@/components/telemetry/display/DisplayDesignShell.svelte';
  import DraftOnDisplay from '@/components/designer/DraftOnDisplay.svelte';
  import { draftHere } from '@/lib/stores/draftHere.svelte';
  import { designer } from '@/lib/designer/store.svelte';
  import { builtinDesignOf } from '@/lib/designer/builtins/designs';
  import { VIEW_DESIGN_KEY, VIEW_INPUT_KEY, VIEW_THEME_KEY, parseTheme, screenInput, viewWin } from '@/lib/designer/viewer';
  import { followPage } from '@/lib/followPage';
  import '@/components/designer/designer.css';

  // The ship maker theme, as the main window's setting says (it comes with the appearance).
  useMakerTheme();

  /** Which display this is: up to six run this page, each with its own saved frame and cockpit. */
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

  // ---- Actions: the app's own commands, the Live Actions tab's gate -----------------------------
  const pad = localPad(telemetryApi);
  const ready = $derived(
    localReady({ settings: telemetry.status?.settings, streaming: !!telemetry.status?.streaming, link: telemetry.link, replay: !!(telemetry.replay ?? telemetry.status?.replay) }),
  );
  // One list, poller and press book for every key (lib/stores/controls.svelte.ts); the list is read only while presses can go through.
  controls.configure({ transport: pad, listWhen: 'ready' });
  $effect(() => {
    const r = ready;
    const up = telemetry.link.state === 'connected';
    untrack(() => controls.sync(r, up));
  });
  // An assistant's draft may be what this window was opened for: asked first.
  onMount(() => draftHere.start());
  const drafting = $derived(!!draftHere.on);
  /** Its own cockpit was started: it stays under a draft that comes later, as it was. */
  let started = $state(false);
  /** Shown as well while nobody has said yet what goes here; then it starts and notes nothing. */
  const own = $derived(started || (draftHere.late && draftHere.on === undefined));
  $effect(() => {
    if (draftHere.on !== null || started) return;
    started = true;
    // Used once (displaySets.ts `usedBefore`); a draft alone does not count.
    publishUsed();
  });
  // A question that was open would press on the draft's behalf.
  $effect(() => {
    if (drafting) controls.confirmOpen = false;
  });

  // ---- A screen design (Cockpits: Open) ----------------
  // Chosen in the main window, shared through localStorage (no Rust command). None stored, or
  // storage blocked: Full dashboard, in memory only.
  function readKey(k: string): string | null {
    try {
      return localStorage.getItem(k);
    } catch {
      return null;
    }
  }
  let designId = $state<string>(readKey(VIEW_DESIGN_KEY(win)) || FIRST_SCREEN.id);
  let designTheme = $state(readTheme(win));
  let designInput = $state(readKey(VIEW_INPUT_KEY(win)));
  const coarse = typeof matchMedia === 'function' && matchMedia('(pointer: coarse)').matches;
  designer.ensure();
  const shownDesign = $derived(designer.shown.find((d) => d.id === designId) ?? builtinDesignOf(designId));
  /** A screen that is gone (deleted, or its pack removed or switched off): said in its place. */
  const goneScreen = $derived(shownDesign || !designer.loaded ? null : (missingScreen(win, designId) ?? 'missing: a cockpit'));
  const designContext = $derived(followPage(telemetry.context, telemetry.frame?.snapshot));
  /** The way out of a cockpit that is gone: the default one. */
  function defaultCockpit() {
    designId = FIRST_SCREEN.id;
    writeScreen(win, FIRST_SCREEN.id, FIRST_SCREEN.name);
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
      designId = e.newValue || FIRST_SCREEN.id;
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

{#snippet designBar(b: ShellBar)}
  <!-- Handle, Mute, Start / Stop, mode, Close; the cockpit's own page tabs are under it. -->
  <DisplayBar
    link={b.link}
    channel={b.channel}
    now={b.now}
    place={b.place}
    {mode}
    toggle={b.toggle}
    ontoggle={b.ontoggle}
    onmode={(m) => void pickMode(m)}
    onclose={() => void closeWindow()}
    ondrag={() => void startDragging()}
  />
{/snippet}

{#snippet draftBar()}
  <DisplayBar link={null} channel={null} now={null} place={null} {mode} onmode={(m) => void pickMode(m)} onclose={() => void closeWindow()} ondrag={() => void startDragging()} />
{/snippet}

{#if draftHere.on}
  <div class="fixed inset-0 z-10"><DraftOnDisplay draft={draftHere.draft} reading={draftHere.reading} bad={draftHere.bad} live={draftHere.on.live} onstop={() => void draftHere.stop()} bar={draftBar} /></div>
{/if}
{#if own}
<div class={drafting ? 'invisible' : 'contents'} inert={drafting} aria-hidden={drafting || undefined}>
{#if shownDesign}
  <div class="fixed inset-0 flex flex-col bg-black">
    <DisplayDesignShell bar={designBar} canStart={started}>
      {#key shownDesign.id}
        <DesignViewer design={shownDesign} {win} theme={designTheme} input={screenInput(designInput, coarse)} context={designContext} />
      {/key}
    </DisplayDesignShell>
  </div>
{:else if goneScreen && !designer.error}
  <div class="fixed inset-0 grid place-content-center gap-3 bg-black p-6 text-center text-white" role="status" data-screen-missing>
    <p class="text-[18px] font-semibold">{goneScreen}</p>
    <p class="text-white/75">It was deleted, or its pack was removed or switched off. Pick another cockpit in the main window, or open {FIRST_SCREEN.name}.</p>
    <div><button type="button" class="min-h-11 rounded-md border border-white/30 px-4 text-[14px] outline-none focus-visible:ring-2 focus-visible:ring-white/70" onclick={defaultCockpit}>{FIRST_SCREEN.name}</button></div>
  </div>
{:else}
  <div class="fixed inset-0 grid place-content-center gap-3 bg-black p-6 text-center text-white" role="status">
    <p class="text-white/75">{designer.error ? 'Your cockpits could not be read.' : 'Reading your cockpits…'}</p>
    {#if designer.error}<div><button type="button" class="min-h-11 rounded-md border border-white/30 px-4 text-[14px] outline-none focus-visible:ring-2 focus-visible:ring-white/70" onclick={defaultCockpit}>{FIRST_SCREEN.name}</button></div>{/if}
  </div>
{/if}
</div>
{:else if !drafting}
  <div class="fixed inset-0 bg-black"></div>
{/if}
{#if !drafting}<PressConfirm />{/if}
<AlertFrame fire={telemetryAlerts.fire ?? demoFire} />
<AlertNow fire={telemetryAlerts.fire ?? demoFire} />
{#if shows.edges}<ResizeEdges onresize={(d) => void startResizing(d)} />{/if}
