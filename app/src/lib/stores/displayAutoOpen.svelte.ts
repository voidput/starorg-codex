/**
 * "Open the display when the game starts" (Cockpits > Display settings) with runes; the rules are
 * lib/displayAutoOpen.ts.
 * - `autoOpenSetting`: the switches, "Open it" and "Check for the game every" (localStorage),
 *   followed through the `storage` event when the other window changes them.
 * - `useDisplayAutoOpen`: the main window calls it once while it initialises (App.svelte). It
 *   feeds the game status (`app.overview`), the display's open state and the stream to
 *   `autoOpenStep` and carries out what it says:
 *   - open: the display set chosen under "Which" (`displays.openSet`), or, as "Open cockpit"
 *     does, what was opened last (a display or a set, where and how it was: `displays.openLast`), but without taking the focus from the game; close: only
 *     the displays opened here;
 *   - hold / release: the background stream for "on a server" (`telemetry.start(target,
 *     'background')` / `telemetry.release('background')`, the hold reasons in
 *     stores/telemetry.svelte.ts). A stream already running is joined, never restarted. On
 *     release while the Live page is open, its view takes the hold over, so its own close
 *     releases it later;
 *   - reads the game status itself at the chosen interval while waiting for the game
 *     (`statusReadEveryMs`): one timer, a read never overlapping the previous one.
 */
import { untrack } from 'svelte';
import { toContractError } from '@/lib/contract/client';
import { telemetryApi } from '@/lib/contract/telemetry';
import {
  AUTO_OPEN_START,
  DISPLAY_AUTO_CLOSE_KEY,
  DISPLAY_AUTO_EVERY_KEY,
  DISPLAY_AUTO_OPEN_KEY,
  DISPLAY_AUTO_TRIGGER_KEY,
  DISPLAY_AUTO_WHAT_KEY,
  autoHoldFailed,
  autoOpenFailed,
  autoOpenStep,
  autoSwitchOn,
  autoWhat,
  onServer,
  parseAutoSwitch,
  parseAutoWhat,
  parseCheckEvery,
  parseTrigger,
  statusReadEveryMs,
  type AutoOpenState,
  type AutoTrigger,
  type AutoWhatSaved,
  type CheckEvery,
} from '@/lib/displayAutoOpen';
import type { DisplaySlot } from '@/lib/display';
import { isTelemetryScreen } from '@/lib/nav';
import { telemetryTarget } from '@/lib/telemetry';
import { app } from '@/lib/stores/app.svelte';
import { displayWin } from '@/lib/stores/displayWin.svelte';
import { telemetry } from '@/lib/stores/telemetry.svelte';
import { toast } from '@/lib/stores/toast.svelte';

function get(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

class AutoOpenSetting {
  open = $state(autoSwitchOn({ getItem: get }, DISPLAY_AUTO_OPEN_KEY));
  close = $state(autoSwitchOn({ getItem: get }, DISPLAY_AUTO_CLOSE_KEY));
  trigger = $state<AutoTrigger>(parseTrigger(get(DISPLAY_AUTO_TRIGGER_KEY)));
  every = $state<CheckEvery>(parseCheckEvery(get(DISPLAY_AUTO_EVERY_KEY)));
  /** Which: what was opened last, or a display set. */
  what = $state<AutoWhatSaved>(parseAutoWhat(get(DISPLAY_AUTO_WHAT_KEY)));

  constructor() {
    if (typeof window === 'undefined') return;
    window.addEventListener('storage', (e) => {
      if (e.key === DISPLAY_AUTO_OPEN_KEY) this.open = parseAutoSwitch(e.newValue) ?? false;
      else if (e.key === DISPLAY_AUTO_CLOSE_KEY) this.close = parseAutoSwitch(e.newValue) ?? false;
      else if (e.key === DISPLAY_AUTO_TRIGGER_KEY) this.trigger = parseTrigger(e.newValue);
      else if (e.key === DISPLAY_AUTO_EVERY_KEY) this.every = parseCheckEvery(e.newValue);
      else if (e.key === DISPLAY_AUTO_WHAT_KEY) this.what = parseAutoWhat(e.newValue);
    });
  }

  #save(key: string, v: string): boolean {
    try {
      localStorage.setItem(key, v);
      return true;
    } catch {
      return false;
    }
  }

  /** Turn one switch on or off; false when it could not be saved (it still holds in this window). */
  set(which: 'open' | 'close', on: boolean): boolean {
    this[which] = on;
    return this.#save(which === 'open' ? DISPLAY_AUTO_OPEN_KEY : DISPLAY_AUTO_CLOSE_KEY, on ? '1' : '0');
  }

  setTrigger(t: AutoTrigger): boolean {
    this.trigger = t;
    return this.#save(DISPLAY_AUTO_TRIGGER_KEY, t);
  }

  setWhat(w: AutoWhatSaved): boolean {
    this.what = w;
    return this.#save(DISPLAY_AUTO_WHAT_KEY, w);
  }

  setEvery(s: CheckEvery): boolean {
    this.every = s;
    return this.#save(DISPLAY_AUTO_EVERY_KEY, String(s));
  }
}

export const autoOpenSetting = new AutoOpenSetting();

/** Call once from the main window's root while it initialises (uses `$effect`). */
export function useDisplayAutoOpen(): void {
  let st: AutoOpenState = AUTO_OPEN_START;
  /** Bumped to run the rules again with nothing else changed (a failed open, the 2 s settle, the hand-over). */
  let tick = $state(0);
  let holding = $state(false);
  let hidden = $state(typeof document !== 'undefined' && document.visibilityState !== 'visible');

  /** The displays opened here, for "Close it when the game closes". */
  let opened: readonly DisplaySlot[] = [];

  async function open() {
    try {
      // The displays' own answer, not this window's copy (it may not have arrived yet).
      if ((await telemetryApi.displayWindows()).length) {
        st = autoOpenFailed(st);
        tick++;
        return;
      }
      // Loaded when it is needed: it brings the screen designs, which the app's start does not.
      const { displays } = await import('@/lib/stores/displays.svelte');
      const what = autoWhat(autoOpenSetting.what, displays.sets);
      opened = what.kind === 'set' ? await displays.openSet(what.set, false) : await displays.openLast();
      // Nothing opened here (a set of phones and tablets only): no display to wait for or to close.
      if (!opened.length) {
        st = autoOpenFailed(st);
        tick++;
      }
    } catch (e) {
      st = autoOpenFailed(st);
      tick++;
      toast('error', 'Cockpit display', toContractError(e).message);
    }
  }

  let retry: ReturnType<typeof setTimeout> | null = null;

  /** Take the background hold; a hold that gives no live stream is reported back and asked again at the check interval. */
  async function hold() {
    const s = telemetry.streaming;
    let ok: boolean;
    if (telemetry.starting || (s && !displayWin.open)) {
      // A start of this window on its way, or a stream with the display closed (only this window
      // can hold it then): count this reason too. A `start` here would restart this window's own stream.
      telemetry.holds.add('background');
      for (let i = 0; i < 120 && telemetry.starting; i++) await new Promise((res) => setTimeout(res, 250));
      ok = !!telemetry.streaming;
    } else {
      // Running for the display: the start joins it (Rust answers without restarting, `start_for`).
      const t = s ? { install: s.install, channel: s.channel } : pickTarget();
      ok = t ? await telemetry.start(t, 'background') : false;
    }
    if (ok || !st.holding) return;
    telemetry.holds.drop('background');
    st = autoHoldFailed(st);
    holding = false;
    if (retry) clearTimeout(retry);
    retry = setTimeout(() => tick++, autoOpenSetting.every * 1000);
  }

  /** The channel the Live page would start (telemetryView.svelte.ts `target`). */
  function pickTarget(): { install: string; channel: string } | null {
    const s = telemetry.status;
    const offered = Array.isArray(s?.channels) ? s.channels.filter((c) => c.offered) : [];
    const t = telemetryTarget(offered, telemetry.picked, s?.streaming ?? null, app.targetKey);
    return t ? { install: t.install, channel: t.channel } : null;
  }

  function release() {
    // The Live page open: its view takes the hold over (its close releases it).
    if (isTelemetryScreen(app.screen)) telemetry.holds.handOver();
    void telemetry.release('background');
  }

  // The display's open / closed, always followed here (not only while a page shows it).
  $effect(() => displayWin.watch());

  $effect(() => {
    const onVis = () => (hidden = document.visibilityState !== 'visible');
    document.addEventListener('visibilitychange', onVis);
    return () => document.removeEventListener('visibilitychange', onVis);
  });

  // Primitives only. Null: not read yet (no overview, or Live telemetry's state not loaded).
  const running = $derived(app.overview ? app.overview.installs.some((i) => Array.isArray(i.channels) && i.channels.some((c) => c.game_running)) : null);
  const known = $derived(!!telemetry.status);
  const replay = $derived(!!(telemetry.replay ?? telemetry.status?.replay));
  const gamelogOn = $derived(!!telemetry.status?.settings.enabled && !!telemetry.status?.settings.gamelog);
  const inWorld = $derived(onServer({ link: telemetry.link.state, hasFrame: !!telemetry.frame, mode: telemetry.context?.mode, replay }));
  const shard = $derived(!!telemetry.gamelog?.session.shard);

  let timer: ReturnType<typeof setTimeout> | null = null;
  $effect(() => {
    void tick;
    const now = running;
    const r = {
      openOn: autoOpenSetting.open,
      closeOn: autoOpenSetting.close,
      trigger: autoOpenSetting.trigger,
      telemetry: telemetry.enabled,
      displayOpen: displayWin.open,
      replay,
      inWorld,
      gamelogOn,
      shard,
      userStops: telemetry.userStops,
    };
    if (now === null || !known) return;
    untrack(() => {
      const out = autoOpenStep(st, { ...r, running: now, now: Date.now() });
      st = out.state;
      holding = st.holding;
      for (const a of out.actions) {
        if (a === 'open') void open();
        else if (a === 'close') for (const s of opened) void telemetryApi.displayClose(s).catch(() => {});
        else if (a === 'hold') void hold();
        else if (a === 'drop') telemetry.holds.drop('background');
        else release();
      }
      if (timer) clearTimeout(timer);
      timer = out.recheckMs === null ? null : setTimeout(() => tick++, out.recheckMs + 50);
    });
  });
  $effect(() => () => {
    if (timer) clearTimeout(timer);
    if (retry) clearTimeout(retry);
  });

  // Reading the game status: one timer at the interval the rules give, cleared when it changes
  // or on unmount; a read that is still running skips the next tick.
  const every = $derived(
    statusReadEveryMs({ openOn: autoOpenSetting.open, closeOn: autoOpenSetting.close, telemetry: telemetry.enabled, running: !!running, hidden, holding, everyS: autoOpenSetting.every }),
  );
  $effect(() => {
    const ms = every;
    if (ms === null) return;
    let reading = false;
    const t = setInterval(() => {
      if (reading) return;
      reading = true;
      void app.refreshQuiet().finally(() => (reading = false));
    }, ms);
    return () => clearInterval(t);
  });
}
