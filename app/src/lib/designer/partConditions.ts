/**
 * What a part needs before it is offered (docs/plans/specs/game-overlay.md, "Parts that need
 * something"): a Navigation part only while Navigation is on. A part that cannot work now is left out of the lists that add parts and
 * ready-made overlays (the overlay editor's Parts list, Build on screen's drawer, the ready-made
 * overlays); one quiet line per need says when they come back. Parts already in an overlay are never
 * touched: only offering is gated. Previews, pictures and the assistant's guide offer every part
 * (`ALL_MET`).
 *
 * A need is one row of `NEED_TABLE`: the element kinds that need it and its words. Whether it is met
 * comes from `NeedFacts`, read in the app window from the plugin store and in the game
 * overlay's window from the `plugins` event (`factsFromPlugins`).
 *
 * Pure; node tests (tests/partconditions.test.ts).
 */
import type { PluginList } from '../contract/plugins.ts';
import { NAV_PLUGIN, pluginPhase, type PluginPhase } from '../plugins.ts';
import { walk, type ElementKind, type Panel } from './panel.ts';
import type { OverlayDesign } from './overlayDesigns.ts';

export const NEEDS = ['navigation'] as const;
export type Need = (typeof NEEDS)[number];

export interface NeedDef {
  /** The element kinds that need it: a panel with one of them anywhere needs it. */
  kinds: readonly ElementKind[];
  /** Why a hidden row is hidden, in a few words. */
  why: string;
  /** The Parts list's foot line while it is not met. */
  parts: string;
  /** The ready-made overlays' foot line while it is not met. */
  overlays: string;
}

/** Every need. Add a row here (and its fact in `metFrom`) to gate another kind of part. */
export const NEED_TABLE: Readonly<Record<Need, NeedDef>> = {
  navigation: {
    kinds: ['nav_strip', 'nav_radar', 'daylight'],
    why: 'Needs Navigation on',
    parts: 'Navigation parts appear when Navigation is on.',
    overlays: 'The Navigation overlay appears when Navigation is on.',
  },
};

export type NeedsMet = Readonly<Record<Need, boolean>>;

/** Every need met: previews, pictures, sample pages and a kit without facts. */
export const ALL_MET: NeedsMet = Object.fromEntries(NEEDS.map((n) => [n, true])) as Record<Need, boolean>;

// ---- What a part needs ---------------------------------------------------------------------------

/** The needs of a panel: of every element of every arrangement, nested ones too. In table order. */
export function panelNeeds(p: Pick<Panel, 'elements' | 'shapes'> | null | undefined): Need[] {
  if (!p) return [];
  const kinds = new Set<string>();
  for (const els of [p.elements, ...Object.values(p.shapes ?? {}).map((x) => x?.elements ?? [])]) walk(els, '', (e) => kinds.add(e.kind));
  return NEEDS.filter((n) => NEED_TABLE[n].kinds.some((k) => kinds.has(k)));
}

/** The needs of a whole overlay: of every panel on every page. A panel it cannot find needs nothing. */
export function overlayNeeds(d: Pick<OverlayDesign, 'pages'>, panelOf: (ref: string) => Pick<Panel, 'elements' | 'shapes'> | null | undefined): Need[] {
  const all = new Set<Need>();
  for (const pg of d.pages) for (const part of pg.parts) if (part.panel) for (const n of panelNeeds(panelOf(part.panel))) all.add(n);
  return NEEDS.filter((n) => all.has(n));
}

// ---- What is offered ------------------------------------------------------------------------------

export interface Gated<T> {
  /** The rows to show, in their order. */
  offered: T[];
  /** The rows left out, each with one reason per unmet need. */
  hidden: { it: T; why: string[] }[];
  /** One line per unmet need that hides a row, in table order. */
  foot: string[];
}

/** The rows whose needs are all met; the others with why, and the foot lines (`what`: which list). */
export function gate<T>(rows: readonly T[], needsOf: (it: T) => readonly Need[], met: NeedsMet, what: 'parts' | 'overlays' = 'parts'): Gated<T> {
  const offered: T[] = [];
  const hidden: Gated<T>['hidden'] = [];
  const unmet = new Set<Need>();
  for (const it of rows) {
    const missing = needsOf(it).filter((n) => !met[n]);
    if (!missing.length) offered.push(it);
    else {
      hidden.push({ it, why: missing.map((n) => NEED_TABLE[n].why) });
      for (const n of missing) unmet.add(n);
    }
  }
  return { offered, hidden, foot: NEEDS.filter((n) => unmet.has(n)).map((n) => NEED_TABLE[n][what]) };
}

// ---- Whether a need is met ------------------------------------------------------------------------

/** What the needs are worked out from. Kept in the Build on screen kit as it was at the start. */
export interface NeedFacts {
  /** Navigation's plugin is on (or the plugin list cannot be read: its parts then show as they are). */
  navigation: boolean;
}

export const NO_FACTS: NeedFacts = { navigation: false };

export function metFrom(f: NeedFacts): NeedsMet {
  return { navigation: f.navigation };
}

/** Navigation counts as on: its switch is on, or the list cannot be read. Not while it is loading. */
export const navigationOn = (phase: PluginPhase): boolean => phase === 'on' || phase === 'unknown';

/** A `plugins` event: Navigation's switch. */
export function factsFromPlugins(f: NeedFacts, list: PluginList | null): NeedFacts {
  return { ...f, navigation: navigationOn(pluginPhase(list, NAV_PLUGIN)) };
}

/** Facts as the kit carries them; null when there are none (an older kit, a sample: every need met). */
export function readFacts(v: unknown): NeedFacts | null {
  if (!v || typeof v !== 'object' || Array.isArray(v)) return null;
  const o = v as Record<string, unknown>;
  return typeof o.navigation === 'boolean' ? { navigation: o.navigation } : null;
}

/** A kit row's needs as sent: known ones only, each once, in table order. */
export function readNeeds(v: unknown): Need[] {
  return Array.isArray(v) ? NEEDS.filter((n) => v.includes(n)) : [];
}
