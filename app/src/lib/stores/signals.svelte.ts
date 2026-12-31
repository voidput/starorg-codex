/**
 * The signal values of one window (docs/plans/specs/v2-panel-designer.md 4): `telemetry_signals`
 * read 5 times a second while at least one custom panel is mounted (`hold`, a refcount), never
 * otherwise, and not while the window is hidden. One `$state.raw` answer for every panel of the
 * window; `rule` is the same answer in the shape rules.ts and panel.ts `elementsFor` read
 * (lib/designer/values.ts `toRuleValues`). The poller's logic is lib/designer/poller.ts.
 */
import { telemetryApi, type TelemetrySignals } from '@/lib/contract/telemetry';
import { Poller } from '@/lib/designer/poller';
import { signalDef } from '@/lib/designer/signals';
import { pluginValues } from './pluginValues.svelte';
import type { RuleValues } from '@/lib/designer/rules';
import type { SignalWire } from '@/lib/contract/telemetry';
import { isStale, neverShown, ruleValue, sameWire, toRuleValues } from '@/lib/designer/values';

/** 5 Hz: under the bus's 10 Hz cap for numbers. */
export const SIGNALS_POLL_MS = 200;

/** One signal's value, on its own: what read it is drawn again when it changes, and only then. */
class Cell {
  wire: SignalWire | undefined;
  constructor(wire: SignalWire | undefined) {
    this.wire = $state.raw(wire);
  }
}

/** The cells are for exactly these ids. */
function holds(cells: ReadonlyMap<string, Cell>, values: Readonly<Record<string, SignalWire>>): boolean {
  const ids = Object.keys(values);
  return ids.length === cells.size && ids.every((id) => cells.has(id));
}

function feed(cells: ReadonlyMap<string, Cell>, values: Readonly<Record<string, SignalWire>>): void {
  for (const [id, cell] of cells) if (!sameWire(cell.wire, values[id])) cell.wire = values[id];
}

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
  /**
   * `latest` and `rule` for drawing: the same shapes, but each signal is read through its own cell,
   * so an answer redraws the elements whose signals changed and no other. The objects stay the same
   * from answer to answer (new ones when the set of signals changes): read a signal from them where
   * it is needed, never watch the object itself.
   */
  live = $state.raw<TelemetrySignals | null>(null);
  liveRule = $state.raw<RuleValues>({});
  #cells = new Map<string, Cell>();
  /** The plugins' live values, the same way; they are in no rule. */
  #plugin = new Map<string, Cell>();
  /** This PC's own values, the same way; in no rule either. */
  #pc = new Map<string, Cell>();
  /** The server the player is on, the same way. */
  #server = new Map<string, Cell>();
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
      if (!this.latest || v.seq !== this.latest.seq || v.version !== this.latest.version) {
        this.latest = v;
        this.#feed(v);
      }
      this.okAt = t;
    },
    () => {
      this.now = Date.now();
      this.failed = true;
    },
  );

  #feed(v: TelemetrySignals) {
    const values = v.values && typeof v.values === 'object' ? v.values : {};
    const ids = Object.keys(values);
    const theirs = v.plugin_values && typeof v.plugin_values === 'object' ? v.plugin_values : undefined;
    const sameSet = !!theirs === !!this.live?.plugin_values && holds(this.#plugin, theirs ?? {});
    const here = v.pc_values && typeof v.pc_values === 'object' ? v.pc_values : undefined;
    const samePc = !!here === !!this.live?.pc_values && holds(this.#pc, here ?? {});
    const server = v.server_values && typeof v.server_values === 'object' ? v.server_values : undefined;
    const sameServer = !!server === !!this.live?.server_values && holds(this.#server, server ?? {});
    // Another set of values: a plugin came, went, stopped or was updated.
    if (!sameSet) pluginValues.changed();
    if (this.live && this.live.version === v.version && sameSet && samePc && sameServer && holds(this.#cells, values)) {
      feed(this.#cells, values);
      if (theirs) feed(this.#plugin, theirs);
      if (here) feed(this.#pc, here);
      if (server) feed(this.#server, server);
      return;
    }
    this.#cells = new Map(ids.map((id) => [id, new Cell(values[id])]));
    this.#plugin = new Map(Object.entries(theirs ?? {}).map(([id, w]) => [id, new Cell(w)]));
    this.#pc = new Map(Object.entries(here ?? {}).map(([id, w]) => [id, new Cell(w)]));
    this.#server = new Map(Object.entries(server ?? {}).map(([id, w]) => [id, new Cell(w)]));
    const read: Record<string, SignalWire> = Object.create(null);
    const rule: Record<string, unknown> = Object.create(null);
    for (const [id, cell] of this.#cells) {
      Object.defineProperty(read, id, { enumerable: true, get: () => cell.wire });
      const def = signalDef(id);
      if (def && !neverShown(def)) Object.defineProperty(rule, id, { enumerable: true, get: () => ruleValue(cell.wire) });
    }
    const plugin: Record<string, SignalWire> = Object.create(null);
    for (const [id, cell] of this.#plugin) Object.defineProperty(plugin, id, { enumerable: true, get: () => cell.wire });
    const pc: Record<string, SignalWire> = Object.create(null);
    for (const [id, cell] of this.#pc) Object.defineProperty(pc, id, { enumerable: true, get: () => cell.wire });
    const on: Record<string, SignalWire> = Object.create(null);
    for (const [id, cell] of this.#server) Object.defineProperty(on, id, { enumerable: true, get: () => cell.wire });
    this.live = { ...v, values: read, plugin_values: theirs && plugin, pc_values: here && pc, server_values: server && on };
    this.liveRule = rule;
  }

  /** A custom panel is mounted: poll while any is. Returns the release. */
  hold(): () => void {
    pluginValues.ensure();
    return this.#poller.hold();
  }
}

export const signals = new Signals();
