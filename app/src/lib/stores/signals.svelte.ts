/**
 * The signal values of one window (docs/plans/specs/v2-panel-designer.md 4): `telemetry_signals`
 * read 5 times a second while at least one custom panel is mounted (`hold`, a refcount), never
 * otherwise, and not while the window is hidden. One `$state.raw` answer for every panel of the
 * window; `rule` is the same answer in the shape rules.ts and panel.ts `elementsFor` read
 * (lib/designer/values.ts `toRuleValues`). The poller's logic is lib/designer/poller.ts.
 */
import { telemetryApi, type TelemetrySignals } from '@/lib/contract/telemetry';
import { Poller } from '@/lib/designer/poller';
import { isStale, toRuleValues } from '@/lib/designer/values';

/** 5 Hz: under the bus's 10 Hz cap for numbers. */
export const SIGNALS_POLL_MS = 200;

class Signals {
  /** The latest answer; null before the first. */
  latest = $state.raw<TelemetrySignals | null>(null);
  /** When the latest good answer came (ms); null before the first. */
  okAt = $state<number | null>(null);
  /** The last read failed. */
  failed = $state(false);
  /** A clock that moves with each read (stale checks, timers). */
  now = $state(Date.now());
  readonly rule = $derived(toRuleValues(this.latest));
  readonly stale = $derived(this.failed || isStale(this.latest, this.okAt, this.now));

  #poller = new Poller<TelemetrySignals>(
    {
      read: () => telemetryApi.signals(),
      everyMs: SIGNALS_POLL_MS,
      setTimer: (fn, ms) => setTimeout(fn, ms),
      clearTimer: (t) => clearTimeout(t as ReturnType<typeof setTimeout>),
      hidden: () => typeof document !== 'undefined' && document.visibilityState !== 'visible',
      onVisible: (fn) => {
        if (typeof document === 'undefined') return () => {};
        document.addEventListener('visibilitychange', fn);
        return () => document.removeEventListener('visibilitychange', fn);
      },
    },
    (v) => {
      const t = Date.now();
      this.now = t;
      if (this.failed) this.failed = false;
      // An unchanged answer keeps the old object: nothing redraws.
      if (!this.latest || v.seq !== this.latest.seq || v.version !== this.latest.version) this.latest = v;
      this.okAt = t;
    },
    () => {
      this.now = Date.now();
      this.failed = true;
    },
  );

  /** A custom panel is mounted: poll while any is. Returns the release. */
  hold(): () => void {
    return this.#poller.hold();
  }
}

export const signals = new Signals();
