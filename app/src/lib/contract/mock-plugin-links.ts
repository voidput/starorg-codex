/**
 * Plugin links in the in-browser mock, for the sandboxed plugins of `&plugins=private`:
 * `&pluginlink=<ask|page|off|openpage|ignored>` waits from the start, and `__pluginLink(<the same>)`
 * sends a later one (`page`: the question of a link that only opens the page; `openpage`: that link
 * once it is always allowed). The links are the samples'.
 */
import type * as T from './types';

export interface PluginLinksSamples {
  ask: T.PluginLinkPending;
  links: T.PluginLinks;
}

const NOT_HERE = { code: 'invalid', message: 'not available in this version of the app' };

export function createPluginLinksMock(rows: () => T.PluginInfo[], samples: PluginLinksSamples | undefined, first: string | null) {
  const arrived = new Set<() => void>();
  const always = new Map<string, Set<string>>();
  let ticket = 1;
  let waiting: T.PluginLinkPending | null = null;

  const row = (id: string) => {
    if (!samples) throw NOT_HERE;
    const p = rows().find((x) => x.id === id && x.package);
    if (!p) throw { code: 'invalid', message: 'There is no such plugin.' };
    return p;
  };
  const declared = (id: string): T.PluginLinks => {
    const p = row(id);
    if (!p.package?.installed || p.package.state !== 'ready') return { links: [], opens: [] };
    const has = (g: string) => p.package!.installed!.grants.includes(g);
    const l = structuredClone(samples!.links);
    return { links: has('links') ? l.links.map((x) => ({ ...x, always: !!always.get(id)?.has(x.name) })) : [], opens: has('opens') ? l.opens : [] };
  };
  const make = (kind: string): T.PluginLinkPending => {
    const p = samples && rows().find((x) => x.package?.installed);
    if (!p || samples.ask.t !== 'ask') return { t: 'ignored' };
    const page = samples.links.links.find((l) => l.opens_page);
    switch (kind) {
      case 'ask':
        return { ...samples.ask, ticket: ticket++, id: p.id, plugin: p.name };
      case 'page':
        return page && !always.get(p.id)?.has(page.name) ? { t: 'ask', ticket: ticket++, id: p.id, plugin: p.name, link: page.name, label: page.label, values: [], opens_page: true } : { t: 'page', id: p.id };
      case 'off':
        return { t: 'off', ticket: ticket++, id: p.id, plugin: p.name };
      case 'openpage':
        return { t: 'page', id: p.id };
      default:
        return { t: 'ignored' };
    }
  };
  const send = (kind: string) => {
    if (waiting && 'ticket' in waiting) return;
    waiting = make(kind);
    arrived.forEach((f) => f());
  };
  if (first) waiting = make(first);

  return {
    send,
    onPluginLink(cb: () => void): () => void {
      arrived.add(cb);
      return () => void arrived.delete(cb);
    },
    handlers: {
      plugin_link_pending: (): T.PluginLinkPending | null => {
        const w = waiting;
        if (w && !('ticket' in w)) waiting = null;
        return structuredClone(w);
      },
      plugin_link_answer: ({ req }: { req: { ticket: number; answer: T.PluginLinkAnswer } }): T.PluginLinkAnswered => {
        const w = waiting;
        if (!w || !('ticket' in w) || w.ticket !== req.ticket) throw { code: 'invalid', message: 'This link is over. Nothing was done.' };
        if (w.t === 'ask' && req.answer === 'always' && !w.opens_page) throw { code: 'invalid', message: 'This link is asked about every time.' };
        waiting = null;
        if (w.t !== 'ask' || req.answer === 'cancel' || !w.opens_page) return { page: null };
        if (req.answer === 'always') always.set(w.id, (always.get(w.id) ?? new Set()).add(w.link));
        return { page: w.id };
      },
      plugin_links: ({ req }: { req: { id: string } }): T.PluginLinks => declared(req.id),
      plugin_link_ask_again: ({ req }: { req: { id: string; name: string } }): T.PluginLinks => {
        always.get(req.id)?.delete(req.name);
        return declared(req.id);
      },
      plugin_open: ({ req }: { req: { id: string; name: string } }): T.PluginOpened => {
        const o = declared(req.id).opens.find((x) => x.name === req.name);
        if (!o) throw { code: 'invalid', message: 'The plugin has no such button.' };
        return { screen: o.screen };
      },
    },
  };
}
