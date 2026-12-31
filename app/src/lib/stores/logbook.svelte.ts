/**
 * The host of the Logbook part (lib/designer/logbookPart.ts) in the windows of the PC: reads the
 * app's own missions, cooldowns and histories while such a list is on screen, never otherwise.
 * Imported by App.svelte and DisplayApp.svelte only: a paired device, a stream and the game overlay
 * get no contract title and no history from here. Kept in memory for as long as it shows.
 */
import { telemetryApi } from '@/lib/contract/telemetry';
import { NO_ANSWERS, holdOrEmpty, liveReader, logbookOf, offerLog, readKept, type LogAnswers } from '@/lib/designer/logbookPart';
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
/** The answers of the last read; `failed`: it went wrong, which leaves nothing old on the screen. Null: no read yet. */
type Read = { v: LogAnswers; failed: boolean } | null;
const FAILED: Read = { v: NO_ANSWERS, failed: true };

class LogbookState {
  #live = $state.raw<Read>(null);
  #kept = $state.raw<Read>(null);
  // One by one: the status comes anew all the time, and a history is worked out again only when one of them changes.
  #gamelog = $derived(telemetry.status?.settings.gamelog);
  #missions = $derived(telemetry.status?.settings.missions);
  #sessions = $derived(telemetry.status?.settings.sessions);

  #book = (r: Read) => {
    const settings = this.#gamelog === undefined ? null : { gamelog: this.#gamelog, missions: !!this.#missions, sessions: !!this.#sessions };
    return r && logbookOf({ ...r.v, failed: r.failed, settings });
  };
  /** Of what is held: the running contracts, or what was kept. */
  live = $derived(this.#book(this.#live));
  kept = $derived(this.#book(this.#kept));

  #reader = liveReader(telemetryApi);
  #livePoll = new Poller<LogAnswers>(
    deps(this.#reader.read, LIVE_MS),
    (v) => (this.#live = { v, failed: false }),
    () => (this.#live = FAILED),
  );
  #keptPoll = new Poller<LogAnswers>(
    deps(() => readKept(telemetryApi), KEPT_MS),
    (v) => (this.#kept = { v, failed: false }),
    () => (this.#kept = FAILED),
  );
  hold = (of: LogList): (() => void) =>
    of === 'sessions' || of === 'totals'
      ? holdOrEmpty(this.#keptPoll, () => (this.#kept = null))
      : holdOrEmpty(this.#livePoll, () => {
          this.#live = null;
          this.#reader.reset();
        });
}
const state = new LogbookState();

offerLog({
  read: (of) => (of === 'sessions' || of === 'totals' ? state.kept : state.live),
  hold: state.hold,
});
