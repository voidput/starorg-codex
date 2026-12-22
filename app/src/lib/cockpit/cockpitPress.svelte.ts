/**
 * One cockpit's buttons (docs/plans/specs/telemetry-interactive-cockpit.md, stage 1.5): what each
 * element presses now (lib/cockpit/cockpitControls.ts over the window's controls store), whether
 * it can, the window's one reason when none can (said once per cockpit, not on ten lamps), and the
 * cockpit's one `sr-only` status. Cockpit.svelte makes it and shares it through Svelte context;
 * CockpitButton.svelte and the elements that hold one (LampStrip, BigGauge, WarningBand) read it.
 * Off (`on` false: the "Cockpit buttons" setting off, a phone without "Allow actions") every
 * element renders as before. A failed read of the control states (every state unknown) counts as
 * no data: nothing presses until a read works again. What a press sends is `cockpitPlan` (pure);
 * a press that sends nothing for a reason the pilot must see (an early release, the armed lapse,
 * a tap on Shields while on) puts a short word on the control for 1.5 s (`hint`), beside the
 * spoken status.
 */
import { getContext, setContext } from 'svelte';
import { controls } from '@/lib/stores/controls.svelte';
import { cockpitChoice, cockpitPlan, pressable, windowReason, type CockpitChoice, type CockpitControl } from './cockpitControls';
import { NOTE_TEXT, type HoldNote, type HoldSend } from './hold';

/** How long a control shows its hint word. */
export const HINT_MS = 1500;
/** The word a step's note puts on the control (the ones where nothing else on it changes). */
const NOTE_HINT: Partial<Record<HoldNote, string>> = { hold_to_arm: 'HOLD 1 S', expired: 'NOT SENT' };

export interface CockpitButtonsInput {
  /** The buttons draw (the setting on; a phone: its own "Allow actions"). */
  on: boolean;
  replay: boolean;
  /** A frame exists. */
  data: boolean;
  /** No new frame for 3 s, or the phone lost its PC. */
  stale: boolean;
  /** The away body (game closed, menu, loading). */
  away: boolean;
  /** The strip or a phone: 44 px targets. */
  touch: boolean;
}

export interface CockpitView {
  choice: CockpitChoice;
  /** Why it cannot be pressed now; null: it can. */
  disabled: string | null;
  /** The reason is the window's, said once by the cockpit (`reasonId`), not on the element. */
  windowWide: boolean;
  pending: boolean;
  phase: 'sending' | 'waiting' | null;
  word: { text: string; ok: boolean } | null;
  /** A short word for a press that sent nothing ("HOLD 1 S", "NOT SENT", "HOLD = OFF"); 1.5 s. */
  hint: string | null;
}

export class CockpitPress {
  #get: () => CockpitButtonsInput;
  /** The cockpit's `sr-only` status text. */
  status = $state('');
  /** The id of the cockpit's one reason line (aria-describedby of every disabled element). */
  readonly reasonId: string;
  /** The last action each element sent: its pending mark and answer stay on it when the choice moves. */
  #last = $state<Partial<Record<CockpitControl, string>>>({});
  #seen: unknown = null;
  #hints = $state<Partial<Record<CockpitControl, string>>>({});
  #hintTimers: Partial<Record<CockpitControl, ReturnType<typeof setTimeout>>> = {};

  constructor(get: () => CockpitButtonsInput, id: string) {
    this.#get = get;
    this.reasonId = `${id}-reason`;
  }

  /** A frame exists and the control states could be read (a failed read: every state unknown). */
  #data(g: CockpitButtonsInput): boolean {
    return g.data && !controls.statesFailed;
  }

  get on(): boolean {
    return this.#get().on;
  }
  get touch(): boolean {
    return this.#get().touch;
  }

  /** The window's reason (Replay, No data, Link stale, Away, Game actions off...); null: pressable. */
  readonly reason = $derived.by(() => {
    const g = this.#get();
    return g.on ? windowReason({ replay: g.replay, data: this.#data(g), stale: g.stale, away: g.away, ready: controls.ready, kind: controls.kind }) : null;
  });

  choice(control: CockpitControl): CockpitChoice {
    const list = controls.list;
    return cockpitChoice(control, {
      control: (a) => controls.index.byAction.get(a),
      // A device: the PC names what it presses only (`pc_only`) without offering it; those still
      // choose (and read "On the PC only"), never "Not available now".
      listed: (a) => controls.listed.has(a) || (controls.kind === 'remote' && controls.pcOnly.includes(a)),
      dangerous: controls.dangerous,
      pcOnly: controls.pcOnly,
      holdable: list?.holdable,
      kind: controls.kind,
    });
  }

  /** Whether the element draws as a button: on, and either the window says why none can press
   *  (shown disabled with it) or the game lists one of its actions. Otherwise today's markup. */
  shows(control: CockpitControl): boolean {
    if (!this.on) return false;
    if (this.reason) return true;
    const c = this.choice(control);
    return !!(c.tap || c.off);
  }

  view(control: CockpitControl): CockpitView {
    const g = this.#get();
    const choice = this.choice(control);
    const data = this.#data(g);
    const w = g.replay || !data || g.stale || g.away ? 'w' : null;
    const disabled = pressable({ replay: g.replay, data, stale: g.stale, away: g.away, ready: controls.ready, kind: controls.kind, choice });
    const acts = [this.#last[control], choice.tap, choice.off].filter((a): a is string => !!a);
    const pend = acts.map((a) => controls.book.pending[a]).find((p) => !!p);
    const word = acts.map((a) => controls.book.words[a]).find((x) => !!x);
    return {
      choice,
      disabled,
      windowWide: !!disabled && (!!w || disabled === this.reason),
      pending: !!pend,
      phase: pend ? (pend.okAt === null ? 'sending' : 'waiting') : null,
      word: word ? { text: word.text, ok: word.ok } : null,
      hint: this.#hints[control] ?? null,
    };
  }

  /** What a released (or clicked) press sends (`cockpitPlan`); `pin`: the choice at the press,
   *  so a choice that moved meanwhile sends nothing. Nothing while it cannot be pressed or waits. */
  press(control: CockpitControl, send: HoldSend, opener: HTMLElement | null, pin: { tap: string | null; off: string | null } | null = null) {
    const v = this.view(control);
    const p = cockpitPlan(v.choice, send, { disabled: v.disabled, pending: v.pending, pin });
    if (p.call && opener) controls.opener = opener;
    if (p.call === 'tap' && p.action) controls.tap(p.action, p.holdMs);
    else if (p.call === 'arm' && p.action) controls.arm(p.action);
    if (p.say) this.say(p.say);
    if (p.hint) this.flash(control, p.hint);
    if (p.call && p.action) this.#last = { ...this.#last, [control]: p.action };
  }

  /** A press step's words in the status, and on the control when nothing else there says it. */
  note(n: HoldNote, control: CockpitControl | null = null) {
    this.say(NOTE_TEXT[n]);
    const h = NOTE_HINT[n];
    if (h && control) this.flash(control, h);
  }

  /** A short word on the control for `HINT_MS`. */
  flash(control: CockpitControl, word: string) {
    this.#hints = { ...this.#hints, [control]: word };
    const t = this.#hintTimers[control];
    if (t) clearTimeout(t);
    this.#hintTimers[control] = setTimeout(() => {
      const next = { ...this.#hints };
      delete next[control];
      this.#hints = next;
    }, HINT_MS);
  }

  say(text: string) {
    // The same words again are still spoken: clear first.
    this.status = '';
    queueMicrotask(() => (this.status = text));
  }

  /** The store's answer to a press, spoken once here (the cockpit owns the window's status). */
  answer(s: { ok: boolean; text: string } | null) {
    if (!s || s === this.#seen) return;
    this.#seen = s;
    this.say(s.text);
  }
}

const KEY = Symbol('cockpit-press');

export function setCockpitPress(p: CockpitPress): CockpitPress {
  return setContext(KEY, p);
}

/** The cockpit's buttons, or null outside a cockpit. */
export function cockpitPress(): CockpitPress | null {
  return getContext<CockpitPress | undefined>(KEY) ?? null;
}
