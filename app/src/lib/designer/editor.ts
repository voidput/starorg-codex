/**
 * The panel editor's model (docs/plans/specs/v2-panel-designer.md 5.1): every change the editor
 * makes to a panel document, as pure functions from one panel to the next, so the component only
 * wires events and the undo history (history.ts) keeps whole documents.
 *
 * - A **layer** is one list of elements being edited: an arrangement (`default`, the panel's own
 *   `elements`, or one screen shape's `shapes.<shape>.elements`), or one case (or the `else`) of a
 *   stack in it. Its elements sit inside `within` (the whole 24 by 24 inner grid, or the stack's
 *   place). The editor enters stacks one level deep (a stack inside a stack is left to files).
 * - Moving and resizing go through the cockpit grid engine (lib/cockpit/grid.ts) as a `fit`
 *   page the size of the layer: a drop onto another element snaps back (`null`), so elements
 *   never overlap, as the format requires.
 * - Issues: `parsePanel` over the edited document (as it will be stored), each with plain words
 *   and the element it points at; the touch check (shapes.ts `touchIssues`) on a touch frame.
 *   Issues that would drop an element on save block Save.
 *
 * Pure; node tests (tests/designereditor.test.ts).
 */
import './wheelMenu.ts';
import { firstFree, move, resize, type GridItem, type GridOpts, stretch, type Sides, type SizeRange } from '../cockpit/grid.ts';
import { humanName } from '../telemetry.ts';
import { SWITCH_LABEL } from './appSwitch.ts';
import {
  MAX_ELEMENTS,
  MAX_NAME,
  PANEL_FORMAT,
  PANEL_GRID,
  PANEL_VERSION,
  PRESS_KINDS,
  accepts,
  parsePanel,
  toStored,
  walk,
  type Element,
  type ElementKind,
  type IssueCode,
  type LogList,
  type Panel,
  type PanelIssue,
  type Rect,
  type StackEl,
  type Step,
} from './panel.ts';
import { SHAPE_RATIO, touchIssues, type Shape } from './shapes.ts';
import { defOf } from './pluginValues.ts';
import { TWO_WAY, twoWay, type TwoWay, type TwoWayId } from './twoWay.ts';
import type { SignalDef } from './signals.ts';

export type Arrangement = 'default' | Shape;

export interface LayerRef {
  arr: Arrangement;
  /** Inside a stack of the arrangement: its index and the case (or `else`). */
  stack?: { index: number; branch: number | 'else' };
}

export interface Layer {
  elements: readonly Element[];
  within: Rect;
}

export const FULL: Rect = [0, 0, PANEL_GRID, PANEL_GRID];

/** Kinds the palette offers, by group, in its order (every kind). */
export const PALETTE_GROUPS: readonly { label: string; kinds: readonly ElementKind[] }[] = [
  { label: 'Values', kinds: ['readout', 'bar', 'gauge', 'tape', 'compass', 'lamp', 'lamps', 'timer', 'list', 'guns'] },
  { label: 'Instruments', kinds: ['levels', 'dial', 'steps', 'progress', 'chart', 'spark', 'banner', 'ship', 'body', 'jump_view', 'qt_floor', 'shield', 'clock'] },
  { label: 'Navigation', kinds: ['nav_strip', 'nav_radar', 'daylight'] },
  { label: 'Timers', kinds: ['timers'] },
  { label: 'Missions and sessions', kinds: ['logbook'] },
  { label: 'Controls', kinds: ['button', 'toggle', 'selector', 'stepper', 'wheel', 'wheel_menu', 'emotes', 'page', 'pages', 'sounds', 'app_switch', 'map'] },
  { label: 'Words and logic', kinds: ['text', 'frame', 'stack'] },
];
export const PALETTE: readonly ElementKind[] = PALETTE_GROUPS.flatMap((g) => g.kinds);

export const KIND_LABEL: Readonly<Record<ElementKind | 'placeholder', string>> = {
  readout: 'Readout',
  text: 'Text',
  bar: 'Bar',
  gauge: 'Gauge',
  tape: 'Tape',
  compass: 'Compass',
  lamp: 'Lamp',
  lamps: 'Lamp row',
  shield: 'Shield diagram',
  spark: 'History line',
  timer: 'Timer',
  list: 'List',
  guns: 'Guns by name',
  button: 'Button',
  stack: 'Either / or (stack)',
  frame: 'Frame',
  levels: 'Rings and bars',
  dial: 'Dial',
  steps: 'Steps',
  progress: 'Progress',
  chart: 'Chart',
  banner: 'Banner',
  clock: 'Clock',
  ship: 'Ship diagram',
  body: 'Body figure',
  jump_view: 'Jump view',
  qt_floor: 'Climb height',
  toggle: 'Switch',
  selector: 'Mode selector',
  stepper: 'Less and more',
  page: 'Page button',
  pages: 'All pages, Back',
  emotes: 'All emotes',
  logbook: 'Logbook',
  sounds: 'Alert sounds',
  app_switch: 'App switch',
  map: 'Contract on the map',
  wheel: 'Wheel',
  wheel_menu: 'Wheel menu',
  nav_strip: 'Heading strip',
  nav_radar: 'Planet radar',
  daylight: 'Light at a place',
  timers: 'Timers',
  placeholder: 'Newer element',
};

export const KIND_HINT: Readonly<Record<ElementKind, string>> = {
  readout: 'A number or word with label and unit',
  text: 'Fixed words',
  bar: 'A level from a value with a range',
  gauge: 'A level on an arc',
  tape: 'A moving scale under a mark',
  compass: 'Heading on a ring',
  lamp: 'One state light',
  lamps: 'A row of state lights',
  shield: 'The shield faces',
  spark: 'A short history line',
  timer: 'A countdown or count-up',
  list: 'Newest lines of a feed',
  guns: 'The fitted guns by name, each with its state',
  button: 'A game action with its state',
  stack: 'Shows the first case whose rule holds',
  frame: 'A border or divider',
  levels: 'Two to six levels as nested rings, rings in a row or upright bars',
  dial: 'A needle over a scale, with limits and the peak',
  steps: 'Phases with the current one lit',
  progress: 'How much of a goal is done, and the time left',
  chart: 'One to three lines over time, with limits',
  banner: 'One large message while its rule holds',
  clock: 'Local time, UTC or the session',
  ship: 'Shield faces, hull and warnings round the ship',
  body: 'The parts Game.log last reported injured, with their tier',
  jump_view: 'A quantum jump as a picture: the portal drawn as the drive calibrates, the tunnel, the arrival',
  qt_floor: 'How high to climb before quantum travel, an estimate; on this PC\'s windows only',
  toggle: 'On and off, drawn as a switch',
  selector: 'Up to eight choices, the one in force lit',
  stepper: 'Minus and plus round a value',
  page: 'Goes to a page of your design; nothing goes to the game',
  pages: 'Opens an overview of every page, or goes back to the page above',
  emotes: 'Every emote the game lists, as keys, with pages where they do not fit',
  logbook: 'A list of your contracts, their steps, the cooldowns or your sessions; on this PC\'s windows only',
  sounds: 'On, Critical only or Off for the alert sounds',
  app_switch: 'Turns a part of the app on or off: telemetry, sounds, overlays, sharing, a plugin',
  map: 'Opens the tracked contract\'s place on StarOrg Lab\'s map',
  wheel: 'Two to twelve actions round a ring: emotes, ship keys',
  wheel_menu: 'A wheel of actions, pages and groups that open a ring of their own',
  nav_strip: 'Which way to turn to your destination, how far and how long',
  nav_radar: 'Your destination and the places around you',
  daylight: 'Light or night at your destination, how long it lasts, the next hours as a bar',
  timers: 'The executive hangars and the timers you started, counting down',
};

/** The lists of a logbook, as the editor names them. */
export const LOG_LIST_LABEL: Readonly<Record<LogList, string>> = { steps: 'Steps of the followed contract', contracts: 'Open contracts', cooldowns: 'Cooldowns', sessions: 'Earlier sessions', totals: 'Totals since counting began' };

/** Size a new element takes on the inner grid, `[w, h]`. */
export const DEFAULT_SIZE: Readonly<Record<ElementKind, [number, number]>> = {
  readout: [12, 8],
  text: [24, 4],
  bar: [24, 5],
  gauge: [10, 10],
  tape: [24, 6],
  compass: [10, 10],
  lamp: [8, 5],
  lamps: [24, 6],
  shield: [12, 12],
  spark: [24, 6],
  timer: [12, 6],
  list: [24, 10],
  guns: [24, 12],
  button: [8, 6],
  stack: [12, 12],
  frame: [24, 1],
  levels: [12, 14],
  dial: [12, 14],
  steps: [24, 6],
  progress: [12, 10],
  chart: [24, 12],
  banner: [24, 8],
  clock: [12, 6],
  ship: [16, 16],
  body: [10, 20],
  jump_view: [16, 16],
  qt_floor: [16, 8],
  toggle: [8, 8],
  selector: [24, 10],
  stepper: [16, 7],
  logbook: [24, 16],
  emotes: [24, 16], page: [8, 6], pages: [8, 6], sounds: [24, 8], app_switch: [8, 8], map: [12, 8],
  wheel: [12, 24],
  wheel_menu: [12, 24],
  nav_strip: [24, 12],
  nav_radar: [16, 24],
  daylight: [24, 8],
  timers: [24, 10],
};

/** Kinds that need a signal (`signal`) to be kept on save. */
export const NEEDS_SIGNAL: readonly ElementKind[] = ['readout', 'bar', 'gauge', 'dial', 'progress', 'tape', 'compass', 'lamp', 'shield', 'ship', 'spark', 'timer', 'list'];

/** The element kind a dragged-in signal becomes (5.1: a level a bar, an enum a lamp, heading a tape). */
export function defaultKindFor(def: SignalDef): ElementKind {
  const k = def.kind;
  if (k.t === 'number' && k.unit === 'deg') return 'tape';
  if (k.t === 'number' && k.min !== null && k.max !== null) return 'bar';
  if (k.t === 'state' || k.t === 'bool' || k.t === 'alert_level') return 'lamp';
  if (k.t === 'ratios') return 'shield';
  if (k.t === 'time_ms') return 'timer';
  if (k.t === 'pulse' || k.t === 'alert_pulse') return 'list';
  return 'readout';
}

/** Kinds an element bound to `def` may be drawn as (the inspector's "Draw as"). */
export function kindsFor(def: SignalDef): ElementKind[] {
  return NEEDS_SIGNAL.filter((k) => accepts(k === 'lamp' ? 'lamp_item' : k, def));
}

/** The phases of a jump, as the drive reports them. */
export const QUANTUM_STEPS: readonly Step[] = [
  { label: 'Idle', when: { signal: 'ship.quantum.state', is: 'idle' } },
  { label: 'Spool', when: { all: [{ signal: 'ship.quantum.state', is: 'aligning' }, { signal: 'ship.quantum.spool', below: 1 }] } },
  { label: 'Align', when: { all: [{ signal: 'ship.quantum.state', is: 'aligning' }, { signal: 'ship.quantum.calibration', below: 1 }] } },
  { label: 'Ready', when: { signal: 'ship.quantum.state', is: 'aligning' } },
  { label: 'Jump', when: { signal: 'ship.quantum.state', is: 'traveling' } },
  { label: 'Cool', when: { signal: 'ship.quantum.state', is: 'cooldown' } },
];

/**
 * Where a control starts: working examples to change, so nobody faces an empty button
 * (docs/telemetry-designer.md, "Buttons").
 */
export const TEMPLATES = {
  on_off: {
    label: 'On / off switch',
    hint: 'One tap turns it over; lit while it is on',
    element: { kind: 'toggle', label: 'Lights', icon: 'lightbulb', when: { signal: 'control.lights', is: 'ON' }, on: 'v_lights_on', off: 'v_lights_off', enabled: { when: { signal: 'game.in_ship', is: true }, reason: 'Only in a ship' } },
  },
  three: {
    label: 'Button with states',
    hint: 'Its words, icon and action follow what the game reports',
    element: {
      kind: 'button',
      action: 'v_toggle_landing_system',
      label: 'Gear',
      icon: 'plane-landing',
      states: [
        { when: { signal: 'control.gear', is: 'DOWN' }, label: 'DOWN', look: 'on', action: 'v_retract_landing_system' },
        { when: { any: [{ signal: 'control.gear', is: 'DEPLOYING' }, { signal: 'control.gear', is: 'RETRACTING' }] }, label: 'MOVING', look: 'moving' },
        { when: { signal: 'control.gear', is: 'UP' }, label: 'UP', look: 'off', action: 'v_deploy_landing_system' },
      ],
      enabled: { when: { signal: 'game.in_ship', is: true }, reason: 'Only in a ship' },
    },
  },
  modes: {
    label: 'Mode switch',
    hint: 'Several choices, the one in force lit',
    element: {
      kind: 'selector',
      label: 'Flight mode',
      items: [
        { label: 'SCM', action: 'v_master_mode_set_scm', when: { signal: 'control.master_mode', is: 'SCM' }, icon: 'swords' },
        { label: 'NAV', action: 'v_master_mode_set_nav', when: { signal: 'control.master_mode', is: 'NAV' }, icon: 'navigation' },
      ],
    },
  },
  page: { label: 'Page button', hint: 'Moves to a page of your design', element: { kind: 'page', go: 'next' } },
  wheel: {
    label: 'Emote wheel',
    hint: 'Actions round a ring, the first at the top',
    element: {
      kind: 'wheel',
      label: 'Emotes',
      items: [
        { label: 'Wave', action: 'emote_wave' },
        { label: 'Salute', action: 'emote_salute' },
        { label: 'Point', action: 'emote_point' },
        { label: 'Come', action: 'emote_come' },
        { label: 'Agree', action: 'emote_agree' },
        { label: 'Disagree', action: 'emote_disagree' },
        { label: 'Wait', action: 'emote_wait' },
        { label: 'Cheer', action: 'emote_cheer' },
      ],
    },
  },
} as const satisfies Record<string, { label: string; hint: string; element: object }>;
export type TemplateId = keyof typeof TEMPLATES;

/** A new element of `kind` at `at`, bound to `signal` when given (an unbound one blocks Save until it gets one). */
export function newElement(kind: ElementKind, at: Rect, signal?: string): Element {
  switch (kind) {
    case 'text':
      return { kind, at, text: 'Label', role: 'label' };
    case 'frame':
      return { kind, at, edge: 'bottom' };
    case 'guns':
    case 'nav_strip':
    case 'nav_radar':
    case 'timers':
    case 'daylight':
    case 'body':
    case 'jump_view':
    case 'qt_floor':
      return { kind, at };
    case 'logbook':
      return { kind, at, of: 'steps' };
    case 'button':
      return { kind, at, action: '' };
    case 'lamps':
      return { kind, at, items: signal ? [{ signal }] : [] };
    case 'stack':
      return { kind, at, cases: [{ when: { signal: signal ?? 'control.gear', is: 'DOWN' }, elements: [] }], else: [] };
    // The rest start as something that already works, to be changed rather than built.
    case 'levels':
      return { kind, at, items: signal ? [{ signal }] : [{ signal: 'ship.hull', label: 'Hull' }, { signal: 'ship.shield', label: 'Shields' }, { signal: 'ship.fuel.hydrogen', label: 'Hydrogen' }, { signal: 'ship.fuel.quantum', label: 'Quantum' }] };
    case 'dial':
      return { kind, at, signal: signal ?? 'ship.speed' };
    case 'steps':
      return { kind, at, trail: true, steps: structuredClone(QUANTUM_STEPS) as Step[] };
    case 'progress':
      return signal ? { kind, at, signal } : { kind, at, signal: 'ship.quantum.progress', label: 'Jump done', time: 'ship.quantum.eta' };
    case 'chart':
      return { kind, at, items: [{ signal: signal ?? 'ship.speed' }], area: true };
    case 'banner':
      return { kind, at, items: [{ when: { signal: 'alert.missile_incoming', is: true }, text: 'Missile incoming', tone: 'danger' }, { when: { signal: 'alert.shield_face_down', is: true }, text: 'Shield face down', tone: 'warn' }], calm: 'All clear' };
    case 'clock':
      return { kind, at, zone: 'local' };
    case 'ship':
      return { kind, at, signal: signal ?? 'ship.shield.faces', hull: 'ship.hull', marks: [{ signal: 'ship.lamp.misl', label: 'Missile' }, { signal: 'ship.lamp.hit', label: 'Hit' }] };
    case 'toggle':
      return structuredClone({ ...TEMPLATES.on_off.element, at }) as unknown as Element;
    case 'selector':
      return structuredClone({ ...TEMPLATES.modes.element, at }) as unknown as Element;
    case 'stepper':
      return { kind, at, minus: 'v_dec_scan_focus_level', plus: 'v_inc_scan_focus_level', label: 'Scan focus' };
    case 'page':
      return { kind, at, go: 'next' };
    case 'pages':
      return { kind, at, go: 'overview' };
    case 'sounds':
      return { kind, at, label: 'Alert sounds' };
    case 'app_switch':
      return { kind, at, switch: 'telemetry' };
    case 'map':
    case 'emotes':
      return { kind, at };
    case 'wheel':
      return structuredClone({ ...TEMPLATES.wheel.element, at }) as unknown as Element;
    case 'wheel_menu':
      return {
        kind,
        at,
        label: 'Menu',
        items: [
          { label: 'All pages', go: 'overview' },
          { label: 'Emotes', icon: 'hand', items: [{ label: 'Wave', action: 'emote_wave' }, { label: 'Salute', action: 'emote_salute' }, { label: 'Point', action: 'emote_point' }] },
          { label: 'Lights', action: 'v_lights', when: { signal: 'control.lights', is: 'ON' } },
        ],
        drag: true,
      };
    default:
      return { kind, at, signal: signal ?? '' } as Element;
  }
}

// ---- Layers -------------------------------------------------------------------------------------

export function arrangementOf(panel: Panel, arr: Arrangement): readonly Element[] | null {
  if (arr === 'default') return panel.elements;
  return panel.shapes?.[arr]?.elements ?? null;
}

export function layerOf(panel: Panel, ref: LayerRef): Layer | null {
  const els = arrangementOf(panel, ref.arr);
  if (!els) return null;
  if (!ref.stack) return { elements: els, within: FULL };
  const st = els[ref.stack.index];
  if (!st || st.kind !== 'stack') return null;
  const list = ref.stack.branch === 'else' ? st.else : st.cases[ref.stack.branch]?.elements;
  return list ? { elements: list, within: st.at } : null;
}

function withArrangement(panel: Panel, arr: Arrangement, elements: Element[]): Panel {
  if (arr === 'default') return { ...panel, elements };
  return { ...panel, shapes: { ...panel.shapes, [arr]: { elements } } };
}

/** The panel with the layer's elements replaced. */
export function setLayer(panel: Panel, ref: LayerRef, elements: Element[]): Panel {
  const els = arrangementOf(panel, ref.arr);
  if (!els) return panel;
  if (!ref.stack) return withArrangement(panel, ref.arr, elements);
  const { index, branch } = ref.stack;
  const st = els[index];
  if (!st || st.kind !== 'stack') return panel;
  const next: StackEl = branch === 'else' ? { ...st, else: elements } : { ...st, cases: st.cases.map((c, i) => (i === branch ? { ...c, elements } : c)) };
  return withArrangement(panel, ref.arr, els.map((e, i) => (i === index ? next : e)));
}

/** A shape's own arrangement made from the default one ("customise"). */
export function customise(panel: Panel, shape: Shape): Panel {
  if (panel.shapes?.[shape]) return panel;
  return withArrangement(panel, shape, structuredClone(panel.elements) as Element[]);
}

/** A shape's own arrangement removed: it follows the default again ("automatic"). */
export function resetArrangement(panel: Panel, shape: Shape): Panel {
  if (!panel.shapes?.[shape]) return panel;
  const shapes = { ...panel.shapes };
  delete shapes[shape];
  const out: Panel = { ...panel };
  if (Object.keys(shapes).length) out.shapes = shapes;
  else delete out.shapes;
  return out;
}

// ---- Placing --------------------------------------------------------------------------------------

function gridOf(layer: Layer): { items: GridItem[]; opts: GridOpts } {
  const [ox, oy, w, h] = layer.within;
  return {
    items: layer.elements.map((e, i) => ({ p: String(i), x: e.at[0] - ox, y: e.at[1] - oy, w: e.at[2], h: e.at[3] })),
    opts: { fit: 'height', cols: w, rows: h },
  };
}

function rectOf(layer: Layer, it: GridItem): Rect {
  return [it.x + layer.within[0], it.y + layer.within[1], it.w, it.h];
}

/** Elements counted the way the format caps them (nested ones too), in one arrangement. */
export function countElements(elements: readonly Element[]): number {
  let n = 0;
  walk(elements, '', () => (n += 1));
  return n;
}

export type AddResult = { ok: true; panel: Panel; index: number } | { ok: false; reason: 'no_room' | 'too_many' | 'no_layer' };

/**
 * Add `kind` to the layer: at `x`, `y` (layer cells from its top left) when it fits there, else the
 * first free place; the size shrinks to fit when the default one has no room.
 */
export function addElement(panel: Panel, ref: LayerRef, kind: ElementKind, opts: { signal?: string; x?: number; y?: number } = {}): AddResult {
  const layer = layerOf(panel, ref);
  if (!layer) return { ok: false, reason: 'no_layer' };
  const all = arrangementOf(panel, ref.arr) ?? [];
  if (countElements(all) >= MAX_ELEMENTS) return { ok: false, reason: 'too_many' };
  const { items, opts: g } = gridOf(layer);
  const [lw, lh] = [layer.within[2], layer.within[3]];
  let [w, h] = DEFAULT_SIZE[kind];
  w = Math.min(w, lw);
  h = Math.min(h, lh);
  let at: { x: number; y: number } | null = null;
  if (opts.x !== undefined && opts.y !== undefined) {
    const x = Math.max(0, Math.min(lw - w, Math.round(opts.x)));
    const y = Math.max(0, Math.min(lh - h, Math.round(opts.y)));
    const r = { p: 'new', x, y, w, h };
    if (!items.some((o) => o.x < r.x + r.w && r.x < o.x + o.w && o.y < r.y + r.h && r.y < o.y + o.h)) at = { x, y };
  }
  // No room at the default size: try smaller sizes, halving each way.
  while (!at) {
    at = firstFree(items, w, h, g);
    if (at) break;
    if (w === 1 && h === 1) return { ok: false, reason: 'no_room' };
    if (w >= h && w > 1) w = Math.max(1, Math.floor(w / 2));
    else h = Math.max(1, Math.floor(h / 2));
  }
  const el = newElement(kind, rectOf(layer, { p: 'new', x: at.x, y: at.y, w, h }), opts.signal);
  const next = [...layer.elements, el];
  return { ok: true, panel: setLayer(panel, ref, next), index: next.length - 1 };
}

/** The two-way button of a switch at the first free place: one key, or, for a switch the game does not report, a stack with the two keys of its unknown state (not inside another stack). */
export function addTwoWay(panel: Panel, ref: LayerRef, id: TwoWayId): AddResult {
  const pair = (TWO_WAY[id] as TwoWay).sent;
  const r = addElement(panel, ref, pair ? 'stack' : 'button');
  if (!r.ok) return r;
  const layer = layerOf(r.panel, ref)!;
  const at = layer.elements[r.index]!.at;
  // Two keys need two cells.
  if (pair && (ref.stack || at[2] * at[3] < 2)) return { ok: false, reason: 'no_room' };
  return { ok: true, index: r.index, panel: setLayer(r.panel, ref, layer.elements.map((e, i) => (i === r.index ? twoWay(id, at, at[2] >= at[3] ? 'row' : 'column') : e))) };
}

/** Element `i` of the layer to `x`, `y` (layer cells); null when it would overlap another (snaps back). */
export function moveElement(panel: Panel, ref: LayerRef, i: number, x: number, y: number): Panel | null {
  const layer = layerOf(panel, ref);
  if (!layer || !layer.elements[i]) return null;
  const { items, opts } = gridOf(layer);
  const r = move(items, String(i), x, y, opts);
  if (!r.ok) return null;
  const it = r.items[i]!;
  const at = rectOf(layer, it);
  const el = layer.elements[i]!;
  if (at.every((v, k) => v === el.at[k])) return panel;
  return setLayer(panel, ref, layer.elements.map((e, k) => (k === i ? shift(e, at) : e)) as Element[]);
}

/** Element `i` of the layer to `w` by `h`, its corner kept; null when it would overlap or leave a stack's child outside. */
export function resizeElement(panel: Panel, ref: LayerRef, i: number, w: number, h: number): Panel | null {
  const layer = layerOf(panel, ref);
  if (!layer || !layer.elements[i]) return null;
  const { items, opts } = gridOf(layer);
  const r = resize(items, String(i), w, h, opts);
  if (!r.ok) return null;
  const at = rectOf(layer, r.items[i]!);
  const el = layer.elements[i]!;
  if (at.every((v, k) => v === el.at[k])) return panel;
  if (el.kind === 'stack' && !stackFits(el, at)) return null;
  return setLayer(panel, ref, layer.elements.map((e, k) => (k === i ? { ...e, at } : e)) as Element[]);
}

/** The ranges of a layer's elements while one is sized: a stack is never squeezed (its children keep their places in it), only moved along. */
const squeeze = (layer: { elements: readonly Element[] }): Record<string, SizeRange> =>
  Object.fromEntries(layer.elements.flatMap((e, k) => (e.kind === 'stack' ? [[String(k), { min: [e.at[2], e.at[3]] as const, max: [24, 24] as const }]] : [])));

/** Where every element of the layer would be with element `i` sized by its sides, the others making room; `limited`: it stopped short. */
export function stretchRects(elements: readonly Element[], within: Rect, i: number, sides: Sides, dx: number, dy: number): { at: Rect[]; limited: boolean } {
  const layer = { elements: elements as Element[], within };
  const { items, opts } = gridOf(layer);
  const ranges = squeeze(layer);
  const el = elements[i];
  // The one that is sized: a stack stops where a child of it begins, on the side that is pulled.
  if (el?.kind === 'stack') ranges[String(i)] = { min: stackLeast(el, sides), max: [24, 24] };
  else delete ranges[String(i)];
  const r = stretch(items, String(i), sides, dx, dy, { ...opts, ranges });
  return { at: r.items.map((it) => rectOf(layer, it)), limited: r.limited };
}

/** Element `i` sized by its sides, its neighbours making room; null when nothing changes or a stack's child would be left outside. */
export function stretchElement(panel: Panel, ref: LayerRef, i: number, sides: Sides, dx: number, dy: number): Panel | null {
  const layer = layerOf(panel, ref);
  const el = layer?.elements[i];
  if (!layer || !el) return null;
  const { at } = stretchRects(layer.elements, layer.within, i, sides, dx, dy);
  if (at.every((r, k) => r.every((v, n) => v === layer.elements[k]!.at[n]))) return null;
  if (el.kind === 'stack' && !stackFits(el, at[i]!)) return null;
  return setLayer(panel, ref, layer.elements.map((e, k) => (k === i ? { ...e, at: at[k]! } : at[k]!.every((v, n) => v === e.at[n]) ? e : shift(e, at[k]!))) as Element[]);
}

/** The least size of a stack pulled by these sides: its children stay inside. */
function stackLeast(st: StackEl, sides: Sides): readonly [number, number] {
  const kids = [...st.cases.flatMap((c) => c.elements), ...(st.else ?? [])];
  const least = (k: 0 | 1, side: number) => {
    if (!kids.length) return 1;
    if (side === 0) return st.at[k + 2]!;
    const far = side > 0 ? Math.max(...kids.map((e) => e.at[k]! + e.at[k + 2]!)) - st.at[k]! : st.at[k]! + st.at[k + 2]! - Math.min(...kids.map((e) => e.at[k]!));
    return Math.max(1, far);
  };
  return [least(0, sides.x), least(1, sides.y)];
}

/** A stack's children inside a new place for it. */
function stackFits(st: StackEl, at: Rect): boolean {
  const inside = (e: Element) => e.at[0] >= at[0] && e.at[1] >= at[1] && e.at[0] + e.at[2] <= at[0] + at[2] && e.at[1] + e.at[3] <= at[1] + at[3];
  return st.cases.every((c) => c.elements.every(inside)) && (st.else ?? []).every(inside);
}

/** An element moved to `at` (a stack's children move with it). */
function shift(e: Element, at: Rect): Element {
  if (e.kind !== 'stack') return { ...e, at };
  const dx = at[0] - e.at[0];
  const dy = at[1] - e.at[1];
  const mv = (list: readonly Element[]): Element[] => list.map((c) => shift(c, [c.at[0] + dx, c.at[1] + dy, c.at[2], c.at[3]]));
  return { ...e, at, cases: e.cases.map((c) => ({ ...c, elements: mv(c.elements) })), ...(e.else ? { else: mv(e.else) } : {}) };
}

export function removeElement(panel: Panel, ref: LayerRef, i: number): Panel {
  const layer = layerOf(panel, ref);
  if (!layer || !layer.elements[i]) return panel;
  return setLayer(panel, ref, layer.elements.filter((_, k) => k !== i) as Element[]);
}

/** A copy of element `i` in the first free place of its size (smaller when there is none). */
export function duplicateElement(panel: Panel, ref: LayerRef, i: number): AddResult {
  const layer = layerOf(panel, ref);
  const el = layer?.elements[i];
  if (!layer || !el) return { ok: false, reason: 'no_layer' };
  if (countElements(arrangementOf(panel, ref.arr) ?? []) + countElements([el]) > MAX_ELEMENTS) return { ok: false, reason: 'too_many' };
  const { items, opts } = gridOf(layer);
  const f = firstFree(items, el.at[2], el.at[3], opts);
  if (!f) return { ok: false, reason: 'no_room' };
  const copy = shift(structuredClone(el) as Element, rectOf(layer, { p: 'c', x: f.x, y: f.y, w: el.at[2], h: el.at[3] }));
  const next = [...layer.elements, copy];
  return { ok: true, panel: setLayer(panel, ref, next as Element[]), index: next.length - 1 };
}

/** Element `i` moved `delta` places in the list (reading and focus order). Returns the panel and its new index. */
export function reorderElement(panel: Panel, ref: LayerRef, i: number, delta: number): { panel: Panel; index: number } {
  const layer = layerOf(panel, ref);
  if (!layer || !layer.elements[i]) return { panel, index: i };
  const j = Math.max(0, Math.min(layer.elements.length - 1, i + delta));
  if (j === i) return { panel, index: i };
  const next = [...layer.elements];
  const [el] = next.splice(i, 1);
  next.splice(j, 0, el!);
  return { panel: setLayer(panel, ref, next as Element[]), index: j };
}

/**
 * Element `i` with fields changed: `undefined` removes a field. `at` is not changed here (move
 * and resize keep the no-overlap rule).
 */
export function patchElement(panel: Panel, ref: LayerRef, i: number, patch: Record<string, unknown>): Panel {
  const layer = layerOf(panel, ref);
  const el = layer?.elements[i];
  if (!layer || !el) return panel;
  const next: Record<string, unknown> = { ...el };
  for (const [k, v] of Object.entries(patch)) {
    if (k === 'at') continue;
    // The page key's two kinds are one choice in the editor ("Goes to"); every other kind stays.
    if (k === 'kind' && !(['page', 'pages'].includes(el.kind) && (v === 'page' || v === 'pages'))) continue;
    if (v === undefined) delete next[k];
    else next[k] = v;
  }
  return setLayer(panel, ref, layer.elements.map((e, k) => (k === i ? (next as unknown as Element) : e)) as Element[]);
}

/**
 * Element `i` drawn as another kind for the same signal ("Draw as"): its place and signal kept,
 * the other fields of the old kind dropped.
 */
export function changeKind(panel: Panel, ref: LayerRef, i: number, kind: ElementKind): Panel {
  const layer = layerOf(panel, ref);
  const el = layer?.elements[i];
  if (!layer || !el || el.kind === kind || el.kind === 'stack' || kind === 'stack') return panel;
  const signal = 'signal' in el ? el.signal : undefined;
  const next = newElement(kind, el.at, signal);
  if ('label' in el && el.label && kind !== 'text' && kind !== 'frame') (next as { label?: string }).label = el.label;
  if ('show' in el && el.show) (next as { show?: unknown }).show = el.show;
  if ('press' in el && el.press && PRESS_KINDS.includes(kind)) (next as { press?: unknown }).press = el.press;
  return setLayer(panel, ref, layer.elements.map((e, k) => (k === i ? next : e)) as Element[]);
}

// ---- Panel-level ----------------------------------------------------------------------------------

/** A new, empty panel. */
export function blankPanel(name = 'New panel'): Panel {
  return { format: PANEL_FORMAT, version: PANEL_VERSION, name, size: { default: [8, 6], min: [4, 3], max: [24, 12] }, elements: [] };
}

/** "Name (copy)", "Name (copy 2)"...: a name none of `taken` has, within the name cap. */
export function copyName(name: string, taken: Iterable<string>, word = 'copy'): string {
  const set = new Set(taken);
  for (let n = 1; n < 1000; n++) {
    const tail = n === 1 ? ` (${word})` : ` (${word} ${n})`;
    const cand = `${name.slice(0, Math.max(1, MAX_NAME - tail.length)).trimEnd()}${tail}`;
    if (!set.has(cand)) return cand;
  }
  return name.slice(0, MAX_NAME);
}

/** `name` is one `copyName` gives a copy of `of` ("X (copy)", "X (copy 2)"), cut short or not. */
export function isCopyName(name: string, of: string): boolean {
  const tail = / \(copy(?: \d+)?\)$/.exec(name)?.[0];
  return !!tail && name === `${of.slice(0, Math.max(1, MAX_NAME - tail.length)).trimEnd()}${tail}`;
}

/** A fresh id, `prefix-` and 8 base-36 characters, none of `taken`. `rand` for tests. */
export function freshId(prefix: string, taken: Iterable<string>, rand: () => number = Math.random): string {
  const set = new Set(taken);
  for (;;) {
    let s = '';
    for (let i = 0; i < 8; i++) s += Math.floor(rand() * 36).toString(36);
    const id = `${prefix}-${s}`;
    if (!set.has(id)) return id;
  }
}

/** A short name for an element in lists, the live region and issues: "Bar: ship.fuel.hydrogen". */
export function elementName(el: Element): string {
  const kind = KIND_LABEL[el.kind];
  if (el.kind === 'text') return `${kind}: ${el.text}`;
  if (el.kind === 'button') return `${kind}: ${el.label ?? (el.action ? humanName(el.action) : 'no action')}`;
  if (el.kind === 'lamps') return `${kind}: ${el.items.length} lamps`;
  if (el.kind === 'app_switch') return `${kind}: ${SWITCH_LABEL[el.switch]}`;
  if (el.kind === 'steps') return `${kind}: ${el.steps.map((s) => s.label).join(', ')}`;
  if (el.kind === 'levels' || el.kind === 'chart') return `${kind}: ${el.items.map((i) => i.label ?? i.signal).join(', ')}`;
  if (el.kind === 'selector' || el.kind === 'wheel' || el.kind === 'wheel_menu') return `${kind}: ${el.label ?? el.items.map((i) => i.label).join(', ')}`;
  if (el.kind === 'banner') return `${kind}: ${el.items[0]?.text ?? ''}`;
  if (el.kind === 'toggle' || el.kind === 'stepper' || el.kind === 'page' || el.kind === 'pages' || el.kind === 'sounds' || el.kind === 'map' || el.kind === 'clock') return el.label ? `${kind}: ${el.label}` : kind;
  if (el.kind === 'logbook') return `${kind}: ${LOG_LIST_LABEL[el.of].toLowerCase()}`;
  if (el.kind === 'placeholder') return `${kind}: ${el.wanted}`;
  if ('signal' in el) return `${kind}: ${('label' in el && el.label) || el.signal || 'no signal'}`;
  return kind;
}

/** "column 3, row 1, 12 wide, 8 tall": where an element is, for the live region (1-based). */
export function placeWords(at: Rect): string {
  return `column ${at[0] + 1}, row ${at[1] + 1}, ${at[2]} wide, ${at[3]} tall`;
}

// ---- Issues ---------------------------------------------------------------------------------------

export interface IssueRow {
  /** The path parsePanel gives (`elements.3.signal`). */
  path: string;
  text: string;
  /** Saving would drop the element (or the panel cannot be saved as it is). */
  blocking: boolean;
  /** The element it is about, when it is in an arrangement the editor shows. */
  target: { arr: Arrangement; index: number } | null;
}

const ISSUE_WORDS: Readonly<Record<IssueCode, string>> = {
  bad_at: 'Its place is outside the grid',
  overlap: 'It overlaps another element',
  too_many: 'Too many elements (48 at most, nested ones count)',
  too_deep: 'Too deeply nested (a switch inside a switch inside a switch)',
  bad_rule: 'Its "Show when" rule is not valid',
  bad_signal: 'Pick a signal for it',
  wrong_kind: 'This signal cannot be drawn this way; it will read N/A',
  bad_icon: 'Unknown icon',
  bad_action: 'Pick an action for it',
  bad_value: 'A value is not valid and will be dropped',
  text_cut: 'Text is too long and will be cut',
  dangerous_removed: 'A dangerous action',
  bad_size: 'The panel size was adjusted',
};

/** Codes that drop the element on save: Save waits until they are fixed. */
const BLOCKING: ReadonlySet<IssueCode> = new Set(['bad_at', 'overlap', 'too_many', 'too_deep', 'bad_rule', 'bad_signal', 'bad_action']);

/** `elements.3...` or `shapes.tall.elements.0...`: the arrangement and top-level element index. */
export function issueTarget(path: string): IssueRow['target'] {
  const m = /^(?:shapes\.([a-z]+)\.)?elements\.(\d+)/.exec(path);
  if (!m) return null;
  return { arr: (m[1] as Shape | undefined) ?? 'default', index: Number(m[2]) };
}

/** The kind of the innermost element a path leads through. */
function kindAtPath(panel: Panel, path: string): string | undefined {
  let at: unknown = panel;
  let kind: string | undefined;
  for (const k of path.split('.')) {
    at = at && typeof at === 'object' ? (at as Record<string, unknown>)[k] : undefined;
    const own = at && typeof at === 'object' ? (at as { kind?: unknown }).kind : undefined;
    if (typeof own === 'string') kind = own;
  }
  return kind;
}
/** Kinds whose entries are dropped without a label, with all they hold. */
const NAMED_ENTRIES: ReadonlySet<string> = new Set(['wheel', 'wheel_menu', 'selector']);

/** The element a path points at (top level only), for the issue's words. */
function elementAtPath(panel: Panel, t: IssueRow['target']): Element | null {
  if (!t) return null;
  return arrangementOf(panel, t.arr)?.[t.index] ?? null;
}

/**
 * The editor's issue list: parsePanel's issues on the document as it would be stored, in plain
 * words with the element they are about; on a touch frame, buttons under 44 px on a tile of
 * `touchTile` CSS px.
 */
export function editorIssues(panel: Panel, opts: { touchTile?: { w: number; h: number } | null } = {}): IssueRow[] {
  const r = parsePanel(JSON.parse(JSON.stringify(toStored(panel))), { source: 'stored' });
  if (!r.ok) return [{ path: '', text: `The panel cannot be read: ${r.error}`, blocking: true, target: null }];
  const rows: IssueRow[] = r.issues.map((i: PanelIssue) => {
    const target = issueTarget(i.path);
    const el = elementAtPath(panel, target);
    const what = el ? `${elementName(el)}: ` : i.path ? `${i.path}: ` : '';
    // A bad value of a field the element cannot be without (its lamps, cases or words) drops it too.
    // What is wrong with an indicator's press drops the press, never the indicator.
    const press = /\.press(\.|$)/.test(i.path);
    const kind = kindAtPath(panel, i.path);
    const unnamed = i.code === 'bad_value' && /\.items\.\d+\.label$/.test(i.path) && NAMED_ENTRIES.has(kind ?? '');
    const drops = !press && (unnamed || BLOCKING.has(i.code) || (i.code === 'bad_value' && (/\.(items|cases|text|steps|go|page|when)$/.test(i.path) || /elements\.\d+$/.test(i.path))));
    const words = press && i.code === 'bad_action' ? 'An action of its press is not valid and will be dropped' : unnamed ? 'Type its words: an entry without them is dropped' : i.code === 'bad_value' && /elements\.\d+\.items$/.test(i.path) && NAMED_ENTRIES.has(kind ?? '') ? 'It needs at least two entries' : i.code === 'bad_value' && /\.items$/.test(i.path) ? 'It needs at least one entry' : i.code === 'bad_value' && /\.text$/.test(i.path) ? 'Type the words it shows' : ISSUE_WORDS[i.code];
    return { path: i.path, text: `${what}${words}${i.detail && i.code !== 'too_many' && i.code !== 'wrong_kind' ? ` (${i.detail})` : ''}`, blocking: drops, target };
  });
  for (const n of r.newer) {
    if (n.what === 'more') continue;
    rows.push({ path: n.path, text: `${n.what === 'kind' ? 'Element kind' : 'Signal'} ${n.name} needs a newer version`, blocking: false, target: issueTarget(n.path) });
  }
  if (opts.touchTile && opts.touchTile.w > 0 && opts.touchTile.h > 0) {
    for (const t of touchIssues(panel, opts.touchTile)) {
      const target = issueTarget(t.path);
      const el = elementAtPath(panel, target);
      rows.push({ path: t.path, text: `${el ? `${elementName(el)}: ` : ''}${t.w} by ${t.h} px on a touch screen. ${t.fix}`, blocking: false, target });
    }
  }
  return rows;
}

/** Whether Save may go ahead: no issue would drop an element. */
export const canSave = (rows: readonly IssueRow[]): boolean => !rows.some((r) => r.blocking);

/** The signal a bound element reads, with its catalogue entry (undefined for an id this build lacks). */
export function boundSignal(el: Element): { id: string; def: SignalDef | undefined } | null {
  if (!('signal' in el) || !el.signal) return null;
  return { id: el.signal, def: defOf(el.signal) };
}

// ---- What the canvas draws ------------------------------------------------------------------------

/** Two documents the same (JSON documents: key order as built). */
export const sameJson = (a: unknown, b: unknown): boolean => JSON.stringify(a) === JSON.stringify(b);

/**
 * A panel tile's real size, CSS px, on a screen `frame` (24 columns, 12 rows: a display page) at
 * the panel's default size; for a shape's own arrangement, a tile of that shape with the same area.
 */
export function tileSize(frame: { w: number; h: number }, size: readonly [number, number], arr: Arrangement): { w: number; h: number } {
  const w = (frame.w / 24) * size[0];
  const h = (frame.h / 12) * Math.min(12, size[1]);
  if (arr === 'default') return { w: Math.round(w), h: Math.round(h) };
  const r = SHAPE_RATIO[arr];
  const area = w * h;
  return { w: Math.round(Math.sqrt(area * r)), h: Math.round(Math.sqrt(area / r)) };
}

/**
 * The panel as the canvas draws it for a layer: that arrangement only (no other shapes), and
 * inside a stack the case being edited in place of the stack, so what is edited is what is seen
 * whatever the rules say now. An automatic shape draws the default arrangement.
 */
export function drawLayer(panel: Panel, ref: LayerRef): Panel {
  const els = arrangementOf(panel, ref.arr) ?? panel.elements;
  let flat: Element[] = [...els];
  if (ref.stack) {
    const st = els[ref.stack.index];
    if (st && st.kind === 'stack') {
      const inner = ref.stack.branch === 'else' ? (st.else ?? []) : (st.cases[ref.stack.branch]?.elements ?? []);
      flat = [...els.filter((_, i) => i !== ref.stack!.index), ...inner];
    }
  }
  const out: Panel = { ...panel, elements: flat };
  delete out.shapes;
  return out;
}
