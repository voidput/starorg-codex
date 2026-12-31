/**
 * The app switches of a cockpit in this window (lib/designer/appSwitch.ts;
 * docs/plans/specs/cockpit-controls.md, 1): read while a switch shows, and read again when one of
 * the parts behind them says it changed. What a switch shows is the app's last answer; a press only
 * marks it as on its way. A press that is refused leaves the state as it was, with the reason on
 * the key for a moment.
 */
import { SvelteMap, SvelteSet } from 'svelte/reactivity';
import { getTransport, toContractError } from '@/lib/contract/client';
import { appSwitchesApi, type AppSwitchAsk, type AppSwitchId, type AppSwitchState } from '@/lib/contract/appSwitches';
import { NOT_KNOWN, offerSwitches, unknownStates } from '@/lib/designer/appSwitch';

/** A part may change with no word: read again. */
const POLL_MS = 15_000;
const NOTE_MS = 6_000;

class AppSwitches {
  states = $state.raw<readonly AppSwitchState[] | null>(null);
  readonly #busy = new SvelteSet<AppSwitchId>();
  readonly #notes = new SvelteMap<AppSwitchId, string>();
  readonly #timers = new Map<AppSwitchId, ReturnType<typeof setTimeout>>();
  #held = 0;
  #poll: ReturnType<typeof setInterval> | null = null;
  #off: Promise<(() => void)[]> | null = null;
  #soon: ReturnType<typeof setTimeout> | null = null;
  /** Goes up with every answer asked for: an older one that comes later is dropped. */
  #seq = 0;

  busy = (id: AppSwitchId): boolean => this.#busy.has(id);
  note = (id: AppSwitchId): string | null => this.#notes.get(id) ?? null;

  #say(id: AppSwitchId, text: string | null): void {
    clearTimeout(this.#timers.get(id));
    if (text === null) return void this.#notes.delete(id);
    this.#notes.set(id, text);
    this.#timers.set(id, setTimeout(() => this.#notes.delete(id), NOTE_MS));
  }

  async load(): Promise<void> {
    const n = ++this.#seq;
    try {
      const r = await appSwitchesApi.get();
      if (!Array.isArray(r.switches)) throw new Error('no switches');
      if (n === this.#seq) this.states = r.switches;
    } catch {
      // Not known is what a failed read is: never the last state as if it still held.
      if (n === this.#seq) this.states = this.states?.map((s) => ({ ...s, on: null, phase: null, available: false, reason: NOT_KNOWN })) ?? unknownStates();
    }
  }

  /** Several parts often change together: one read for them. */
  #again = (): void => {
    this.#soon ??= setTimeout(() => {
      this.#soon = null;
      if (this.#held) void this.load();
    }, 150);
  };

  /** Not read while the window was hidden: at once when it is back. */
  #seen = (): void => {
    if (document.visibilityState !== 'hidden') this.#again();
  };

  hold = (): (() => void) => {
    if (this.#held++ === 0) {
      void this.load();
      this.#poll = setInterval(() => document.visibilityState !== 'hidden' && this.#again(), POLL_MS);
      document.addEventListener('visibilitychange', this.#seen);
      this.#off = getTransport()
        .then((t) => Promise.all([t.onTelemetryStatus(this.#again), t.onTelemetryAlerts(this.#again), t.onRelay(this.#again), t.onRelayAsk(this.#again), t.onPlugins(this.#again), t.onGameOverlay(this.#again)]))
        .catch(() => []);
    }
    let done = false;
    return () => {
      if (done) return;
      done = true;
      if (--this.#held > 0) return;
      document.removeEventListener('visibilitychange', this.#seen);
      if (this.#poll) clearInterval(this.#poll);
      void this.#off?.then((l) => l.forEach((f) => f()));
      this.#poll = this.#off = null;
    };
  };

  set = (id: AppSwitchId, on: boolean): void => void this.#set(id, on);
  async #set(id: AppSwitchId, on: boolean): Promise<void> {
    if (this.#busy.has(id)) return;
    this.#busy.add(id);
    this.#say(id, null);
    const n = ++this.#seq;
    try {
      const r = await appSwitchesApi.set({ id, on });
      if (n === this.#seq) this.states = r.switches;
      else await this.load();
      if (r.outcome === 'asked') this.#say(id, 'Answer it in the app');
    } catch (e) {
      this.#say(id, toContractError(e).message);
      await this.load();
    } finally {
      this.#busy.delete(id);
    }
  }
}

export const appSwitches = new AppSwitches();
offerSwitches(appSwitches);

/** The main window: a switch pressed in a cockpit needs its question asked here. Returns the stop. */
export function onSwitchAsk(run: (a: AppSwitchAsk) => void): () => void {
  let stop: (() => void) | null = null;
  let over = false;
  void getTransport()
    .then((t) => t.onAppSwitchAsk(run))
    .then((f) => (over ? f() : (stop = f)))
    .catch(() => {});
  return () => {
    over = true;
    stop?.();
  };
}
