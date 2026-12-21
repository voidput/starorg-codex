<script lang="ts">
  /**
   * The telemetry display window's root (`?window=display`; docs/plans/specs/telemetry-display-window.md):
   * a second window for a touch panel such as the Corsair Xeneon Edge. No sidebar, header,
   * palette or relay: its bar (drag handle, pages, Windowed / Borderless / Fullscreen, Close)
   * and three pages (Cockpit, Missions, Session) of the Live telemetry page's own panels.
   * - Modes: Windowed has the OS title bar and edges (the bar hides its handle and Close),
   *   Borderless is the touch panel's look with invisible resize edges (ResizeEdges.svelte,
   *   never by touch), Fullscreen covers the screen. Picked in the bar or in Settings (Live
   *   telemetry); Rust switches the frame (`telemetry_display_mode`) and tells both windows.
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
   * - Keyboard: Esc leaves fullscreen, F11 toggles it (back to the frame it had); the tabs take
   *   Left, Right, Home, End, the modes Left and Right.
   * - Size, place, fullscreen, monitor and frame are saved for the next open (displayWindow.ts).
   *
   * The pages and the state around them are DisplayShell.svelte (shared with LAN view's paired
   * page); this root adds the bar's window controls, the theme and the stream it joins.
   */
  import { onDestroy, onMount } from 'svelte';
  import DisplayBar from '@/components/telemetry/display/DisplayBar.svelte';
  import DisplayShell, { type ShellBar } from '@/components/telemetry/display/DisplayShell.svelte';
  import ResizeEdges from '@/components/telemetry/display/ResizeEdges.svelte';
  import { DISPLAY_FRAME_KEY, DISPLAY_PAGE_KEY, barFor, frameOf, modeOf, parseFrame, parsePage, type DisplayFrame, type DisplayMode, type DisplayPage } from '@/lib/display';
  import { closeWindow, currentFrame, isFullscreen, saveGeometry, savedFrame, setMode, startDragging, startResizing, watchGeometry } from '@/lib/displayWindow';
  import { api, inTauri } from '@/lib/contract/client';
  import { applyAppearance } from '@/lib/theme';
  import type { Appearance } from '@/lib/contract/types';
  import { app } from '@/lib/stores/app.svelte';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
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
  function onDisplay(d: { open: boolean; mode: DisplayMode | null }) {
    if (!d.open || !d.mode) return;
    fullscreen = d.mode === 'fullscreen';
    frame = frameOf(d.mode, frame);
  }
  /** No context menu on a long press (or a right click): nothing here offers one. */
  const noMenu = (e: Event) => e.preventDefault();

  // ---- Appearance: follows the main window's theme -------------------------------------------
  function onStorage(e: StorageEvent) {
    // The preview has no Rust to switch the frame: Settings' choice shows through storage.
    if (e.key === DISPLAY_FRAME_KEY && !inTauri()) {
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
    onpage={selectPage}
    onmode={(m) => void pickMode(m)}
    onclose={() => void closeWindow()}
    ondrag={() => void startDragging()}
  />
{/snippet}

<DisplayShell {page} onpage={selectPage} {bar} join />
{#if shows.edges}<ResizeEdges onresize={(d) => void startResizing(d)} />{/if}
