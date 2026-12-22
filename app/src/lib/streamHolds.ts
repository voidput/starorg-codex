/**
 * Why one window holds the live telemetry stream (stores/telemetry.svelte.ts). Rust keeps one hold
 * per window (`ScreenHolds`); inside the main window two things may need it:
 * - 'view': the Live telemetry page, or the display's own view (every caller that existed before);
 * - 'background': the main window waiting to open the display once the player is on a server
 *   (stores/displayAutoOpen.svelte.ts).
 * The window's Rust hold is let go only when no reason is left, so the Live page closing does not
 * drop the background wait, and the wait ending does not stop the Live page's stream. With only
 * 'view' ever used (the feature off, and always in the display) it behaves as before: every
 * release is sent. Pure; unit-tested in tests/displayautoopen.test.ts.
 */
export type HoldReason = 'view' | 'background';

export class StreamHolds {
  #reasons = new Set<HoldReason>();

  add(r: HoldReason): void {
    this.#reasons.add(r);
  }

  has(r: HoldReason): boolean {
    return this.#reasons.has(r);
  }

  /** `r` lets go; true when no reason is left (send the window's release to Rust). */
  release(r: HoldReason): boolean {
    this.#reasons.delete(r);
    return this.#reasons.size === 0;
  }

  /** Forget `r` here only (Rust no longer counts it, e.g. a replay took the stream over). */
  drop(r: HoldReason): void {
    this.#reasons.delete(r);
  }

  /** The background hold handed to the open Live page: its own close releases the stream later. */
  handOver(): void {
    if (this.#reasons.has('background')) this.#reasons.add('view');
  }
}

/**
 * Whether a stop is the user stopping the live stream (what ends the background wait for that
 * game session): a live stream ran, no replay, and not the stop half of a restart (the cockpit's
 * Start, Back to live).
 */
export const countsAsUserStop = (o: { streaming: boolean; replay: boolean; restart: boolean }): boolean => o.streaming && !o.replay && !o.restart;

/**
 * Whether the Live page asks for the stream when it opens (or its channel changes): when another
 * channel or none streams, and also when its channel streams but this window does not hold it
 * yet (the display window started it): the ask joins it in Rust (`start_for` joins when another
 * window holds it; no restart), and this window listens and holds it. Already holding its
 * channel (for the page or the background wait): nothing (a start from the only holder restarts).
 */
export const liveStartNeeded = (o: { target: string; streaming: string; holding: boolean }): boolean => !!o.target && (o.streaming !== o.target || !o.holding);
