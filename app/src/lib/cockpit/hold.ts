/**
 * The press of one cockpit control, from finger or key down to what it sends
 * (docs/plans/specs/telemetry-interactive-cockpit.md, stage 1.5). Pure, with the time in every
 * event, so node tests run it on a fake clock (tests/hold.test.ts); `HoldDriver` wraps it with an
 * injectable clock and one timer for the component.
 *
 * Modes (lib/cockpit/cockpitControls.ts picks one per control):
 * - `tap`: release sends a tap, however long it was held.
 * - `holdable` (the game lists the action as holdable; the PC only): release before 350 ms is a
 *   tap; after that release sends `hold_ms = clamp(elapsed, 350, 10000)`, and at 10 s the hold
 *   sends itself (`MAX_HOLD_MS`, as the Rust gate).
 * - `arm` (dangerous; the PC only): held 1000 ms the control is armed; release while armed sends
 *   with the confirmation. A pointer released early: nothing, "Hold to arm"; a key released early
 *   (no brush-by risk) is passed on as `click`, the PC's dialog. Armed for 3 s, then it lapses
 *   and sends nothing. No `hold_ms` ever (arming wins over holdable).
 * - `tap_on_hold_off` (Shields, G-safe): release before 600 ms is a tap (on); held 600 ms,
 *   release sends the off action.
 *
 * Every cancel sends nothing: the pointer more than 12 px outside the control, a tap's finger
 * more than 12 px from where it began or a scroll while it is down (touch events: a pan sends no
 * cancel there), `pointercancel`,
 * `lostpointercapture`, the window losing focus or turning hidden, Escape, the control turning
 * disabled, what it presses changing mid-press. After a cancel (or a hold that sent itself) the
 * rest of the gesture does nothing.
 * Keys: Space or Enter down (not a repeat) is the press, its key up the release, Escape cancels.
 * The click: tied to the gesture. Every pointer press (`down`, and `touch`: a press the control
 * ignored because it was inert) owes one click, which pays it and does nothing. The debt lasts
 * until `OWED_MS` after the finger lifts, however long it was down: a press that gets no click (a
 * long touch on Android, a scrolled one) must not swallow the next real one. A new press ends it
 * (`free`), and a key press owes none (its default is prevented). A click owed nothing and with no pointer behind it (`assistive`:
 * `detail` 0, a screen reader or switch) is passed on as `click`: a tap, or the PC's dialog for a
 * dangerous action (the non-timed path). A pointer's click (`detail` above 0) is never assistive.
 * Pointer and touch: the press gate (`gateStep`) lets one input own a press, so a finger the
 * browser reports as both pointer and touch events (or as touch, then compat mouse events) is
 * one press; a `lostpointercapture` before `pointerup` cancels only if no `up` follows in the
 * same turn.
 */

export type HoldMode = 'tap' | 'holdable' | 'arm' | 'tap_on_hold_off';

/** How long after its release a press's own click can still come (it follows at once). */
export const OWED_MS = 700;
/** Below this a holdable control's release is a tap; the shortest hold sent. */
export const TAP_MAX_MS = 350;
/** The longest hold sent (Rust `trigger::MAX_HOLD_MS`); a hold this long sends itself. */
export const MAX_HOLD_MS = 10_000;
/** How long a dangerous control is held before it is armed. */
export const ARM_MS = 1000;
/** How long it stays armed. */
export const ARMED_FOR_MS = 3000;
/** Tap on, hold off: how long the hold for off is. */
export const OFF_HOLD_MS = 600;
/** How far the pointer may leave the control before the press is cancelled. */
export const SLOP_PX = 12;
/** A hold's ring goes round once in this long, then again (a 1-3 s hold still fills it). */
export const HOLD_LAP_MS = 2000;

export type CancelReason = 'moved' | 'scrolled' | 'pointercancel' | 'lostpointercapture' | 'blur' | 'hidden' | 'escape' | 'disabled' | 'changed';

export type HoldEvent =
  | { kind: 'down'; by: 'pointer' | 'key'; now: number }
  | { kind: 'up'; by: 'pointer' | 'key'; now: number }
  /** A pointer move, with the control's rect then. `travel`: how far the finger went from where
   *  the press began (touch events: no `pointercancel` tells a pan apart there). `still`: a hold is
   *  held in place as well, until it is ready or armed (the control lies on a page that swipes). */
  | { kind: 'move'; x: number; y: number; rect: Rect; travel?: number; still?: boolean; now: number }
  | { kind: 'cancel'; reason: CancelReason; now: number }
  /** A press the control ignored (it was inert then): it owes its click all the same. */
  | { kind: 'touch'; by: 'pointer' | 'key'; now: number }
  /** A new press that is not this machine's: the last one's click is not coming any more. */
  | { kind: 'free'; now: number }
  /** The element's click; `assistive`: no pointer behind it (`detail` 0). */
  | { kind: 'click'; assistive: boolean; now: number }
  /** The timer: time-based steps only (armed, lapsed, the 10 s hold). */
  | { kind: 'tick'; now: number };

export interface Rect {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

export interface HoldState {
  mode: HoldMode;
  /** `idle`, `down` (pressed, not armed), `armed` (arm mode only). */
  phase: 'idle' | 'down' | 'armed';
  by: 'pointer' | 'key' | null;
  /** When it went down. */
  at: number;
  /** The ring is showing (and "Holding" was said). */
  ring: boolean;
  /** Tap on, hold off: held long enough for off ("Release to switch off" was said). */
  ready: boolean;
  /** A pointer press began whose click has not come yet: the next click is that press's own. */
  owed: boolean;
  /** When that press was let go (`owed` ends `OWED_MS` later); null: still down, or nothing owed. */
  released: number | null;
}

/** What a step sends; null: nothing. */
export type HoldSend =
  | { kind: 'tap' }
  | { kind: 'hold'; ms: number }
  /** Armed and released: the dangerous action with `confirmed: true`. */
  | { kind: 'confirmed' }
  /** Tap on, hold off: the off action. */
  | { kind: 'off' }
  /** An assistive click: a tap, or the PC's dialog for a dangerous action. */
  | { kind: 'click' };

/** What a step says (one `sr-only` status per cockpit); null: nothing new. */
export type HoldNote = 'holding' | 'armed' | 'ready_off' | 'hold_to_arm' | 'expired' | 'cancelled';

export interface HoldResult {
  state: HoldState;
  send: HoldSend | null;
  note: HoldNote | null;
}

export function idleHold(mode: HoldMode): HoldState {
  return { mode, phase: 'idle', by: null, at: 0, ring: false, ready: false, owed: false, released: null };
}

/** `clamp(elapsed, 350, 10000)`, whole ms. */
export function holdMs(elapsed: number): number {
  return Math.round(Math.min(MAX_HOLD_MS, Math.max(TAP_MAX_MS, elapsed)));
}

/** When the ring shows: at once for arming, after the tap window for a hold. */
function ringAfter(mode: HoldMode): number | null {
  return mode === 'arm' ? 0 : mode === 'holdable' || mode === 'tap_on_hold_off' ? TAP_MAX_MS : null;
}

/** Whether the point is more than `SLOP_PX` outside the rect. */
export function beyondSlop(x: number, y: number, r: Rect, slop = SLOP_PX): boolean {
  return x < r.left - slop || x > r.right + slop || y < r.top - slop || y > r.bottom + slop;
}

/** The reasons after which the browser may never report the pointer's release. */
const TAKEN: readonly CancelReason[] = ['pointercancel', 'lostpointercapture', 'scrolled', 'blur', 'hidden'];

/** The press is let go: a pointer's click is due now, a key's never comes. */
function letGo(s: HoldState, by: 'pointer' | 'key', now: number): HoldState {
  return by === 'pointer' ? { ...s, owed: true, released: now } : { ...s, owed: false, released: null };
}

function end(s: HoldState): HoldState {
  return { ...s, phase: 'idle', by: null, ring: false, ready: false };
}

/** The time-based steps up to `now`: the ring, armed, lapsed, ready for off, the 10 s hold. */
function advance(s: HoldState, now: number): HoldResult {
  if (s.phase === 'idle') {
    const over = s.owed && s.released !== null && now - s.released >= OWED_MS;
    return { state: over ? { ...s, owed: false, released: null } : s, send: null, note: null };
  }
  const t = now - s.at;
  let state = s;
  let note: HoldNote | null = null;
  const ra = ringAfter(s.mode);
  if (!state.ring && ra !== null && t >= ra) {
    state = { ...state, ring: true };
    note = 'holding';
  }
  switch (s.mode) {
    case 'holdable':
      if (t >= MAX_HOLD_MS) return { state: end(state), send: { kind: 'hold', ms: MAX_HOLD_MS }, note };
      break;
    case 'arm':
      if (state.phase === 'down' && t >= ARM_MS) {
        state = { ...state, phase: 'armed' };
        note = 'armed';
      }
      if (state.phase === 'armed' && t >= ARM_MS + ARMED_FOR_MS) return { state: end(state), send: null, note: 'expired' };
      break;
    case 'tap_on_hold_off':
      if (!state.ready && t >= OFF_HOLD_MS) {
        state = { ...state, ready: true };
        note = 'ready_off';
      }
      break;
    case 'tap':
      break;
  }
  return { state, send: null, note };
}

/** One step of a control's press. */
export function holdStep(s0: HoldState, ev: HoldEvent): HoldResult {
  const a = advance(s0, ev.now);
  if (a.send || (a.note === 'expired' && ev.kind !== 'down')) {
    // The timed step wins; a click still pays what is owed, a touch still owes.
    if (ev.kind === 'click') return { ...a, state: { ...a.state, owed: false, released: null } };
    if (ev.kind === 'touch') return { ...a, state: { ...a.state, owed: ev.by === 'pointer', released: null } };
    if (ev.kind === 'up') return { ...a, state: letGo(a.state, ev.by, ev.now) };
    return a;
  }
  const s = a.state;
  const keep = (r: Partial<HoldResult>): HoldResult => ({ state: r.state ?? s, send: r.send ?? null, note: r.note ?? a.note });
  switch (ev.kind) {
    case 'tick':
      return keep({});
    case 'down': {
      if (s.phase !== 'idle' && !(ev.by === 'pointer' && s.by === 'pointer')) return keep({});
      // A pointer press over an unfinished one (its release was lost; the press gate lets a lone
      // touch begin anew): the old press ends unsent and the new one gets its own clock, so its
      // release is never judged by the old press's time (armed, ready for off).
      const r = advance({ ...s, phase: 'down', by: ev.by, at: ev.now, ring: false, ready: false, owed: ev.by === 'pointer', released: null }, ev.now);
      return s.phase === 'idle' ? r : { ...r, note: r.note ?? 'cancelled' };
    }
    case 'touch':
      return keep({ state: { ...s, owed: ev.by === 'pointer', released: null } });
    case 'free':
      return s.phase === 'idle' ? keep({ state: { ...s, owed: false, released: null } }) : keep({});
    case 'up': {
      if (s.phase === 'idle') return keep({ state: letGo(s, ev.by, ev.now) });
      if (s.by !== ev.by) return keep({});
      const t = ev.now - s.at;
      const done = letGo(end(s), ev.by, ev.now);
      switch (s.mode) {
        case 'tap':
          return keep({ state: done, send: { kind: 'tap' } });
        case 'holdable':
          return keep({ state: done, send: t < TAP_MAX_MS ? { kind: 'tap' } : { kind: 'hold', ms: holdMs(t) } });
        case 'arm':
          if (s.phase === 'armed') return keep({ state: done, send: { kind: 'confirmed' } });
          // A key let go early: the dialog (keys have no brush-by risk); a pointer: nothing.
          return s.by === 'key' ? keep({ state: done, send: { kind: 'click' } }) : keep({ state: done, note: 'hold_to_arm' });
        case 'tap_on_hold_off':
          return keep({ state: done, send: s.ready ? { kind: 'off' } : { kind: 'tap' } });
      }
      return keep({});
    }
    case 'move': {
      if (s.phase === 'idle' || s.by !== 'pointer') return keep({});
      // A tap whose finger travelled (a scroll or a page swipe taking over, which touch events
      // do not report): cancelled even inside the control.
      const waits = s.mode === 'tap' || (ev.still === true && !s.ready && s.phase !== 'armed');
      const travelled = waits && ev.travel !== undefined && ev.travel > SLOP_PX;
      if (!travelled && !beyondSlop(ev.x, ev.y, ev.rect)) return keep({});
      return keep({ state: end(s), note: 'cancelled' });
    }
    case 'cancel':
      // What is owed stays owed until after the release. The engine took the pointer: no release
      // may follow, so the time runs from here (a release that comes after all starts it anew).
      if (s.phase === 'idle') return keep({});
      return keep({ state: s.by === 'pointer' && TAKEN.includes(ev.reason) ? letGo(end(s), 'pointer', ev.now) : end(s), note: 'cancelled' });
    case 'click':
      // A press's own click (however late), or one while pressed: handled by the press.
      if (s.phase !== 'idle') return keep({});
      if (s.owed) return keep({ state: { ...s, owed: false, released: null } });
      return ev.assistive ? keep({ send: { kind: 'click' } }) : keep({});
  }
}

/** When the next time-based step is due, or null (nothing left to time). */
export function nextDue(s: HoldState): number | null {
  if (s.phase === 'idle') return s.owed && s.released !== null ? s.released + OWED_MS : null;
  const ra = ringAfter(s.mode);
  if (!s.ring && ra !== null) return s.at + ra;
  switch (s.mode) {
    case 'holdable':
      return s.at + MAX_HOLD_MS;
    case 'arm':
      return s.phase === 'down' ? s.at + ARM_MS : s.at + ARM_MS + ARMED_FOR_MS;
    case 'tap_on_hold_off':
      return s.ready ? null : s.at + OFF_HOLD_MS;
    case 'tap':
      return null;
  }
}

/**
 * The ring, 0..1: a hold's elapsed going round every 2 s (`HOLD_LAP_MS`; the component draws the
 * full track beside it, so a short hold still shows), arming's out of 1 s (full while armed),
 * off's out of 600 ms. Reduced motion: four steps (the text countdown stays).
 */
export function holdProgress(s: HoldState, now: number, reducedMotion = false): number {
  if (s.phase === 'idle' || !s.ring) return 0;
  const t = Math.max(0, now - s.at);
  const span = s.mode === 'holdable' ? HOLD_LAP_MS : s.mode === 'arm' ? ARM_MS : s.mode === 'tap_on_hold_off' ? OFF_HOLD_MS : 0;
  if (!span) return 0;
  // A hold goes round and again (its track is drawn full beside it); arming and off fill once.
  const p = s.mode === 'holdable' ? (t % span) / span : Math.min(1, t / span);
  return reducedMotion ? Math.floor(p * 4) / 4 : p;
}

/** The control's second line while pressed; null when it shows none. */
export function holdLine(s: HoldState, now: number): string | null {
  if (s.phase === 'idle' || !s.ring) return null;
  const secs = (ms: number) => `${(Math.max(0, ms) / 1000).toFixed(1)} s`;
  const t = now - s.at;
  switch (s.mode) {
    case 'holdable':
      return `Hold ${secs(Math.min(t, MAX_HOLD_MS))}`;
    case 'arm':
      return s.phase === 'armed' ? 'Release to send' : `Hold ${secs(ARM_MS - t)} to arm`;
    case 'tap_on_hold_off':
      return s.ready ? 'Release to switch off' : `Hold ${secs(OFF_HOLD_MS - t)} for off`;
    case 'tap':
      return null;
  }
}

/** The status words for a note (the cockpit's one `sr-only` status). */
export const NOTE_TEXT: Record<HoldNote, string> = {
  holding: 'Holding',
  armed: 'Armed, release to send',
  ready_off: 'Release to switch off',
  hold_to_arm: 'Hold to arm',
  expired: 'Armed too long, not sent',
  cancelled: 'Cancelled',
};

/**
 * A key on the control as a step, and whether its default is prevented: Space or Enter down (a
 * repeat is swallowed) presses, its up releases, Escape cancels. Other keys: nothing.
 */
export function keyEvent(e: { type: 'keydown' | 'keyup'; key: string; repeat: boolean }, now: number): { event: HoldEvent | null; prevent: boolean } {
  const press = e.key === ' ' || e.key === 'Enter' || e.key === 'Spacebar';
  if (e.key === 'Escape') return { event: e.type === 'keydown' ? { kind: 'cancel', reason: 'escape', now } : null, prevent: false };
  if (!press) return { event: null, prevent: false };
  if (e.type === 'keydown') return { event: e.repeat ? null : { kind: 'down', by: 'key', now }, prevent: true };
  return { event: { kind: 'up', by: 'key', now }, prevent: true };
}

/** How far a point is from another (px). */
export function travel(a: { x: number; y: number }, b: { x: number; y: number }): number {
  return Math.hypot(a.x - b.x, a.y - b.y);
}

/** Only the primary button of a mouse, pen or the first touch starts a press. */
export function isPrimaryPress(e: { button: number; isPrimary?: boolean }): boolean {
  return e.button === 0 && e.isPrimary !== false;
}

// ---- One physical press, whichever events the engine sends ---------------------------------------

/**
 * How long after a touch press the engine's other copy of it is ignored: WebKitGTK may send a
 * touch only as touch events and then, at the release, compatibility mouse events (pointerdown,
 * pointerup and click with `pointerType` "mouse"); an engine with touch pointer events may send
 * touch events beside them.
 */
export const COMPAT_MS = 1000;
/** A press whose end never came (the window lost the events) stops blocking after this long. */
export const GATE_STALE_MS = 15_000;

/**
 * The raw input a control sees. `pointerType` as the event says it ('mouse', 'pen', 'touch', or
 * '' where an engine leaves it out). `lost`: `lostpointercapture`, which WebKit may deliver
 * before the `pointerup` it belongs to; `settle`: the turn after it ended (the component's
 * timeout 0), when a lost capture with no release is a cancel.
 */
export type GateInput =
  | { kind: 'pointerdown'; pointerType: string; now: number }
  | { kind: 'pointermove' | 'pointerup' | 'pointercancel'; pointerType: string; now: number }
  | { kind: 'lost'; now: number }
  | { kind: 'settle'; now: number }
  | { kind: 'touchstart'; id: number; only: boolean; now: number }
  | { kind: 'touchmove' | 'touchend' | 'touchcancel'; ids: readonly number[]; now: number };

export interface GateState {
  /** Which input drives the press now: the first one that began it. */
  owner: 'pointer' | 'touch' | null;
  pointerType: string | null;
  touchId: number | null;
  at: number;
  /** A capture was lost while pressed: a cancel unless the release comes in the same turn. */
  lost: boolean;
  /** After a touch press: pointer events (the compatibility copy) are ignored until then. */
  mutePointerUntil: number;
  /** After a touch pointer press: touch events (a late copy) are ignored until then. */
  muteTouchUntil: number;
}

/** What the press machine gets: `down` / `move` / `up` / `cancel`, or nothing. */
export type GatePass = 'down' | 'move' | 'up' | 'cancel' | null;

export function idleGate(): GateState {
  return { owner: null, pointerType: null, touchId: null, at: 0, lost: false, mutePointerUntil: 0, muteTouchUntil: 0 };
}

/**
 * One physical press is counted once. The input that begins a press owns it until its end;
 * the other input's events for that press are ignored (a pointer event with `pointerType`
 * "touch" first: the touch events beside it are ignored; touch events first, as WebKitGTK may
 * send them alone: the pointer events and the compatibility mouse events after them are
 * ignored, and their click only pays the press's owed click in the machine). The click is not
 * gated: the press machine ties it to the press (`owed`). A lost capture cancels only when no
 * release follows in the same turn (`settle`). A press whose end never came stops blocking
 * after `GATE_STALE_MS`, and a touch with no other finger down (`only`) always begins anew.
 */
export function gateStep(g: GateState, ev: GateInput): { state: GateState; pass: GatePass } {
  const none = { state: g, pass: null } as const;
  const stale = g.owner !== null && ev.now - g.at > GATE_STALE_MS;
  const free = g.owner === null || stale;
  const done = (s: Partial<GateState>, pass: GatePass) => ({ state: { ...g, owner: null, pointerType: null, touchId: null, lost: false, ...s }, pass });
  switch (ev.kind) {
    case 'pointerdown':
      if (!free || ev.now < g.mutePointerUntil) return none;
      return { state: { ...g, owner: 'pointer', pointerType: ev.pointerType, touchId: null, at: ev.now, lost: false }, pass: 'down' };
    case 'pointermove':
      return g.owner === 'pointer' ? { state: g, pass: 'move' } : none;
    case 'pointerup':
    case 'pointercancel':
      if (g.owner !== 'pointer') return none;
      return done({ muteTouchUntil: g.pointerType === 'touch' ? ev.now + COMPAT_MS : g.muteTouchUntil }, ev.kind === 'pointerup' ? 'up' : 'cancel');
    case 'lost':
      return g.owner === 'pointer' ? { state: { ...g, lost: true }, pass: null } : none;
    case 'settle':
      if (g.owner !== 'pointer' || !g.lost) return none;
      return done({ muteTouchUntil: g.pointerType === 'touch' ? ev.now + COMPAT_MS : g.muteTouchUntil }, 'cancel');
    case 'touchstart':
      if (!(free || (ev.only && g.owner === 'touch')) || ev.now < g.muteTouchUntil) return none;
      return { state: { ...g, owner: 'touch', pointerType: null, touchId: ev.id, at: ev.now, lost: false }, pass: 'down' };
    case 'touchmove':
      return g.owner === 'touch' && g.touchId !== null && ev.ids.includes(g.touchId) ? { state: g, pass: 'move' } : none;
    case 'touchend':
    case 'touchcancel':
      if (g.owner !== 'touch' || g.touchId === null || !ev.ids.includes(g.touchId)) return none;
      return done({ mutePointerUntil: ev.now + COMPAT_MS }, ev.kind === 'touchend' ? 'up' : 'cancel');
  }
}

// ---- The driver --------------------------------------------------------------------------------

export interface HoldClock {
  now(): number;
  set(fn: () => void, ms: number): unknown;
  clear(handle: unknown): void;
}

export const realClock: HoldClock = {
  now: () => Date.now(),
  set: (fn, ms) => setTimeout(fn, ms),
  clear: (h) => clearTimeout(h as ReturnType<typeof setTimeout>),
};

/**
 * One control's press with its timer: events in (without the time), results out through
 * `onResult` (only when something is sent or said). The mode is read at each press: a mode
 * changed mid-press waits for the next one. `dispose` cancels a press in progress (the control
 * went away).
 */
export class HoldDriver {
  state: HoldState;
  #clock: HoldClock;
  #timer: unknown = null;
  #onResult: (r: HoldResult) => void;
  #onState: (s: HoldState) => void;

  /** `onState`: every new state, also those of the timer that send and say nothing. */
  constructor(mode: HoldMode, onResult: (r: HoldResult) => void, clock: HoldClock = realClock, onState: (s: HoldState) => void = () => {}) {
    this.#onState = onState;
    this.state = idleHold(mode);
    this.#onResult = onResult;
    this.#clock = clock;
  }

  /** The next press's mode (ignored while pressed). */
  setMode(mode: HoldMode) {
    if (this.state.phase === 'idle' && this.state.mode !== mode) this.state = { ...this.state, mode };
  }

  /** One event; the time is the clock's. */
  dispatch(ev: DistributiveOmit<HoldEvent, 'now'>): HoldResult {
    const r = holdStep(this.state, { ...ev, now: this.#clock.now() } as HoldEvent);
    this.#apply(r);
    return r;
  }

  dispose() {
    if (this.state.phase !== 'idle') this.dispatch({ kind: 'cancel', reason: 'disabled' });
    this.#stop();
  }

  #apply(r: HoldResult) {
    this.state = r.state;
    this.#onState(r.state);
    this.#stop();
    const due = nextDue(r.state);
    if (due !== null) this.#timer = this.#clock.set(() => {
      this.#timer = null;
      this.dispatch({ kind: 'tick' });
    }, Math.max(0, due - this.#clock.now()));
    if (r.send || r.note) this.#onResult(r);
  }

  #stop() {
    if (this.#timer !== null) this.#clock.clear(this.#timer);
    this.#timer = null;
  }
}

type DistributiveOmit<T, K extends PropertyKey> = T extends unknown ? Omit<T, K> : never;
