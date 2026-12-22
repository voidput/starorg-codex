/**
 * The telemetry display window as the main window sees it (docs/plans/specs/telemetry-display-window.md):
 * open or not and its mode, followed from Rust (`telemetry_display_status` and the
 * `telemetry-display` event) while a page shows it, and its Open / Close. One state for the Live
 * telemetry page's "Open telemetry display" button and Cockpit > Display window
 * (docs/plans/specs/cockpit-group.md), so they never disagree.
 */
import { api, toContractError } from '@/lib/contract/client';
import { telemetryApi, type DisplayStatus } from '@/lib/contract/telemetry';
import type { DisplayMode } from '@/lib/display';
import { openRequest } from '@/lib/displayWindow';
import { toast } from '@/lib/stores/toast.svelte';

class DisplayWin {
  open = $state(false);
  /** Null while closed. */
  mode = $state<DisplayMode | null>(null);
  busy = $state(false);
  #watchers = 0;
  #stop: (() => void) | null = null;

  #follow = (d: DisplayStatus) => {
    this.open = d.open;
    this.mode = d.open ? d.mode : null;
  };

  /** Follow the window while a page shows it; returns the stop (call it from an `$effect`). */
  watch(): () => void {
    if (this.#watchers++ === 0) {
      let alive = true;
      telemetryApi
        .displayStatus()
        .then((d) => alive && this.#follow(d))
        .catch(() => {});
      const off = api.onTelemetryDisplay((d) => alive && this.#follow(d));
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

  /** Open it at its last size, place and frame (a first open is windowed), or close it. */
  async toggle(): Promise<void> {
    this.busy = true;
    try {
      this.#follow(this.open ? await telemetryApi.displayClose() : await telemetryApi.displayOpen(openRequest()));
    } catch (e) {
      toast('error', 'Telemetry display', toContractError(e).message);
    } finally {
      this.busy = false;
    }
  }
}

export const displayWin = new DisplayWin();
