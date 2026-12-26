/**
 * The places of the tracked contract for a cockpit's `map` element (lib/designer/contractMap.ts), in
 * the windows of the PC: `telemetry_missions` read every 2 s while such a key is on screen, never
 * otherwise. Imported by App.svelte and DisplayApp.svelte only: a paired device gets no places and
 * opens nothing on the PC. Kept in memory for as long as it shows.
 */
import { telemetryApi, type MissionsView } from '@/lib/contract/telemetry';
import { mapKeys, offerMap } from '@/lib/designer/contractMap';
import { Poller } from '@/lib/designer/poller';
import { openLab } from '@/lib/links';
import { telemetry } from '@/lib/stores/telemetry.svelte';

const POLL_MS = 2000;

class ContractMapState {
  #view = $state.raw<MissionsView | null>(null);
  #read = $state(false);
  now = $derived(this.#read ? mapKeys(this.#view, telemetry.mapChannel) : null);

  #poller = new Poller<MissionsView | null>(
    {
      read: () => telemetryApi.missions(),
      everyMs: POLL_MS,
      setTimer: (fn, ms) => setTimeout(fn, ms),
      clearTimer: (t) => clearTimeout(t as ReturnType<typeof setTimeout>),
      hidden: () => document.visibilityState !== 'visible',
      onVisible: (fn) => {
        document.addEventListener('visibilitychange', fn);
        return () => document.removeEventListener('visibilitychange', fn);
      },
    },
    (v) => {
      this.#view = v;
      this.#read = true;
    },
    // A read that failed leaves no old place to press.
    () => {
      this.#view = null;
      this.#read = false;
    },
  );
  hold = (): (() => void) => this.#poller.hold();
}
const state = new ContractMapState();

offerMap({
  get now() {
    return state.now;
  },
  hold: state.hold,
  open: (t) => {
    const channel = telemetry.mapChannel;
    if (channel) void openLab(channel, t);
  },
});
