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
   *
   * The pages and the state around them are DisplayShell.svelte (shared with LAN view's paired
   * page); this root adds the bar's window controls, the theme and the stream it joins.
   */
  import { onDestroy, onMount } from 'svelte';
  import DisplayBar from '@/components/telemetry/display/DisplayBar.svelte';
  import DisplayShell, { type ShellBar } from '@/components/telemetry/display/DisplayShell.svelte';
  import { DISPLAY_PAGE_KEY, parsePage, type DisplayPage } from '@/lib/display';
  import { closeWindow, isFullscreen, saveGeometry, setFullscreen, startDragging, watchGeometry } from '@/lib/displayWindow';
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
</script>

<svelte:window onkeydown={onKey} />

{#snippet bar(b: ShellBar)}
  <DisplayBar
    {page}
    link={b.link}
    channel={b.channel}
    now={b.now}
    place={b.place}
    {fullscreen}
    onpage={selectPage}
    onfullscreen={() => void toggleFullscreen()}
    onclose={() => void closeWindow()}
    ondrag={() => void startDragging()}
  />
{/snippet}

<DisplayShell {page} onpage={selectPage} {bar} join />
