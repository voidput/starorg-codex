/**
 * Optimistic presses with rollback, and what a stateful action button shows
 * (docs/plans/specs/telemetry-interactive-cockpit.md, 2.1). Pure, so node tests can run it
 * (tests/press.test.ts); the store around it is lib/stores/controls.svelte.ts.
 *
 * 1. Tap: the button goes pending at once. Only for a two-state group (`on` true or false) whose
 *    other state's label was seen this session (`rememberLabels`, filled from the polls), and
 *    only when the press surely flips it (`predictText`), it shows that label in the pending
 *    style; otherwise it keeps the old text with the pending mark. Cycles, values and
 *    annunciators never predict.
 * 2. Answer OK: SENT for 1.5 s; the caller reads the control states again at 150, 400 and
 *    900 ms; the first read whose state differs from the one at the tap ends pending.
 * 3. Rollback: refused, error, any other answer, or (verified two-state groups only) no change
 *    2.5 s after the OK: the real state returns with the answer's word (REFUSED, TOO SOON,
 *    UNSUPPORTED...) or "No change" for 1.5 s. An unverified group, a value or an annunciator (Peak
 *    G's reset may leave "peak 1.0 G" as it was) never claims "No change": it just ends pending.
 */
import type { TelemetryControlGroup, TelemetryControlKind, TelemetryControlState, TelemetryControlTone } from '../contract/telemetry.ts';
import { CONTROL_GROUP_LABEL, controlChip, humanName } from '../telemetry.ts';
import type { ActionsReady } from '../remote/actions.ts';
import { SET_WORD_OF, setGroupOf } from './controlSets.ts';
import { MAX_HOLD_MS } from './hold.ts';

export const FEEDBACK_MS = 1500;
export const NO_CHANGE_MS = 2500;
/** A press with no answer at all after this long stops waiting (the transports time out before). */
export const ANSWER_GIVE_UP_MS = 15_000;
/** Control states are read again this long after an OK, instead of waiting for the 1 s tick. */
export const FAST_READS_MS: readonly number[] = [150, 400, 900];

/** The labels of a two-state group's states seen this session, by group id. */
export type LabelMemory = Readonly<Record<string, { on?: string; off?: string }>>;

/** Learn the state labels a poll shows (two-state groups with a state only). Same object when nothing is new. */
export function rememberLabels(mem: LabelMemory, controls: readonly TelemetryControlState[]): LabelMemory {
  let out: Record<string, { on?: string; off?: string }> | null = null;
  for (const c of controls) {
    if (c.on === null || !c.available || !c.group) continue;
    const side = c.on ? 'on' : 'off';
    const cur = (out ?? mem)[c.group];
    if (cur?.[side] === c.text) continue;
    out ??= { ...mem };
    out[c.group] = { ...cur, [side]: c.text };
  }
  return out ?? mem;
}

/** A toggle by its name (the map's toggles and cycles say so, `v_lights` is the one exception). */
export function isToggle(action: string): boolean {
  return /toggle|cycle/.test(action) || action === 'v_lights';
}

/**
 * The group kinds whose `on` is a real two-state reading (the map's toggle, on and off actions and
 * `active_when: true`). Annunciators carry `on` too (anything but OFF) but their actions only
 * show (a ping, a quantum spool), and values have none: those never predict.
 */
const TWO_STATE_KINDS: ReadonlySet<TelemetryControlKind> = new Set(['bool', 'any_bool', 'availability', 'enum']);

/**
 * The state text a press will surely lead to, or null (no prediction). Only for a two-state group
 * (`kind`, see TWO_STATE_KINDS; null or unknown: never), never for a set action of a segmented row
 * or a cycle. `lit` tells the set-on, set-off and toggle actions apart (lit_for in the Rust
 * resolver: toggle and on-actions are lit while on, off-actions while off): an off-action pressed
 * while on turns it off; a toggle or an on-action pressed while off turns it on; while on, only a
 * toggle (by name) turns it off; an action already in its state predicts nothing.
 */
export function predictText(action: string, c: TelemetryControlState | undefined, mem: LabelMemory, kind: TelemetryControlKind | null | undefined): string | null {
  if (!c || c.on === null || !c.available) return null;
  if (!kind || !TWO_STATE_KINDS.has(kind)) return null;
  if (setGroupOf(action) || /_cycle_(forward|back)$|^v_master_mode_cycle$/.test(action)) return null;
  const labels = mem[c.group];
  if (!labels) return null;
  let to: 'on' | 'off' | null;
  if (c.on === false) to = c.lit ? null : 'on';
  else if (!c.lit) to = 'off';
  else to = isToggle(action) ? 'off' : null;
  if (!to) return null;
  const t = labels[to];
  return t && t !== c.text ? t : null;
}

export interface PendingPress {
  action: string;
  /** The map group, null for a stateless action (nothing to confirm). */
  group: string | null;
  /** The state text at the tap. */
  before: string | null;
  predicted: string | null;
  /** "No change" may be claimed: a verified group whose kind is not a value or an annunciator. */
  verified: boolean;
  at: number;
  /** When the OK came; null while the answer waits. */
  okAt: number | null;
}

export interface PressWord {
  text: string;
  ok: boolean;
  until: number;
}

export interface PressBook {
  pending: Readonly<Record<string, PendingPress>>;
  words: Readonly<Record<string, PressWord>>;
}

export const EMPTY_BOOK: PressBook = { pending: {}, words: {} };

export type PressEvent =
  | { kind: 'tap'; action: string; control: TelemetryControlState | undefined; groupKind?: TelemetryControlKind | null; mem: LabelMemory; now: number }
  | { kind: 'answer'; action: string; ok: boolean; word: string; now: number }
  | { kind: 'read'; controls: ReadonlyMap<string, TelemetryControlState>; now: number }
  | { kind: 'tick'; now: number };

function without<T>(r: Readonly<Record<string, T>>, k: string): Record<string, T> {
  const out = { ...r };
  delete out[k];
  return out;
}

/** One step of the press book. */
export function pressStep(book: PressBook, ev: PressEvent): PressBook {
  switch (ev.kind) {
    case 'tap': {
      const c = ev.control;
      const p: PendingPress = {
        action: ev.action,
        group: c?.group || null,
        before: c ? c.text : null,
        predicted: predictText(ev.action, c, ev.mem, ev.groupKind),
        verified: !!c?.verified && ev.groupKind !== 'value' && ev.groupKind !== 'annunciator',
        at: ev.now,
        okAt: null,
      };
      return { pending: { ...book.pending, [ev.action]: p }, words: without(book.words, ev.action) };
    }
    case 'answer': {
      const p = book.pending[ev.action];
      const words = { ...book.words, [ev.action]: { text: ev.word, ok: ev.ok, until: ev.now + FEEDBACK_MS } };
      // Refused, failed or any answer but OK: the real state returns at once.
      if (!ev.ok || !p || p.group === null) return { pending: without(book.pending, ev.action), words };
      return { pending: { ...book.pending, [ev.action]: { ...p, okAt: ev.now } }, words };
    }
    case 'read': {
      let pending: Record<string, PendingPress> | null = null;
      for (const p of Object.values(book.pending)) {
        if (p.okAt === null) continue;
        const c = ev.controls.get(p.action);
        if (c && c.text === p.before) continue;
        // The state moved (or the action has none any more): confirmed.
        pending ??= { ...book.pending };
        delete pending[p.action];
      }
      return pending ? { ...book, pending } : book;
    }
    case 'tick': {
      let pending: Record<string, PendingPress> | null = null;
      let words: Record<string, PressWord> | null = null;
      for (const [a, w] of Object.entries(book.words)) {
        if (ev.now < w.until) continue;
        words ??= { ...book.words };
        delete words[a];
      }
      for (const p of Object.values(book.pending)) {
        const late = p.okAt !== null ? ev.now - p.okAt >= NO_CHANGE_MS : ev.now - p.at >= ANSWER_GIVE_UP_MS;
        if (!late) continue;
        pending ??= { ...book.pending };
        delete pending[p.action];
        // Only a verified group says it did not change; an unverified one may simply not show it.
        if (p.okAt !== null && p.verified) {
          words ??= { ...book.words };
          words[p.action] = { text: 'No change', ok: false, until: ev.now + FEEDBACK_MS };
        }
      }
      return pending || words ? { pending: pending ?? book.pending, words: words ?? book.words } : book;
    }
  }
}

/** Whether the book holds anything a timer must step (a pending press or a word to clear). */
export function bookBusy(b: PressBook): boolean {
  return Object.keys(b.pending).length > 0 || Object.keys(b.words).length > 0;
}

// ---- What a button shows ------------------------------------------------------------------------

/** Why a button cannot be pressed now, as short text on it (never only a tooltip). */
export function readyWord(r: ActionsReady, kind: 'local' | 'remote'): string | null {
  switch (r) {
    case 'ready':
      return null;
    case 'game_actions_off':
      return 'Game actions off';
    case 'not_running':
      return 'Game not running';
    case 'device_off':
      return kind === 'remote' ? 'Actions are off for this device' : 'Game actions off';
  }
}

export interface ButtonInput {
  action: string;
  control: TelemetryControlState | undefined;
  group: TelemetryControlGroup | undefined;
  /** The group answered FAILED here with a known issue: N/A until Refresh. */
  parked?: boolean;
  pending: PendingPress | undefined;
  word: PressWord | undefined;
  kind: 'local' | 'remote';
  ready: ActionsReady;
  /** The game lists the action now (a device: the PC offers it). */
  listed: boolean;
  /** Dangerous: asks first on the PC. */
  dangerous: boolean;
  /** A device: the PC presses it only (dangerous). */
  pcOnly?: boolean;
  /** What the press asks about first, here and now ("No air here", helmetAir.ts). */
  warns?: string | null;
}

export interface ButtonView {
  /** "Gear" for a stateful action, the human name for a stateless one. */
  name: string;
  /** The state ("DOWN"), the predicted one while pending; null for a stateless action. */
  state: string | null;
  /** "Gear · DOWN" or the name: the button's text. */
  label: string;
  /** The action's own name when the label alone does not say what a press does ("Lights on",
   *  "Toggle qdrive engagement"); null for toggles, set rows and stateless actions. */
  variant: string | null;
  tone: TelemetryControlTone;
  unverified: boolean;
  /** The action matches the state now (the active one of a segmented row). */
  lit: boolean;
  pending: boolean;
  /** While pending: `sending` until the answer, then `waiting` for the state to move (the
   *  button's second line: "Sending…", then "Waiting…" once the SENT word is gone). */
  phase: 'sending' | 'waiting' | null;
  /** The pending text is a prediction. */
  predicted: boolean;
  word: { text: string; ok: boolean } | null;
  dangerous: boolean;
  /** A short warning on the key; the press asks first (never on an inert one). */
  warns: string | null;
  /** Why it is inert, as text; null when it can be pressed. */
  disabled: string | null;
  /** What makes it inert: the window's readiness (the same for every button), the PC only (a
   *  device), or the game not listing it now. */
  inert: 'ready' | 'pc_only' | 'unlisted' | null;
  note: string | null;
}

/** State words shown in other words on a button ("Guns · NOT GUNS" reads "Guns · OFF"). */
const SHOWN_STATE: Readonly<Record<string, string>> = { 'NOT GUNS': 'OFF' };

/** Why an unverified switch shows no state: its button's title and description, never a mark. */
export const UNREPORTED = 'The game does not report this state.';

export function buttonView(i: ButtonInput): ButtonView {
  const chip = controlChip(i.control, i.group, i.parked);
  const name = i.control ? (CONTROL_GROUP_LABEL[i.control.group] ?? humanName(i.control.group)) : humanName(i.action);
  // A state word only where the game confirms it (a verified group), or says the control is not
  // there now (N/A, NO SHIP): an unverified switch shows its name alone, never a guessed word.
  const confirmed = !!i.control && (i.control.verified || !i.control.available);
  const state0 = i.control ? (i.parked ? 'N/A' : confirmed ? (SHOWN_STATE[i.control.text] ?? i.control.text) : null) : null;
  /** The state is not shown (an unverified switch): nothing of it is claimed, not its lit edge,
   *  its tone or "on now"; the button reads as the action's own words, so the on, off and
   *  toggle buttons of one group stay told apart. */
  const hidden = !!i.control && !confirmed && !i.parked;
  const predicted = !!i.pending?.predicted && confirmed;
  const state = predicted ? i.pending!.predicted : state0;
  const pcOnly = i.kind === 'remote' && (!!i.pcOnly || i.dangerous);
  const notReady = readyWord(i.ready, i.kind);
  const inert: ButtonView['inert'] = pcOnly ? 'pc_only' : notReady ? 'ready' : i.listed ? null : 'unlisted';
  const disabled = inert === 'pc_only' ? 'On the PC only' : inert === 'ready' ? notReady : inert === 'unlisted' ? 'Not available now' : null;
  const showKind = i.group?.kind === 'annunciator' || i.group?.kind === 'value';
  // A set action shown alone (its row has one button): name its target, "Set SCM" over "Mode · NAV".
  const setWord = setGroupOf(i.action) ? SET_WORD_OF[i.action] : undefined;
  const variant = setWord ? `Set ${setWord}` : i.control && (showKind || (!isToggle(i.action) && i.control.group !== 'operator_guns')) ? humanName(i.action) : null;
  return {
    name,
    state,
    label: state ? `${name} · ${state}` : hidden ? humanName(i.action) : name,
    variant: hidden ? null : variant,
    tone: hidden ? 'muted' : (chip?.tone ?? 'muted'),
    unverified: !!chip?.unverified,
    lit: confirmed && !!i.control?.lit && !i.parked,
    pending: !!i.pending,
    phase: i.pending ? (i.pending.okAt === null ? 'sending' : 'waiting') : null,
    predicted,
    word: i.word ? { text: i.word.text, ok: i.word.ok } : null,
    dangerous: i.dangerous,
    warns: disabled ? null : (i.warns ?? null),
    disabled,
    inert,
    note: [chip?.unverified && i.control?.available ? UNREPORTED : null, chip?.note ?? null].filter(Boolean).join(' ') || null,
  };
}

/**
 * What a tap does (controls.svelte.ts `tap`): nothing (`ignore`: not pressable from here, not
 * listed by the game now, pending already), the PC's dialog first (`confirm`: dangerous, on the PC
 * only, every time), or the press at once (`send`).
 */
export function tapDecision(o: { kind: 'local' | 'remote'; action: string; ready: ActionsReady; dangerous: readonly string[]; pcOnly: readonly string[]; pending: boolean; listed: boolean; needsConfirm: boolean }): 'ignore' | 'confirm' | 'send' {
  if (!mayPress(o) || !o.listed) return 'ignore';
  if (o.kind === 'local' && o.needsConfirm) return 'confirm';
  return 'send';
}

/**
 * The PC asked for a confirmation the list did not foresee (its gate is newer than the list):
 * open the dialog for this action, unless the dialog is open already for another one (its
 * target never changes under the player): then this press is answered NOT SENT.
 */
export function lateConfirm(o: { action: string; open: boolean; openFor: string | null; remote: boolean }): 'dialog' | 'not_sent' {
  if (o.remote) return 'not_sent';
  return o.open && o.openFor !== null && o.openFor !== o.action ? 'not_sent' : 'dialog';
}

/** The reads after an answer: again at 150, 400 and 900 ms after an OK, none otherwise. */
export function readsAfter(ok: boolean): readonly number[] {
  return ok ? FAST_READS_MS : [];
}

/** A held key repeating on a focused button (Enter fires a click per repeat): one tap is one
 *  press, so the repeats are dropped. */
export function isKeyRepeat(e: { repeat: boolean; key: string }): boolean {
  return e.repeat && (e.key === 'Enter' || e.key === ' ');
}

/** How long the controls status line keeps a press's answer (the button's word lasts 1.5 s). */
export const STATUS_MS = 5000;

/**
 * Whether a press may be sent from here at all (before any transport): never a dangerous or
 * PC-only action from a device, never while not ready, never an action pending already.
 */
export function mayPress(o: { kind: 'local' | 'remote'; action: string; ready: ActionsReady; dangerous: readonly string[]; pcOnly: readonly string[]; pending: boolean }): boolean {
  if (o.ready !== 'ready' || o.pending) return false;
  if (o.kind === 'remote' && (o.pcOnly.includes(o.action) || o.dangerous.includes(o.action))) return false;
  return true;
}

/**
 * A cockpit control's hold-to-arm, released while armed (lib/cockpit/hold.ts): sent at once with
 * its confirmation (`send`), on the PC only and only when a tap could go (`mayPress`, listed);
 * a device never arms (`ignore`).
 */
export function armDecision(o: { kind: 'local' | 'remote'; action: string; ready: ActionsReady; dangerous: readonly string[]; pcOnly: readonly string[]; pending: boolean; listed: boolean }): 'ignore' | 'send' {
  if (o.kind !== 'local' || !o.listed || !mayPress(o)) return 'ignore';
  return 'send';
}

/**
 * The `hold_ms` a press sends: null from a device, for no hold, or for an action the game does
 * not list as holdable (the Rust gate refuses those); else whole ms in 1..10000. The Actions
 * tab's Hold button and a cockpit control's hold both come through here.
 */
export function holdFor(o: { kind: 'local' | 'remote'; action: string; holdable: readonly string[] | undefined; hold: number | null }): number | null {
  if (o.kind !== 'local' || o.hold === null || !Number.isFinite(o.hold) || !o.holdable?.includes(o.action)) return null;
  return Math.max(1, Math.min(MAX_HOLD_MS, Math.round(o.hold)));
}

/**
 * What a press hands its transport: a device never sends a confirmation nor a hold (the LAN
 * refuses both; the PC's dialog and holds are the PC's own); the PC sends what was decided.
 */
export function sendArgs(kind: 'local' | 'remote', confirmed: boolean, hold: number | null): { confirmed: boolean; holdMs: number | null } {
  return kind === 'remote' ? { confirmed: false, holdMs: null } : { confirmed, holdMs: hold };
}
