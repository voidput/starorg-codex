/**
 * What a group file under ./panels exports: `export default panels({ ... })`. A panel is written
 * without `format` and `version`; ids start with `builtin-` and never change or go away (a saved
 * design names them). Pure data: no import but this file.
 */
import { aboutAction } from '../keys.ts';
import type { Element, Panel, StepsEl } from '../panel.ts';

/** `needs` of a panel about a vehicle: hidden on foot, with the reason. */
export const inShip: NonNullable<Panel['needs']> = { context: ['ship', 'ground', 'quantum', 'mining', 'salvage'], empty: 'No ship' };
/** `needs` of a panel about the body: it stays on in a seat too, so none. Of one that only makes sense on foot: */
export const onFoot: NonNullable<Panel['needs']> = { context: ['foot'], empty: 'On foot only' };

/** The phases of a quantum jump, in their order (a `steps` element with `trail`). */
export const JUMP_STEPS = [
  { label: 'Idle', when: { signal: 'ship.quantum.state', is: 'idle' } },
  { label: 'Spool', when: { all: [{ signal: 'ship.quantum.state', is: 'aligning' }, { signal: 'ship.quantum.spool', below: 1 }] } },
  { label: 'Align', when: { all: [{ signal: 'ship.quantum.state', is: 'aligning' }, { signal: 'ship.quantum.calibration', below: 1 }] } },
  { label: 'Ready', when: { signal: 'ship.quantum.state', is: 'aligning' }, tone: 'ok' },
  { label: 'Jump', when: { signal: 'ship.quantum.state', is: 'traveling' } },
  { label: 'Cool', when: { signal: 'ship.quantum.state', is: 'cooldown' } },
] satisfies StepsEl['steps'];

export type PanelBody = Omit<Panel, 'format' | 'version'>;
export interface PanelGroupBody {
  id: string;
  label: string;
  /** Place of the group in the lists, smallest first. */
  order: number;
  panels: Readonly<Record<`builtin-${string}`, PanelBody>>;
}
export interface PanelGroup {
  id: string;
  label: string;
  order: number;
  panels: Readonly<Record<string, Panel>>;
}

/**
 * One action, one icon, in every panel and every shape: where an action has an icon of its own
 * (keys.ts `aboutAction`), a key's `icon` in a group file is left out and the action's shows. The
 * icons of a button's states stay: they picture the state.
 */
function oneIcon(els: readonly Element[]): Element[] {
  return els.map((e): Element => {
    if (e.kind === 'button' && e.icon && aboutAction(e.action).icon) {
      const { icon: _, ...rest } = e;
      return rest;
    }
    if (e.kind === 'toggle' && e.icon && aboutAction(e.on).icon) {
      const { icon: _, ...rest } = e;
      return rest;
    }
    if (e.kind === 'selector' || e.kind === 'wheel') return { ...e, items: e.items.map((c) => { const { icon, ...rest } = c; return icon && !aboutAction(c.action).icon ? c : rest; }) };
    if (e.kind === 'stack') return { ...e, cases: e.cases.map((c) => ({ ...c, elements: oneIcon(c.elements as Element[]) as typeof c.elements })), ...(e.else ? { else: oneIcon(e.else as Element[]) as typeof e.else } : {}) };
    return e;
  });
}
const iconsOf = (p: PanelBody): PanelBody => ({
  ...p,
  elements: oneIcon(p.elements),
  ...(p.shapes ? { shapes: Object.fromEntries(Object.entries(p.shapes).map(([k, v]) => [k, { ...v, elements: oneIcon(v!.elements) }])) as PanelBody['shapes'] } : {}),
});

export function panels(g: PanelGroupBody): PanelGroup {
  return { ...g, panels: Object.fromEntries(Object.entries(g.panels).map(([id, p]) => [id, { format: 'starorg-codex-panel', version: 1, ...iconsOf(p) }])) };
}
