/**
 * What a panel shows, as one of the built-in panels' own groups (Flight, On foot, ...), for the
 * lists a player finds panels in (partList.ts, "What it shows"). Worked out each time and never saved.
 *
 * The rule. Everything the panel draws counts for a subject, once however often it is drawn, nested
 * elements and every shape's arrangement included:
 *
 * - a value counts 1 for the subject of its signal (numbered ones, as gun 1 to 8, count together);
 * - a kind with a source of its own (the body, the party, a wheel, the planet radar, ...) counts 2;
 * - a key counts 1 for the subject of its action, or a half for Controls when the action has none:
 *   nearly every panel may carry a gear or a mode key;
 * - alerts count 3 at most together, and for Status when they are of three subjects or more;
 * - a signal that only decides when something shows (Show when, a stack's cases, what a key needs)
 *   counts a quarter, and what only says where the player
 *   sits (in a ship, on foot) or that the game is there nothing.
 *
 * The subject with two thirds of the count is the panel's. Less is "Mixed"; nothing known to count
 * is "Other". No signal tells a ground vehicle's speed from a ship's, or says what a mining laser
 * does: a panel shown only in ground vehicles is Ground vehicle, one only while mining or salvaging Mining.
 *
 * Pure; node tests (tests/paneltopic.test.ts) hold every built-in panel against its own group.
 */
import './wheelMenu.ts';
import { PANEL_GROUPS } from './builtins/index.ts';
import { panelOffers } from './overlayEdit.ts';
import type { PackItem } from './packItems.ts';
import type { Listed } from './partList.ts';
import { TEAM_KINDS, actionsOf, pressesOf, signalsOf, walk, type Element, type Panel } from './panel.ts';
import { ruleSignals } from './rules.ts';
import { SHAPES } from './shapes.ts';

/** A group id of the built-in panels, or neither one subject nor none known. */
export type TopicId = string;
export const MIXED: TopicId = 'mixed';
export const OTHER: TopicId = 'other';

/** Built-in groups that say how a panel is made, not what it shows: a player's panel is never put there. */
export const FORM_GROUPS: readonly string[] = ['dash', 'showcase', 'everywhere', 'overlay'];

/** The share of the count one subject needs. */
export const TOPIC_SHARE = 2 / 3;

/** First match wins. `null`: says nothing about the subject. */
const SIGNAL_TOPICS: readonly (readonly [RegExp, TopicId | null])[] = [
  // Where the player sits, and the link every level reads beside its own value.
  [/^game\.(mode|in_ship|on_foot|locomotion|link|running)$|^ship\.(class|vehicle_type)$/, null],
  [/^alert\.(boost_|gear_overspeed|g_load|pull_up|proximity)/, 'flight'],
  [/^alert\.(hydrogen_|quantum_low|hull_)/, 'systems'],
  [/^alert\.(shield|missile_|hit_warning|decoys_|noise_)/, 'combat'],
  [/^alert\.(oxygen_|health_|hunger_|thirst_|radiation|body_|unbreathable|crimestat_|leaving_armistice|you_|corpse|heart_rate|injury_)/, 'foot'],
  [/^alert\.qt_/, 'quantum'],
  [/^alert\.contract_/, 'missions'],
  [/^alert\.refinery_/, 'mining'],
  [/^alert\./, 'status'],
  [/^ship\.(speed|vertical_speed|heading|altitude|altitude_radar|g|g_peak|boost|atmosphere|landed|cruise)(\.|$)|^control\.ifcs\./, 'flight'],
  [/^ship\.quantum\.|^ship\.lamp\.qdrv$|^control\.quantum_drive$|^game\.log\.quantum_/, 'quantum'],
  [/^ship\.(shield|face\d|guns?\d*|countermeasures)(\.|$)|^ship\.lamp\.(misl|hit)$|^ship\.power\.shield_emitters$|^control\.(weapons\.|operator_guns$|power\.shields$)/, 'combat'],
  [/^ship\.|^control\.power\./, 'systems'],
  [/^control\./, 'controls'],
  [/^actor\.|^game\.(armistice|crime_stat)$|^game\.log\.injuries/, 'foot'],
  [/^mission\.(server\.|session\.disconnects$)|^game\.log\.disconnect/, 'status'],
  [/^mission\.|^game\.log\.(contract_|blueprint_)/, 'missions'],
  [/^game\.log\.refinery_/, 'mining'],
  [/^game\.log\./, 'gamelog'],
  [/^game\.|^identity\./, 'status'],
  [/^nav\./, 'nav'],
  [/^timers\./, 'timers'],
  [/^pc\./, 'pc'],
];

/** The subject of a signal; `OTHER` for one of a plugin or a later version, null where it says none. */
export function signalTopic(id: string): TopicId | null {
  const hit = SIGNAL_TOPICS.find(([re]) => re.test(id));
  return hit ? hit[1] : OTHER;
}

/** Kinds with a source of their own: what they read is not looked at. */
const KIND_TOPICS: Readonly<Partial<Record<Element['kind'], TopicId>>> = {
  ...Object.fromEntries(TEAM_KINDS.map((k) => [k, 'team'])),
  body: 'foot',
  emotes: 'foot',
  guns: 'combat',
  shield: 'combat',
  ship: 'combat',
  jump_view: 'quantum',
  nav_strip: 'nav',
  nav_radar: 'nav',
  daylight: 'nav',
  qt_floor: 'pc',
  timers: 'timers',
  map: 'missions',
  logbook: 'missions',
  sounds: 'controls',
  app_switch: 'controls',
  page: 'controls',
  pages: 'controls',
  wheel: 'wheels',
  wheel_menu: 'wheels',
};

const ACTION_TOPICS: readonly (readonly [RegExp, TopicId])[] = [
  // Changing the ship's mode is a switch, whatever the mode is for; so are the flight assists (no line of their own).
  [/^v_set_\w+_mode$|^v_master_mode_/, 'controls'],
  [/^emote_|^pc_|^visor_|^toggle_flashlight$|^toggleEquipHelmet$|^mobiglas$/, 'foot'],
  [/mining|salvage/, 'mining'],
  [/^v_(weapon|missile|target_(?!hail)|shield)/, 'combat'],
  [/countermeasure|gimbal/, 'combat'],
];
/** The subject of an action a key sends; Controls when it has none of its own. */
export const actionTopic = (action: string): TopicId => ACTION_TOPICS.find(([re]) => re.test(action))?.[1] ?? 'controls';

/** The signals an element only waits for: Show when and what a key needs. */
function gatesOf(e: Element): string[] {
  return [...('show' in e && e.show ? ruleSignals(e.show) : []), ...('enabled' in e && e.enabled ? ruleSignals(e.enabled.when) : []), ...pressesOf(e).flatMap((x) => (x.press.enabled ? ruleSignals(x.press.enabled.when) : []))];
}

/** An element without its conditions, so only what it draws is read. */
function bare(e: Element): Element {
  const { show: _s, enabled: _e, press: _p, ...rest } = e as Element & { show?: unknown; enabled?: unknown; press?: unknown };
  return (e.kind === 'lamps' ? { ...rest, items: e.items.map(({ press: _i, ...x }) => x) } : rest) as Element;
}

const drawnSignals = (e: Element): string[] => signalsOf({ elements: [bare(e)] } as unknown as Panel);
const together = (id: string): string => id.replace(/\d+/g, '#');

/** What counts for which subject, by the rule above. */
export function topicCounts(panel: Pick<Panel, 'elements' | 'shapes'>): Map<TopicId, number> {
  const drawn = new Map<string, TopicId>();
  const gates = new Map<string, TopicId>();
  const alerts = new Map<string, TopicId>();
  const kinds = new Set<Element['kind']>();
  const keys = new Set<string>();
  const put = (to: Map<string, TopicId>, id: string) => {
    const t = signalTopic(id);
    if (t) to.set(together(id), t);
  };
  for (const els of [panel.elements, ...SHAPES.map((s) => panel.shapes?.[s]?.elements ?? [])]) walk(els, '', (e) => {
    for (const id of gatesOf(e)) put(gates, id);
    if (e.kind === 'stack') {
      for (const c of e.cases) for (const id of ruleSignals(c.when)) put(gates, id);
      return;
    }
    if (KIND_TOPICS[e.kind]) return void kinds.add(e.kind);
    if (e.kind === 'placeholder') return void drawn.set(`kind ${e.wanted}`, OTHER);
    // An indicator that also presses is about what it reads.
    const actions = pressesOf(e).length ? [] : actionsOf(e);
    // A key's lamp is part of the key.
    if (actions.length) return actions.forEach((a) => keys.add(a.action));
    for (const id of drawnSignals(e)) put(id.startsWith('alert.') ? alerts : drawn, id);
  });

  const out = new Map<TopicId, number>();
  const add = (t: TopicId, n: number) => out.set(t, (out.get(t) ?? 0) + n);
  for (const t of drawn.values()) add(t, 1);
  for (const k of kinds) add(KIND_TOPICS[k]!, 2);
  for (const a of keys) {
    const t = actionTopic(a);
    add(t, t === 'controls' ? 0.5 : 1);
  }
  const each = Math.min(1, 3 / alerts.size);
  const many = new Set(alerts.values()).size >= 3;
  for (const t of alerts.values()) add(many ? 'status' : t, each);
  for (const [id, t] of gates) if (!drawn.has(id) && !alerts.has(id)) add(t, 0.25);
  return out;
}

/** The built-in group a panel would be in, `MIXED` or `OTHER`. */
export function topicOf(panel: Pick<Panel, 'elements' | 'shapes' | 'needs'>): TopicId {
  const only = panel.needs?.context ?? [];
  if (only.length && only.every((c) => c === 'ground')) return 'ground';
  if (only.length && only.every((c) => c === 'mining' || c === 'salvage')) return 'mining';
  const counts = [...topicCounts(panel)].sort((a, b) => b[1] - a[1]);
  const all = counts.reduce((n, [, c]) => n + c, 0);
  if (!all) return OTHER;
  const [best, n] = counts[0]!;
  // A hair under, for sums of thirds and quarters.
  return n / all >= TOPIC_SHARE - 1e-9 ? best : MIXED;
}

export interface Topic {
  id: TopicId;
  name: string;
  /** Its place among the groups. */
  order: number;
}

const TOPICS: ReadonlyMap<TopicId, Topic> = new Map([
  ...PANEL_GROUPS.map((g, i): [TopicId, Topic] => [g.id, { id: g.id, name: g.label, order: i }]),
  [MIXED, { id: MIXED, name: 'Mixed', order: 1000 }],
  [OTHER, { id: OTHER, name: 'Other', order: 1001 }],
]);
const OWN_GROUP: ReadonlyMap<string, TopicId> = new Map(PANEL_GROUPS.flatMap((g) => Object.keys(g.panels).map((id): [string, TopicId] => [id, g.id])));
/** Worked out once a panel: the lists ask again at every key of a search. */
const known = new WeakMap<object, Topic>();

/** The group a list shows a panel in: a built-in one its own, any other by the rule. */
export function topicFor(ref: string | null, panel: Panel): Topic {
  const own = ref === null ? undefined : OWN_GROUP.get(ref);
  if (own) return TOPICS.get(own)!;
  let t = known.get(panel);
  if (!t) known.set(panel, (t = TOPICS.get(topicOf(panel)) ?? TOPICS.get(OTHER)!));
  return t;
}

/** A panel's row in a list to find panels in. */
export interface PanelRow extends Listed {
  ref: string;
  panel: Panel;
  topic: Topic;
  cells: readonly [number, number];
}

/** Every panel there is to put on a page: the player's, the built-in ones, the packs'. */
export const panelRows = (own: Readonly<Record<string, { panel: Panel }>>, packs: readonly PackItem[]): PanelRow[] =>
  panelOffers(own, packs).map((o) => ({ ref: o.ref, name: o.panel.name, from: o.from, panel: o.panel, cells: o.panel.size.default, topic: topicFor(o.from === 'yours' ? null : o.ref, o.panel) }));
