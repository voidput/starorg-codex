/**
 * The telemetry display windows as the main window sees them
 * (docs/plans/specs/telemetry-display-window.md): which are open and in what mode, followed from
 * Rust (`telemetry_display_status` and the `telemetry-display` event) while a page shows it, and
 * their open / close. One state for every page, so they never disagree. What they show, the
 * display sets and the "Open telemetry display" button are lib/stores/displays.svelte.ts.
 */
import { api } from '@/lib/contract/client';
import { telemetryApi, type DisplayStatus } from '@/lib/contract/telemetry';
import { DISPLAY_SLOTS, type DisplayMode, type DisplaySlot } from '@/lib/display';
import { openRequest } from '@/lib/displayWindow';

type State = { open: boolean; mode: DisplayMode | null };
const CLOSED: State = { open: false, mode: null };

class DisplayWin {
  #state = $state.raw<Record<DisplaySlot, State>>({ 1: CLOSED, 2: CLOSED, 3: CLOSED });
  /** The open displays, in order. */
  openSlots = $derived(DISPLAY_SLOTS.filter((s) => this.#state[s].open));
  /** Any display is open. */
  open = $derived(this.openSlots.length > 0);
  busy = $state(false);
  #watchers = 0;
  #stop: (() => void) | null = null;

  isOpen = (slot: DisplaySlot): boolean => this.#state[slot].open;
  /** Null while closed. */
  modeOf = (slot: DisplaySlot): DisplayMode | null => this.#state[slot].mode;

  follow = (d: DisplayStatus): void => {
    this.#state = { ...this.#state, [d.slot]: { open: d.open, mode: d.open ? d.mode : null } };
  };

  /** Follow the windows while a page shows them; returns the stop (call it from an `$effect`). */
  watch(): () => void {
    if (this.#watchers++ === 0) {
      let alive = true;
      // An event is newer than the answer to the first question: it wins.
      const heard = new Set<DisplaySlot>();
      const off = api.onTelemetryDisplay((d) => {
        if (!alive) return;
        heard.add(d.slot);
        this.follow(d);
      });
      for (const s of DISPLAY_SLOTS) {
        telemetryApi
          .displayStatus(s)
          .then((d) => alive && !heard.has(s) && this.follow(d))
          .catch(() => {});
      }
      this.#stop = () => {
        alive = false;
        void off.then((f) => f());
      };
    }
    let done = false;
    return () => {
      if (done) return;
      done = true;
      if (--this.#watchers === 0) {
        this.#stop?.();
        this.#stop = null;
      }
    };
  }

  /** Open one at its last size, place and frame (a first open is windowed), or bring it to the front. Throws the contract error. */
  async openSlot(slot: DisplaySlot, focus = true): Promise<void> {
    this.follow(await telemetryApi.displayOpen(openRequest(slot), { slot, focus }));
  }

  async closeSlot(slot: DisplaySlot): Promise<void> {
    this.follow(await telemetryApi.displayClose(slot));
  }
}

export const displayWin = new DisplayWin();
