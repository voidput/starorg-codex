/**
 * What a file under ./designs exports: `export default builtinDesign({ ... })`. Places are written
 * `key: [x, y, w, h]` on the 24 by 12 page grid; the keys are the page's own names for its panels.
 * The five shapes are all required: an arrangement is drawn for each screen, never left to the
 * automatic reflow. A panel not placed in a shape is left out there.
 */
import type { FollowPage } from '../../followPage.ts';
import { placeOf, type Design, type DesignPage } from '../designs.ts';
import { FOLLOW_RULES, WAIT_MS_DEFAULT, type PageLogic, type PageRule } from '../pageLogic.ts';
import { SHAPES, type InputKind, type Shape } from '../shapes.ts';
import type { Seat } from '../panel.ts';
import type { Rule } from '../rules.ts';

export type Place = readonly [number, number, number, number];

export interface BuiltinPageBody<K extends string = string> {
  id: string;
  name: string;
  look?: string;
  /** The page it belongs under, or: always one press away (pageGroups.ts). */
  parent?: string;
  shared?: true;
  /** This page's name for a panel to the panel's id. */
  panels: Readonly<Record<K, string>>;
  /** More panels in one of those places, each a tab beside the first (placeTabs.ts). */
  tabs?: Readonly<Partial<Record<K, readonly string[]>>>;
  forms: Readonly<Record<Shape, Readonly<Partial<Record<K, Place>>>>>;
}

/** A page, with the places checked against its own panel names. */
export function page<K extends string>(p: BuiltinPageBody<K>): BuiltinPageBody {
  return p as unknown as BuiltinPageBody;
}

/** A rule that holds in one of `seats` (the game's `game.mode`). */
export function seatIs(...seats: Seat[]): Rule {
  const one = (seat: Seat): Rule => ({ signal: 'game.mode', is: seat });
  return seats.length === 1 ? one(seats[0]!) : { any: seats.map(one) };
}

/**
 * The same page for another seat: the same places, with the panels a pilot's hands use swapped
 * (by the page's own names) for ones that seat may read or use. `forms` gives a shape an
 * arrangement of its own where a swapped panel needs other room than the one it replaces (the jump
 * view where a key strip was); the other shapes keep the page's.
 */
export function seatPage(p: BuiltinPageBody, id: string, name: string, swap: Readonly<Record<string, string>>, forms: Partial<BuiltinPageBody['forms']> = {}): BuiltinPageBody {
  for (const k of Object.keys(swap)) if (!Object.hasOwn(p.panels, k)) throw new Error(`${p.id}: no panel ${k} to swap`);
  for (const f of Object.values(forms)) for (const k of Object.keys(f ?? {})) if (!Object.hasOwn(p.panels, k)) throw new Error(`${p.id}: no panel ${k} to place`);
  return { ...p, id, name, panels: Object.fromEntries(Object.entries(p.panels).map(([k, v]) => [k, swap[k] ?? v])), forms: { ...p.forms, ...forms } };
}

export interface BuiltinDesignBody {
  id: `builtin-design-${string}`;
  name: string;
  /** One line: what it is for. */
  about: string;
  /** Place in the list, smallest first. */
  order: number;
  made_for: InputKind;
  /** The screen its preview is drawn on. */
  shape: Shape;
  look: string;
  /** Draw in the look of the ship being flown, `look` without one. */
  follow_maker?: boolean;
  /** What the preview shows the player doing. */
  sample: FollowPage;
  pages: readonly BuiltinPageBody[];
  /** Page logic: what the player does to the page that shows; the first page otherwise. */
  follow?: Readonly<Partial<Record<FollowPage, string>>>;
  /** Rules tried before `follow` (an alert, landing gear down...). */
  rules?: readonly PageRule[];
}

export interface BuiltinDesign {
  about: string;
  order: number;
  sample: FollowPage;
  design: Design;
}

function logicOf(b: BuiltinDesignBody): PageLogic | undefined {
  if (b.pages.length < 2 || (!b.follow && !b.rules)) return undefined;
  const rules = FOLLOW_RULES.flatMap((r) => {
    const to = b.follow?.[r.context as FollowPage];
    return to ? [{ when: r.when, page: to }] : [];
  });
  return { on: true, rules: [...(b.rules ?? []), ...rules], default: b.pages[0]!.id, wait_ms: WAIT_MS_DEFAULT };
}

export function builtinDesign(b: BuiltinDesignBody): BuiltinDesign {
  const pages: DesignPage[] = b.pages.map((p) => ({
    id: p.id,
    name: p.name,
    ...(p.look ? { look: p.look } : {}),
    ...(p.parent ? { parent: p.parent } : {}),
    ...(p.shared ? { shared: p.shared } : {}),
    panels: Object.entries(p.panels).map(([id, panel]) => placeOf(id, [panel, ...(p.tabs?.[id] ?? [])])),
    forms: Object.fromEntries(SHAPES.map((s) => [s, Object.entries(p.forms[s]).map(([key, at]) => ({ p: key, x: at![0], y: at![1], w: at![2], h: at![3] }))])),
  }));
  const logic = logicOf(b);
  return {
    about: b.about,
    order: b.order,
    sample: b.sample,
    design: { kind: 'design', id: b.id, name: b.name, made_for: b.made_for, hints: { shape: b.shape, look: b.look, ...(b.follow_maker ? { follow_maker: true } : {}) }, pages, ...(logic ? { logic } : {}) },
  };
}
