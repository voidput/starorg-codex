/**
 * The cockpit layouts file in the in-browser mock: the Rust rules (contract/cockpit.rs) over a
 * document in memory: `rev` counts up, a stale `base_rev` is refused, the envelope and the
 * 1 MiB cap are checked. Pure, so node tests run it.
 */
import type * as C from './cockpit';
import { addPage, addPanel, newDesign, nextPanelId } from '../designer/designs.ts';
import { BUILTIN_LOOKS } from '../designer/look.ts';

type Fail = (code: 'invalid' | 'stale' | 'needs-decision', message: string) => never;

const ID = /^[A-Za-z0-9_-]{1,64}$/;
const isObj = (v: unknown) => !!v && typeof v === 'object' && !Array.isArray(v);

/** Why Rust would refuse this document's envelope, or null. */
export function envelopeProblem(d: C.CockpitDoc): string | null {
  if (d.v !== 1) return `Cockpit layouts version ${d.v} cannot be saved by this version.`;
  for (const [what, m, cap] of [['panels', d.panels, 256], ['looks', d.looks, 64]] as const) {
    if (!isObj(m)) return `${what} is not an object.`;
    const keys = Object.keys(m);
    if (keys.length > cap) return `At most ${cap} ${what} can be saved.`;
    for (const k of keys) {
      if (!ID.test(k)) return `Not an id for ${what}.`;
      if (!isObj((m as Record<string, unknown>)[k])) return `${what}.${k} is not an object.`;
    }
  }
  if (!Array.isArray(d.layouts) || d.layouts.length > 16 || d.layouts.some((l) => !isObj(l))) return 'At most 16 layouts, each an object.';
  for (const [k, v] of Object.entries(d.overlays ?? {})) if (!/^panel-[1-8]$/.test(k) || !isObj(v)) return `Not a panel overlay slot: ${k.slice(0, 24)}`;
  for (const [k, v] of Object.entries(d.overlay_designs ?? {})) if (!/^overlay-[1-8]$/.test(k) || !isObj(v)) return `Not an overlay design slot: ${k.slice(0, 24)}`;
  if (d.before !== undefined && !isObj(d.before)) return 'before is not an object.';
  if (d.headers !== undefined && !isObj(d.headers)) return 'headers is not an object.';
  return null;
}

/**
 * A demo document for renders (`&designer=demo`): one panel, one look and one two-page design of
 * the user's own, all synthetic.
 */
export function demoCockpitDoc(): C.CockpitDoc {
  let d = newDesign('design-demo0001', 'Flight deck', 'wide', 'conduit', 'touch');
  const add = (pi: number, ref: string, size: [number, number]) => {
    d = addPanel(d, pi, 'wide', ref, size, {}, nextPanelId(d.pages[pi]!)) ?? d;
  };
  d.pages[0]!.name = 'Flight';
  for (const [ref, size] of [['builtin-speed', [6, 6]], ['builtin-heading', [6, 6]], ['builtin-altitude', [6, 6]], ['panel-demo0001', [6, 6]], ['builtin-fuel', [8, 6]], ['builtin-shields', [8, 6]], ['builtin-g', [8, 6]]] as const) add(0, ref, [...size]);
  d = addPage(d, 'Systems') ?? d;
  for (const [ref, size] of [['builtin-power', [8, 6]], ['builtin-lamps', [8, 6]], ['builtin-gear-lights', [8, 6]], ['builtin-assists', [12, 6]], ['builtin-vitals', [12, 6]]] as const) add(1, ref, [...size]);
  // Page logic: the built-in list, on foot showing Systems.
  d.logic = { ...d.logic!, rules: d.logic!.rules.map((r) => (JSON.stringify(r.when).includes('game.on_foot') ? { ...r, page: d.pages[1]!.id } : r)) };
  const landing = {
    format: 'starorg-codex-panel',
    version: 1,
    name: 'Landing',
    title: 'Landing',
    size: { default: [6, 6], min: [4, 4], max: [12, 12] },
    elements: [
      { kind: 'readout', at: [0, 0, 12, 9], signal: 'ship.speed', label: 'Speed', format: 'int', unit: 'm/s', tones: [{ above: 200, tone: 'warn' }] },
      { kind: 'readout', at: [12, 0, 12, 9], signal: 'ship.altitude', label: 'Altitude', format: 'distance' },
      { kind: 'lamp', at: [0, 9, 12, 8], signal: 'control.gear', label: 'Gear' },
      { kind: 'button', at: [12, 9, 12, 8], action: 'v_lights', label: 'Lights', state: 'control.lights' },
      { kind: 'stack', at: [0, 17, 24, 7], cases: [{ when: { signal: 'control.gear', is: 'DOWN' }, elements: [{ kind: 'text', at: [0, 17, 24, 7], text: 'Gear down: clear to land', role: 'label', align: 'center' }] }], else: [{ kind: 'bar', at: [0, 17, 24, 7], signal: 'ship.fuel.hydrogen', label: 'Fuel' }] },
    ],
  };
  const night = { ...JSON.parse(JSON.stringify(BUILTIN_LOOKS.ops)), name: 'Night shift', colour: { ...BUILTIN_LOOKS.ops.colour, accent: '#e0a63c', on_accent: '#160f02', track: '#e0a63c29' } };
  return { v: 1, rev: 1, panels: { 'panel-demo0001': landing as never }, looks: { 'look-demo0001': night }, layouts: [JSON.parse(JSON.stringify(d))] };
}

/** A seed with a header row for all displays (`&header=`). */
export const withHeaderRow = (seed: C.CockpitDoc | null, id: string | null): C.CockpitDoc | null => (id ? { ...(seed ?? { v: 1, rev: 1, panels: {}, looks: {}, layouts: [], overlays: {} }), headers: { default: id } } : seed);

/**
 * `&designer=groups`: the same with one design of eleven pages (scripts/check-page-groups.cjs):
 * pages under Flight, two always one press away, a place with three tabs, a key to all pages.
 * `&instrument=` draws it in that style.
 */
export function groupsCockpitDoc(instrument: string | null = null): C.CockpitDoc {
  const doc = demoCockpitDoc();
  const keys = { format: 'starorg-codex-panel', version: 1, name: 'Page keys', size: { default: [8, 4], min: [4, 2], max: [24, 12] }, elements: [{ kind: 'pages', at: [0, 0, 12, 24], go: 'overview' }, { kind: 'pages', at: [12, 0, 12, 24], go: 'back' }] };
  // Always at a caution, for the mark on a tab that is not open.
  const watch = { format: 'starorg-codex-panel', version: 1, name: 'Fast', size: { default: [8, 6], min: [4, 2], max: [24, 12] }, elements: [{ kind: 'readout', at: [0, 0, 24, 24], signal: 'ship.speed', label: 'Speed', tones: [{ above: 1, tone: 'warn' }] }] };
  let d = newDesign('design-groups01', 'Whole cockpit', 'wide', 'hud', 'touch');
  const fill = (pi: number, parts: readonly (readonly [string, [number, number]])[]) => {
    for (const [ref, size] of parts) d = addPanel(d, pi, 'wide', ref, size, {}, nextPanelId(d.pages[pi]!)) ?? d;
  };
  d.pages[0]!.name = 'Flight';
  fill(0, [['builtin-speed', [8, 6]], ['builtin-fuel', [8, 6]], ['builtin-shields', [8, 6]], ['builtin-g', [8, 6]], ['panel-keys0001', [8, 6]]]);
  d.pages[0]!.panels[1]!.tabs = ['builtin-power', 'panel-watch001'];
  const more: [string, { parent?: string; shared?: true }, string][] = [
    ['Targets', { parent: 'page-1' }, 'builtin-threats'], ['Power', { parent: 'page-1' }, 'builtin-power'], ['Landing', { parent: 'page-1' }, 'panel-demo0001'],
    ['Turret', {}, 'builtin-guns'], ['Ground vehicle', {}, 'builtin-speed'], ['On foot', {}, 'builtin-vitals'], ['Mining', {}, 'builtin-fuel'],
    ['Missions', { shared: true }, 'builtin-lamps'], ['Stats', { shared: true }, 'builtin-g'], ['This session', { parent: 'page-9' }, 'builtin-heading'],
  ];
  for (const [name, group, ref] of more) {
    d = addPage(d, name) ?? d;
    Object.assign(d.pages.at(-1)!, group);
    fill(d.pages.length - 1, [[ref, [12, 8]], ['panel-keys0001', [8, 4]]]);
  }
  const page = (n: string) => d.pages.find((p) => p.name === n)!.id;
  if (instrument) d.hints = { ...d.hints, instrument: instrument as never };
  d.logic = { on: true, rules: [{ when: { signal: 'game.on_foot', is: true }, page: page('On foot') }], default: 'page-1', wait_ms: 0 };
  return { ...doc, panels: { ...doc.panels, 'panel-keys0001': keys as never, 'panel-watch001': watch as never }, layouts: [JSON.parse(JSON.stringify(d))] };
}

/** `fileState`: how the file reads before the first save (`damaged`, `newer`: renders of the notices). */
export function createCockpitMock(fail: Fail, seed: C.CockpitDoc | null = null, fileState: 'damaged' | 'newer' | null = null) {
  let stored: C.CockpitDoc | null = seed;
  let state: 'damaged' | 'newer' | null = fileState;
  const empty = (): C.CockpitDoc => ({ v: 1, rev: 0, panels: {}, looks: {}, layouts: [], overlays: {} });
  const handlers = {
    cockpit_layouts_get: (): C.CockpitLayoutsView => (state ? { doc: empty(), state } : stored ? { doc: structuredClone(stored), state: 'ok' } : { doc: empty(), state: 'none' }),
    cockpit_layouts_save: ({ req }: { req: C.CockpitLayoutsSave }): C.CockpitLayoutsView => {
      if (state === 'newer') fail('needs-decision', 'The cockpit layouts file was made by a newer version of the app; this version does not write over it.');
      if (state === 'damaged') {
        state = null;
        stored = null;
      }
      const rev = stored?.rev ?? 0;
      if (req.base_rev !== rev) fail('stale', `The cockpit layouts changed in another window (now revision ${rev}, this edit started from ${req.base_rev}).`);
      const p = envelopeProblem(req.doc);
      if (p) fail('invalid', p);
      const doc: C.CockpitDoc = { v: 1, rev: rev + 1, panels: structuredClone(req.doc.panels), looks: structuredClone(req.doc.looks), layouts: structuredClone(req.doc.layouts), overlays: structuredClone(req.doc.overlays ?? {}), ...(Object.keys(req.doc.overlay_designs ?? {}).length ? { overlay_designs: structuredClone(req.doc.overlay_designs) } : {}), ...(req.doc.before ? { before: structuredClone(req.doc.before) } : {}), ...(req.doc.headers ? { headers: structuredClone(req.doc.headers) } : {}) };
      if (JSON.stringify(doc, null, 2).length > 1048576) fail('invalid', 'The cockpit layouts are over the 1 MiB cap.');
      stored = doc;
      return { doc: structuredClone(doc), state: 'ok' };
    },
  };
  return { handlers };
}
