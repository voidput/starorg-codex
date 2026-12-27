/**
 * What Build on screen's inspector sets on a part (docs/plans/specs/game-overlay.md, Build on
 * screen), apart from its place and size: when it shows, by the page logic's contexts, and its own
 * party list options, put on its panel when it is drawn. Pure; node tests
 * (tests/buildonscreen.test.ts).
 */
import type { Element, Panel, PartyEl } from './panel.ts';
import { FOLLOW_RULES } from './pageLogic.ts';
import type { PartyOpts } from './overlayDesigns.ts';
import type { Rule } from './rules.ts';

// ---- When it shows ------------------------------------------------------------------------------

/** The choices of **Shows**: always, or one context of the page logic, in the Follow table's order. */
export const SHOW_CHOICES: readonly { id: string; label: string; rule: Rule | undefined }[] = [
  { id: 'always', label: 'Always', rule: undefined },
  ...['ship', 'foot', 'ground', 'quantum', 'mining', 'salvage'].map((c) => {
    const f = FOLLOW_RULES.find((r) => r.context === c)!;
    return { id: c, label: f.label, rule: f.when };
  }),
];

/** JSON with its keys in order, so two equal rules read the same however they were built. */
function canon(v: unknown): string {
  if (Array.isArray(v)) return `[${v.map(canon).join(',')}]`;
  if (v && typeof v === 'object') {
    return `{${Object.keys(v)
      .sort()
      .map((k) => `${JSON.stringify(k)}:${canon((v as Record<string, unknown>)[k])}`)
      .join(',')}}`;
  }
  return JSON.stringify(v);
}

/** Which choice a part's rule is; `own`: a rule made in the editor, none of them. */
export function showChoice(rule: Rule | undefined): string {
  if (!rule) return 'always';
  const c = canon(rule);
  return SHOW_CHOICES.find((x) => x.rule && canon(x.rule) === c)?.id ?? 'own';
}

/** The rule of a choice, a copy; undefined: always (or not a choice). */
export function showRule(id: string): Rule | undefined {
  const r = SHOW_CHOICES.find((x) => x.id === id)?.rule;
  return r ? (structuredClone(r) as Rule) : undefined;
}

// ---- Party list options -------------------------------------------------------------------------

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
function* allOf(p: Panel): Generator<Element> {
  yield* every(p.elements);
  for (const s of Object.values(p.shapes ?? {})) if (s) yield* every(s.elements);
}

/** The panel lists the room (a party element somewhere in it). */
export const hasParty = (p: Panel | null | undefined): boolean => !!p && [...allOf(p)].some((e) => e.kind === 'party');

/** What the panel's own first party list says, as the part's options would. */
export function panelParty(p: Panel | null | undefined): PartyOpts {
  const el = p ? ([...allOf(p)].find((e) => e.kind === 'party') as PartyEl | undefined) : undefined;
  return { hide_me: el?.hide_me === true, squads: el?.squads !== false, my_squad_first: el?.my_squad_first !== false, my_squad_only: el?.my_squad_only === true };
}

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
