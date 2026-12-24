/**
 * One refcounted poller (docs/plans/specs/v2-panel-designer.md 4, "Rate"): reads while at least
 * one holder is mounted, stops when the last lets go, pauses while the document is hidden and
 * reads at once when it shows again. Never two reads at a time. Timers, the clock and
 * visibility are passed in, so node tests drive it (tests/designervalues.test.ts);
 * lib/stores/signals.svelte.ts wires it to the window.
 */

export interface PollerDeps<T> {
  read(): Promise<T>;
  /** Milliseconds between reads. */
  everyMs: number;
  setTimer(fn: () => void, ms: number): unknown;
  clearTimer(t: unknown): void;
  hidden(): boolean;
  /** Subscribe to visibility changes; returns the unsubscribe. */
  onVisible(fn: () => void): () => void;
  /** A read that has not answered after this long counts as failed (the data reads stale) and polling goes on; default 3000. */
  timeoutMs?: number;
}

/** A read that did not answer in time. */
export class PollTimeout extends Error {
  constructor() {
    super('No answer in time');
    this.name = 'PollTimeout';
  }
}

export class Poller<T> {
  #deps: PollerDeps<T>;
  #onData: (v: T) => void;
  #onError: (e: unknown) => void;
  #refs = 0;
  #timer: unknown = null;
  #reading = false;
  #offVisible: (() => void) | null = null;
  /** Reads started (tests). */
  reads = 0;

  constructor(deps: PollerDeps<T>, onData: (v: T) => void, onError: (e: unknown) => void) {
    this.#deps = deps;
    this.#onData = onData;
    this.#onError = onError;
  }

  get holders(): number {
    return this.#refs;
  }

  /** A holder is mounted; returns its release (a second call does nothing). */
  hold(): () => void {
    this.#refs++;
    if (this.#refs === 1) {
      this.#offVisible = this.#deps.onVisible(() => {
        if (!this.#deps.hidden()) this.#schedule(0);
      });
      this.#schedule(0);
    }
    let done = false;
    return () => {
      if (done) return;
      done = true;
      this.#refs--;
      if (this.#refs === 0) this.#stop();
    };
  }

  #stop() {
    if (this.#timer !== null) this.#deps.clearTimer(this.#timer);
    this.#timer = null;
    this.#offVisible?.();
    this.#offVisible = null;
  }

  #schedule(ms: number) {
    if (this.#timer !== null) this.#deps.clearTimer(this.#timer);
    this.#timer = this.#deps.setTimer(() => {
      this.#timer = null;
      void this.#tick();
    }, ms);
  }

  async #tick() {
    if (this.#refs === 0) return;
    // Hidden: no read and no timer; the visibility change starts it again.
    if (this.#deps.hidden()) return;
    if (this.#reading) return;
    this.#reading = true;
    this.reads++;
    let guard: unknown = null;
    try {
      // A call that never settles must not stop polling: it times out, reports an error (the
      // store then reads stale) and the next read goes ahead; a late answer is dropped.
      const timedOut = new Promise<never>((_, reject) => {
        guard = this.#deps.setTimer(() => reject(new PollTimeout()), this.#deps.timeoutMs ?? 3000);
      });
      const v = await Promise.race([this.#deps.read(), timedOut]);
      if (this.#refs > 0) this.#onData(v);
    } catch (e) {
      if (this.#refs > 0) this.#onError(e);
    } finally {
      if (guard !== null) this.#deps.clearTimer(guard);
      this.#reading = false;
      if (this.#refs > 0 && !this.#deps.hidden()) this.#schedule(this.#deps.everyMs);
    }
  }
}
