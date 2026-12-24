/**
 * The panel document of the panel designer (docs/plans/specs/v2-panel-designer.md 3, 3.1, 4, 6):
 * a panel is data, elements bound to signals on the panel's own 24 by 24 inner grid. No code,
 * no markup, no URL, no file.
 *
 * `parsePanel` never trusts its input. It rebuilds the document from named fields only:
 *
 * - unknown keys are dropped; formats, tones, roles, alignments and variants come from fixed lists;
 * - caps: 48 elements an arrangement (nested ones count), name and title 40 characters, labels
 *   24, `text` 120, element nesting 3 levels, 8 cases a stack, 16 lamps, 16 `map` entries,
 *   8 `tones`;
 * - `at` is `[x, y, w, h]`, whole numbers on the 24 by 24 inner grid (inside its stack for a
 *   stack's children); an element that overlaps an earlier one of the same list is dropped;
 * - icons by an allowlist of the bundled set; actions by the rule of `trigger::valid_action_name`;
 *   signal ids by the catalogue's id grammar;
 * - text is plain (lib/designer/text.ts `cleanText`, shared with looks and rules): NFKC, format,
 *   control, filler and lone surrogate characters removed, combining runs capped, spaces
 *   collapsed, then cut to the cap;
 * - size: callers apply the file caps before parsing (256 KB a file, 512 KB inflated; cockpit
 *   8.2); `textLength` (the JSON text's length, when the caller has it) refuses a document over
 *   `PANEL_MAX_TEXT` before anything is read;
 * - an element kind this build does not know is kept as a `placeholder` (its place only) and an
 *   unknown signal id is kept as written; both are listed in `newer` ("needs a newer version");
 * - identity-class bindings (`identity.*`, the mission texts) are listed in `identity`;
 * - from an import (the default), dangerous actions are removed unless `keepDangerous`; every
 *   button is listed with its label and its real action (`buttons`).
 *
 * Pure; node tests only (tests/designerpanel.test.ts).
 */
import type { FollowPage } from '../followPage.ts';
import { humanName } from '../telemetry.ts';
import { evalRule, ruleSignals, validSignalId, validateRule, type Rule, type RuleScalar, type RuleValues } from './rules.ts';
import { SHAPES, isShape, type Shape } from './shapes.ts';
import { isIdentitySignal, signalDef, type SignalDef } from './signals.ts';
import { cleanText } from './text.ts';

export const PANEL_FORMAT = 'starorg-codex-panel';
export const PANEL_VERSION = 1;
/** The inner grid, cells each way. */
export const PANEL_GRID = 24;
/** Page grid columns (cockpit 4.2); a panel's `size` is in page cells. */
export const PAGE_COLS = 24;
export const PAGE_MAX_ROWS = 24;

export const MAX_ELEMENTS = 48;
export const MAX_NAME = 40;
export const MAX_LABEL = 24;
export const MAX_TEXT = 120;
export const MAX_UNIT = 12;
export const MAX_DEPTH = 3;
export const MAX_CASES = 8;
export const MAX_LAMPS = 16;
export const MAX_MAP = 16;
export const MAX_TONES = 8;
/** Raw entries looked at in one list (elements, tones, cases, shapes) before the rest is ignored. */
const MAX_SCAN = 1000;
/** Entries kept in each of `issues`, `newer` and `identity`; one more entry then says how many went. */
export const MAX_REPORT = 200;
/** Longest JSON text of one panel document (the file cap of cockpit 8.2). */
export const PANEL_MAX_TEXT = 256 * 1024;

export const ELEMENT_KINDS = ['readout', 'text', 'bar', 'gauge', 'tape', 'compass', 'lamp', 'lamps', 'shield', 'spark', 'timer', 'list', 'button', 'stack', 'frame'] as const;
export type ElementKind = (typeof ELEMENT_KINDS)[number];

export const FORMATS = ['int', '1dp', 'percent', 'distance', 'speed', 'heading', 'duration', 'clock', 'credits_delta', 'text'] as const;
export type Format = (typeof FORMATS)[number];
export const TONES = ['ok', 'warn', 'danger', 'dim'] as const;
export type Tone = (typeof TONES)[number];
export const ALIGNS = ['start', 'center', 'end'] as const;
export type Align = (typeof ALIGNS)[number];
export const TEXT_ROLES = ['title', 'label', 'note'] as const;
export type TextRole = (typeof TEXT_ROLES)[number];
export const BAR_DIRS = ['right', 'up'] as const;
export const GAUGE_SWEEPS = [180, 240, 270] as const;
/** The kinds with a text size (`size`): those that draw words or figures. */
export const SIZED_KINDS: readonly ElementKind[] = ['readout', 'text', 'bar', 'gauge', 'tape', 'compass', 'lamp', 'lamps', 'shield', 'timer', 'list'];
/** Text sizes: the look's own (`m`), or larger for the value a panel is about (fit.ts `SIZE_FACTOR`). */
export const SIZES = ['m', 'l', 'xl'] as const;
export type TextSize = (typeof SIZES)[number];
export const FRAME_EDGES = ['box', 'top', 'bottom', 'left', 'right'] as const;
export const CONTEXTS: readonly FollowPage[] = ['foot', 'ship', 'ground', 'quantum', 'mining', 'salvage'];

/**
 * Icons a panel may name: a subset of the Lucide icons the app already bundles (file names under
 * `@lucide/svelte/icons/`). A file cannot bring an icon.
 */
export const ICONS = [
  'alarm-clock', 'arrow-down', 'arrow-left', 'arrow-right', 'arrow-up', 'bell', 'bell-off', 'bomb', 'circle-alert', 'circle-check',
  'circle-dot', 'circle-x', 'clock', 'cpu', 'crosshair', 'droplets', 'eye', 'eye-off', 'flag', 'flashlight', 'gauge', 'gem', 'globe',
  'hammer', 'hard-hat', 'heart', 'info', 'life-buoy', 'locate-fixed', 'map', 'map-pin', 'package', 'pickaxe', 'plug', 'power', 'radio',
  'rocket', 'scan-search', 'shield-alert', 'shield-check', 'sparkles', 'star', 'swords', 'timer', 'triangle-alert', 'unplug',
  'volume-2', 'volume-x', 'wrench', 'zap',
] as const;
export type IconName = (typeof ICONS)[number];

/**
 * Actions the gate refuses without a confirmation (Rust `trigger::DANGEROUS`; the test reads
 * trigger.rs). The game's own list at run time (`telemetry_actions.dangerous`) may be passed instead.
 */
export const DANGEROUS_ACTIONS: readonly string[] = [
  'v_self_destruct',
  'v_eject',
  'v_emergency_exit',
  'v_power_set_off',
  'v_power_toggle',
  'v_power_set_thrusters_off',
  'v_power_toggle_thrusters',
  'v_toggle_qdrive_engagement',
  'v_jettison_volatile_cargo',
];

/** History series a `spark` may draw: signal id to the history key (`TelemetrySeries`). */
export const SPARK_SERIES: Readonly<Record<string, string>> = {
  'ship.speed': 'speed',
  'ship.vertical_speed': 'vsi',
  'ship.g': 'g',
  'ship.hull': 'hull',
  'ship.shield': 'shield',
  'ship.fuel.hydrogen': 'hydrogen_fuel',
  'ship.fuel.quantum': 'quantum_fuel',
  'ship.boost': 'boost',
};

export type Rect = [number, number, number, number];

export type ToneRule = { tone: Tone } & ({ above: number } | { below: number } | { between: [number, number] } | { is: RuleScalar });

interface Base {
  at: Rect;
  show?: Rule;
  /** SIZED_KINDS only. */
  size?: TextSize;
}

export interface ReadoutEl extends Base {
  kind: 'readout';
  signal: string;
  format?: Format;
  unit?: string;
  label?: string;
  icon?: IconName;
  map?: Record<string, string>;
  tones?: ToneRule[];
  align?: Align;
}
export interface TextEl extends Base {
  kind: 'text';
  text: string;
  role?: TextRole;
  align?: Align;
}
export interface BarEl extends Base {
  kind: 'bar';
  signal: string;
  label?: string;
  tones?: ToneRule[];
  dir?: (typeof BAR_DIRS)[number];
}
export interface GaugeEl extends Base {
  kind: 'gauge';
  signal: string;
  label?: string;
  tones?: ToneRule[];
  sweep?: (typeof GAUGE_SWEEPS)[number];
}
export interface TapeEl extends Base {
  kind: 'tape';
  signal: string;
  step?: number;
  span?: number;
}
export interface CompassEl extends Base {
  kind: 'compass';
  signal: string;
}
export interface LampItem {
  signal: string;
  label?: string;
  icon?: IconName;
  map?: Record<string, string>;
}
export interface LampEl extends Base, LampItem {
  kind: 'lamp';
}
export interface LampsEl extends Base {
  kind: 'lamps';
  items: LampItem[];
  columns?: number;
}
export interface ShieldEl extends Base {
  kind: 'shield';
  signal: string;
  /** Also show the total. */
  total?: boolean;
}
export interface SparkEl extends Base {
  kind: 'spark';
  signal: string;
  window_s?: number;
}
export interface TimerEl extends Base {
  kind: 'timer';
  signal: string;
  label?: string;
  done_text?: string;
}
export interface ListEl extends Base {
  kind: 'list';
  signal: string;
  rows?: number;
}
export interface ButtonEl extends Base {
  kind: 'button';
  action: string;
  label?: string;
  icon?: IconName;
  state?: string;
}
export interface StackCase {
  when: Rule;
  elements: Element[];
}
export interface StackEl extends Base {
  kind: 'stack';
  cases: StackCase[];
  else?: Element[];
}
export interface FrameEl extends Base {
  kind: 'frame';
  edge?: (typeof FRAME_EDGES)[number];
}
/** An element kind this build does not know: its place only, drawn as "needs a newer version". */
export interface PlaceholderEl {
  kind: 'placeholder';
  at: Rect;
  wanted: string;
  /**
   * The element as the user's own file has it (stored documents only, never an import): written
   * back unchanged by `toStored`, so a newer build's element survives an older build saving the
   * panel. Never drawn and never read by this build.
   */
  raw?: Record<string, unknown>;
}

export type Element = ReadoutEl | TextEl | BarEl | GaugeEl | TapeEl | CompassEl | LampEl | LampsEl | ShieldEl | SparkEl | TimerEl | ListEl | ButtonEl | StackEl | FrameEl | PlaceholderEl;

export interface PanelSize {
  default: [number, number];
  min: [number, number];
  max: [number, number];
}

export interface Panel {
  format: typeof PANEL_FORMAT;
  version: typeof PANEL_VERSION;
  name: string;
  title?: string;
  size: PanelSize;
  needs?: { context: FollowPage[]; empty?: string };
  elements: Element[];
  /** Inner arrangements by the panel tile's own shape (5.4); `elements` is the default. */
  shapes?: Partial<Record<Shape, { elements: Element[] }>>;
}

export type IssueCode =
  | 'bad_at'
  | 'overlap'
  | 'too_many'
  | 'too_deep'
  | 'bad_rule'
  | 'bad_signal'
  | 'wrong_kind'
  | 'bad_icon'
  | 'bad_action'
  | 'bad_value'
  | 'text_cut'
  | 'dangerous_removed'
  | 'bad_size';

export interface PanelIssue {
  path: string;
  code: IssueCode;
  detail?: string;
}

/** Something this build cannot draw: an element kind or a signal id it does not know. */
export interface NewerItem {
  path: string;
  /** `more`: the list was cut at MAX_REPORT; `count` say how many entries went. */
  what: 'kind' | 'signal' | 'more';
  name: string;
  count?: number;
}

export interface ButtonEntry {
  path: string;
  /** The real action, always shown in an import preview. */
  action: string;
  /** The action's own name in plain words. */
  actionName: string;
  /** What the button shows: its label, else the action's own name. */
  label: string;
  /** The label differs from the action's own name: mark it in the preview. */
  relabelled: boolean;
  dangerous: boolean;
}

export type PanelParse =
  | {
      ok: true;
      panel: Panel;
      issues: PanelIssue[];
      newer: NewerItem[];
      /** Identity-class signals bound or read anywhere, by name. */
      identity: { path: string; signal: string; count?: number }[];
      /** Dangerous buttons removed from an import. */
      removed: ButtonEntry[];
    }
  | { ok: false; error: string; newer: boolean };

export interface ParseOpts {
  /** `import` (default) removes dangerous buttons unless `keepDangerous`; `stored` keeps them. */
  source?: 'import' | 'stored';
  keepDangerous?: boolean;
  /** The dangerous list to apply; default `DANGEROUS_ACTIONS`. */
  dangerous?: readonly string[];
  /** The length of the JSON text the document came from: over PANEL_MAX_TEXT it is refused unread. */
  textLength?: number;
}

// ---- Text ---------------------------------------------------------------------------------------

export { cleanText };

/** The game's action names with a capital, one by one (`trigger::MIXED_CASE`). */
export const MIXED_CASE_ACTIONS: readonly string[] = ['toggleEquipHelmet'];

/** The rule `trigger::valid_action_name` applies in Rust: `^[a-z0-9_]{1,64}$`, or one of `MIXED_CASE_ACTIONS`. */
export function validActionName(s: unknown): s is string {
  return typeof s === 'string' && (/^[a-z0-9_]{1,64}$/.test(s) || MIXED_CASE_ACTIONS.includes(s));
}

export function isIcon(v: unknown): v is IconName {
  return typeof v === 'string' && (ICONS as readonly string[]).includes(v);
}

// ---- Signal kinds per element ---------------------------------------------------------------------

const TAPE_UNITS = ['deg', 'm', 'm/s'];

/** Whether an element kind can draw a signal of this catalogue entry (3.1 "Signal types"). */
export function accepts(kind: ElementKind | 'lamp_item' | 'button_state', def: SignalDef): boolean {
  const k = def.kind;
  switch (kind) {
    case 'readout':
      return true;
    case 'bar':
    case 'gauge':
      return k.t === 'number' && k.min !== null && k.max !== null;
    case 'tape':
      return k.t === 'number' && TAPE_UNITS.includes(k.unit);
    case 'compass':
      return k.t === 'number' && k.unit === 'deg';
    case 'lamp':
    case 'lamp_item':
      return k.t === 'state' || k.t === 'bool' || k.t === 'alert_level';
    case 'button_state':
      return k.t === 'state' || k.t === 'bool';
    case 'shield':
      return k.t === 'ratios';
    case 'spark':
      return def.id in SPARK_SERIES;
    case 'timer':
      return k.t === 'time_ms' || (k.t === 'number' && k.unit === 's');
    case 'list':
      return k.t === 'pulse' || k.t === 'alert_pulse' || k.t === 'text';
    default:
      return false;
  }
}

// ---- Parsing --------------------------------------------------------------------------------------

interface Ctx {
  issues: PanelIssue[];
  newer: NewerItem[];
  identity: { path: string; signal: string; count?: number }[];
  /** `what:name@path` of every newer / identity entry kept, so each is listed once. */
  listed: Set<string>;
  /** Entries that did not fit under MAX_REPORT. */
  over: { issues: number; newer: number; identity: number };
  /** Elements accepted in the current arrangement. */
  count: number;
  full: boolean;
}

type Raw = Record<string, unknown>;

interface ElOpts {
  /** Remove dangerous buttons (an import without "keep"). */
  strip: boolean;
  removed: ButtonEntry[];
  dangerous: readonly string[];
  /** A stored document: keep an unknown element's own fields (`PlaceholderEl.raw`). */
  keepRaw: boolean;
}

function obj(v: unknown): Raw | null {
  return v && typeof v === 'object' && !Array.isArray(v) ? (v as Raw) : null;
}

function own(o: Raw, k: string): unknown {
  return Object.prototype.hasOwnProperty.call(o, k) ? o[k] : undefined;
}

function oneOf<T extends string | number>(v: unknown, list: readonly T[]): T | undefined {
  return (list as readonly unknown[]).includes(v) ? (v as T) : undefined;
}

function wholeIn(v: unknown, lo: number, hi: number): number | undefined {
  return typeof v === 'number' && Number.isInteger(v) && v >= lo && v <= hi ? v : undefined;
}

function numIn(v: unknown, lo: number, hi: number): number | undefined {
  return typeof v === 'number' && Number.isFinite(v) && v >= lo && v <= hi ? v : undefined;
}

function rect(v: unknown, within: Rect): Rect | null {
  if (!Array.isArray(v) || v.length !== 4 || !v.every((n) => typeof n === 'number' && Number.isInteger(n))) return null;
  const [x, y, w, h] = v as number[];
  if (w! < 1 || h! < 1) return null;
  const [bx, by, bw, bh] = within;
  if (x! < bx || y! < by || x! + w! > bx + bw || y! + h! > by + bh) return null;
  // -0 is 0 (a round trip through JSON would change it).
  return [x! + 0, y! + 0, w! + 0, h! + 0];
}

function overlaps(a: Rect, b: Rect): boolean {
  return a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3];
}

const at = (path: string, key: string) => (path ? `${path}.${key}` : key);

/** An issue, while fewer than MAX_REPORT are listed. */
function issue(ctx: Ctx, i: PanelIssue): void {
  if (ctx.issues.length < MAX_REPORT) ctx.issues.push(i);
  else ctx.over.issues += 1;
}

function text(o: Raw, key: string, max: number, path: string, ctx: Ctx): string | undefined {
  const raw = own(o, key);
  if (raw === undefined) return undefined;
  const t = cleanText(raw, max);
  if (!t) {
    if (raw !== '') issue(ctx, { path: at(path, key), code: 'bad_value' });
    return undefined;
  }
  if (t.cut) issue(ctx, { path: at(path, key), code: 'text_cut' });
  return t.text;
}

function pick<T extends string | number>(o: Raw, key: string, list: readonly T[], path: string, ctx: Ctx): T | undefined {
  const raw = own(o, key);
  if (raw === undefined) return undefined;
  const v = oneOf(raw, list);
  if (v === undefined) issue(ctx, { path: `${path}.${key}`, code: 'bad_value' });
  return v;
}

function bounded(o: Raw, key: string, lo: number, hi: number, whole: boolean, path: string, ctx: Ctx): number | undefined {
  const raw = own(o, key);
  if (raw === undefined) return undefined;
  const v = whole ? wholeIn(raw, lo, hi) : numIn(raw, lo, hi);
  if (v === undefined) issue(ctx, { path: `${path}.${key}`, code: 'bad_value' });
  return v;
}

function icon(o: Raw, path: string, ctx: Ctx): IconName | undefined {
  const raw = own(o, 'icon');
  if (raw === undefined) return undefined;
  if (isIcon(raw)) return raw;
  issue(ctx, { path: `${path}.icon`, code: 'bad_icon' });
  return undefined;
}

/** Note a signal id this build lacks or one of identity class: once per place, MAX_REPORT at most. */
function noteSignal(id: string, path: string, ctx: Ctx): SignalDef | undefined {
  const def = signalDef(id);
  if (!def) note(ctx, 'newer', `signal:${id}@${path}`, () => ctx.newer.push({ path, what: 'signal', name: id }));
  if (isIdentitySignal(id)) note(ctx, 'identity', `identity:${id}@${path}`, () => ctx.identity.push({ path, signal: id }));
  return def;
}

function note(ctx: Ctx, list: 'newer' | 'identity', key: string, add: () => void): void {
  if (ctx.listed.has(key)) return;
  if (ctx[list].length >= MAX_REPORT) {
    ctx.over[list] += 1;
    return;
  }
  ctx.listed.add(key);
  add();
}

/** A required signal binding; null (element dropped) when it is not an id. */
function signal(o: Raw, key: string, use: Parameters<typeof accepts>[0], path: string, ctx: Ctx): string | null {
  const raw = own(o, key);
  if (!validSignalId(raw)) {
    issue(ctx, { path: `${path}.${key}`, code: 'bad_signal' });
    return null;
  }
  const def = noteSignal(raw, `${path}.${key}`, ctx);
  if (def && !accepts(use, def)) issue(ctx, { path: `${path}.${key}`, code: 'wrong_kind', detail: raw });
  return raw;
}

function rule(raw: unknown, path: string, ctx: Ctx): Rule | null {
  const r = validateRule(raw);
  if (!r.ok) {
    issue(ctx, { path, code: 'bad_rule', detail: r.error });
    return null;
  }
  for (const id of ruleSignals(r.rule)) noteSignal(id, path, ctx);
  return r.rule;
}

function map(o: Raw, path: string, ctx: Ctx): Record<string, string> | undefined {
  const raw = own(o, 'map');
  if (raw === undefined) return undefined;
  const m = obj(raw);
  if (!m) {
    issue(ctx, { path: `${path}.map`, code: 'bad_value' });
    return undefined;
  }
  const out: Record<string, string> = {};
  let n = 0;
  for (const k of Object.keys(m)) {
    if (n >= MAX_MAP) {
      issue(ctx, { path: `${path}.map`, code: 'too_many' });
      break;
    }
    // Keys are state keys: short and plain; never a name every object has (`__proto__`,
    // `constructor`, `toString`...), so a lookup can never reach an inherited member.
    if (Object.hasOwn(Object.prototype, k) || k === '__proto__' || k.length > 64 || cleanText(k, 64)?.text !== k) continue;
    const t = cleanText(m[k], MAX_LABEL);
    if (!t) continue;
    out[k] = t.text;
    n += 1;
  }
  return n ? out : undefined;
}

function tones(o: Raw, path: string, ctx: Ctx): ToneRule[] | undefined {
  const raw = own(o, 'tones');
  if (raw === undefined) return undefined;
  if (!Array.isArray(raw)) {
    issue(ctx, { path: `${path}.tones`, code: 'bad_value' });
    return undefined;
  }
  const out: ToneRule[] = [];
  for (let i = 0; i < raw.length && i < MAX_SCAN; i++) {
    if (out.length >= MAX_TONES) {
      issue(ctx, { path: `${path}.tones`, code: 'too_many' });
      break;
    }
    const t = obj(raw[i]);
    const tone = t ? oneOf(own(t, 'tone'), TONES) : undefined;
    const ops = t ? ['above', 'below', 'between', 'is'].filter((k) => own(t, k) !== undefined) : [];
    // Each tone is a rule leaf on the element's own signal; the leaf check is the rule's.
    const leaf = t && tone && ops.length === 1 ? validateRule({ signal: 'x.x', [ops[0]!]: own(t, ops[0]!) }) : null;
    if (!tone || !leaf || !leaf.ok) {
      issue(ctx, { path: `${path}.tones.${i}`, code: 'bad_value' });
      continue;
    }
    const { signal: _s, ...op } = leaf.rule as Raw;
    out.push({ tone, ...op } as ToneRule);
  }
  return out.length ? out : undefined;
}

function lampItem(o: Raw, path: string, ctx: Ctx): LampItem | null {
  const s = signal(o, 'signal', 'lamp_item', path, ctx);
  if (!s) return null;
  const item: LampItem = { signal: s };
  const label = text(o, 'label', MAX_LABEL, path, ctx);
  if (label) item.label = label;
  const ic = icon(o, path, ctx);
  if (ic) item.icon = ic;
  const m = map(o, path, ctx);
  if (m) item.map = m;
  return item;
}

function element(v: unknown, path: string, within: Rect, depth: number, ctx: Ctx, opts: ElOpts): Element | null {
  const o = obj(v);
  if (!o) {
    issue(ctx, { path, code: 'bad_value' });
    return null;
  }
  const at = rect(own(o, 'at'), within);
  if (!at) {
    issue(ctx, { path: `${path}.at`, code: 'bad_at' });
    return null;
  }
  const kindRaw = own(o, 'kind');
  const kind = oneOf(kindRaw, ELEMENT_KINDS);
  if (!kind) {
    const wanted = typeof kindRaw === 'string' && /^[a-z][a-z0-9_]{0,31}$/.test(kindRaw) ? kindRaw : '?';
    note(ctx, 'newer', `kind:${wanted}@${path}`, () => ctx.newer.push({ path, what: 'kind', name: wanted }));
    if (opts.keepRaw && wanted !== '?' && wanted !== 'placeholder') {
      // JSON-safe by origin (the file was JSON); copied so the stored document shares nothing.
      const raw = JSON.parse(JSON.stringify(o)) as Record<string, unknown>;
      return { kind: 'placeholder', at, wanted, raw };
    }
    return { kind: 'placeholder', at, wanted };
  }
  let show: Rule | undefined;
  if (own(o, 'show') !== undefined) {
    const r = rule(own(o, 'show'), `${path}.show`, ctx);
    if (!r) return null;
    show = r;
  }
  const textSize = SIZED_KINDS.includes(kind) ? pick(o, 'size', SIZES, path, ctx) : undefined;
  const base = { at, ...(show ? { show } : {}), ...(textSize ? { size: textSize } : {}) };
  const label = () => text(o, 'label', MAX_LABEL, path, ctx);
  const sig = (use: Parameters<typeof accepts>[0]) => signal(o, 'signal', use, path, ctx);
  const set = <T extends object>(el: T, extra: Record<string, unknown>): T => {
    for (const [k, val] of Object.entries(extra)) if (val !== undefined) (el as Raw)[k] = val;
    return el;
  };
  switch (kind) {
    case 'readout': {
      const s = sig('readout');
      if (!s) return null;
      return set({ kind, ...base, signal: s } as ReadoutEl, {
        format: pick(o, 'format', FORMATS, path, ctx),
        unit: text(o, 'unit', MAX_UNIT, path, ctx),
        label: label(),
        icon: icon(o, path, ctx),
        map: map(o, path, ctx),
        tones: tones(o, path, ctx),
        align: pick(o, 'align', ALIGNS, path, ctx),
      });
    }
    case 'text': {
      const t = text(o, 'text', MAX_TEXT, path, ctx);
      if (!t) {
        // `text` already said why a value it was given is bad; a missing or empty one is said here.
        const raw = own(o, 'text');
        if (raw === undefined || raw === '') issue(ctx, { path: `${path}.text`, code: 'bad_value' });
        return null;
      }
      return set({ kind, ...base, text: t } as TextEl, { role: pick(o, 'role', TEXT_ROLES, path, ctx), align: pick(o, 'align', ALIGNS, path, ctx) });
    }
    case 'bar':
    case 'gauge': {
      const s = sig(kind);
      if (!s) return null;
      const el = set({ kind, ...base, signal: s } as BarEl | GaugeEl, { label: label(), tones: tones(o, path, ctx) });
      if (kind === 'bar') return set(el, { dir: pick(o, 'dir', BAR_DIRS, path, ctx) });
      return set(el, { sweep: pick(o, 'sweep', GAUGE_SWEEPS, path, ctx) });
    }
    case 'tape': {
      const s = sig('tape');
      if (!s) return null;
      return set({ kind, ...base, signal: s } as TapeEl, { step: bounded(o, 'step', 0.1, 10_000, false, path, ctx), span: bounded(o, 'span', 1, 100_000, false, path, ctx) });
    }
    case 'compass': {
      const s = sig('compass');
      return s ? { kind, ...base, signal: s } : null;
    }
    case 'lamp': {
      const item = lampItem(o, path, ctx);
      return item ? { kind, ...base, ...item } : null;
    }
    case 'lamps': {
      const raw = own(o, 'items');
      const items: LampItem[] = [];
      if (Array.isArray(raw)) {
        for (let i = 0; i < raw.length && i < MAX_SCAN; i++) {
          if (items.length >= MAX_LAMPS) {
            issue(ctx, { path: `${path}.items`, code: 'too_many' });
            break;
          }
          const io = obj(raw[i]);
          const it = io ? lampItem(io, `${path}.items.${i}`, ctx) : null;
          if (it) items.push(it);
        }
      }
      if (!items.length) {
        issue(ctx, { path: `${path}.items`, code: 'bad_value' });
        return null;
      }
      return set({ kind, ...base, items } as LampsEl, { columns: bounded(o, 'columns', 1, 8, true, path, ctx) });
    }
    case 'shield': {
      const s = sig('shield');
      if (!s) return null;
      const total = own(o, 'total');
      return set({ kind, ...base, signal: s } as ShieldEl, { total: typeof total === 'boolean' ? total : undefined });
    }
    case 'spark': {
      const s = sig('spark');
      if (!s) return null;
      return set({ kind, ...base, signal: s } as SparkEl, { window_s: bounded(o, 'window_s', 10, 3600, true, path, ctx) });
    }
    case 'timer': {
      const s = sig('timer');
      if (!s) return null;
      return set({ kind, ...base, signal: s } as TimerEl, { label: label(), done_text: text(o, 'done_text', MAX_LABEL, path, ctx) });
    }
    case 'list': {
      const s = sig('list');
      if (!s) return null;
      return set({ kind, ...base, signal: s } as ListEl, { rows: bounded(o, 'rows', 1, 12, true, path, ctx) });
    }
    case 'button': {
      const action = own(o, 'action');
      if (!validActionName(action)) {
        issue(ctx, { path: `${path}.action`, code: 'bad_action' });
        return null;
      }
      const el = set({ kind, ...base, action } as ButtonEl, { label: label(), icon: icon(o, path, ctx) });
      if (own(o, 'state') !== undefined) {
        const st = signal(o, 'state', 'button_state', path, ctx);
        if (st) el.state = st;
      }
      if (opts.strip && opts.dangerous.includes(action)) {
        opts.removed.push(buttonEntry(el, path, opts.dangerous));
        issue(ctx, { path, code: 'dangerous_removed', detail: action });
        return null;
      }
      return el;
    }
    case 'stack': {
      if (depth >= MAX_DEPTH) {
        issue(ctx, { path, code: 'too_deep' });
        return null;
      }
      const raw = own(o, 'cases');
      const cases: StackCase[] = [];
      if (Array.isArray(raw)) {
        for (let i = 0; i < raw.length && i < MAX_SCAN && !ctx.full; i++) {
          if (cases.length >= MAX_CASES) {
            issue(ctx, { path: `${path}.cases`, code: 'too_many' });
            break;
          }
          const c = obj(raw[i]);
          const cp = `${path}.cases.${i}`;
          const when = c ? rule(own(c, 'when'), `${cp}.when`, ctx) : null;
          if (!c || !when) {
            if (!c) issue(ctx, { path: cp, code: 'bad_value' });
            continue;
          }
          cases.push({ when, elements: list(own(c, 'elements'), `${cp}.elements`, at, depth + 1, ctx, opts) });
        }
      }
      if (!cases.length) {
        issue(ctx, { path: `${path}.cases`, code: 'bad_value' });
        return null;
      }
      const el: StackEl = { kind, ...base, cases };
      if (own(o, 'else') !== undefined) el.else = list(own(o, 'else'), `${path}.else`, at, depth + 1, ctx, opts);
      return el;
    }
    case 'frame':
      return set({ kind, ...base } as FrameEl, { edge: pick(o, 'edge', FRAME_EDGES, path, ctx) });
  }
}

function list(v: unknown, path: string, within: Rect, depth: number, ctx: Ctx, opts: ElOpts): Element[] {
  const out: Element[] = [];
  if (!Array.isArray(v)) {
    if (v !== undefined) issue(ctx, { path, code: 'bad_value' });
    return out;
  }
  for (let i = 0; i < v.length; i++) {
    if (ctx.full || i >= MAX_SCAN) {
      issue(ctx, { path, code: 'too_many', detail: `${v.length - i} not read` });
      break;
    }
    // Reserve the element's own slot before its children are read, so nesting counts too.
    ctx.count += 1;
    if (ctx.count > MAX_ELEMENTS) {
      ctx.count -= 1;
      ctx.full = true;
      issue(ctx, { path, code: 'too_many', detail: `${v.length - i} not read` });
      break;
    }
    const before = ctx.count;
    const mark = { newer: ctx.newer.length, identity: ctx.identity.length };
    const el = element(v[i], `${path}.${i}`, within, depth, ctx, opts);
    const overlap = !!el && out.some((p) => overlaps(p.at, el.at));
    if (overlap) issue(ctx, { path: `${path}.${i}`, code: 'overlap' });
    if (!el || overlap) {
      // Dropped: its slot and its children's go back, and what it noted is no longer in the output.
      ctx.count = before - 1;
      ctx.full = false;
      for (const n of ctx.newer.splice(mark.newer)) ctx.listed.delete(`${n.what}:${n.name}@${n.path}`);
      for (const n of ctx.identity.splice(mark.identity)) ctx.listed.delete(`identity:${n.signal}@${n.path}`);
      continue;
    }
    out.push(el);
  }
  return out;
}

function pair(v: unknown, hiW: number, hiH: number): [number, number] | null {
  if (!Array.isArray(v) || v.length !== 2) return null;
  const w = wholeIn(v[0], 1, hiW);
  const h = wholeIn(v[1], 1, hiH);
  return w !== undefined && h !== undefined ? [w, h] : null;
}

const SIZE_FALLBACK: PanelSize = { default: [8, 6], min: [4, 3], max: [24, 12] };

function size(v: unknown, ctx: Ctx): PanelSize {
  const o = obj(v);
  const d = o ? pair(own(o, 'default'), PAGE_COLS, PAGE_MAX_ROWS) : null;
  if (!d) {
    issue(ctx, { path: 'size', code: 'bad_size' });
    return structuredClone(SIZE_FALLBACK);
  }
  const min = pair(own(o!, 'min'), PAGE_COLS, PAGE_MAX_ROWS) ?? d;
  const max = pair(own(o!, 'max'), PAGE_COLS, PAGE_MAX_ROWS) ?? d;
  // min <= default <= max on each axis; a range that leaves out its own default is widened to it.
  const out: PanelSize = {
    default: [d[0], d[1]],
    min: [Math.min(min[0], d[0]), Math.min(min[1], d[1])],
    max: [Math.max(max[0], d[0]), Math.max(max[1], d[1])],
  };
  if (out.min[0] !== min[0] || out.min[1] !== min[1] || out.max[0] !== max[0] || out.max[1] !== max[1]) issue(ctx, { path: 'size', code: 'bad_size' });
  return out;
}

const MIGRATIONS: Readonly<Record<number, (o: Raw) => Raw>> = {
  // version n -> n + 1. None yet: version 1 is the first.
};

/** The raw document moved to the current version, or why not ("made by a newer version"). */
export function migratePanel(v: unknown): { ok: true; doc: Raw } | { ok: false; error: string; newer: boolean } {
  const o = obj(v);
  if (!o) return { ok: false, error: 'not a panel', newer: false };
  if (own(o, 'format') !== PANEL_FORMAT) return { ok: false, error: 'not a panel', newer: false };
  let version = own(o, 'version');
  if (typeof version !== 'number' || !Number.isInteger(version) || version < 1) return { ok: false, error: 'no version', newer: false };
  if (version > PANEL_VERSION) return { ok: false, error: 'made by a newer version', newer: true };
  let doc = o;
  while ((version as number) < PANEL_VERSION) {
    const step = MIGRATIONS[version as number];
    if (!step) return { ok: false, error: `no migration from version ${version}`, newer: false };
    doc = step(doc);
    version = (version as number) + 1;
  }
  return { ok: true, doc };
}

/** A panel document rebuilt from untrusted input; see the module comment. */
export function parsePanel(v: unknown, opts: ParseOpts = {}): PanelParse {
  if (typeof opts.textLength === 'number' && opts.textLength > PANEL_MAX_TEXT) return { ok: false, error: `larger than ${PANEL_MAX_TEXT / 1024} KB`, newer: false };
  const m = migratePanel(v);
  if (!m.ok) return m;
  const o = m.doc;
  const ctx: Ctx = { issues: [], newer: [], identity: [], listed: new Set(), over: { issues: 0, newer: 0, identity: 0 }, count: 0, full: false };
  const removed: ButtonEntry[] = [];
  const dangerous = opts.dangerous ?? DANGEROUS_ACTIONS;
  const eopts = { strip: (opts.source ?? 'import') === 'import' && !opts.keepDangerous, removed, dangerous, keepRaw: opts.source === 'stored' };
  const rawName = own(o, 'name');
  const name = cleanText(rawName, MAX_NAME);
  if (name?.cut) issue(ctx, { path: 'name', code: 'text_cut' });
  if (!name && rawName !== undefined) issue(ctx, { path: 'name', code: 'bad_value' });
  const panel: Panel = {
    format: PANEL_FORMAT,
    version: PANEL_VERSION,
    name: name?.text ?? 'Panel',
    size: size(own(o, 'size'), ctx),
    elements: [],
  };
  const title = text(o, 'title', MAX_NAME, '', ctx);
  if (title) panel.title = title;
  const needs = obj(own(o, 'needs'));
  if (needs) {
    const ctxs = Array.isArray(own(needs, 'context')) ? (own(needs, 'context') as unknown[]) : [];
    const context = CONTEXTS.filter((c) => ctxs.includes(c));
    const empty = text(needs, 'empty', MAX_NAME, 'needs', ctx);
    if (context.length) panel.needs = empty ? { context, empty } : { context };
  }
  const grid: Rect = [0, 0, PANEL_GRID, PANEL_GRID];
  panel.elements = list(own(o, 'elements'), 'elements', grid, 1, ctx, eopts);
  const shapes = obj(own(o, 'shapes'));
  if (shapes) {
    const out: Partial<Record<Shape, { elements: Element[] }>> = {};
    for (const s of SHAPES) {
      const so = obj(own(shapes, s));
      if (!so) continue;
      ctx.count = 0;
      ctx.full = false;
      out[s] = { elements: list(own(so, 'elements'), `shapes.${s}.elements`, grid, 1, ctx, eopts) };
    }
    // Unknown shape names: the first few are reported, by a cleaned name (never the raw key).
    let unknown = 0;
    for (const k of Object.keys(shapes).slice(0, MAX_SCAN)) {
      if (isShape(k)) continue;
      if (unknown++ < 4) issue(ctx, { path: `shapes.${cleanText(k, 16)?.text.replace(/[^A-Za-z0-9_-]/g, '_') ?? '?'}`, code: 'bad_value' });
    }
    if (unknown > 4) issue(ctx, { path: 'shapes', code: 'bad_value', detail: `${unknown - 4} more unknown shapes` });
    if (Object.keys(out).length) panel.shapes = out;
  }
  // Fix field order for a stable round trip.
  const ordered: Panel = { format: panel.format, version: panel.version, name: panel.name, ...(panel.title ? { title: panel.title } : {}), size: panel.size, ...(panel.needs ? { needs: panel.needs } : {}), elements: panel.elements, ...(panel.shapes ? { shapes: panel.shapes } : {}) };
  if (ctx.over.issues) ctx.issues.push({ path: '', code: 'too_many', detail: `${ctx.over.issues} more issues` });
  if (ctx.over.newer) ctx.newer.push({ path: '', what: 'more', name: '', count: ctx.over.newer });
  if (ctx.over.identity) ctx.identity.push({ path: '', signal: '', count: ctx.over.identity });
  return { ok: true, panel: ordered, issues: ctx.issues, newer: ctx.newer, identity: ctx.identity, removed };
}

// ---- Reading a panel ------------------------------------------------------------------------------

/** Every element of a list, nested ones included, with its path. */
export function walk(elements: readonly Element[], path: string, fn: (e: Element, path: string) => void): void {
  elements.forEach((e, i) => {
    const p = `${path}.${i}`;
    fn(e, p);
    if (e.kind === 'stack') {
      e.cases.forEach((c, j) => walk(c.elements, `${p}.cases.${j}.elements`, fn));
      if (e.else) walk(e.else, `${p}.else`, fn);
    }
  });
}

function arrangements(panel: Panel): [Element[], string][] {
  const out: [Element[], string][] = [[panel.elements, 'elements']];
  for (const s of SHAPES) {
    const a = panel.shapes?.[s];
    if (a) out.push([a.elements, `shapes.${s}.elements`]);
  }
  return out;
}

/** Words compared as the same: NFKC, lower case, white space, punctuation and `_` left out. */
const norm = (s: string) => s.normalize('NFKC').toLowerCase().replace(/[\s\p{P}_]+/gu, '');

/** Whether a button's label says something other than its action (its own name or its id). */
export function isRelabelled(label: string | undefined, action: string): boolean {
  if (!label) return false;
  const l = norm(label);
  const name = humanName(action);
  // "Emote: Wave" may be shown as "Wave": the group's word left out says nothing else.
  return l !== norm(name) && l !== norm(name.slice(name.indexOf(': ') + 1)) && l !== norm(action);
}

function buttonEntry(b: ButtonEl, path: string, dangerous: readonly string[]): ButtonEntry {
  const actionName = humanName(b.action);
  const label = b.label ?? actionName;
  const relabelled = isRelabelled(b.label, b.action);
  return { path, action: b.action, actionName, label, relabelled, dangerous: dangerous.includes(b.action) };
}

/** Every button of every arrangement: what it shows beside the action it really presses. */
export function buttonsOf(panel: Panel, opts: { dangerous?: readonly string[] } = {}): ButtonEntry[] {
  const dangerous = opts.dangerous ?? DANGEROUS_ACTIONS;
  const out: ButtonEntry[] = [];
  for (const [els, root] of arrangements(panel)) walk(els, root, (e, p) => {
    if (e.kind === 'button') out.push(buttonEntry(e, p, dangerous));
  });
  return out;
}

/** Every signal id the panel reads (bindings, button states, rules), once each, in order of first use. */
export function signalsOf(panel: Panel): string[] {
  const out: string[] = [];
  const add = (id: string | undefined) => {
    if (id && !out.includes(id)) out.push(id);
  };
  for (const [els] of arrangements(panel)) walk(els, '', (e) => {
    if ('show' in e && e.show) ruleSignals(e.show).forEach(add);
    switch (e.kind) {
      case 'button':
        add(e.state);
        break;
      case 'lamps':
        e.items.forEach((i) => add(i.signal));
        break;
      case 'stack':
        e.cases.forEach((c) => ruleSignals(c.when).forEach(add));
        break;
      case 'text':
      case 'frame':
      case 'placeholder':
        break;
      default:
        add(e.signal);
    }
  });
  return out;
}

/** An element to draw now: stacks resolved, hidden ones left out (their space stays empty). */
export type DrawElement = Exclude<Element, StackEl>;

/**
 * The elements to draw for these values, in order: the arrangement for `shape` (or the default),
 * `show` rules applied, each stack replaced by the elements of its first case that holds (else
 * its `else`). A pure function of the values.
 */
export function elementsFor(panel: Panel, values: RuleValues, shape?: Shape): DrawElement[] {
  const out: DrawElement[] = [];
  const visit = (els: readonly Element[]) => {
    for (const e of els) {
      if ('show' in e && e.show && !evalRule(e.show, values)) continue;
      if (e.kind === 'stack') {
        const c = e.cases.find((x) => evalRule(x.when, values));
        visit(c ? c.elements : (e.else ?? []));
      } else out.push(e);
    }
  };
  visit((shape && panel.shapes?.[shape]?.elements) || panel.elements);
  return out;
}

/**
 * A panel as written to a file: each element this build does not know goes back under its own
 * kind name. `keepRaw` (the user's own layouts file) writes its original fields back too, with
 * the place it has now; without it (a shared file) only its kind and place.
 */
export function toStored(panel: Panel, keepRaw = true): Panel {
  const fix = (els: readonly Element[]): Element[] =>
    els.map((e) => {
      if (e.kind === 'placeholder') return (keepRaw && e.raw ? { ...e.raw, kind: e.wanted, at: e.at } : { kind: e.wanted, at: e.at }) as unknown as Element;
      if (e.kind === 'stack') return { ...e, cases: e.cases.map((c) => ({ ...c, elements: fix(c.elements) })), ...(e.else ? { else: fix(e.else) } : {}) };
      return e;
    });
  const out: Panel = { ...panel, elements: fix(panel.elements) };
  if (panel.shapes) out.shapes = Object.fromEntries(Object.entries(panel.shapes).map(([k, v]) => [k, { elements: fix(v!.elements) }]));
  return out;
}
