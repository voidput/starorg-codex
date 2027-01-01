/**
 * What a control shows and which single action a press would send
 * (docs/plans/specs/v2-panel-designer.md, step U7). Pure; node tests (tests/designerkeys.test.ts).
 *
 * - One press by a person sends one action. Nothing here presses: a rule only changes what is shown
 *   and which action a press would send.
 * - A state is what the game reports now, never a guess after a press. What this app last sent for a
 *   switch the game does not report (`control.sent.*`) is drawn as that: "Last sent: open", never lit.
 * - A key whose action follows its state takes no press while that state is on its way.
 * - The action is fixed when the finger goes down (`guardDown`); if it changed under the finger in
 *   the last 300 ms before that, the press is ignored and said so.
 */
import { evalRule, ruleSignals, type RuleValues } from './rules.ts';
import type { ButtonEl, ButtonState, Enabled, IconName, Tone } from './panel.ts';
import type { SignalDef } from './signals.ts';
import { MISSING_WORD, defaultTone, keyWord, isMissing, type MissingReading, type Reading } from './values.ts';
import type { TelemetrySignals } from '../contract/telemetry.ts';
import type { ButtonView } from '../cockpit/press.ts';
import { offHold } from '../cockpit/offHold.ts';
import { SENT_SHORT, SENT_WORDS, isSentId, sentWords } from './sent.ts';
import { stateIndex, unreadable } from './keyState.ts';
export { stateIndex, unreadable } from './keyState.ts';

/** How a key is drawn: lit, quiet, on its way, as last sent from here (not confirmed by the game), not known (no data, no ship), or without a state. */
export type KeyLook = 'on' | 'off' | 'moving' | 'sent' | 'unknown' | 'plain';

export interface KeyFaceView {
  look: KeyLook;
  tone: Tone | null;
  /** The control's name. */
  label: string;
  /** Its state in a word, on its own line; empty for none. */
  word: string;
  icon?: IconName;
  /** A small line under them. */
  note?: string;
}

export const STATE_UNKNOWN = 'State unknown';

/** What an action sets, for a key bound to that value: the key is lit while the value is that. */
const TARGETS: Readonly<Record<string, readonly string[]>> = {
  v_set_flight_mode: ['FLIGHT'],
  v_set_guns_mode: ['GUNS'],
  v_set_scan_mode: ['SCAN'],
  v_set_mining_mode: ['MINING'],
  v_set_quantum_mode: ['QUANTUM'],
  v_set_refuel_mode: ['REFUEL'],
  v_set_salvage_mode: ['SALVAGE'],
  v_master_mode_set_nav: ['NAV'],
  v_master_mode_set_scm: ['SCM'],
  v_deploy_landing_system: ['DOWN'],
  v_retract_landing_system: ['UP'],
  v_weapon_gimbals_state_set_locked: ['LOCKED'],
  v_weapon_gimbals_state_set_unlocked: ['FREE'],
  v_weapon_pip_set_lead: ['LEAD'],
  v_weapon_pip_set_lag: ['LAG'],
  v_open_all_doors: ['OPEN'],
  v_transform_deploy: ['DEPLOYED'],
  v_transform_retract: ['STOWED'],
  v_close_all_doors: ['CLOSED'],
  v_lock_all_doors: ['LOCKED'],
  v_unlock_all_doors: ['UNLOCKED'],
  v_ifcs_vector_decoupling_on: ['DECOUPLED'],
  v_ifcs_vector_decoupling_off: ['COUPLED'],
};

/** The state keys an action leads to, when it sets one value rather than flips it; null for a toggle. */
export function setsTo(action: string): readonly string[] | null {
  if (Object.hasOwn(TARGETS, action)) return TARGETS[action]!;
  if (/_on$/.test(action)) return ['ON', 'ARMED'];
  if (/_off$/.test(action)) return ['OFF'];
  return null;
}

/**
 * What an action is about: the value the game reports for it and an icon of its own (no two actions
 * of different meaning share one). By the action's stem, so on, off and toggle agree. A key that
 * names no `state` or `icon` takes these; one that does keeps its own.
 */
const ABOUT: readonly (readonly [RegExp, string | null, IconName | null])[] = [
  [/^v_set_flight_mode$/, 'control.operator_mode', 'rocket'],
  [/^v_set_guns_mode$/, 'control.operator_mode', 'crosshair'],
  [/^v_set_scan_mode$/, 'control.operator_mode', 'radar'],
  [/^v_set_mining_mode$/, 'control.operator_mode', 'pickaxe'],
  [/^v_set_quantum_mode$/, 'control.operator_mode', 'orbit'],
  [/^v_set_refuel_mode$/, 'control.operator_mode', 'fuel'],
  [/^v_set_salvage_mode$/, 'control.operator_mode', 'recycle'],
  [/^v_master_mode_set_nav$/, 'control.master_mode', 'navigation'],
  [/^v_master_mode_set_scm$/, 'control.master_mode', 'swords'],
  [/^v_master_mode_cycle$/, 'control.master_mode', 'refresh-cw'],
  [/landing_system$/, 'control.gear', 'plane-landing'],
  [/^v_lights/, 'control.lights', 'lightbulb'],
  [/^v_vtol/, 'control.vtol', 'arrow-up'],
  [/^v_transform/, 'control.transform', 'layers'],
  [/gforce_safety$|gsafe/, 'control.ifcs.g_safe', 'gauge'],
  [/_esp$/, 'control.ifcs.esp', 'target'],
  [/proximity_assist/, 'control.ifcs.proximity_assist', 'circle-dot'],
  [/vector_decoupling/, 'control.ifcs.decoupled', 'move-3d'],
  [/speed_limiter_(?!up|down)/, 'control.ifcs.speed_limiter', 'timer'],
  [/power_\w*shields/, 'control.power.shields', 'shield'],
  [/power_\w*weapons/, 'control.power.weapons', 'zap'],
  [/power_\w*thrusters/, 'control.power.thrusters', 'wind'],
  [/^v_power_/, 'control.power.main', 'power'],
  [/gimbals_state/, 'control.weapons.gimbals', 'locate-fixed'],
  [/light_amplification/, 'control.light_amp', 'eye'],
  [/^v_unlock_all_doors$/, 'control.door_locks', 'lock-open'],
  [/^v_close_all_doors$/, 'control.doors', 'door-closed'],
  [/all_doorlocks$|lock_all_doors$/, 'control.door_locks', 'lock'],
  [/all_doors$/, 'control.doors', 'door-open'],
  [/^v_inc_scan_focus_level$/, null, 'plus'],
  [/^v_dec_scan_focus_level$/, null, 'minus'],
  [/^v_invoke_ping$/, null, 'radio'],
  [/^v_scanning_trigger_scan$/, null, 'scan-search'],
  [/^v_target_hail$/, null, 'megaphone'],
  [/^v_atc_request$/, null, 'tower-control'],
  [/^v_toggle_docking_request$/, null, 'anchor'],
  [/^v_flightready$/, null, 'circle-check'],
  [/^mobiglas$/, null, 'smartphone'],
  [/^v_starmap$/, null, 'map'],
  [/^pc_pit_inventory$/, null, 'backpack'],
  [/flashlight/, null, 'flashlight'],
  [/^visor_wipe$/, null, 'droplets'],
  [/^toggleEquipHelmet$/, null, 'hard-hat'],
];
export function aboutAction(action: string): { state: string | null; icon: IconName | undefined } {
  const a = ABOUT.find(([re]) => re.test(action));
  return { state: a?.[1] ?? null, icon: a?.[2] ?? undefined };
}

/** An action's name for a key that shows its state beside it: "Set flight mode" is "Flight", "ESP on / off" is "ESP". */
export function keyName(words: string): string {
  const s = words.replace(/^Set (.+) mode$/i, '$1').replace(/^(NAV|SCM) mode$/, '$1').replace(/ (on \/ off|lock \/ unlock|open \/ close)$/i, '');
  return s ? s[0]!.toUpperCase() + s.slice(1) : words;
}

/** What a control is called when its own name would be one of its states ("Decoupled" over COUPLED). */
const CONTROL_NAMES: Readonly<Record<string, string>> = {
  'control.ifcs.decoupled': 'Coupling',
  'control.master_mode': 'Master mode',
  'control.operator_mode': 'Operator mode',
  'control.gear': 'Gear',
  'control.transform': 'Transform',
  'control.doors': 'Doors',
  'control.door_locks': 'Door locks',
  'control.weapons.gimbals': 'Gimbals',
  'control.weapons.pip_lag': 'PIP',
  'control.weapons.pip_single': 'PIP grouping',
};

/**
 * The name over a state that flips: never one of the states itself, which would contradict the word
 * under it half of the time. A key that sets one value keeps its name: that value is what it does.
 */
export function controlName(label: string, action: string, state: string | null | undefined, def: SignalDef | undefined): string {
  if (!state || setsTo(action) || def?.kind.t !== 'state') return label;
  const keys: readonly string[] = def.kind.keys;
  const words = label.toUpperCase().match(/[\p{L}\p{N}]+/gu) ?? [];
  const isState = words.some((w) => w !== 'ON' && w !== 'OFF' && keys.includes(w));
  // "Doors" is the doors' own key; the one for their locks says so.
  if (state === 'control.door_locks' && label === 'Doors') return CONTROL_NAMES[state]!;
  return isState ? (CONTROL_NAMES[state] ?? label) : label;
}

/** The words of a key's label are all in its action's own name ("Gear", "Gear down"): nothing to add. */
export function saysIt(label: string, name: string): boolean {
  const words = (s: string) => s.toLowerCase().match(/[\p{L}\p{N}]+/gu) ?? [];
  const own = new Set(words(name));
  const l = words(label);
  return l.length > 0 && l.every((w) => own.has(w));
}

const PRESS = 'Press: ';

/**
 * What a press really sends, where a key's own words (`label`) say something else than the action's
 * name (`real`); '' where they say it. One rule for every key that sends a game action: a button, a
 * switch, a choice and a wheel's slice, whoever made the panel.
 */
export const pressLine = (label: string, real: string): string => (label && !saysIt(label, real) ? `${PRESS}${real}` : '');

/**
 * Where a press leads, for a key whose own words already name its action: "Press: up", or "Hold: open"
 * for the risky half. In small letters, while an action's name starts with a capital (a test checks
 * them all): so `pressOnly` tells this line, which is only for where there is room, from the one that
 * is never left out.
 */
const leadLine = (action: string, state: string): string => `${offHold(action) ? 'Hold: ' : PRESS}${DOES[state] ?? state.toLowerCase()}`;
/** States that read better as what the press does. */
const DOES: Readonly<Record<string, string>> = { CLOSED: 'close', LOCKED: 'lock', UNLOCKED: 'unlock' };
const isLead = (line: string): boolean => /^(Press|Hold): \p{Ll}/u.test(line);

/** The part of a key's line that stays while it cannot be pressed: what it would send, never a note. */
export const pressOnly = (hint: string): string => (hint.startsWith(PRESS) && !isLead(hint) ? hint : '');

/** The line under a key's name, but for "Press: ...": an answer to a press, or a note. */
export interface KeyLine {
  answer: string;
  note: string;
  tone: 'ok' | 'warn' | 'danger' | null;
}

/**
 * What a key says under its name now (its button's view `v`), beside what a press really sends, which
 * `keyWords` never leaves out. `said`: its own word for a moment (the action had just changed); `off`:
 * its panel says why it cannot be pressed; `asks`: a dangerous action asks here first. A caution
 * colours the line; its words show where the key has no line of what is sent.
 */
export function keyLine(v: Pick<ButtonView, 'word' | 'phase' | 'disabled' | 'dangerous' | 'warns'>, o: { said: string; off: boolean; hint: string; asks: boolean }): KeyLine {
  if (o.said) return { answer: o.said, note: '', tone: 'warn' };
  if (v.word) return { answer: v.word.text, note: '', tone: v.word.ok ? 'ok' : 'warn' };
  if (v.phase === 'sending') return { answer: 'Sending\u2026', note: '', tone: null };
  if (v.phase === 'waiting') return { answer: 'Sent, waiting\u2026', note: '', tone: null };
  // Why it cannot be pressed: in its tooltip and spoken name, and once in the panel's head; the face only dims.
  if (o.off || v.disabled) return { answer: '', note: '', tone: null };
  if (v.dangerous && o.asks) return { answer: '', note: 'Asks first', tone: 'danger' };
  if (v.warns) return { answer: '', note: v.warns, tone: 'warn' };
  return { answer: '', note: pressOnly(o.hint) ? '' : o.hint, tone: null };
}

/**
 * The line under a button: what a press really sends where the key's own words say something else,
 * whatever its state reads (unknown, not verified, N/A, no ship): that is when a wrong label misleads
 * most. The note of its face shows only where there is no such line.
 */
export function buttonHint(el: Pick<ButtonEl, 'label' | 'state' | 'states'>, name: string, real: string, face: KeyFaceView): string {
  const press = el.states?.length || el.label ? pressLine(name, real) : '';
  return press || (face.look === 'unknown' ? '' : (face.note ?? ''));
}

const quiet = (r: Reading) => r.t === 'state' && ['OFF', 'off', 'none', 'NONE', 'UP', 'STOWED', 'COUPLED', 'CLOSED', 'FREE', 'ARMED', 'NONE'].includes(r.key);

/** The face of a key bound to one signal (`state`), or to none. */
export function keyFace(o: { label: string; icon?: IconName; action: string; r: Reading | null; def: SignalDef | undefined }): KeyFaceView {
  const base = { label: o.label, icon: o.icon, tone: null as Tone | null };
  const r = o.r;
  if (!r) return { ...base, look: 'plain', word: '' };
  // Not in a ship, or a ship without it: nothing to press for.
  if (r.t === 'no_ship' || r.t === 'na') return { ...base, look: 'unknown', word: MISSING_WORD[r.t] };
  if (r.t === 'alert_off') return { ...base, look: 'plain', word: '', note: MISSING_WORD.alert_off };
  // Its action is one and the same whatever the state is, so it stays a normal key; the state is not
  // guessed, also for a group never seen changing in a real session.
  if (isMissing(r) || (o.def && o.def.family === 'control' && !o.def.verified)) return { ...base, look: 'plain', word: '', note: STATE_UNKNOWN };
  const key = r.t === 'state' ? r.key : r.t === 'bool' ? (r.v ? 'ON' : 'OFF') : '';
  if (o.def && isSentId(o.def.id)) return { ...base, look: 'sent', word: sentWords(key) };
  if (r.t === 'state' && r.pending) return { ...base, look: 'moving', word: key };
  const tone = defaultTone(r, o.def);
  const to = setsTo(o.action);
  if (to) {
    // A key that sets one value: the one in force is lit, the others say nothing of it.
    const here = to.includes(key);
    return { ...base, look: here ? 'on' : 'off', tone: here ? tone : null, word: here ? 'ACTIVE' : '' };
  }
  const on = r.t === 'bool' ? r.v : r.t === 'state' ? (r.on ?? !quiet(r)) : false;
  return { ...base, look: on ? 'on' : 'off', tone, word: key };
}

export interface ButtonNow {
  face: KeyFaceView;
  /** The one action a press sends now. */
  action: string;
  /** The state showing (-1: the default). */
  index: number;
  /** Why no state can be told, when none can. */
  lost?: MissingReading;
  /** Why it takes no press in this state: it is on its way. */
  wait?: string;
}

export const MOVING_WORDS = 'Moving: wait';

/** The states a press from state `i` leads to, as far as the button itself says: the word of the one its action sets, or for a toggle the first drawn the other way. */
function leadsTo(states: readonly ButtonState[], i: number, action: string): string | null {
  const lit = (s: ButtonState) => s.look === 'on';
  const sets = setsTo(action);
  const to = states.find((s, k) => k !== i && s.look !== 'moving' && (sets ? 'is' in s.when && sets.includes(String(s.when.is)) : lit(s) !== lit(states[i]!)));
  return to && to.label.toLowerCase() !== states[i]!.label.toLowerCase() ? to.label : null;
}

/** A button with states: what it shows and would send now. */
export function buttonNow(el: Pick<ButtonEl, 'action' | 'label' | 'icon' | 'states'>, name: string, sig: TelemetrySignals | null, rule: RuleValues): ButtonNow {
  const states: readonly ButtonState[] = el.states ?? [];
  const lost = unreadable(states.map((s) => s.when), sig);
  if (lost) {
    // Only a key whose action follows its state needs the state to say what it would press.
    const needs = states.some((s) => s.action && s.action !== el.action) || lost.t === 'no_ship' || lost.t === 'na';
    const face: KeyFaceView = needs ? { look: 'unknown', tone: null, label: name, word: keyWord(lost), icon: el.icon } : { look: 'plain', tone: null, label: name, word: '', icon: el.icon, note: lost.t === 'alert_off' ? MISSING_WORD.alert_off : STATE_UNKNOWN };
    return { face, action: el.action, index: -1, lost };
  }
  const i = stateIndex(states, rule);
  const s = states[i];
  if (!s) return { face: { look: 'off', tone: null, label: name, word: '', icon: el.icon }, action: el.action, index: -1 };
  const action = s.action ?? el.action;
  const face: KeyFaceView = { look: s.look ?? 'off', tone: s.tone ?? null, label: name, word: s.label, icon: s.icon ?? el.icon };
  const nothing = 'is' in s.when && s.when.is === 'NONE';
  if (ruleSignals(s.when).some(isSentId)) Object.assign(face, { look: 'sent', word: nothing ? s.label : sentWords(s.label) });
  // A key with one action for every state does the same thing in each: only one whose action follows its state waits.
  const follows = states.some((x) => x.action && x.action !== el.action);
  if (s.look === 'moving' && !s.action && follows) return { face, action, index: i, wait: MOVING_WORDS };
  const to = states.some((x) => x.action) ? leadsTo(states, i, action) : null;
  return { face: to ? { ...face, note: leadLine(action, to) } : face, action, index: i };
}

/** Why a control cannot be pressed now, in its own words; null when it can. */
export function blockedBy(e: Enabled | undefined, rule: RuleValues): string | null {
  if (!e || evalRule(e.when, rule)) return null;
  return e.reason ?? 'Not now';
}

// ---- The press guard ------------------------------------------------------------------------------

/** An action that changed this shortly before the finger went down is not the one the player aimed at. */
export const SETTLE_MS = 300;
export const CHANGED_WORDS = 'It changed: press again';

export interface GuardState {
  /** What a press would send now, and since when. */
  action: string;
  since: number;
  /** Fixed at the finger's (or the key's) going down; null while nothing is pressed. */
  held: { action: string; ok: boolean } | null;
}

export const guardStart = (action: string, now = -Infinity): GuardState => ({ action, since: now, held: null });

/** The values moved: the action a press would send may be another. A finger already down keeps its own. */
export function guardAction(s: GuardState, action: string, now: number): GuardState {
  return s.action === action ? s : { ...s, action, since: now };
}

export function guardDown(s: GuardState, now: number): GuardState {
  return { ...s, held: { action: s.action, ok: now - s.since >= SETTLE_MS } };
}

/** Up, away or cancelled. */
export const guardUp = (s: GuardState): GuardState => (s.held ? { ...s, held: null } : s);

/**
 * The click: the action fixed when it began, or null when it is ignored. A click with no beginning
 * (an assistive device) is judged as if it began now.
 */
export function guardClick(s: GuardState, now: number): string | null {
  const h = s.held ?? guardDown(s, now).held!;
  return h.ok ? h.action : null;
}

// ---- Page buttons -----------------------------------------------------------------------------------

/** What a page button needs of the design it is on (DesignViewer.svelte gives it by context). */
export interface PageNav {
  pages: readonly { id: string; name: string; parent?: string; shared?: boolean }[];
  /** The page shown. */
  current: number;
  /** Following what the player does is paused by a page picked by hand. */
  paused: boolean;
  /** The design has page logic that is on. */
  follows: boolean;
  go(index: number): void;
  follow(): void;
  /** Following was switched off here ("Page follow"): it stays so until it is switched on again. */
  held: boolean;
  hold(): void;
  /** What next and previous go through (pageGroups.ts `pageRow`), as indexes; absent: every page. */
  order?: readonly number[];
  /** The pages of the group shown: a name two groups have means theirs. */
  near?: readonly number[];
  /** The page Back goes to by name; null: nowhere. */
  above?: string | null;
  back?(): void;
  /** The page overview is open. */
  open?: boolean;
  overview?(): void;
}

export interface PageTarget {
  /** The page it goes to; null for "follow again". */
  index: number | null;
  label: string;
  /** Lit: it is the page shown (or following is on). */
  on: boolean;
  reason: string | null;
}

const fold = (s: string) => s.normalize('NFKC').trim().toLowerCase();

export function pageTarget(e: { go: 'next' | 'previous' | 'follow' | 'named'; page?: string; label?: string }, nav: PageNav | null): PageTarget {
  const own = (d: string) => e.label ?? d;
  if (e.go === 'follow') {
    const label = own('Follow me');
    if (!nav) return { index: null, label, on: false, reason: 'Only on a screen design' };
    return { index: null, label, on: nav.follows && !nav.paused && !nav.held, reason: nav.follows ? null : 'This design does not follow' };
  }
  if (e.go === 'named') {
    const label = own(e.page ?? 'Page');
    if (!nav) return { index: null, label, on: false, reason: 'Only on a screen design' };
    const named = (k: number) => fold(nav.pages[k]!.name) === fold(e.page ?? '');
    const i = nav.near?.find(named) ?? nav.pages.findIndex((_, k) => named(k));
    return { index: i < 0 ? null : i, label, on: i === nav.current && i >= 0, reason: i < 0 ? `No page "${e.page}"` : null };
  }
  const label = own(e.go === 'next' ? 'Next' : 'Previous');
  if (!nav) return { index: null, label, on: false, reason: 'Only on a screen design' };
  const order = nav.order ?? nav.pages.map((_, k) => k);
  const to = order[order.indexOf(nav.current) + (e.go === 'next' ? 1 : -1)];
  return to === undefined ? { index: null, label, on: false, reason: e.go === 'next' ? 'The last page' : 'The first page' } : { index: to, label, on: false, reason: null };
}

/** The face of the `pages` key: the overview of every page, or Back. */
export function pagesTarget(e: { go: 'overview' | 'back'; label?: string }, nav: PageNav | null): PageTarget {
  const label = e.label ?? (e.go === 'back' ? 'Back' : 'All pages');
  const face = (on: boolean, reason: string | null): PageTarget => ({ index: null, label, on, reason });
  if (!nav) return face(false, 'Only on a screen design');
  if (e.go === 'back') return face(false, nav.above ? null : 'Nothing to go back to');
  return face(!!nav.open, null);
}

// ---- Fitting -----------------------------------------------------------------------------------------

export interface KeyFit {
  /** Icon over words, or in a line with them. */
  stack: boolean;
  /** Sizes in CSS px; 0: left out. */
  icon: number;
  label: number;
  word: number;
  sub: number;
  /** The name takes two lines. */
  two?: boolean;
}

/** Room a bold word of `n` characters takes at 1 px. */
const run = (n: number, wide: number, em = 0.7) => n * em * wide;
/** A state is in capitals: wider. */
const CAPS = 0.82;
/** "Last sent: open": small letters, and not as bold. */
const SMALL = 0.62;

/**
 * The parts of a key in a tile of `w` by `h` (inside its padding): the state word larger than the
 * name, the icon as large as the rest leaves. A low tile puts them in one line. The icon goes first,
 * then the note; the name and the state stay, 11 px at least, 9.5 where a word would be cut otherwise.
 */
export function keyFit(i: { w: number; h: number; label: number; word: number; sub: number; icon: boolean; px: number; wide?: number; /** The word is not in capitals. */ small?: boolean; /** Lines of the word (`word` is its longest). */ rows?: number; /** The name's longest word, when it has several. */ longest?: number }): KeyFit {
  const wide = i.wide ?? 1;
  const [w, h] = [Math.max(1, i.w), Math.max(1, i.h)];
  // 11 px where it fits; a narrow tile goes to 9.5 before a word is cut.
  const fit = (n: number, want: number, room: number, em?: number) => (n ? Math.max(9.5, Math.min(Math.max(want, 11), room / run(n, wide, em))) : 0);
  const rows = i.rows ?? 1;
  const lines = (i.label ? 1 : 0) + (i.word ? rows : 0);
  const LH = 1.2;
  const two = !!i.longest && i.longest < i.label && run(i.label, wide) * 11 > w && h >= (lines + 1) * 11 * LH + 2;
  const stack = h >= lines * 9.5 * LH + 2;
  if (!stack) {
    // One line: name, then state.
    const n = i.label + i.word + (i.word ? 1 : 0);
    const px = Math.min(fit(n, i.px, w - (i.icon ? 20 : 0)), h / LH);
    const noIcon = i.icon && run(n, wide) * px > w - px * 1.4;
    const size = Math.max(9, noIcon ? Math.min(fit(n, i.px, w), h / LH) : px);
    return { stack: false, icon: i.icon && !noIcon ? size * 1.2 : 0, label: size, word: i.word ? size : 0, sub: 0 };
  }
  const big = Math.max(i.px, Math.min(w, h) * 0.13);
  let label = fit(two ? i.longest! : i.label, i.word ? big * 0.92 : big * 1.1, w);
  let word = fit(i.word, big * (i.small ? 1.1 : 1.45), w, i.small ? SMALL : CAPS);
  // A note of long words has no place in a very narrow tile: it stays for screen readers.
  let sub = i.sub && w >= 52 ? Math.max(11, Math.min(i.px * 0.8, 15)) : 0;
  const words = () => (label * (two ? 2 : 1) + word * rows) * LH + (sub ? sub * 1.25 * Math.ceil((run(i.sub, wide) * sub) / w) + 2 : 0);
  /** Down to `floor`, never up to it. */
  const shrink = (floor: number) => {
    while (words() > h && (label > floor || word > floor)) {
      label = i.label ? Math.max(Math.min(label, floor), label * 0.94) : 0;
      word = i.word ? Math.max(Math.min(word, floor), word * 0.94) : 0;
    }
  };
  shrink(11);
  // The note goes before the name and the state get small.
  if (words() > h + 0.5) sub = 0;
  shrink(9.5);
  const left = h - words() - 6;
  let icon = i.icon ? Math.min(left, w * 0.5, Math.max(big * 2.4, h * 0.34)) : 0;
  if (icon < 15) icon = 0;
  const r = (x: number) => Math.round(x * 10) / 10;
  return { stack: true, icon: r(icon), label: r(label), word: r(word), sub: r(sub), ...(two ? { two } : {}) };
}

/**
 * "Last sent: open" in a tile: whole at 11 px, else on two lines, else "Sent: open", else "Open?". Never
 * cut, and never as if it were so. `len`: its longest line.
 */
function sentFit(word: string, w: number, h: number, wide: number): { text: string; len: number; rows: number } {
  const state = word.slice(SENT_WORDS.length);
  const one = (text: string) => ({ text, len: text.length, rows: 1 });
  const roomy = (s: string, px: number) => run(s.length, wide, SMALL) * px <= w;
  if (w < 2 || roomy(word, 11)) return one(word);
  // The name over it, and its own two lines.
  if (h >= 3 * 11 * 1.2 + 2 && roomy(state, 11)) {
    for (const head of [SENT_WORDS, SENT_SHORT]) if (roomy(head.trim(), 11)) return { text: `${head.trim()}\n${state}`, len: Math.max(head.trim().length, state.length), rows: 2 };
  }
  if (roomy(SENT_SHORT + state, 9.5)) return one(SENT_SHORT + state);
  return one(`${state[0]!.toUpperCase()}${state.slice(1)}?`);
}

export interface KeyWords {
  /** The name drawn: the key's own, or its action's where the line "Press: ..." is not drawn. */
  label: string;
  /** The state's word drawn: "Last sent: open" takes two lines or fewer words where it has no room. */
  word: string;
  /** The line under it; left out (for screen readers) where `fit.sub` is 0. */
  sub: string;
  /** The key's own label gave way to the action's name. */
  swapped: boolean;
  fit: KeyFit;
}

/**
 * What a key's face says in a tile of `w` by `h`. A key whose label says something else than its action
 * (`press`, from `pressLine`) always shows the action: in the line "Press: ...", whole, or, in a tile
 * too small for it and while an `answer` ("Sending...", "Hold to switch off") takes the line, as the
 * name itself. So no size and no moment leaves only the misleading label. A `note` (a caution, "Asks
 * first") gives way to the line.
 */
export function keyWords(i: { w: number; h: number; label: string; word: string; press: string; answer?: string; note?: string; icon: boolean; px: number; wide?: number; /** Sizes the name as if it were this text. */ like?: string }): KeyWords {
  const answer = i.answer ?? '';
  const other = answer || (i.note ?? '');
  const longest = (s: string) => Math.max(...s.split(' ').map((x) => x.length));
  const small = i.word.startsWith(SENT_WORDS);
  const sent = small ? sentFit(i.word, i.w, i.h, i.wide ?? 1) : { text: i.word, len: i.word.length, rows: 1 };
  const word = sent.text;
  const fit = (label: string, sub: string) => keyFit({ w: i.w, h: i.h, label: label.length, word: sent.len, sub: sub.length, icon: i.icon, px: i.px, wide: i.wide, longest: longest(label), small, rows: sent.rows });
  if (!i.press) {
    const f = fit(i.like ?? i.label, other);
    // Where a press leads is only for where there is room: never at the cost of the state's own word.
    if (isLead(other) && word) {
      const bare = fit(i.like ?? i.label, '');
      if (f.word < bare.word * 0.8) return { label: i.label, word, sub: other, swapped: false, fit: bare };
    }
    return { label: i.label, word, sub: other, swapped: false, fit: f };
  }
  if (!answer) {
    const f = fit(i.like ?? i.label, i.press);
    if (f.sub && run(longest(i.press), i.wide ?? 1) * f.sub <= i.w) return { label: i.label, word, sub: i.press, swapped: false, fit: f };
  }
  const real = i.press.slice(PRESS.length);
  return { label: real, word, sub: other, swapped: true, fit: fit(real, other) };
}

/** What sizes a wheel's slice: the longer of its label and, where that says something else, its action's name (`keyWords` may draw either). */
export function sliceName(label: string, real: string): { label: string; must: boolean } {
  const must = pressLine(label, real) !== '';
  return { label: must && real.length > label.length ? real : label, must };
}

/** Columns and rows for `n` equal tiles in `w` by `h`: the split whose tiles are widest for their height without being slivers. */
export function gridFor(n: number, w: number, h: number): { cols: number; rows: number } {
  let best = { cols: n, rows: 1, score: -1 };
  for (let cols = 1; cols <= n; cols++) {
    const rows = Math.ceil(n / cols);
    const [cw, ch] = [w / cols, h / rows];
    // Words are wide: a tile counts for its height and for half its width; a half-filled last row costs a little.
    const score = Math.min(cw / 1.9, ch) * (1 - 0.04 * (cols * rows - n));
    if (score > best.score + 1e-6) best = { cols, rows, score };
  }
  return { cols: best.cols, rows: best.rows };
}
