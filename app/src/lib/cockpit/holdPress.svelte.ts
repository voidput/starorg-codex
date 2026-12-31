/**
 * One button's held press: the hold machine (hold.ts) with its timer, fed by the button's pointer,
 * touch, key and click events. CockpitButton.svelte (the Cockpit page) and ActionButton.svelte (a
 * panel's key that is held to switch off, offHold.ts) both use it, so a press means the same on
 * both. The component binds `el`, passes the handlers to its button and draws `hs`.
 *
 * - Pointer and touch events both feed the machine through one press gate (`gateStep`): one finger
 *   is one press, however the engine reports it.
 * - Turned inert mid-press, or what it presses changed: cancelled, nothing is sent. So do Escape
 *   (wherever focus is, before the window's own Escape), the window losing focus or hidden, and All
 *   pages opening over the page (`COVERED`).
 * - Made while a component initialises (it owns effects).
 */
import { onDestroy, untrack } from 'svelte';
import { COVERED } from './swipePage';
import { HoldDriver, gateStep, holdProgress, idleGate, idleHold, isPrimaryPress, keyEvent, travel, type CancelReason, type GateInput, type GatePass, type HoldMode, type HoldResult, type HoldState, type Rect } from './hold';

export interface HoldPressInput {
  mode: HoldMode;
  /** It cannot be pressed now. */
  inert: boolean;
  /** What a press would send, as text: a change mid-press cancels it. */
  target: string;
  /** This button is not held at all: touches are left alone, its own click handler presses. */
  off?: boolean;
  /**
   * It lies on a page that a finger swipes (swipePage.ts): a touch or pen that
   * travels more than `SLOP_PX` is a swipe and sends nothing, also inside the control and in every
   * mode, until a hold is ready. Once ready the finger is the press's: its release is marked
   * (`preventDefault`) and turns no page.
   */
  swiped?: boolean;
}

export class HoldPress {
  el = $state<HTMLElement | null>(null);
  hs = $state<HoldState>(idleHold('tap'));
  now = $state(0);
  readonly pressing = $derived(this.hs.phase !== 'idle');
  readonly armed = $derived(this.hs.phase === 'armed' || (this.hs.mode === 'tap_on_hold_off' && this.hs.ready));
  readonly progress = $derived.by(() => holdProgress(this.hs, this.now, this.#reduced));

  #get: () => HoldPressInput;
  #onBegin: () => void;
  #driver: HoldDriver;
  #reduced = typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;
  #rect: Rect | null = null;
  #gate = idleGate();
  #settle: ReturnType<typeof setTimeout> | null = null;
  /** Where the touch press began (touch events: a pan is told apart by how far it went). */
  #from: { x: number; y: number } | null = null;
  #scrollWatched = false;
  /** This press got as far as ready or armed: with `swiped` the page does not take its release. */
  #took = false;

  /** `begin`: a press starts (pin what it presses); `result`: something is sent or said. */
  constructor(get: () => HoldPressInput, on: { begin?: () => void; result: (r: HoldResult) => void }) {
    this.#get = get;
    this.#onBegin = on.begin ?? (() => {});
    this.#driver = new HoldDriver(
      untrack(() => get().mode),
      on.result,
      undefined,
      (s) => this.#sync(s),
    );
    const mode = $derived(get().mode);
    const inert = $derived(get().inert);
    const target = $derived(get().target);
    // Turned off by the press itself (it switched off, so a tap switches on): its release and click
    // are still this machine's.
    const off = $derived(get().off === true && !this.hs.owed);
    $effect(() => this.#driver.setMode(mode));
    $effect(() => {
      if (inert) untrack(() => this.cancel('disabled'));
    });
    $effect(() => {
      void target;
      untrack(() => this.cancel('changed'));
    });
    // The ring follows the hold while it shows (and only then).
    $effect(() => {
      if (this.hs.phase === 'idle' || !this.hs.ring) return;
      let raf = 0;
      const tick = () => {
        this.now = Date.now();
        raf = requestAnimationFrame(tick);
      };
      raf = requestAnimationFrame(tick);
      return () => cancelAnimationFrame(raf);
    });
    $effect(() => {
      const blur = () => this.cancel('blur');
      const hidden = () => document.visibilityState !== 'visible' && this.cancel('hidden');
      const covered = () => this.cancel('hidden');
      window.addEventListener('blur', blur);
      window.addEventListener(COVERED, covered);
      window.addEventListener('keydown', this.#escape, true);
      document.addEventListener('visibilitychange', hidden);
      return () => {
        window.removeEventListener('blur', blur);
        window.removeEventListener(COVERED, covered);
        window.removeEventListener('keydown', this.#escape, true);
        document.removeEventListener('visibilitychange', hidden);
      };
    });
    // Touch listeners by hand: a hold's touchmove must be able to prevent the pan (not passive).
    $effect(() => {
      const b = this.el;
      if (!b || off) return;
      b.addEventListener('touchstart', this.#tstart, { passive: true });
      b.addEventListener('touchmove', this.#tmove, { passive: false });
      b.addEventListener('touchend', this.#tend, { passive: true });
      b.addEventListener('touchcancel', this.#tend, { passive: true });
      return () => {
        b.removeEventListener('touchstart', this.#tstart);
        b.removeEventListener('touchmove', this.#tmove);
        b.removeEventListener('touchend', this.#tend);
        b.removeEventListener('touchcancel', this.#tend);
        this.#watchScroll(false);
        if (this.#settle) clearTimeout(this.#settle);
      };
    });
    onDestroy(() => this.#driver.dispose());
  }

  #sync(s: HoldState) {
    this.hs = s;
    if (s.ready || s.phase === 'armed') this.#took = true;
    this.now = Date.now();
  }
  #step(ev: Parameters<HoldDriver['dispatch']>[0]) {
    this.#driver.dispatch(ev);
  }
  /** A new press on a button that is not held (any more): the last hold's click is not coming. */
  readonly free = () => {
    if (this.hs.owed) this.#step({ kind: 'free' });
  };
  #gated(input: GateInput): GatePass {
    const r = gateStep(this.#gate, input);
    this.#gate = r.state;
    return r.pass;
  }
  cancel(reason: CancelReason) {
    if (this.hs.phase !== 'idle') this.#step({ kind: 'cancel', reason });
  }
  #begin(by: 'pointer' | 'key') {
    // A second input during a press is not a press (hold.ts `down`): what the first one pinned stays.
    if (this.hs.phase === 'idle' || (by === 'pointer' && this.hs.by === 'pointer')) {
      this.#took = false;
      this.#onBegin();
    }
    this.#step({ kind: 'down', by });
  }
  #startAt(t: HTMLElement, at: { x: number; y: number } | null = null) {
    const r = t.getBoundingClientRect();
    this.#rect = { left: r.left, top: r.top, right: r.right, bottom: r.bottom };
    this.#from = at;
    // A press over an unfinished one (its release was lost) restarts the press (hold.ts `down`).
    this.#begin('pointer');
  }

  readonly down = (e: PointerEvent) => {
    if (!isPrimaryPress(e)) return;
    this.#took = false;
    const input: GateInput = { kind: 'pointerdown', pointerType: e.pointerType ?? '', now: Date.now() };
    // Not held (any more): a new press ends the debt, a touch's own late pointer events do not.
    if (this.#get().off) return gateStep(this.#gate, input).pass === 'down' ? this.free() : undefined;
    if (this.#gated(input) !== 'down') return;
    // Inert: nothing starts, but the press owes its click (released once free, it sends nothing).
    if (this.#get().inert) return this.#step({ kind: 'touch', by: 'pointer' });
    const t = e.currentTarget as HTMLElement;
    try {
      t.setPointerCapture(e.pointerId);
    } catch {
      /* the pointer is gone already */
    }
    this.#startAt(t, this.#get().swiped && e.pointerType !== 'mouse' ? { x: e.clientX, y: e.clientY } : null);
  };
  #moved(at: { x: number; y: number }) {
    if (this.hs.phase === 'idle' || !this.#rect) return;
    this.#step({ kind: 'move', x: at.x, y: at.y, rect: this.#rect, travel: this.#from ? travel(this.#from, at) : undefined, still: this.#get().swiped });
  }
  readonly move = (e: PointerEvent) => {
    if (this.#gated({ kind: 'pointermove', pointerType: e.pointerType ?? '', now: Date.now() }) !== 'move') return;
    this.#moved({ x: e.clientX, y: e.clientY });
  };
  readonly up = (e: PointerEvent) => {
    if (!isPrimaryPress(e)) return;
    if (this.#get().swiped && this.#took) e.preventDefault();
    this.#took = false;
    if (this.#gated({ kind: 'pointerup', pointerType: e.pointerType ?? '', now: Date.now() }) !== 'up') return;
    // A quick swipe may report where it ended with the release only.
    if (this.#get().swiped) this.#moved({ x: e.clientX, y: e.clientY });
    this.#step({ kind: 'up', by: 'pointer' });
  };
  readonly pcancel = (e: PointerEvent) => {
    if (this.#gated({ kind: 'pointercancel', pointerType: e.pointerType ?? '', now: Date.now() }) === 'cancel') this.cancel('pointercancel');
  };
  /** A lost capture cancels only when no release follows in the same turn (WebKit may send it
   *  before the pointerup it belongs to). */
  readonly lost = () => {
    this.#gated({ kind: 'lost', now: Date.now() });
    if (this.#settle) clearTimeout(this.#settle);
    this.#settle = setTimeout(() => {
      this.#settle = null;
      if (this.#gated({ kind: 'settle', now: Date.now() }) === 'cancel') this.cancel('lostpointercapture');
    }, 0);
  };

  #ids = (e: TouchEvent) => Array.from(e.changedTouches ?? [], (t) => t.identifier);
  #tstart = (e: TouchEvent) => {
    const t = e.changedTouches?.[0];
    if (!t) return;
    if (this.#get().off) return this.free();
    if (this.#gated({ kind: 'touchstart', id: t.identifier, only: (e.touches?.length ?? 1) <= 1, now: Date.now() }) !== 'down') return;
    if (this.#get().inert) return this.#step({ kind: 'touch', by: 'pointer' });
    this.#startAt(e.currentTarget as HTMLElement, { x: t.clientX, y: t.clientY });
    // A scroll anywhere while a touch tap is down: the engine took the gesture (no touchcancel
    // says so), nothing is sent.
    if (this.#get().mode === 'tap') this.#watchScroll(true);
  };
  #onScroll = () => {
    if (this.#gate.owner === 'touch' && this.hs.phase !== 'idle' && this.hs.mode === 'tap') this.#step({ kind: 'cancel', reason: 'scrolled' });
  };
  #watchScroll(on: boolean) {
    if (on === this.#scrollWatched || typeof document === 'undefined') return;
    this.#scrollWatched = on;
    if (on) document.addEventListener('scroll', this.#onScroll, { capture: true, passive: true });
    else document.removeEventListener('scroll', this.#onScroll, { capture: true });
  }
  #tmove = (e: TouchEvent) => {
    if (this.#gated({ kind: 'touchmove', ids: this.#ids(e), now: Date.now() }) !== 'move') return;
    const mode = this.#get().mode;
    // A hold is never turned into a pan (where touch-action is not honoured).
    if (mode !== 'tap' && e.cancelable) e.preventDefault();
    const t = Array.from(e.changedTouches ?? []).find((x) => x.identifier === this.#gate.touchId) ?? e.changedTouches?.[0];
    if (this.hs.phase === 'idle' || !this.#rect || !t) return;
    // A tap's move the engine will not let us cancel: it is panning already.
    if (mode === 'tap' && !e.cancelable) return this.#step({ kind: 'cancel', reason: 'scrolled' });
    this.#moved({ x: t.clientX, y: t.clientY });
  };
  #tend = (e: TouchEvent) => {
    this.#watchScroll(false);
    const pass = this.#gated({ kind: e.type === 'touchcancel' ? 'touchcancel' : 'touchend', ids: this.#ids(e), now: Date.now() });
    const t = e.changedTouches?.[0];
    if (pass === 'up' && t && this.#get().swiped) this.#moved({ x: t.clientX, y: t.clientY });
    if (pass === 'up') this.#step({ kind: 'up', by: 'pointer' });
    else if (pass === 'cancel') this.cancel('pointercancel');
  };

  /** A key went down here as a hold: its release is ours too, whatever the button became. */
  #keyed = false;
  /** That key: another one going up during its press is not its release. */
  #key = '';
  readonly key = (e: KeyboardEvent) => {
    if (this.#get().off && !(e.type === 'keyup' && this.#keyed)) return this.free();
    const k = keyEvent({ type: e.type === 'keyup' ? 'keyup' : 'keydown', key: e.key, repeat: e.repeat }, 0);
    if (k.prevent) e.preventDefault();
    if (!k.event || k.event.kind === 'cancel') return; // Escape: the window's listener
    if (this.hs.phase !== 'idle' && this.hs.by === 'key' && this.#keyed && e.key !== this.#key) return;
    this.#keyed = k.event.kind === 'down';
    this.#key = this.#keyed ? e.key : '';
    if (k.event.kind === 'down') {
      if (this.#get().inert) this.#step({ kind: 'touch', by: 'key' });
      else this.#begin('key');
    } else if (k.event.kind === 'up') this.#step({ kind: 'up', by: 'key' });
  };
  /** Escape cancels a press wherever focus is (a touch hold does not focus the button), before
   *  the window's own Escape (leave full screen) sees it. */
  #escape = (e: KeyboardEvent) => {
    if (e.key !== 'Escape' || this.hs.phase === 'idle') return;
    e.stopPropagation();
    e.preventDefault();
    this.#step({ kind: 'cancel', reason: 'escape' });
  };
  readonly blur = () => {
    if (this.hs.by === 'key') this.cancel('blur');
  };
  readonly click = (e: MouseEvent) => {
    // `detail` 0: no pointer behind it (a screen reader, a switch). The machine decides.
    this.#step({ kind: 'click', assistive: e.detail === 0 });
  };
}
