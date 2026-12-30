/**
 * Live values of plugins in the designer (docs/plans/specs/plugin-sandbox.md 22.11): what the
 * installed plugins declare, beside the signal catalogue and never in it. An id is
 * `plugin.<slug>.<name>`; no family of the catalogue is called `plugin` (scripts/gen-signals.ts).
 *
 * A plugin's value draws as any part draws its kind, and nothing more: no rule may name one
 * (rules.ts), no device, stream or overlay gets one, and a panel that shows one says whose it is
 * (`originWords`, drawn by PanelBody.svelte whatever the look or the document says).
 *
 * The declarations come from the window's store (lib/stores/pluginValues.svelte.ts) through
 * `usePluginSources`; until then there are none. Pure; node tests (tests/designerpluginvalues.test.ts).
 */
import type { PluginValueKind, PluginValueSource } from '../contract/plugins.ts';
import type { SignalWire } from '../contract/telemetry.ts';
import { isPcId, pcDef } from './pcValues.ts';
import { signalDef, type Family, type SignalDef, type SignalKind, type Unit } from './signals.ts';

const PREFIX = 'plugin.';

export const isPluginId = (id: string): boolean => id.startsWith(PREFIX);
export const pluginValueId = (slug: string, name: string): string => `${PREFIX}${slug}.${name}`;
/** `feed` of `plugin.feed.queue`. */
const slugOf = (id: string): string => id.split('.')[1] ?? '';

/** Null: not read yet. */
let sources: () => readonly PluginValueSource[] | null = () => null;

/** Where the declarations are read from. A getter, so that whoever draws from them follows a change. */
export function usePluginSources(get: () => readonly PluginValueSource[] | null): void {
  sources = get;
}

/** The declarations were read at least once: an id that is not in them is of no installed plugin. */
export const pluginSourcesKnown = (): boolean => sources() !== null;

function kindOf(k: PluginValueKind): SignalKind {
  switch (k.t) {
    case 'number':
      return { t: 'number', unit: k.unit as Unit, min: k.min, max: k.max, step: 0 };
    case 'state':
      return { t: 'state', keys: k.keys };
    case 'text':
      return { t: 'text', maxChars: k.max_chars };
    default:
      return { t: k.t };
  }
}

function defOfDecl(slug: string, name: string, kind: PluginValueKind): SignalDef {
  // Its own family, which the catalogue does not have: nothing that asks for one of the catalogue's finds it.
  return { id: pluginValueId(slug, name), family: 'plugin' as string as Family, kind: kindOf(kind), identity: false, since: 0, retired: null, verified: true, needsShip: false };
}

function pluginDef(id: string): SignalDef | undefined {
  const s = sources()?.find((x) => x.installed && x.slug === slugOf(id));
  const v = s?.values.find((x) => pluginValueId(s.slug, x.name) === id);
  return s && v ? defOfDecl(s.slug, v.name, v.kind) : undefined;
}

/** What an id is: the catalogue's entry, an installed plugin's declaration or one of this PC's own values. Undefined: none. */
export function defOf(id: string): SignalDef | undefined {
  return isPluginId(id) ? pluginDef(id) : isPcId(id) ? pcDef(id) : signalDef(id);
}

export interface PluginValueGroup {
  slug: string;
  /** The app's own name for the plugin. */
  name: string;
  defs: SignalDef[];
}

/** The declared values, plugin by plugin; only of those that are installed. */
export const pluginValueGroups = (): PluginValueGroup[] => groupsOf(sources() ?? []);

function groupsOf(list: readonly PluginValueSource[]): PluginValueGroup[] {
  return list.filter((s) => s.installed && s.values.length > 0).map((s) => ({ slug: s.slug, name: s.name, defs: s.values.map((v) => defOfDecl(s.slug, v.name, v.kind)) }));
}

/**
 * "from Feed" for a panel that reads these ids; null when none is a plugin's. The names are the
 * app's own; a plugin this app does not know (or has not read yet) is "a plugin".
 */
export function originWords(ids: readonly string[]): string | null {
  const names = new Set<string>();
  for (const id of ids) if (isPluginId(id)) names.add(sources()?.find((s) => s.slug === slugOf(id))?.name ?? 'a plugin');
  return names.size ? `from ${[...names].join(', ')}` : null;
}

/** Made-up values of what is declared, for the designer's sample data. */
export const samplePluginValues = (): Record<string, SignalWire> => sampleValuesOf(sources() ?? []);

export function sampleValuesOf(list: readonly PluginValueSource[]): Record<string, SignalWire> {
  const out: Record<string, SignalWire> = {};
  for (const g of groupsOf(list))
    for (const d of g.defs) {
      const k = d.kind;
      out[d.id] =
        k.t === 'number' ? k.min! + (k.max! - k.min!) * 0.6 : k.t === 'count' ? 3 : k.t === 'bool' ? true : k.t === 'state' ? { key: k.keys[0] ?? '', on: null, pending: false, caution: false } : 'Sample'.slice(0, k.t === 'text' ? k.maxChars : 0);
    }
  return out;
}
