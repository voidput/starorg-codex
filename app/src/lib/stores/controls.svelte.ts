/**
 * Game controls for one window (docs/plans/specs/telemetry-interactive-cockpit.md, 2.1 and 9):
 * the action list, the control states and the presses, shared by every button the window shows
 * (the main window's Actions tab and quick bar, the display window's Actions page and quick bar,
 * a paired device's Actions page and quick bar). One list, one poller, one press book per window.
 *
 * - The window's root calls `configure` once with its transport (lib/actionsPad.ts: the app's
 *   own commands on the PC, the PC's signed API on a device) and keeps `sync` current: the gate is the caller's,
 *   unchanged (`mainReady`, `localReady`, a device's `/api/me`); the Rust gate behind
 *   `telemetry_trigger` (and on a device the LAN limits) still decides each press.
 * - Control states (`telemetry_control_states`, through the active transport, so a device asks
 *   its PC) are read about once a second while at least one button is on screen (`hold`, a
 *   refcount), the window is visible and a frame exists; again at 150, 400 and 900 ms after a
 *   press is answered OK.
 * - Presses: optimistic with rollback (lib/cockpit/press.ts). Dangerous actions ask every time on
 *   the PC (`confirm`, shown by PressConfirm.svelte); a device never sends one. The helmet where
 *   there is no air asks in the same dialog, on a device too (helmetAir.ts, a check of the page). The decisions are
 *   pure (press.ts `tapDecision`, `lateConfirm`, `readsAfter`) so node tests run them. One tap is
 *   one press (a held key's repeats are dropped, `isKeyRepeat`); a hold only on the PC, from the
 *   Actions tab's Hold button or a cockpit control held (`holdFor`: holdable actions only). A
 *   cockpit control arms a dangerous action by a 1 s hold (`arm`: the PC only, sent confirmed,
 *   no dialog); the dialog stays for the Actions page and an assistive click. The status line's
 *   answer goes after STATUS_MS or the next tap.
 * - The surfaces `hold` only while they draw at least one button (not while they show a reason).
 */
import { untrack } from 'svelte';
import { telemetryApi, type TelemetryControlStates } from '@/lib/contract/telemetry';
import { controlIndex, humanName } from '@/lib/telemetry';
import { padFeedback, padNeedsConfirm, padWord, type ActionsTransport, type PadList, type PadPress } from '@/lib/actionsPad';
import type { ActionsReady } from '@/lib/remote/actions';
import { airWarning, type AirWarning } from '@/lib/cockpit/helmetAir';
import { EMPTY_BOOK, STATUS_MS, armDecision, bookBusy, buttonView, holdFor, lateConfirm, pressStep, readsAfter, rememberLabels, sendArgs, tapDecision, type ButtonView, type LabelMemory, type PressBook, type PressEvent } from '@/lib/cockpit/press';
import { telemetry } from '@/lib/stores/telemetry.svelte';

const POLL_MS = 1000;
const TICK_MS = 100;

class Controls {
  transport = $state.raw<ActionsTransport | null>(null);
  /** `ready`: the list is read only while presses can go through (the display, a device: the
   *  page looks the same whatever came before); `always`: also read-only (the main window). */
  listWhen: 'ready' | 'always' = 'ready';
  ready = $state<ActionsReady>('game_actions_off');
  list = $state.raw<PadList | null>(null);
  loading = $state(false);
  /** The list could not be read (the reason; "Try again" offers a new read). */
  loadError = $state<string | null>(null);
  states = $state.raw<TelemetryControlStates | null>(null);
  /** The last read of the control states failed (while a frame exists): every state is unknown,
   *  so the cockpit presses nothing ("No data") until a read works again. */
  statesFailed = $state(false);
  readonly index = $derived(controlIndex(this.states));
  book = $state.raw<PressBook>(EMPTY_BOOK);
  /** The latest press's answer in words, for the status line. */
  status = $state<{ ok: boolean; text: string; action: string } | null>(null);
  /** `<ship class>/<group>` the game answered FAILED to (known issue): N/A until Refresh. */
  parked = $state.raw<string[]>([]);
  /** How many status lines (the Actions page's, the Actions tab's) are on screen: the quick bar
   *  draws its own (screen readers only) while none is, so each answer is spoken once. */
  statusLines = $state(0);
  /** The press waiting for the dialog (dangerous: every time, the PC only; `air`: the helmet where
   *  there is no air, helmetAir.ts, a device too). */
  confirm = $state<{ action: string; hold: number | null; dangerous: boolean; air?: AirWarning | null } | null>(null);
  confirmOpen = $state(false);
  /** The button last pressed: focus goes back to it after the dialog. */
  opener: HTMLElement | null = null;
  /** Called when a press says actions went off (a device: the PC's readiness, at once). */
  onOff: ((r: ActionsReady) => void) | null = null;

  #mem: LabelMemory = {};
  #refs = 0;
  #poll: ReturnType<typeof setTimeout> | null = null;
  #tick: ReturnType<typeof setTimeout> | null = null;
  #fast: ReturnType<typeof setTimeout>[] = [];
  #statusTimer: ReturnType<typeof setTimeout> | null = null;
  #reading = false;
  #loads = 0;
  #listKey = '';

  readonly kind = $derived(this.transport?.kind ?? 'local');
  readonly dangerous = $derived(this.list?.confirm ?? []);
  readonly pcOnly = $derived(this.list?.pc_only ?? []);
  readonly listed = $derived(new Set((this.list?.actions ?? []).map((a) => a.action_name)));
  readonly shipClass = $derived(telemetry.frame?.snapshot.ship?.class_name ?? '');

  /** The window's way to the game; once, from its root. */
  configure(o: { transport: ActionsTransport; listWhen?: 'ready' | 'always'; onOff?: (r: ActionsReady) => void }) {
    if (this.transport !== o.transport) {
      this.transport = o.transport;
      this.list = null;
      this.#listKey = '';
    }
    this.listWhen = o.listWhen ?? 'ready';
    this.onOff = o.onOff ?? null;
  }

  /** Whether presses can go through now, and whether the game is connected (the list is read again
   *  when either changes: it is empty until you spawn). */
  sync(ready: ActionsReady, connected: boolean) {
    if (this.ready !== ready) this.ready = ready;
    const key = `${ready}/${connected}`;
    if (key === this.#listKey) return;
    this.#listKey = key;
    if (this.listWhen === 'ready' && ready !== 'ready') {
      this.#loads++;
      this.list = null;
      this.loadError = null;
      this.loading = false;
      return;
    }
    void this.load();
  }

  /** Read the list again (Refresh, Try again). Parked groups are let go. */
  async load() {
    const t = this.transport;
    if (!t) return;
    const n = ++this.#loads;
    this.loading = true;
    this.loadError = null;
    try {
      const l = await t.list();
      if (n !== this.#loads) return;
      this.list = l;
      this.parked = [];
    } catch (e) {
      if (n !== this.#loads) return;
      this.loadError = e instanceof Error && e.message ? e.message : 'The list could not be read.';
    } finally {
      if (n === this.#loads) this.loading = false;
    }
  }

  /** A status line is on screen; returns the release. */
  ownStatus(): () => void {
    // Untracked: the effect that calls this must not depend on the count it changes.
    untrack(() => this.statusLines++);
    let done = false;
    return () => {
      if (done) return;
      done = true;
      untrack(() => this.statusLines--);
    };
  }

  // ---- control states -----------------------------------------------------------------------

  /** A button is on screen: poll while any is. Returns the release. */
  hold(): () => void {
    this.#refs++;
    if (this.#refs === 1) {
      if (typeof document !== 'undefined') document.addEventListener('visibilitychange', this.#onVisible);
      this.#schedule(0);
    }
    let done = false;
    return () => {
      if (done) return;
      done = true;
      this.#refs--;
      if (this.#refs === 0) {
        if (typeof document !== 'undefined') document.removeEventListener('visibilitychange', this.#onVisible);
        if (this.#poll) clearTimeout(this.#poll);
        this.#poll = null;
        this.states = null;
        this.statesFailed = false;
      }
    };
  }

  #onVisible = () => {
    if (typeof document !== 'undefined' && document.visibilityState === 'visible') this.#schedule(0);
  };

  #schedule(ms: number) {
    if (this.#poll) clearTimeout(this.#poll);
    this.#poll = setTimeout(() => void this.#read(true), ms);
  }

  async #read(again: boolean) {
    if (this.#refs === 0) return;
    const hidden = typeof document !== 'undefined' && document.visibilityState !== 'visible';
    if (hidden) return; // back with visibilitychange
    if (!telemetry.frame) {
      this.states = null;
      if (again) this.#schedule(POLL_MS);
      return;
    }
    if (this.#reading) {
      if (again) this.#schedule(POLL_MS);
      return;
    }
    this.#reading = true;
    try {
      const s = await telemetryApi.controlStates();
      if (this.#refs === 0) return;
      this.states = s;
      if (this.statesFailed) this.statesFailed = false;
      if (Array.isArray(s?.controls)) {
        this.#mem = rememberLabels(this.#mem, s.controls);
        this.#step({ kind: 'read', controls: controlIndex(s).byAction, now: Date.now() });
      }
    } catch {
      if (this.#refs > 0) {
        this.states = null;
        this.statesFailed = true;
      }
    } finally {
      this.#reading = false;
      if (again && this.#refs > 0) this.#schedule(POLL_MS);
    }
  }

  // ---- presses ------------------------------------------------------------------------------

  #step(ev: PressEvent) {
    const next = pressStep(this.book, ev);
    if (next !== this.book) this.book = next;
    if (bookBusy(this.book) && !this.#tick) {
      const run = () => {
        this.#tick = null;
        this.#step({ kind: 'tick', now: Date.now() });
      };
      this.#tick = setTimeout(run, TICK_MS);
    }
  }

  /** What the button of `action` shows now. */
  view(action: string): ButtonView {
    const c = this.index.byAction.get(action);
    const g = c ? this.index.groups.get(c.group) : undefined;
    return buttonView({
      action,
      control: c,
      group: g,
      parked: !!c && this.parked.includes(`${this.shipClass}/${c.group}`),
      pending: this.book.pending[action],
      word: this.book.words[action],
      kind: this.kind,
      ready: this.ready,
      listed: this.listed.has(action),
      dangerous: this.dangerous.includes(action),
      pcOnly: this.pcOnly.includes(action),
      warns: airWarning(action, telemetry.frame)?.word,
    });
  }

  /** A tap (or Enter) on the button of `action`. `hold` (ms) from the Actions tab's Hold button
   *  or a cockpit control held (lib/cockpit/hold.ts): the PC only, holdable actions only
   *  (`holdFor`); a device's press never holds. */
  tap(action: string, hold: number | null = null) {
    const kind = this.kind;
    const d = tapDecision({ kind, action, ready: this.ready, dangerous: this.dangerous, pcOnly: this.pcOnly, pending: !!this.book.pending[action], listed: this.listed.has(action), needsConfirm: padNeedsConfirm(kind, action, this.list) });
    if (d === 'ignore') return;
    this.#say(null);
    const held = holdFor({ kind, action, holdable: this.list?.holdable, hold });
    const air = airWarning(action, telemetry.frame);
    if (d === 'confirm' || air) {
      this.confirm = { action, hold: held, dangerous: d === 'confirm', air };
      this.confirmOpen = true;
      return;
    }
    void this.#send(action, false, held);
  }

  /** A cockpit control armed by a 1 s hold and released (lib/cockpit/hold.ts): the dangerous
   *  action at once with its confirmation, instead of the dialog. The PC only (`armDecision`): a
   *  device never arms; no hold is sent with it. */
  arm(action: string) {
    const d = armDecision({ kind: this.kind, action, ready: this.ready, dangerous: this.dangerous, pcOnly: this.pcOnly, pending: !!this.book.pending[action], listed: this.listed.has(action) });
    if (d === 'ignore') return;
    this.#say(null);
    void this.#send(action, true, null);
  }

  /** The dialog's Press. Nothing is sent when actions went off while it was open. */
  async confirmed() {
    const p = this.confirm;
    if (!p) return;
    if (this.ready !== 'ready') {
      const f = padFeedback(p.action, { kind: 'off', reason: this.ready }, this.kind);
      this.#say({ ok: f.ok, text: f.text, action: p.action });
      this.#step({ kind: 'answer', action: p.action, ok: false, word: 'NOT SENT', now: Date.now() });
      return;
    }
    await this.#send(p.action, true, p.hold);
  }

  /** The status line's answer; it goes after a few seconds or with the next tap. */
  #say(s: { ok: boolean; text: string; action: string } | null) {
    this.status = s;
    if (this.#statusTimer) clearTimeout(this.#statusTimer);
    this.#statusTimer = s ? setTimeout(() => (this.status = null), STATUS_MS) : null;
  }

  async #send(action: string, confirmed: boolean, hold: number | null) {
    const t = this.transport;
    if (!t) return;
    // A device never sends a confirmation, nor a hold.
    const remote = t.kind === 'remote';
    const c0 = this.index.byAction.get(action);
    this.#step({ kind: 'tap', action, control: c0, groupKind: c0 ? this.index.groups.get(c0.group)?.kind : null, mem: this.#mem, now: Date.now() });
    const a = sendArgs(t.kind, confirmed, hold);
    const r: PadPress = await t.press(action, a.confirmed, a.holdMs);
    if (r.kind === 'confirm' && !confirmed && lateConfirm({ action, open: this.confirmOpen, openFor: this.confirm?.action ?? null, remote }) === 'dialog') {
      // The PC asks for its confirmation (the list was older than its gate): the dialog.
      this.book = { pending: Object.fromEntries(Object.entries(this.book.pending).filter(([a]) => a !== action)), words: this.book.words };
      this.confirm = { action, hold, dangerous: this.dangerous.includes(action) };
      this.confirmOpen = true;
      return;
    }
    // (A dialog open for another action keeps its target: this press is answered NOT SENT.)
    const c = this.index.byAction.get(action);
    const known = !!(c && this.index.groups.get(c.group)?.known_issue);
    const w = padWord(r, known);
    this.#step({ kind: 'answer', action, ok: w.ok, word: w.text, now: Date.now() });
    const f = padFeedback(action, r, t.kind);
    this.#say({ ok: f.ok, text: f.text, action });
    if (c && known && r.kind === 'answer' && r.answer.outcome?.status === 'FAILED') {
      const key = `${this.shipClass}/${c.group}`;
      if (!this.parked.includes(key)) this.parked = [...this.parked, key];
    }
    const reads = readsAfter(w.ok);
    if (reads.length) {
      for (const t of this.#fast) clearTimeout(t);
      this.#fast = reads.map((ms) => setTimeout(() => void this.#read(false), ms));
    }
    if (r.kind === 'off') {
      this.ready = r.reason;
      this.onOff?.(r.reason);
    }
  }

  /** The dialog's words for the press waiting on it. */
  confirmName(): string {
    return this.confirm ? humanName(this.confirm.action) : 'the action';
  }
}

export const controls = new Controls();
