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
 * - `needs`: activities (`context`) and seats (`seat`, optional) from fixed lists, unknown words
 *   left out; no activity, no need. `seat` came without a version step: an older build drops the
 *   key as unknown and shows the panel from every seat;
 * - from an import (the default), dangerous actions are removed unless `keepDangerous`; every
 *   button is listed with its label and its real action (`buttons`).
 *
 * Pure; node tests only (tests/designerpanel.test.ts).
 */
import { wheelHook } from './wheelHook.ts';
import type { FollowPage } from '../followPage.ts';
import { humanName } from '../actionNames.ts';
import { evalRule, ruleSignals, validSignalId, validateRule, type Rule, type RuleScalar, type RuleValues } from './rules.ts';
import { SHAPES, isShape, type Shape } from './screenShape.ts';
import { isEstimated, isPositionSignal } from './values.ts';
import { defOf, isPluginId } from './pluginValues.ts';
import { isPcId } from './pcValues.ts';
import { isServerId } from './serverValues.ts';
import { isIdentitySignal, type SignalDef } from './signals.ts';
import { GUN_SIGNALS } from './guns.ts';
import { RECHARGE_SIGNALS, showsRecharge } from './shieldRecharge.ts';
import { HIT_SIGNALS } from './hitPart.ts';
import { BODY_SIGNALS } from './body.ts';
import { JUMP_SIGNALS, JUMP_STYLES, type JumpStyle } from './jumpView.ts';
import { RADAR_SIGNALS, STRIP_SIGNALS } from './nav.ts';
import { MAX_TIMER_ROWS, TIMERS_SIGNALS } from './timersPart.ts';
import { DAYLIGHT_SIGNALS } from './daylightPart.ts';
import { QT_FLOOR_PC, QT_FLOOR_SIGNALS } from './qtFloorPart.ts';
import { SWITCH_IDS, type SwitchId } from './switchIds.ts';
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

export const ELEMENT_KINDS = ['readout', 'text', 'bar', 'gauge', 'tape', 'compass', 'lamp', 'lamps', 'shield', 'spark', 'timer', 'list', 'button', 'stack', 'frame', 'levels', 'dial', 'steps', 'progress', 'chart', 'banner', 'clock', 'ship', 'toggle', 'selector', 'stepper', 'page', 'guns', 'sounds', 'app_switch', 'map', 'wheel', 'party', 'fleet', 'target', 'help', 'squad', 'nav_strip', 'nav_radar', 'timers', 'daylight', 'body', 'jump_view', 'qt_floor', 'emotes', 'logbook', 'pages', 'wheel_menu'] as const;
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
/** The kinds that show the player's team (team.ts). They bind no signal; a stream source draws them only with its Teammates switch on, a paired device never. */
export const TEAM_KINDS: readonly ElementKind[] = ['party', 'squad', 'fleet', 'target', 'help'];
/** Three sizes of one design (`size` of `party` and `fleet`): two lines a member, one line, a chip. */
export const TEAM_SIZES = ['full', 'compact', 'strip'] as const;
export type TeamSize = (typeof TEAM_SIZES)[number];
/** Members one part shows at most: what the relay client hands on. */
export const MAX_TEAM_ROWS = 12;
/** The kinds with a text size (`size`): those that draw words or figures. */
export const SIZED_KINDS: readonly ElementKind[] = ['readout', 'text', 'bar', 'gauge', 'tape', 'compass', 'lamp', 'lamps', 'shield', 'timer', 'list', 'levels', 'dial', 'steps', 'progress', 'chart', 'banner', 'clock', 'ship', 'guns', 'nav_strip', 'nav_radar', 'timers', 'daylight', 'body', 'jump_view', 'qt_floor', 'app_switch', 'logbook'];
/**
 * The indicators that may have a press of their own (`press`); each lamp of `lamps` has its own instead.
 * An element or lamp stays what it reads: a press is something it also has (docs/plans/specs/cockpit-controls.md).
 */
export const PRESS_KINDS: readonly ElementKind[] = ['readout', 'bar', 'gauge', 'tape', 'compass', 'lamp', 'shield', 'timer', 'levels', 'dial', 'steps', 'progress', 'ship'];
/** Text sizes: the look's own (`m`), or larger for the value a panel is about (fit.ts `SIZE_FACTOR`). */
export const SIZES = ['m', 'l', 'xl'] as const;
export type TextSize = (typeof SIZES)[number];
/** The lists of a `logbook` (logbookPart.ts). */
export const LOG_LISTS = ['steps', 'contracts', 'cooldowns', 'sessions', 'totals'] as const;
export type LogList = (typeof LOG_LISTS)[number];
/** The most rows a `logbook` lists. */
export const MAX_LOG_ROWS = 20;
export const FRAME_EDGES = ['box', 'top', 'bottom', 'left', 'right'] as const;
// Controls (step U7). One press by a person sends one action: a state or a rule only picks which one
// a press would send and what the key shows. Nothing here can press by itself.
export const MAX_STATES = 8;
export const MAX_CHOICES = 8;
/** Slices of a wheel (wheel.ts `WHEEL_MIN`/`WHEEL_MAX`). */
export const MIN_SLICES = 2;
export const MAX_SLICES = 12;
export const KEY_LOOKS = ['on', 'off', 'moving'] as const;
export const PAGE_GOES = ['next', 'previous', 'follow', 'named'] as const;
/** What the `pages` key does. A kind of its own: a build that does not know it keeps its place. */
export const PAGES_GOES = ['overview', 'back'] as const;
// The instruments (step U7): their fixed lists and caps.
export const LEVEL_STYLES = ['nested', 'row', 'columns'] as const;
export const PROGRESS_STYLES = ['ring', 'bar'] as const;
export const CLOCKS = ['local', 'utc', 'session'] as const;
/** The signal of the `session` clock. */
export const SESSION_SIGNAL = 'mission.session.play_time';
export const MAX_LEVELS = 6;
export const MAX_MARKS = 4;
export const MAX_STEPS = 8;
export const MAX_CHART_LINES = 3;
export const MAX_BANNERS = 6;
export const MAX_SHIP_MARKS = 6;
/** Longest message of a banner: it has to be read in a glance. */
export const MAX_BANNER_TEXT = 40;
export const CONTEXTS: readonly FollowPage[] = ['foot', 'ship', 'ground', 'quantum', 'mining', 'salvage'];
/** The seats of `needs.seat`: the keys of `game.mode` for a player in a seat (lib/designer/seat.ts). */
export const SEATS = ['pilot', 'gunner', 'crew'] as const;
export type Seat = (typeof SEATS)[number];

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
  // For controls (step U7), so no icon has to stand for two things.
  'target', 'anchor', 'door-open', 'door-closed', 'lock', 'lock-open', 'radar', 'orbit', 'plane', 'plane-landing', 'lightbulb', 'shield', 'sliders-horizontal', 'activity', 'fuel', 'battery-charging', 'waypoints', 'scan', 'radiation', 'wind', 'thermometer',
  'users', 'hand', 'navigation', 'satellite-dish', 'recycle', 'move-3d', 'compass', 'layers', 'smartphone', 'backpack', 'fan', 'megaphone', 'tower-control', 'focus', 'refresh-cw', 'chevron-left', 'chevron-right', 'minus', 'plus',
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
  'actor.health': 'health',
  'actor.oxygen': 'oxygen',
  'actor.heart_rate': 'heart_rate',
  'actor.body_temperature': 'body_temperature',
};

export type Rect = [number, number, number, number];

export type ToneRule = { tone: Tone } & ({ above: number } | { below: number } | { between: [number, number] } | { is: RuleScalar });

interface Base {
  at: Rect;
  show?: Rule;
  /** SIZED_KINDS only. */
  size?: TextSize;
  /** PRESS_KINDS only. */
  press?: Press;
}

/**
 * What a press on an indicator sends: `tap` one game action, `hold` another, at least one of them.
 * A dangerous action is only ever the `tap`, which is then armed by holding, and has no `hold` beside it.
 */
export interface Press {
  tap?: string;
  hold?: string;
  enabled?: Enabled;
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
  /** Fill outward from the middle (center zero), for signed or balanced readings. */
  bipolar?: boolean;
  /** "Flash on a hit": the part a fall of 3 points or more takes shows red and fades; a hull under 25 % blinks (hitPart.ts). */
  hit?: boolean;
}
export interface GaugeEl extends Base {
  kind: 'gauge';
  signal: string;
  label?: string;
  tones?: ToneRule[];
  sweep?: (typeof GAUGE_SWEEPS)[number];
  /** Fill outward from top center (center zero), e.g. roll or trim arcs. */
  bipolar?: boolean;
  /** "Flash on a hit": the part a fall of 3 points or more takes shows red and fades; a hull under 25 % blinks (hitPart.ts). */
  hit?: boolean;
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
  /** A lamp of a grid only (`lamps`); a ship's marks have none. */
  press?: Press;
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
  /** `false` hides when each face starts to recharge (shieldRecharge.ts); shown otherwise. */
  recharge?: boolean;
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
/** The seat's guns by name with their state (guns.ts): a fixed source, only the row cap and the filling are the file's. */
export interface GunsEl extends Base {
  kind: 'guns';
  rows?: number;
  /** The rows fill the box, evenly spread. */
  fill?: boolean;
}
/** The body figure (body.ts): the parts Game.log last reported injured, a fixed source with no fields of its own. */
export interface BodyEl extends Base {
  kind: 'body';
}
/**
 * A quantum trip as a picture (jumpView.ts), a fixed source: the drive's state and figures. `style`:
 * the portal's shape, `auto` (absent) the look's maker's, else a neutral ring.
 */
export interface JumpViewEl extends Base {
  kind: 'jump_view';
  style?: JumpStyle;
}
/** How high to climb before quantum travel (qtFloorPart.ts), a fixed source with no fields of its own. This PC's own windows only. */
export interface QtFloorEl extends Base {
  kind: 'qt_floor';
}
/** The way to the destination (nav.ts), a fixed source: turn, distance, time and height under a heading scale. */
export interface NavStripEl extends Base {
  kind: 'nav_strip';
  /** Words only, no heading scale: the compact "way to a place". */
  plain?: boolean;
}
/** The destination and the places around the pilot (nav.ts), a fixed source. */
export interface NavRadarEl extends Base {
  kind: 'nav_radar';
}
/** The hangar doors and the started timers (timersPart.ts), a fixed source: `timers.*`. */
export interface TimersEl extends Base {
  kind: 'timers';
  /** Rows at most, the hangars counted. */
  rows?: number;
  /** Only what the player started: the hangars are left out. */
  started?: boolean;
}
/** Light or night at the destination, with the next hours as a bar (daylightPart.ts), a fixed source. */
export interface DaylightEl extends Base {
  kind: 'daylight';
}
export interface ButtonEl extends Base {
  kind: 'button';
  action: string;
  label?: string;
  icon?: IconName;
  state?: string;
  /** What it shows and sends instead while a rule holds, the first that does (8 at most). */
  states?: ButtonState[];
  enabled?: Enabled;
}
/** What a control needs before it can be pressed, and why not in the player's words. */
export interface Enabled {
  when: Rule;
  reason?: string;
}
/** One state of a button: the first whose rule holds shows; its action is what a press then sends. */
export interface ButtonState {
  when: Rule;
  label: string;
  icon?: IconName;
  tone?: Tone;
  /** Lit, quiet (default) or on its way. */
  look?: (typeof KEY_LOOKS)[number];
  /** Absent: the button's own action. */
  action?: string;
}
/** A switch: on while `when` holds; a press sends `off` then, else `on`. */
export interface ToggleEl extends Base {
  kind: 'toggle';
  when: Rule;
  on: string;
  off: string;
  label?: string;
  icon?: IconName;
  enabled?: Enabled;
}
export interface Choice {
  label: string;
  action: string;
  /** This choice is the one in force. */
  when?: Rule;
  icon?: IconName;
}
/** Up to eight choices in one element, the one in force lit, each one action. */
export interface SelectorEl extends Base {
  kind: 'selector';
  items: Choice[];
  label?: string;
  enabled?: Enabled;
}
/** Minus and plus with the value between them: two actions that come as a pair. */
export interface StepperEl extends Base {
  kind: 'stepper';
  minus: string;
  plus: string;
  signal?: string;
  label?: string;
  unit?: string;
  format?: Format;
  enabled?: Enabled;
}
/** Moves between the pages of the design it is on. It sends nothing to the game. */
export interface PageEl extends Base {
  kind: 'page';
  go: (typeof PAGE_GOES)[number];
  /** The page's name, for `named`. */
  page?: string;
  label?: string;
  icon?: IconName;
}
/** Opens the overview of every page of the design it is on, or goes back to the page above. It sends nothing to the game. */
export interface PagesEl extends Base {
  kind: 'pages';
  go: (typeof PAGES_GOES)[number];
  label?: string;
  icon?: IconName;
}
/** How the alerts sound on this PC: On, Critical only, Off (soundMode.ts). It sends nothing to the game. */
export interface SoundsEl extends Base {
  kind: 'sounds';
  label?: string;
}
/** One part of the app on or off (appSwitch.ts). Its name and state come from the app, never from here; it sends nothing to the game, and no rule presses it. */
export interface AppSwitchEl extends Base {
  kind: 'app_switch';
  switch: SwitchId;
  icon?: IconName;
  size?: TextSize;
}
/** The tracked contract's place on StarOrg Lab's map, without its name (contractMap.ts). It sends nothing to the game. */
export interface MapEl extends Base {
  kind: 'map';
  label?: string;
}
/**
 * A radial wheel: 2 to 12 keys round a hub, the first at the top, clockwise (wheel.ts). Each slice
 * is one action, pressed like a selector's choice; `when` lights the slice in force (a state),
 * none for a stateless action (an emote). `label` is written in the hub.
 */
export interface WheelEl extends Base {
  kind: 'wheel';
  items: Choice[];
  label?: string;
  enabled?: Enabled;
}
/**
 * Every emote the game lists, as keys, with pages where they do not fit (emotesPart.ts): the
 * window's own list of game actions, no fields of its own.
 */
export interface EmotesEl extends Base {
  kind: 'emotes';
}
/** Where a slice of a wheel menu goes: the overview, the page above, or (`pages`) every page of the design as slices in its place. */
export const SLICE_GOES = [...PAGES_GOES, 'pages'] as const;
/** A slice that moves between the pages of the design: one by its name, or one of `SLICE_GOES`. */
export type PageSlice = { label: string; icon?: IconName } & ({ page: string } | { go: (typeof SLICE_GOES)[number] });
/** A slice that opens a ring of its own. */
export interface GroupSlice {
  label: string;
  icon?: IconName;
  items: Slice[];
}
export type Slice = Choice | PageSlice | GroupSlice;
/**
 * A wheel whose slices are an action, a page of the design or a further ring (wheelMenu.ts); in a
 * ring below the first the hub goes back. `drag`: a finger may also slide from the hub and let go.
 */
export interface WheelMenuEl extends Base {
  kind: 'wheel_menu';
  items: Slice[];
  label?: string;
  enabled?: Enabled;
  drag?: boolean;
}
/**
 * One list of the player's own log (logbookPart.ts): the steps of the followed contract, the open
 * contracts, the cooldowns, the sessions kept, the totals. It binds no signal: titles and history
 * stay in the windows of the PC, and anywhere else the part says so. No money in any of them.
 */
export interface LogbookEl extends Base {
  kind: 'logbook';
  of: LogList;
  /** Rows at most; as many as fit without it. */
  rows?: number;
}
/** The elements a player presses. */
export type ControlEl = ButtonEl | ToggleEl | SelectorEl | StepperEl | PageEl | SoundsEl | AppSwitchEl | MapEl | WheelEl | WheelMenuEl | EmotesEl | PagesEl;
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
/** One level of a `levels` element: a value with a range. */
export interface LevelItem {
  signal: string;
  label?: string;
  tones?: ToneRule[];
}
/** Two to six levels in one instrument: nested rings, rings side by side, or upright bars. */
export interface LevelsEl extends Base {
  kind: 'levels';
  items: LevelItem[];
  style?: (typeof LEVEL_STYLES)[number];
  /** "Flash on a hit": the part a fall of 3 points or more takes shows red and fades; a hull under 25 % blinks (hitPart.ts). */
  hit?: boolean;
}
/** A limit drawn on a scale: a thick mark, in a tone when it has one. */
export interface Mark {
  at: number;
  tone?: Tone;
}
/** A round instrument: a needle over ticks, limits, and the peak when a signal has it. */
export interface DialEl extends Base {
  kind: 'dial';
  signal: string;
  label?: string;
  unit?: string;
  format?: Format;
  /** The scale's ends; without them the signal's own range, else the usual one of its unit (instruments.ts). */
  min?: number;
  max?: number;
  tones?: ToneRule[];
  marks?: Mark[];
  /** A second number in the same unit, drawn as a hollow pointer (the peak G). */
  peak?: string;
}
export interface Step {
  label: string;
  when: Rule;
  tone?: Tone;
}
/** A row of phases, the first whose rule holds lit; `trail`: those before it are drawn as done. */
export interface StepsEl extends Base {
  kind: 'steps';
  steps: Step[];
  label?: string;
  trail?: boolean;
}
/** A share of a goal with the time left. */
export interface ProgressEl extends Base {
  kind: 'progress';
  signal: string;
  /** What 100 % is: a number, or a signal that has it; a value with a range needs neither. */
  goal?: number;
  goal_signal?: string;
  /** Seconds left, or the moment it ends. */
  time?: string;
  style?: (typeof PROGRESS_STYLES)[number];
  label?: string;
  done_text?: string;
  tones?: ToneRule[];
}
export interface ChartItem {
  signal: string;
  label?: string;
}
/** One to three lines over time on one scale (one unit), with a time axis and limits. */
export interface ChartEl extends Base {
  kind: 'chart';
  items: ChartItem[];
  window_s?: number;
  area?: boolean;
  limits?: Mark[];
}
export interface BannerItem {
  when: Rule;
  text: string;
  note?: string;
  tone?: Tone;
}
/** One large message while its rule holds (the first that does); `calm` otherwise. */
export interface BannerEl extends Base {
  kind: 'banner';
  items: BannerItem[];
  calm?: string;
}
export interface ClockEl extends Base {
  kind: 'clock';
  zone?: (typeof CLOCKS)[number];
  seconds?: boolean;
  label?: string;
}
/** The ship from above: its shield faces, the hull as the ship's fill, warning marks around it. */
export interface ShipEl extends Base {
  kind: 'ship';
  signal: string;
  hull?: string;
  marks?: LampItem[];
}
interface TeamBase extends Omit<Base, 'size' | 'press'> {
  label?: string;
  /** Draw nothing while there is no team, target or call. */
  hide_empty?: boolean;
}
/** Party frames: everyone in the room, the urgent ones first. */
export interface PartyEl extends TeamBase {
  kind: 'party';
  size?: TeamSize;
  max?: number;
  /** Your own row is not listed, only your teammates; the head count still counts you. Absent: listed. */
  hide_me?: boolean;
  /** Rows under their squad's name when the room has squads (docs/plans/specs/relay-squads.md). Absent: on. */
  squads?: boolean;
  /** Your own squad's rows before the others. Absent: on. */
  my_squad_first?: boolean;
  /** Only your own squad's rows. Absent: off. */
  my_squad_only?: boolean;
}
/** The room's ships, the worst hull first. */
export interface FleetEl extends TeamBase {
  kind: 'fleet';
  size?: TeamSize;
  max?: number;
}
/** Your squad in the room: its name and type, who it reports to, its lead, members up and down. */
export interface SquadEl extends TeamBase {
  kind: 'squad';
}
/** The target someone in the room called. */
export interface TargetEl extends TeamBase {
  kind: 'target';
}
/** Who called for help, and the key that calls. The key sends a place name to the room, nothing to the game. */
export interface HelpEl extends TeamBase {
  kind: 'help';
  max?: number;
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

export type Element = LogbookEl | ReadoutEl | TextEl | BarEl | GaugeEl | TapeEl | CompassEl | LampEl | LampsEl | ShieldEl | SparkEl | TimerEl | ListEl | GunsEl | ButtonEl | StackEl | FrameEl | LevelsEl | DialEl | StepsEl | ProgressEl | ChartEl | BannerEl | ClockEl | ShipEl | ToggleEl | SelectorEl | StepperEl | PageEl | PagesEl | WheelMenuEl | SoundsEl | AppSwitchEl | MapEl | WheelEl | PartyEl | FleetEl | TargetEl | HelpEl | SquadEl | NavStripEl | NavRadarEl | TimersEl | DaylightEl | PlaceholderEl | BodyEl | JumpViewEl | QtFloorEl | EmotesEl;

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
  /** Shown only in these activities and, with `seat`, only from these seats; `empty` is said otherwise. */
  needs?: { context: FollowPage[]; seat?: Seat[]; empty?: string };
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
export type SignalUse = ElementKind | 'lamp_item' | 'button_state' | 'level_item' | 'dial_peak' | 'progress_goal' | 'progress_time' | 'chart_item' | 'ship_hull';
export function accepts(kind: SignalUse, def: SignalDef): boolean {
  const k = def.kind;
  switch (kind) {
    case 'readout':
      return true;
    case 'bar':
    case 'gauge':
    case 'level_item':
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
    case 'ship_hull':
      return k.t === 'number' && k.unit === 'ratio';
    case 'dial':
    case 'dial_peak':
      return k.t === 'number';
    case 'progress':
    case 'progress_goal':
      return k.t === 'number' || k.t === 'count';
    case 'shield':
    case 'ship':
      return k.t === 'ratios';
    case 'spark':
    case 'chart_item':
      return def.id in SPARK_SERIES;
    case 'timer':
    case 'progress_time':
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

export type Raw = Record<string, unknown>;

interface ElOpts {
  /** Remove dangerous buttons (an import without "keep"). */
  strip: boolean;
  removed: ButtonEntry[];
  dangerous: readonly string[];
  /** A stored document: keep an unknown element's own fields (`PlaceholderEl.raw`). */
  keepRaw: boolean;
}
/** For the reader of a kind that lives in a file of its own (wheelMenu.ts). */
export type { Ctx, ElOpts };

function obj(v: unknown): Raw | null {
  return v && typeof v === 'object' && !Array.isArray(v) ? (v as Raw) : null;
}

export function own(o: Raw, k: string): unknown {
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
export function issue(ctx: Ctx, i: PanelIssue): void {
  if (ctx.issues.length < MAX_REPORT) ctx.issues.push(i);
  else ctx.over.issues += 1;
}

export function text(o: Raw, key: string, max: number, path: string, ctx: Ctx): string | undefined {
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

export function icon(o: Raw, path: string, ctx: Ctx): IconName | undefined {
  const raw = own(o, 'icon');
  if (raw === undefined) return undefined;
  if (isIcon(raw)) return raw;
  issue(ctx, { path: `${path}.icon`, code: 'bad_icon' });
  return undefined;
}

/** Note a signal id this build lacks or one of identity class: once per place, MAX_REPORT at most. */
function noteSignal(id: string, path: string, ctx: Ctx): SignalDef | undefined {
  const def = defOf(id);
  // A plugin's live value of no installed plugin says so itself; no newer version of the app has it.
  if (!def && !isPluginId(id)) note(ctx, 'newer', `signal:${id}@${path}`, () => ctx.newer.push({ path, what: 'signal', name: id }));
  // `nav.*` is not refused, only hidden until the player shows it (values.ts `neverShown`).
  if (isIdentitySignal(id) && !isPositionSignal(id)) note(ctx, 'identity', `identity:${id}@${path}`, () => ctx.identity.push({ path, signal: id }));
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
function signal(o: Raw, key: string, use: SignalUse, path: string, ctx: Ctx): string | null {
  const raw = own(o, key);
  if (!validSignalId(raw)) {
    issue(ctx, { path: `${path}.${key}`, code: 'bad_signal' });
    return null;
  }
  const def = noteSignal(raw, `${path}.${key}`, ctx);
  if (def && !accepts(use, def)) issue(ctx, { path: `${path}.${key}`, code: 'wrong_kind', detail: raw });
  return raw;
}

export function rule(raw: unknown, path: string, ctx: Ctx): Rule | null {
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

/** An optional signal binding: left out when absent, reported when not an id. */
function optSignal(o: Raw, key: string, use: SignalUse, path: string, ctx: Ctx): string | undefined {
  return own(o, key) === undefined ? undefined : (signal(o, key, use, path, ctx) ?? undefined);
}

/** A capped list of objects: each read by `read`, those it refuses left out; empty is a `bad_value`. */
export function items<T>(o: Raw, key: string, max: number, path: string, ctx: Ctx, read: (o: Raw, path: string) => T | null): T[] {
  const raw = own(o, key);
  const out: T[] = [];
  if (Array.isArray(raw)) {
    for (let i = 0; i < raw.length && i < MAX_SCAN; i++) {
      if (out.length >= max) {
        issue(ctx, { path: `${path}.${key}`, code: 'too_many' });
        break;
      }
      const io = obj(raw[i]);
      if (!io) {
        issue(ctx, { path: `${path}.${key}.${i}`, code: 'bad_value' });
        continue;
      }
      const it = read(io, `${path}.${key}.${i}`);
      if (it) out.push(it);
    }
  }
  return out;
}

/** An action by name; null (element dropped) when it is not one. */
export function actionOf(o: Raw, key: string, path: string, ctx: Ctx): string | null {
  const a = own(o, key);
  if (validActionName(a)) return a;
  issue(ctx, { path: `${path}.${key}`, code: 'bad_action' });
  return null;
}

/** On an import: a dangerous action is listed as removed and what sends it goes. */
export function dangerousGoes(action: string, label: string | undefined, path: string, ctx: Ctx, opts: ElOpts, entry = actionEntry): boolean {
  if (!opts.strip || !opts.dangerous.includes(action)) return false;
  opts.removed.push(entry(action, label, path, opts.dangerous));
  issue(ctx, { path, code: 'dangerous_removed', detail: action });
  return true;
}

/** `enabled`: a rule and a reason; a rule that cannot be read leaves the control never pressable. */
export function enabled(o: Raw, path: string, ctx: Ctx): Enabled | undefined {
  const raw = own(o, 'enabled');
  if (raw === undefined) return undefined;
  const eo = obj(raw);
  const when = eo ? rule(own(eo, 'when'), `${path}.enabled.when`, ctx) : null;
  if (!eo) issue(ctx, { path: `${path}.enabled`, code: 'bad_value' });
  const reason = eo ? text(eo, 'reason', MAX_BANNER_TEXT, `${path}.enabled`, ctx) : undefined;
  if (when) return reason ? { when, reason } : { when };
  // Dropping it would make a guarded control pressable: it stays, held shut by a rule nothing meets.
  return { when: { signal: 'game.running', is: 'never' }, reason: reason ?? 'Its rule cannot be read' };
}

/**
 * An indicator's `press`. What cannot be used is said and left out, and with nothing left there is no
 * press: the indicator itself always stays. A dangerous action is never a `hold`, and leaves none beside it.
 */
function press(o: Raw, kind: ElementKind, path: string, ctx: Ctx, opts: ElOpts): Press | undefined {
  const raw = own(o, 'press');
  if (raw === undefined) return undefined;
  const p = `${path}.press`;
  const po = obj(raw);
  const bad = (key: string, detail?: string) => issue(ctx, { path: key, code: 'bad_value', ...(detail ? { detail } : {}) });
  if (!po) return void bad(p);
  const read = (how: 'tap' | 'hold'): string | undefined => {
    const a = own(po, how);
    if (a === undefined) return undefined;
    if (!validActionName(a)) return void bad(`${p}.${how}`);
    const goes = opts.strip && opts.dangerous.includes(a) && dangerousGoes(a, cleanText(own(o, 'label'), MAX_LABEL)?.text, `${p}.${how}`, ctx, opts, pressEntry(kind, how));
    return goes ? undefined : a;
  };
  const tap = read('tap');
  let hold = read('hold');
  if (hold && (opts.dangerous.includes(hold) || (tap && opts.dangerous.includes(tap)))) {
    bad(`${p}.hold`, opts.dangerous.includes(hold) ? 'a dangerous action can only be the tap, armed by holding' : 'a dangerous tap leaves no hold');
    hold = undefined;
  }
  const on = enabled(po, p, ctx);
  if (tap || hold) return { ...(tap ? { tap } : {}), ...(hold ? { hold } : {}), ...(on ? { enabled: on } : {}) };
  if (own(po, 'tap') === undefined && own(po, 'hold') === undefined) bad(p);
  return undefined;
}

/** Limits on a scale: numbers in the signal's own unit. */
function marks(o: Raw, key: string, path: string, ctx: Ctx): Mark[] | undefined {
  if (own(o, key) === undefined) return undefined;
  const out = items<Mark>(o, key, MAX_MARKS, path, ctx, (m, p) => {
    const v = bounded(m, 'at', -1e9, 1e9, false, p, ctx);
    if (v === undefined) {
      if (own(m, 'at') === undefined) issue(ctx, { path: `${p}.at`, code: 'bad_value' });
      return null;
    }
    const tone = pick(m, 'tone', TONES, p, ctx);
    return tone ? { at: v + 0, tone } : { at: v + 0 };
  });
  return out.length ? out : undefined;
}

export function flag(o: Raw, key: string, path: string, ctx: Ctx): boolean | undefined {
  const raw = own(o, key);
  if (raw === undefined || typeof raw === 'boolean') return raw;
  issue(ctx, { path: `${path}.${key}`, code: 'bad_value' });
  return undefined;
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
  const known = oneOf(kindRaw, ELEMENT_KINDS);
  // A switch of a later version is kept as a kind it does not know is, not lost with the next save.
  const kind = known === 'app_switch' && !oneOf(own(o, 'switch'), SWITCH_IDS) ? null : known;
  if (!kind || (kind === 'wheel_menu' && !wheelHook.code)) {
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
  const presses = PRESS_KINDS.includes(kind) ? press(o, kind, path, ctx, opts) : undefined;
  const base = { at, ...(show ? { show } : {}), ...(textSize ? { size: textSize } : {}), ...(presses ? { press: presses } : {}) };
  const label = () => text(o, 'label', MAX_LABEL, path, ctx);
  const sig = (use: SignalUse) => signal(o, 'signal', use, path, ctx);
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
      const el = set({ kind, ...base, signal: s } as BarEl | GaugeEl, { label: label(), tones: tones(o, path, ctx), bipolar: flag(o, 'bipolar', path, ctx), hit: flag(o, 'hit', path, ctx) });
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
          if (!it) continue;
          const pr = press(io!, 'lamp', `${path}.items.${i}`, ctx, opts);
          items.push(pr ? { ...it, press: pr } : it);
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
      const recharge = own(o, 'recharge');
      return set({ kind, ...base, signal: s } as ShieldEl, { total: typeof total === 'boolean' ? total : undefined, recharge: typeof recharge === 'boolean' ? recharge : undefined });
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
    case 'guns':
      return set({ kind, ...base } as GunsEl, { rows: bounded(o, 'rows', 1, 8, true, path, ctx), fill: flag(o, 'fill', path, ctx) });
    case 'nav_strip':
      return set({ kind, ...base } as NavStripEl, { plain: flag(o, 'plain', path, ctx) });
    case 'nav_radar':
      return set({ kind, ...base } as NavRadarEl, {});
    case 'timers':
      return set({ kind, ...base } as TimersEl, { rows: bounded(o, 'rows', 1, MAX_TIMER_ROWS, true, path, ctx), started: flag(o, 'started', path, ctx) });
    case 'daylight':
      return set({ kind, ...base } as DaylightEl, {});
    case 'body':
      return set({ kind, ...base } as BodyEl, {});
    case 'qt_floor':
      return set({ kind, ...base } as QtFloorEl, {});
    case 'emotes':
      return set({ kind, ...base } as EmotesEl, {});
    case 'logbook':
      return set({ kind, ...base, of: pick(o, 'of', LOG_LISTS, path, ctx) ?? 'steps' } as LogbookEl, { rows: bounded(o, 'rows', 1, MAX_LOG_ROWS, true, path, ctx) });
    case 'jump_view':
      return set({ kind, ...base } as JumpViewEl, { style: pick(o, 'style', JUMP_STYLES, path, ctx) });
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
      if (dangerousGoes(action, el.label, path, ctx, opts)) return null;
      if (own(o, 'states') !== undefined) {
        const states = items<ButtonState>(o, 'states', MAX_STATES, path, ctx, (io, p) => {
          const when = rule(own(io, 'when'), `${p}.when`, ctx);
          const l = text(io, 'label', MAX_LABEL, p, ctx);
          if (!l) issue(ctx, { path: `${p}.label`, code: 'bad_value' });
          const a = own(io, 'action');
          if (a !== undefined && !validActionName(a)) {
            issue(ctx, { path: `${p}.action`, code: 'bad_action' });
            return null;
          }
          if (!when || !l || (a !== undefined && dangerousGoes(a as string, l, p, ctx, opts))) return null;
          return set({ when, label: l } as ButtonState, { icon: icon(io, p, ctx), tone: pick(io, 'tone', TONES, p, ctx), look: pick(io, 'look', KEY_LOOKS, p, ctx), action: a });
        });
        if (states.length) el.states = states;
      }
      return set(el, { enabled: enabled(o, path, ctx) });
    }
    case 'toggle': {
      const when = rule(own(o, 'when'), `${path}.when`, ctx);
      const [on, off] = [actionOf(o, 'on', path, ctx), actionOf(o, 'off', path, ctx)];
      if (!when || !on || !off) return null;
      const el = set({ kind, ...base, when, on, off } as ToggleEl, { label: label(), icon: icon(o, path, ctx), enabled: enabled(o, path, ctx) });
      // Half a switch is no switch: either side dangerous takes the whole.
      if (dangerousGoes(on, el.label, `${path}.on`, ctx, opts) || dangerousGoes(off, el.label, `${path}.off`, ctx, opts)) return null;
      return el;
    }
    case 'selector': {
      const list = items<Choice>(o, 'items', MAX_CHOICES, path, ctx, (io, p) => {
        const l = text(io, 'label', MAX_LABEL, p, ctx);
        if (!l) issue(ctx, { path: `${p}.label`, code: 'bad_value' });
        const a = actionOf(io, 'action', p, ctx);
        const when = own(io, 'when') === undefined ? undefined : rule(own(io, 'when'), `${p}.when`, ctx);
        if (!l || !a || when === null || dangerousGoes(a, l, p, ctx, opts)) return null;
        return set({ label: l, action: a } as Choice, { when, icon: icon(io, p, ctx) });
      });
      if (!list.length) return none(ctx, `${path}.items`);
      return set({ kind, ...base, items: list } as SelectorEl, { label: label(), enabled: enabled(o, path, ctx) });
    }
    case 'wheel': {
      const list = items<Choice>(o, 'items', MAX_SLICES, path, ctx, (io, p) => {
        const l = text(io, 'label', MAX_LABEL, p, ctx);
        if (!l) issue(ctx, { path: `${p}.label`, code: 'bad_value' });
        const a = actionOf(io, 'action', p, ctx);
        const when = own(io, 'when') === undefined ? undefined : rule(own(io, 'when'), `${p}.when`, ctx);
        if (!l || !a || when === null || dangerousGoes(a, l, p, ctx, opts)) return null;
        return set({ label: l, action: a } as Choice, { when, icon: icon(io, p, ctx) });
      });
      if (list.length < MIN_SLICES) return none(ctx, `${path}.items`);
      return set({ kind, ...base, items: list } as WheelEl, { label: label(), enabled: enabled(o, path, ctx) });
    }
    case 'wheel_menu': {
      const m = wheelHook.code!.read(o, path, ctx, opts);
      return m && { ...base, ...m };
    }
    case 'stepper': {
      const [minus, plus] = [actionOf(o, 'minus', path, ctx), actionOf(o, 'plus', path, ctx)];
      if (!minus || !plus) return null;
      const el = set({ kind, ...base, minus, plus } as StepperEl, {
        signal: optSignal(o, 'signal', 'readout', path, ctx),
        label: label(),
        unit: text(o, 'unit', MAX_UNIT, path, ctx),
        format: pick(o, 'format', FORMATS, path, ctx),
        enabled: enabled(o, path, ctx),
      });
      if (dangerousGoes(minus, el.label, `${path}.minus`, ctx, opts) || dangerousGoes(plus, el.label, `${path}.plus`, ctx, opts)) return null;
      return el;
    }
    case 'page': {
      const go = pick(o, 'go', PAGE_GOES, path, ctx);
      const page = text(o, 'page', MAX_NAME, path, ctx);
      if (!go || (go === 'named' && !page)) return none(ctx, `${path}.${go ? 'page' : 'go'}`);
      return set({ kind, ...base, go } as PageEl, { page: go === 'named' ? page : undefined, label: label(), icon: icon(o, path, ctx) });
    }
    case 'pages': {
      const go = pick(o, 'go', PAGES_GOES, path, ctx);
      return go ? set({ kind, ...base, go } as PagesEl, { label: label(), icon: icon(o, path, ctx) }) : none(ctx, `${path}.go`);
    }
    case 'sounds':
      return set({ kind, ...base } as SoundsEl, { label: label() });
    case 'app_switch':
      return set({ kind, ...base, switch: oneOf(own(o, 'switch'), SWITCH_IDS)! } as AppSwitchEl, { icon: icon(o, path, ctx) });
    case 'map':
      return set({ kind, ...base } as MapEl, { label: label() });
    case 'party':
    case 'fleet':
      return set({ kind, ...base } as PartyEl | FleetEl, { size: pick(o, 'size', TEAM_SIZES, path, ctx), max: bounded(o, 'max', 1, MAX_TEAM_ROWS, true, path, ctx), hide_empty: flag(o, 'hide_empty', path, ctx), ...(kind === 'party' ? { hide_me: flag(o, 'hide_me', path, ctx), squads: flag(o, 'squads', path, ctx), my_squad_first: flag(o, 'my_squad_first', path, ctx), my_squad_only: flag(o, 'my_squad_only', path, ctx) } : {}), label: label() });
    case 'target':
    case 'squad':
      return set({ kind, ...base } as TargetEl | SquadEl, { hide_empty: flag(o, 'hide_empty', path, ctx), label: label() });
    case 'help':
      return set({ kind, ...base } as HelpEl, { max: bounded(o, 'max', 1, MAX_TEAM_ROWS, true, path, ctx), hide_empty: flag(o, 'hide_empty', path, ctx), label: label() });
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
    case 'levels': {
      const list = items<LevelItem>(o, 'items', MAX_LEVELS, path, ctx, (io, p) => {
        const s = signal(io, 'signal', 'level_item', p, ctx);
        return s ? set({ signal: s } as LevelItem, { label: text(io, 'label', MAX_LABEL, p, ctx), tones: tones(io, p, ctx) }) : null;
      });
      if (!list.length) return none(ctx, `${path}.items`);
      return set({ kind, ...base, items: list } as LevelsEl, { style: pick(o, 'style', LEVEL_STYLES, path, ctx), hit: flag(o, 'hit', path, ctx) });
    }
    case 'dial': {
      const s = sig('dial');
      if (!s) return null;
      let min = bounded(o, 'min', -1e9, 1e9, false, path, ctx);
      let max = bounded(o, 'max', -1e9, 1e9, false, path, ctx);
      if (min !== undefined && max !== undefined && min >= max) {
        issue(ctx, { path: `${path}.max`, code: 'bad_value' });
        min = max = undefined;
      }
      return set({ kind, ...base, signal: s } as DialEl, {
        label: label(),
        unit: text(o, 'unit', MAX_UNIT, path, ctx),
        format: pick(o, 'format', FORMATS, path, ctx),
        min: min === undefined ? undefined : min + 0,
        max: max === undefined ? undefined : max + 0,
        tones: tones(o, path, ctx),
        marks: marks(o, 'marks', path, ctx),
        peak: optSignal(o, 'peak', 'dial_peak', path, ctx),
      });
    }
    case 'steps': {
      const list = items<Step>(o, 'steps', MAX_STEPS, path, ctx, (io, p) => {
        const t = text(io, 'label', MAX_LABEL, p, ctx);
        const when = rule(own(io, 'when'), `${p}.when`, ctx);
        if (!t && (own(io, 'label') === undefined || own(io, 'label') === '')) issue(ctx, { path: `${p}.label`, code: 'bad_value' });
        return t && when ? set({ label: t, when } as Step, { tone: pick(io, 'tone', TONES, p, ctx) }) : null;
      });
      if (list.length < 2) return none(ctx, `${path}.steps`);
      return set({ kind, ...base, steps: list } as StepsEl, { label: label(), trail: flag(o, 'trail', path, ctx) });
    }
    case 'progress': {
      const s = sig('progress');
      if (!s) return null;
      const goal = bounded(o, 'goal', 0, 1e9, false, path, ctx);
      if (goal === 0) issue(ctx, { path: `${path}.goal`, code: 'bad_value' });
      return set({ kind, ...base, signal: s } as ProgressEl, {
        goal: goal || undefined,
        goal_signal: optSignal(o, 'goal_signal', 'progress_goal', path, ctx),
        time: optSignal(o, 'time', 'progress_time', path, ctx),
        style: pick(o, 'style', PROGRESS_STYLES, path, ctx),
        label: label(),
        done_text: text(o, 'done_text', MAX_LABEL, path, ctx),
        tones: tones(o, path, ctx),
      });
    }
    case 'chart': {
      let unit: string | null = null;
      const list = items<ChartItem>(o, 'items', MAX_CHART_LINES, path, ctx, (io, p) => {
        const s = signal(io, 'signal', 'chart_item', p, ctx);
        if (!s) return null;
        // One scale: a line in another unit would have to lie about its height.
        const k = defOf(s)?.kind;
        const u = k?.t === 'number' ? k.unit : null;
        if (u !== null && unit !== null && u !== unit) issue(ctx, { path: `${p}.signal`, code: 'wrong_kind', detail: s });
        unit ??= u;
        return set({ signal: s } as ChartItem, { label: text(io, 'label', MAX_LABEL, p, ctx) });
      });
      if (!list.length) return none(ctx, `${path}.items`);
      return set({ kind, ...base, items: list } as ChartEl, { window_s: bounded(o, 'window_s', 30, 3600, true, path, ctx), area: flag(o, 'area', path, ctx), limits: marks(o, 'limits', path, ctx) });
    }
    case 'banner': {
      const list = items<BannerItem>(o, 'items', MAX_BANNERS, path, ctx, (io, p) => {
        const t = text(io, 'text', MAX_BANNER_TEXT, p, ctx);
        const when = rule(own(io, 'when'), `${p}.when`, ctx);
        if (!t && (own(io, 'text') === undefined || own(io, 'text') === '')) issue(ctx, { path: `${p}.text`, code: 'bad_value' });
        return t && when ? set({ when, text: t } as BannerItem, { note: text(io, 'note', MAX_BANNER_TEXT, p, ctx), tone: pick(io, 'tone', TONES, p, ctx) }) : null;
      });
      if (!list.length) return none(ctx, `${path}.items`);
      return set({ kind, ...base, items: list } as BannerEl, { calm: text(o, 'calm', MAX_BANNER_TEXT, path, ctx) });
    }
    case 'clock':
      return set({ kind, ...base } as ClockEl, { zone: pick(o, 'zone', CLOCKS, path, ctx), seconds: flag(o, 'seconds', path, ctx), label: label() });
    case 'ship': {
      const s = sig('ship');
      if (!s) return null;
      const list = own(o, 'marks') === undefined ? [] : items<LampItem>(o, 'marks', MAX_SHIP_MARKS, path, ctx, (io, p) => lampItem(io, p, ctx));
      return set({ kind, ...base, signal: s } as ShipEl, { hull: optSignal(o, 'hull', 'ship_hull', path, ctx), marks: list.length ? list : undefined });
    }
  }
}

/** An element without the parts it is made of: said, and left out. */
function none(ctx: Ctx, path: string): null {
  issue(ctx, { path, code: 'bad_value' });
  return null;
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
    // Seats as contexts: known words in their fixed order, the others left out; a seat alone (no activity) is no need.
    const seats = Array.isArray(own(needs, 'seat')) ? (own(needs, 'seat') as unknown[]) : [];
    const seat = SEATS.filter((x) => seats.includes(x));
    const empty = text(needs, 'empty', MAX_NAME, 'needs', ctx);
    if (context.length) panel.needs = { context, ...(seat.length ? { seat } : {}), ...(empty ? { empty } : {}) };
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

export function actionEntry(action: string, label: string | undefined, path: string, dangerous: readonly string[]): ButtonEntry {
  const actionName = humanName(action);
  return { path, action, actionName, label: label ?? actionName, relabelled: isRelabelled(label, action), dangerous: dangerous.includes(action) };
}

/** The same for an indicator's press: its own name (its kind without one) and how it is pressed. Without a name it claims nothing. */
const pressEntry = (kind: string, how: 'tap' | 'hold') => (action: string, label: string | undefined, path: string, dangerous: readonly string[]): ButtonEntry => ({
  ...actionEntry(action, label, path, dangerous),
  label: `${label ?? kind[0]!.toUpperCase() + kind.slice(1)}: ${how}`,
});

/** Whether a `ButtonEntry`'s path is an indicator's press: a dangerous one is held to arm there, a button asks. */
export const isPressPath = (path: string): boolean => /\.press\.(tap|hold)$/.test(path);

/** Every press on an element: its own, or its lamps', each with its path. */
export function pressesOf(e: Element, path = ''): { press: Press; label?: string; path: string }[] {
  if (e.kind === 'lamps') return e.items.flatMap((x, i) => (x.press ? [{ press: x.press, label: x.label, path: `${path}.items.${i}.press` }] : []));
  if (!('press' in e) || !e.press) return [];
  return [{ press: e.press, label: 'label' in e ? e.label : undefined, path: `${path}.press` }];
}

/** Every action one element can send, each with what the key shows then: a state cannot hide one. */
export function actionsOf(e: Element, path = '', dangerous: readonly string[] = DANGEROUS_ACTIONS): ButtonEntry[] {
  const at = (action: string, label: string | undefined, p: string) => actionEntry(action, label, p, dangerous);
  switch (e.kind) {
    case 'button':
      return [at(e.action, e.label, path), ...(e.states ?? []).map((s, i) => at(s.action ?? e.action, s.label, `${path}.states.${i}`))];
    case 'toggle':
      return [at(e.on, e.label && `${e.label}: on`, `${path}.on`), at(e.off, e.label && `${e.label}: off`, `${path}.off`)];
    case 'selector':
    case 'wheel':
      return e.items.map((c, i) => at(c.action, c.label, `${path}.items.${i}`));
    case 'wheel_menu':
      return wheelHook.code!.actions(e, path, dangerous);
    case 'stepper':
      return [at(e.minus, `${e.label ?? ''} \u2212`.trim(), `${path}.minus`), at(e.plus, `${e.label ?? ''} +`.trim(), `${path}.plus`)];
    default:
      return pressesOf(e, path).flatMap((x) => (['tap', 'hold'] as const).flatMap((how) => (x.press[how] ? [pressEntry(e.kind === 'lamps' ? 'lamp' : e.kind, how)(x.press[how], x.label, `${x.path}.${how}`, dangerous)] : [])));
  }
}

/** Every part of every arrangement, those in the cases of a stack too. */
export function partsOf(panel: Panel): Element[] {
  const out: Element[] = [];
  for (const [els, root] of arrangements(panel)) walk(els, root, (e) => out.push(e));
  return out;
}

/** Every button of every arrangement: what it shows beside the action it really presses. */
export function buttonsOf(panel: Panel, opts: { dangerous?: readonly string[] } = {}): ButtonEntry[] {
  const dangerous = opts.dangerous ?? DANGEROUS_ACTIONS;
  const out: ButtonEntry[] = [];
  for (const [els, root] of arrangements(panel)) walk(els, root, (e, p) => {
    out.push(...actionsOf(e, p, dangerous));
  });
  return out;
}

/** Only messages: banners, or stacks whose every case (and its else) is banners or nothing. */
function onlyBanners(els: readonly Element[]): boolean {
  return els.every((e) => e.kind === 'banner' || (e.kind === 'stack' && e.cases.every((c) => onlyBanners(c.elements)) && onlyBanners(e.else ?? [])));
}

/** A message line: messages alone, a stack of them included (builtins `warnings`). */
export function isMessageLine(p: Pick<Panel, 'elements'>): boolean {
  return p.elements.length > 0 && onlyBanners(p.elements);
}

/** Only this PC's own values (pcValues.ts), as figures or words. */
function onlyPcWords(els: readonly Element[]): boolean {
  return els.every((e) => (e.kind === 'readout' && isPcId(e.signal)) || (e.kind === 'stack' && e.cases.every((c) => onlyPcWords(c.elements)) && onlyPcWords(e.else ?? [])));
}

/**
 * Drawn without its title and plate: page keys alone, or a message line or team parts (they have their
 * own plates) given no title, or a line of this PC's own values one row high given none (the place
 * beside the warning line) or with app switches in it (a header row): a head would take the whole row.
 */
export function isBare(p: Pick<Panel, 'elements' | 'title'> & Partial<Pick<Panel, 'size'>>): boolean {
  if (!p.elements.length) return false;
  if (!p.title && p.size?.default[1] === 1 && (onlyPcWords(p.elements) || p.elements.some((e) => e.kind === 'app_switch'))) return true;
  return p.elements.every((e) => e.kind === 'page' || e.kind === 'pages') || (!p.title && (isMessageLine(p) || p.elements.every((e) => TEAM_KINDS.includes(e.kind as ElementKind))));
}

/**
 * A panel that shows nothing but this PC's own values (`pc.*`: place, destination, climb height; the logbook), in
 * every arrangement: where they are never sent it would be a tile of "Not shown here". The server
 * the player is on is not among them: its part keeps its place there and says so.
 */
export function isPcOnly(p: Panel): boolean {
  const only = (els: readonly Element[]): boolean => els.every((e) => e.kind === 'qt_floor' || e.kind === 'logbook' || (e.kind === 'readout' && isPcId(e.signal) && !isServerId(e.signal)) || (e.kind === 'stack' && [...e.cases.map((c) => c.elements), e.else ?? []].every(only)));
  return arrangements(p).every(([els]) => els.length > 0 && only(els));
}

/** Every signal id the panel reads (bindings, button states, rules), once each, in order of first use. */
export function signalsOf(panel: Panel): string[] {
  const out: string[] = [];
  const add = (id: string | undefined) => {
    if (id && !out.includes(id)) out.push(id);
  };
  for (const [els] of arrangements(panel)) walk(els, '', (e) => {
    if ('show' in e && e.show) ruleSignals(e.show).forEach(add);
    for (const x of pressesOf(e)) if (x.press.enabled) ruleSignals(x.press.enabled.when).forEach(add);
    switch (e.kind) {
      case 'button':
        add(e.state);
        e.states?.forEach((x) => ruleSignals(x.when).forEach(add));
        if (e.enabled) ruleSignals(e.enabled.when).forEach(add);
        break;
      case 'toggle':
        ruleSignals(e.when).forEach(add);
        if (e.enabled) ruleSignals(e.enabled.when).forEach(add);
        break;
      case 'selector':
      case 'wheel':
        e.items.forEach((x) => x.when && ruleSignals(x.when).forEach(add));
        if (e.enabled) ruleSignals(e.enabled.when).forEach(add);
        break;
      case 'wheel_menu':
        wheelHook.code!.rules(e).forEach((r) => ruleSignals(r).forEach(add));
        break;
      case 'stepper':
        add(e.signal);
        if (e.enabled) ruleSignals(e.enabled.when).forEach(add);
        break;
      case 'page':
      case 'pages':
      case 'sounds':
      case 'app_switch':
      case 'map':
      case 'emotes':
      case 'logbook':
        break;
      case 'lamps':
        e.items.forEach((i) => add(i.signal));
        break;
      case 'stack':
        e.cases.forEach((c) => ruleSignals(c.when).forEach(add));
        break;
      case 'levels':
      case 'chart':
        e.items.forEach((i) => add(i.signal));
        if (e.kind === 'levels' && e.hit) HIT_SIGNALS.forEach(add);
        break;
      case 'steps':
        e.steps.forEach((x) => ruleSignals(x.when).forEach(add));
        break;
      case 'guns':
        GUN_SIGNALS.forEach(add);
        break;
      case 'shield':
        add(e.signal);
        if (showsRecharge(e)) RECHARGE_SIGNALS.forEach(add);
        break;
      case 'nav_strip':
        STRIP_SIGNALS.forEach(add);
        break;
      case 'nav_radar':
        RADAR_SIGNALS.forEach(add);
        break;
      case 'timers':
        TIMERS_SIGNALS.forEach(add);
        break;
      case 'daylight':
        DAYLIGHT_SIGNALS.forEach(add);
        break;
      case 'body':
        BODY_SIGNALS.forEach(add);
        break;
      case 'jump_view':
        JUMP_SIGNALS.forEach(add);
        break;
      case 'qt_floor':
        [...QT_FLOOR_SIGNALS, ...QT_FLOOR_PC].forEach(add);
        break;
      case 'banner':
        e.items.forEach((x) => ruleSignals(x.when).forEach(add));
        break;
      case 'clock':
        if (e.zone === 'session') add(SESSION_SIGNAL);
        break;
      case 'dial':
        add(e.signal);
        add(e.peak);
        break;
      case 'progress':
        [e.signal, e.goal_signal, e.time].forEach(add);
        break;
      case 'ship':
        add(e.signal);
        add(e.hull);
        e.marks?.forEach((m) => add(m.signal));
        break;
      case 'text':
      case 'frame':
      case 'party':
      case 'fleet':
      case 'target':
      case 'help':
      case 'squad':
      case 'placeholder':
        break;
      case 'bar':
      case 'gauge':
        add(e.signal);
        if (e.hit) HIT_SIGNALS.forEach(add);
        break;
      default:
        add(e.signal);
    }
  });
  // An estimated figure is marked "≈" by the quality (values.ts `readSignal`): a device or the game
  // overlay serves only what a panel reads (panel_overlay.rs `reads_bound` does the same).
  if (out.some(isEstimated)) add('nav.quality');
  return out;
}

/** The panel has a team part: a stream overlay asks about teammates only then. */
export function hasTeamPart(p: Panel | null): boolean {
  let n = 0;
  if (p) for (const els of [p.elements, ...Object.values(p.shapes ?? {}).map((x) => x!.elements)]) walk(els, '', (e) => (TEAM_KINDS as readonly string[]).includes(e.kind) && n++);
  return n > 0;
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
