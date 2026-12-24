/**
 * The Plugins list in the in-browser mock. No JSON import here, so node can load it.
 *
 * By default: the Rust sample `plugins_list` (the real host over scripted plugins: Live
 * telemetry waiting for a channel, the bridge waiting on it, the MCP server off, an example
 * stopped after an error, one not in this build, and a running pair). `&plugins=none`: no
 * plugin (the card is hidden); `&plugins=error`: the host refused the compiled-in set.
 *
 * Switches change the demo's state with the host's rules in small: a provider with switched-on
 * dependents asks first, Live telemetry needs its setup, a plugin not in this build is
 * refused, a paused dependent keeps its switch and waits.
 */
import type * as T from './types';

export function pluginsMockFor(param: string | null, sample: T.PluginList | undefined): T.PluginList {
  const base: T.PluginList = sample ? structuredClone(sample) : { api: '1', error: null, plugins: [] };
  if (param === 'none') return { ...base, plugins: [] };
  if (param === 'error') return { ...base, plugins: [], error: 'com.example.panel: requires com.example.missing, which is not registered' };
  return base;
}

const NEEDS_SETUP = new Set(['com.voidput.telemetry']);

export function createPluginsMock(start: T.PluginList, audit: T.PluginAudit | undefined) {
  const list: T.PluginList = structuredClone(start);
  const failed = new Set(list.plugins.filter((p) => p.state.state === 'failed').map((p) => p.id));
  const byId = (id: string) => list.plugins.find((p) => p.id === id);
  const now = (): T.PluginList => structuredClone(list);

  /** Every dependent (any number of hops) of `id`. */
  function dependents(id: string): T.PluginInfo[] {
    const out: T.PluginInfo[] = [];
    const todo = [id];
    while (todo.length) {
      const k = todo.pop()!;
      for (const p of list.plugins) if (p.requires.some((r) => r.id === k) && !out.includes(p)) (out.push(p), todo.push(p.id));
    }
    return out;
  }

  /** States again, in start order (providers come first in the list). */
  function settle() {
    for (const p of list.plugins) {
      if (p.state.state === 'unavailable') continue;
      if (!p.enabled) {
        p.state = { state: 'off' };
        p.activity = null;
        continue;
      }
      const req = p.requires.map((r) => byId(r.id)).find((r) => r && r.state.state !== 'running');
      if (req) {
        const s = req.state;
        const state: T.PluginProviderState = s.state === 'off' ? 'off' : s.state === 'failed' ? 'failed' : s.state === 'unavailable' ? 'unavailable' : 'waiting';
        const reason = s.state === 'waiting' ? (s.cause.kind === 'own' ? s.cause.reason : s.cause.reason) : s.state === 'failed' ? { code: 'failed', text: s.text, fix: null } : null;
        p.state = { state: 'waiting', cause: { kind: 'provider', id: req.id, name: req.name, state, reason } };
        p.activity = null;
        continue;
      }
      if (p.state.state === 'waiting' && p.state.cause.kind === 'own') continue;
      if (failed.has(p.id)) {
        p.state = { state: 'failed', text: 'the example page could not open its window' };
        continue;
      }
      p.state = { state: 'running' };
    }
    for (const p of list.plugins) p.held_by = list.plugins.filter((d) => d.state.state === 'running' && d.requires.some((r) => r.id === p.id) && d.kinds.includes('sink')).map((d) => d.id);
  }

  const result = (outcome: T.PluginSetOutcome, extra: Partial<T.PluginSetResult> = {}): T.PluginSetResult => ({ outcome, pauses: [], setup: null, message: null, list: now(), ...extra });

  const handlers = {
    plugins_list: (): T.PluginList => now(),
    plugin_set_enabled: ({ req }: { req: T.PluginSetRequest }): T.PluginSetResult => {
      const p = byId(req.id);
      if (!p) return result('refused', { message: `no plugin ${req.id}` });
      if (p.state.state === 'unavailable') return result('refused', { message: 'not available in this version of the app' });
      if (req.enabled && NEEDS_SETUP.has(p.id)) return result('needs_setup', { setup: p.setup });
      if (!req.enabled) {
        const pauses = dependents(p.id).filter((d) => d.enabled && (d.state.state === 'running' || d.state.state === 'waiting'));
        if (pauses.length && !req.confirm) return result('needs_confirm', { pauses: pauses.map((d) => ({ id: d.id, name: d.name })) });
      }
      p.enabled = req.enabled;
      if (!req.enabled) failed.delete(p.id);
      settle();
      return result('done');
    },
    plugin_retry: ({ req }: { req: { id: string } }): T.PluginList => {
      settle();
      void req;
      return now();
    },
    plugins_audit: (): T.PluginAudit => structuredClone(audit ?? { entries: [] }),
  };
  return { handlers };
}
