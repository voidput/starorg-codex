/**
 * The host of the Logbook part (lib/designer/logbookPart.ts) in the windows of the PC: reads the
 * app's own missions, cooldowns and histories while such a list is on screen, never otherwise.
 * Imported by App.svelte and DisplayApp.svelte only: a paired device, a stream and the game overlay
 * get no contract title and no history from here. Kept in memory for as long as it shows.
 */
import { telemetryApi, type MissionCooldowns, type MissionRun, type MissionsView, type TelemetryStint, type TelemetryUsageTotals } from '@/lib/contract/telemetry';
import { logbookOf, offerLog } from '@/lib/designer/logbookPart';
import type { LogList } from '@/lib/designer/panel';
import { Poller, type PollerDeps } from '@/lib/designer/poller';
import { telemetry } from '@/lib/stores/telemetry.svelte';

const LIVE_MS = 2000;
/** The history files change when a session or a contract ends. */
const KEPT_MS = 60_000;

const deps = <T>(read: () => Promise<T>, everyMs: number): PollerDeps<T> => ({
  read,
  everyMs,
  // The histories can be long.
  timeoutMs: 10_000,
  setTimer: (fn, ms) => setTimeout(fn, ms),
  clearTimer: (t) => clearTimeout(t as ReturnType<typeof setTimeout>),
  hidden: () => document.visibilityState !== 'visible',
  onVisible: (fn) => {
    document.addEventListener('visibilitychange', fn);
    return () => document.removeEventListener('visibilitychange', fn);
  },
});
type Live = { missions: MissionsView | null; cooldowns: MissionCooldowns | null };
type Kept = { missions: MissionsView | null; stints: TelemetryStint[]; runs: MissionRun[] | null; usage: TelemetryUsageTotals | null };

class LogbookState {
  #live = $state.raw<Live | null>(null);
  #kept = $state.raw<Kept | null>(null);
  #liveRead = $state(false);
  #keptRead = $state(false);

  #book = (missions: MissionsView | null) => {
    const s = telemetry.status?.settings;
    return logbookOf({ missions, cooldowns: this.#live?.cooldowns ?? null, stints: this.#kept?.stints ?? null, runs: this.#kept?.runs ?? null, usage: this.#kept?.usage ?? null, settings: s ? { gamelog: s.gamelog, missions: s.missions, sessions: s.sessions } : null });
  };
  /** Of what is held: the running contracts, or what was kept. */
  live = $derived(this.#liveRead ? this.#book(this.#live?.missions ?? null) : null);
  kept = $derived(this.#keptRead ? this.#book(this.#kept?.missions ?? null) : null);

  #livePoll = new Poller<Live>(
    deps(async () => {
      const [missions, cooldowns] = await Promise.all([telemetryApi.missions(), telemetryApi.missionCooldowns()]);
      return { missions, cooldowns };
    }, LIVE_MS),
    (v) => {
      this.#live = v;
      this.#liveRead = true;
    },
    // A read that failed leaves no old contract on the screen.
    () => {
      this.#live = null;
      this.#liveRead = true;
    },
  );
  #keptPoll = new Poller<Kept>(
    deps(async () => {
      const [missions, sessions, history, usage] = await Promise.all([telemetryApi.missions(), telemetryApi.sessions(), telemetryApi.missionHistory(), telemetryApi.usage()]);
      const runs = Array.isArray(history.items) ? history.items : [];
      // With Missions off and nothing kept there is no count to show, not a count of 0.
      return { missions, stints: Array.isArray(sessions.items) ? sessions.items : [], runs: missions || runs.length ? runs : null, usage: usage.usage };
    }, KEPT_MS),
    (v) => {
      this.#kept = v;
      this.#keptRead = true;
    },
    () => {
      this.#kept = null;
      this.#keptRead = true;
    },
  );
  hold = (of: LogList): (() => void) => (of === 'sessions' || of === 'totals' ? this.#keptPoll : this.#livePoll).hold();
}
const state = new LogbookState();

offerLog({
  read: (of) => (of === 'sessions' || of === 'totals' ? state.kept : state.live),
  hold: state.hold,
});
