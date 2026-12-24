/**
 * The cockpit layouts file in the in-browser mock: the Rust rules (contract/cockpit.rs) over a
 * document in memory: `rev` counts up, a stale `base_rev` is refused, the envelope and the
 * 1 MiB cap are checked. Pure, so node tests run it.
 */
import type * as C from './cockpit';

type Fail = (code: 'invalid' | 'stale', message: string) => never;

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
  return null;
}

export function createCockpitMock(fail: Fail) {
  let stored: C.CockpitDoc | null = null;
  const empty = (): C.CockpitDoc => ({ v: 1, rev: 0, panels: {}, looks: {}, layouts: [] });
  const handlers = {
    cockpit_layouts_get: (): C.CockpitLayoutsView => (stored ? { doc: structuredClone(stored), state: 'ok' } : { doc: empty(), state: 'none' }),
    cockpit_layouts_save: ({ req }: { req: C.CockpitLayoutsSave }): C.CockpitLayoutsView => {
      const rev = stored?.rev ?? 0;
      if (req.base_rev !== rev) fail('stale', `The cockpit layouts changed in another window (now revision ${rev}, this edit started from ${req.base_rev}).`);
      const p = envelopeProblem(req.doc);
      if (p) fail('invalid', p);
      const doc: C.CockpitDoc = { v: 1, rev: rev + 1, panels: structuredClone(req.doc.panels), looks: structuredClone(req.doc.looks), layouts: structuredClone(req.doc.layouts) };
      if (JSON.stringify(doc, null, 2).length > 1048576) fail('invalid', 'The cockpit layouts are over the 1 MiB cap.');
      stored = doc;
      return { doc: structuredClone(doc), state: 'ok' };
    },
  };
  return { handlers };
}
