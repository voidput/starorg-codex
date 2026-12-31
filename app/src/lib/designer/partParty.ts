/**
 * A part's own party list options put on its panel, apart from what the inspector offers
 * (partOptions.ts). Pure; node tests (tests/buildonscreen.test.ts).
 */
import type { Element, Panel, PartyEl } from './panel.ts';
import type { PartyOpts } from './overlayDesigns.ts';

/** Every element of a panel, the stacks' cases and the shapes' arrangements too. */
function* every(list: readonly Element[]): Generator<Element> {
  for (const el of list) {
    yield el;
    if (el.kind === 'stack') {
      for (const c of el.cases) yield* every(c.elements);
      if (el.else) yield* every(el.else);
    }
  }
}
export function* allOf(p: Panel): Generator<Element> {
  yield* every(p.elements);
  for (const s of Object.values(p.shapes ?? {})) if (s) yield* every(s.elements);
}

/** The panel lists the room (a party element somewhere in it). */
export const hasParty = (p: Panel | null | undefined): boolean => !!p && [...allOf(p)].some((e) => e.kind === 'party');

/** The options as a party element keeps them: absent where they are the default. */
function onElement(el: PartyEl, o: PartyOpts): PartyEl {
  const { hide_me: _a, squads: _b, my_squad_first: _c, my_squad_only: _d, ...rest } = el;
  return { ...rest, ...(o.hide_me ? { hide_me: true } : {}), ...(o.squads ? {} : { squads: false }), ...(o.my_squad_first ? {} : { my_squad_first: false }), ...(o.my_squad_only ? { my_squad_only: true } : {}) };
}
function onList(list: readonly Element[], o: PartyOpts): Element[] {
  return list.map((el) => {
    if (el.kind === 'party') return onElement(el, o);
    if (el.kind === 'stack') return { ...el, cases: el.cases.map((c) => ({ ...c, elements: onList(c.elements, o) })), ...(el.else ? { else: onList(el.else, o) } : {}) };
    return el;
  });
}

/** The panel as a part with its own party options draws it; the same panel without any. */
export function withParty(p: Panel, o: PartyOpts | undefined): Panel {
  if (!o || !hasParty(p)) return p;
  const shapes = p.shapes ? Object.fromEntries(Object.entries(p.shapes).map(([k, s]) => [k, s ? { elements: onList(s.elements, o) } : s])) : undefined;
  return { ...p, elements: onList(p.elements, o), ...(shapes ? { shapes } : {}) };
}
