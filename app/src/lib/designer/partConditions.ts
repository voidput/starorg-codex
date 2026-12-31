/**
 * What a part needs before it is offered (docs/plans/specs/game-overlay.md, "Parts that need
 * something"): a party part only while the player is in a relay room, a Navigation part only while
 * Navigation is on. A part that cannot work now is left out of the lists that add parts and
 * ready-made overlays (the overlay editor's Parts list, Build on screen's drawer, the ready-made
 * overlays); one quiet line per need says when they come back. Parts already in an overlay are never
 * touched: only offering is gated. Previews, pictures and the assistant's guide offer every part
 * (`ALL_MET`).
 *
 * A build without the relay (every shipped one since 2.3) never meets that need: the foot line then
 * says what is missing instead of when the parts come back (`absent`).
 *
 * A need is one row of `NEED_TABLE`: the element kinds that need it and its words. Whether it is met
 * comes from `NeedFacts`, read in the app window from the relay and plugin stores and in the game
 * overlay's window from the `plugins` and `relay` events (`factsFromPlugins`, `factsFromRelay`).
 *
 * Pure; node tests (tests/partconditions.test.ts).
 */
import type { PluginList } from '../contract/plugins.ts';
import { NAV_PLUGIN, RELAY_PLUGIN, notInstalled, pluginPhase, type PluginPhase } from '../plugins.ts';
import { designPanelRefs, type Design } from './designs.ts';
import { TEAM_KINDS, walk, type ElementKind, type Panel } from './panel.ts';
import type { OverlayDesign } from './overlayDesigns.ts';

export const NEEDS = ['relay', 'navigation'] as const;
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
  /** The same three while what they need is not in this version at all. */
  absent?: { why: string; parts: string; overlays: string };
}

/** Every need. Add a row here (and its fact in `metFrom`) to gate another kind of part. */
export const NEED_TABLE: Readonly<Record<Need, NeedDef>> = {
  relay: {
    kinds: TEAM_KINDS,
    why: 'Needs a relay room',
    parts: 'Party parts appear while you are in a relay room.',
    overlays: 'Overlays with party parts appear while you are in a relay room.',
    absent: {
      why: 'Needs the relay plugin',
      parts: 'Party parts need the relay plugin, which is not installed.',
      overlays: 'Overlays with party parts need the relay plugin, which is not installed.',
    },
  },
  navigation: {
    kinds: ['nav_strip', 'nav_radar', 'daylight'],
    why: 'Needs Navigation on',
    parts: 'Navigation parts appear when Navigation is on.',
    overlays: 'The Navigation overlay appears when Navigation is on.',
  },
};

export type NeedsMet = Readonly<Record<Need, boolean>> & {
  /** Unmet, and not in this version: nothing the player does here meets it. */
  readonly absent?: readonly Need[];
};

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

/** The needs of a cockpit: of every panel on every page, those behind a tab too. */
export function designNeeds(d: Pick<Design, 'pages'>, panelOf: (ref: string) => Pick<Panel, 'elements' | 'shapes'> | null | undefined): Need[] {
  const all = new Set(designPanelRefs(d).flatMap((ref) => panelNeeds(panelOf(ref))));
  return NEEDS.filter((n) => all.has(n));
}

/** The ready-made cockpits to offer: without those whose every page needs the relay while it is not there. `keep`: the one chosen already. */
export function offeredDesigns<T extends { design: Pick<Design, 'id' | 'pages'> }>(all: readonly T[], panelOf: (ref: string) => Pick<Panel, 'elements' | 'shapes'> | null | undefined, met: NeedsMet, keep?: string | null): readonly T[] {
  if (!met.absent?.includes('relay')) return all;
  return all.filter((b) => b.design.id === keep || !b.design.pages.every((p) => designNeeds({ pages: [p] }, panelOf).includes('relay')));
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
  const words = (n: Need) => (met.absent?.includes(n) && NEED_TABLE[n].absent) || NEED_TABLE[n];
  for (const it of rows) {
    const missing = needsOf(it).filter((n) => !met[n]);
    if (!missing.length) offered.push(it);
    else {
      hidden.push({ it, why: missing.map((n) => words(n).why) });
      for (const n of missing) unmet.add(n);
    }
  }
  return { offered, hidden, foot: NEEDS.filter((n) => unmet.has(n)).map((n) => words(n)[what]) };
}

// ---- Whether a need is met ------------------------------------------------------------------------

/** What the needs are worked out from. Kept in the Build on screen kit as it was at the start. */
export interface NeedFacts {
  /** Sharing with a relay is in this build and its plugin is on. */
  relay_plugin: boolean;
  /** Connected to a relay room now, sharing or only seeing the team. */
  relay_room: boolean;
  /** The relay plugin is not installed, or not in this version at all; left out when it has one, or when it is not known yet. */
  relay_absent?: true;
  /** Navigation's plugin is on (or the plugin list cannot be read: its parts then show as they are). */
  navigation: boolean;
}

export const NO_FACTS: NeedFacts = { relay_plugin: false, relay_room: false, navigation: false };

export function metFrom(f: NeedFacts): NeedsMet {
  return { relay: f.relay_plugin && f.relay_room, navigation: f.navigation, ...(f.relay_absent ? { absent: ['relay'] as const } : {}) };
}

/** Navigation counts as on: its switch is on, or the list cannot be read. Not while it is loading. */
export const navigationOn = (phase: PluginPhase): boolean => phase === 'on' || phase === 'unknown';

type RelayLike = { available?: boolean; plugin?: boolean; publisher?: { state?: string } | null };

/** The relay's facts from its status (`relay_status`); none before it is read. */
export function relayFacts(s: RelayLike | null | undefined): Pick<NeedFacts, 'relay_plugin' | 'relay_room' | 'relay_absent'> {
  return { relay_plugin: s?.available === true && s.plugin === true, relay_room: s?.publisher?.state === 'connected', ...(s?.available === false ? { relay_absent: true as const } : {}) };
}

/** A `plugins` event: the relay's and Navigation's switches. */
export function factsFromPlugins(f: NeedFacts, list: PluginList | null): NeedFacts {
  const { relay_absent: _, ...rest } = f;
  return { ...rest, relay_plugin: pluginPhase(list, RELAY_PLUGIN) === 'on', navigation: navigationOn(pluginPhase(list, NAV_PLUGIN)), ...(notInstalled(list, RELAY_PLUGIN) ? { relay_absent: true as const } : {}) };
}

/** A `relay` event: the connection. */
export function factsFromRelay(f: NeedFacts, e: { publisher?: { state?: string } | null } | null | undefined): NeedFacts {
  return { ...f, relay_room: e?.publisher?.state === 'connected' };
}

/** Facts as the kit carries them; null when there are none (an older kit, a sample: every need met). */
export function readFacts(v: unknown): NeedFacts | null {
  if (!v || typeof v !== 'object' || Array.isArray(v)) return null;
  const o = v as Record<string, unknown>;
  if (typeof o.relay_plugin !== 'boolean' || typeof o.relay_room !== 'boolean' || typeof o.navigation !== 'boolean') return null;
  return { relay_plugin: o.relay_plugin, relay_room: o.relay_room, navigation: o.navigation, ...(o.relay_absent === true ? { relay_absent: true as const } : {}) };
}

/** A kit row's needs as sent: known ones only, each once, in table order. */
export function readNeeds(v: unknown): Need[] {
  return Array.isArray(v) ? NEEDS.filter((n) => v.includes(n)) : [];
}
