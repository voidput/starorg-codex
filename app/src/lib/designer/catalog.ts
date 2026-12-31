/**
 * The designer's signal catalogue as the picker shows it (docs/plans/specs/v2-panel-designer.md
 * 5.1 "Signals (by family, searchable, each with its live value and type)"): plain words for ids
 * and kinds, grouped by family, filtered by what an element can draw. Identity-class signals are
 * never offered (they are not shown on any surface; `nav.*` is, where the player shows it), retired ones neither. Pure; node tests
 * (tests/designercatalog.test.ts).
 */
import { humanName } from '../telemetry.ts';
import { validActionName } from './panel.ts';
import { PC_GROUP, isPcId, pcLabel, pcOffered, pcSearch } from './pcValues.ts';
import { isPluginId, pluginValueGroups } from './pluginValues.ts';
import { SIGNALS, type Family, type SignalDef } from './signals.ts';
import { neverShown } from './values.ts';

export const FAMILY_LABEL: Readonly<Record<Family, string>> = {
  ship: 'Ship',
  control: 'Controls',
  alert: 'Alerts',
  mission: 'Missions',
  game: 'Game and link',
  identity: 'Identity',
  actor: 'You',
  nav: 'Navigation',
  timers: 'Timers',
};
const FAMILY_ORDER: readonly Family[] = ['ship', 'actor', 'control', 'alert', 'mission', 'nav', 'timers', 'game'];

const WORD_FIX: Readonly<Record<string, string>> = { ifcs: 'IFCS', g: 'G', qt: 'QT', esp: 'ESP', vtol: 'VTOL', fps: 'FPS', id: 'id' };

/** "ship.fuel.hydrogen" -> "Fuel hydrogen"; "control.ifcs.g_safe" -> "IFCS g safe"; "plugin.feed.queue" -> "Queue" (its group or its panel says whose). */
export function signalWords(id: string): string {
  if (isPcId(id)) return pcLabel(id);
  const parts = id.split('.').slice(isPluginId(id) ? 2 : 1).join(' ').split(/[_ ]+/).filter(Boolean);
  const words = parts.map((w) => WORD_FIX[w] ?? w);
  const s = words.join(' ');
  return s ? s[0]!.toUpperCase() + s.slice(1) : id;
}

/** The kind in a few words: "number, m/s, 0 to 1500", "state: UP, DOWN". */
export function kindWords(def: SignalDef): string {
  const k = def.kind;
  switch (k.t) {
    case 'number': {
      const range = k.min !== null && k.max !== null ? `, ${k.min} to ${k.max}` : '';
      return `number${k.unit ? `, ${k.unit}` : ''}${range}`;
    }
    case 'state':
      return `state: ${k.keys.join(', ')}`;
    case 'bool':
      return 'yes or no';
    case 'count':
      return 'count';
    case 'ratios':
      return `levels (${k.maxLen})`;
    case 'alert_level':
      return `alert (${k.severity})`;
    case 'alert_pulse':
      return `alert pulses (${k.severity})`;
    case 'pulse':
      return 'pulses';
    case 'time_ms':
      return 'time';
    case 'text':
      return 'text';
  }
}

export interface SignalGroup {
  /** A family of the catalogue, `pc` (this PC's own values) or `plugin-<slug>`. */
  family: string;
  label: string;
  signals: SignalDef[];
}

/**
 * Signals an element may bind, grouped by family, matching `query` (words or id, any order).
 * `plugins`: what is no signal after them, this PC's own values and the installed plugins' live values, a
 * group each. Never for a rule.
 */
export function pickableSignals(filter: (d: SignalDef) => boolean = () => true, query = '', plugins = false): SignalGroup[] {
  const terms = query.toLowerCase().split(/\s+/).filter(Boolean);
  const hit = (d: SignalDef) => {
    if (!terms.length) return true;
    const hay = `${d.id} ${signalWords(d.id)} ${kindWords(d)} ${pcSearch(d.id)}`.toLowerCase();
    return terms.every((t) => hay.includes(t));
  };
  const own: SignalGroup[] = FAMILY_ORDER.map((family) => ({
    family,
    label: FAMILY_LABEL[family],
    signals: SIGNALS.filter((d) => d.family === family && !neverShown(d) && d.retired === null && filter(d) && hit(d)),
  }));
  const here: SignalGroup[] = plugins ? [{ family: 'pc', label: PC_GROUP, signals: pcOffered().filter((d) => filter(d) && hit(d)) }] : [];
  const theirs = plugins ? pluginValueGroups().map((g) => ({ family: `plugin-${g.slug}`, label: `Plugin: ${g.name}`, signals: g.defs.filter((d) => filter(d) && hit(d)) })) : [];
  return [...own, ...here, ...theirs].filter((g) => g.signals.length > 0);
}

// ---- Actions (a button's action picker) -----------------------------------------------------------

export interface ActionChoice {
  action: string;
  /** Its own name in plain words. */
  words: string;
  dangerous: boolean;
}

export interface ActionGroup {
  label: string;
  actions: ActionChoice[];
}

/**
 * The actions a button may press, grouped: the game's own list when it answers (by its
 * categories), else the actions this app knows by name. Only names that pass the gate's rule
 * (`validActionName`); dangerous ones marked (they always ask, with their real name).
 */
export function actionChoices(game: readonly { action_name: string; category: string }[] | null, opts: { dangerous: readonly string[]; known: readonly string[]; query?: string }): ActionGroup[] {
  const terms = (opts.query ?? '').toLowerCase().split(/\s+/).filter(Boolean);
  const hit = (a: string) => !terms.length || terms.every((t) => `${a} ${humanName(a)}`.toLowerCase().includes(t));
  const choice = (a: string): ActionChoice => ({ action: a, words: humanName(a), dangerous: opts.dangerous.includes(a) });
  if (game && game.length) {
    const by = new Map<string, string[]>();
    for (const g of game) {
      if (!validActionName(g.action_name) || !hit(g.action_name)) continue;
      const list = by.get(g.category) ?? [];
      if (!list.includes(g.action_name)) list.push(g.action_name);
      by.set(g.category, list);
    }
    return [...by.entries()].map(([c, list]) => ({ label: humanName(c), actions: list.map(choice) }));
  }
  const known = [...new Set(opts.known)].filter((a) => validActionName(a) && hit(a)).sort((a, b) => humanName(a).localeCompare(humanName(b)));
  return known.length ? [{ label: 'Actions this app knows', actions: known.map(choice) }] : [];
}

/** The keys a `map` can rename for a signal: a state's keys, yes / no, an alert's active / clear. */
export function mapKeysFor(def: SignalDef | undefined): string[] {
  const k = def?.kind;
  if (!k) return [];
  if (k.t === 'state') return [...k.keys];
  if (k.t === 'bool') return ['true', 'false'];
  if (k.t === 'alert_level') return ['active', 'clear'];
  return [];
}
