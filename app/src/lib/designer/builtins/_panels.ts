/**
 * What a group file under ./panels exports: `export default panels({ ... })`. A panel is written
 * without `format` and `version`; ids start with `builtin-` and never change or go away (a saved
 * design names them). Pure data: no import but this file.
 */
import type { Panel } from '../panel.ts';

/** `needs` of a panel about a vehicle: hidden on foot, with the reason. */
export const inShip: NonNullable<Panel['needs']> = { context: ['ship', 'ground', 'quantum', 'mining', 'salvage'], empty: 'No ship' };
/** `needs` of a panel about the body: it stays on in a seat too, so none. Of one that only makes sense on foot: */
export const onFoot: NonNullable<Panel['needs']> = { context: ['foot'], empty: 'On foot only' };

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

export function panels(g: PanelGroupBody): PanelGroup {
  return { ...g, panels: Object.fromEntries(Object.entries(g.panels).map(([id, p]) => [id, { format: 'starorg-codex-panel', version: 1, ...p }])) };
}
