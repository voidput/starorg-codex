/**
 * Plugin links in the in-browser mock, for the sandboxed plugins of `&plugins=private`:
 * `&pluginlink=<ask|many|page|off|openpage|ignored>` waits from the start, and `__pluginLink(<the same>)`
 * sends a later one (`many`: eight long values; `page`: the question of a link that only opens the page; `openpage`: that link
 * once it is always allowed). The links are the samples'.
 */
import type * as T from './types';

export interface PluginLinksSamples {
  ask: T.PluginLinkPending;
  links: T.PluginLinks;
}

/** 200 characters each: words, no break at all, wide ones, another direction, stacked marks. */
const LONG = ['Meet at the station. ', 'W', '測', '﷽', 'أهلا وسهلا ', 'e\u0301\u0302\u0303\u0304\u0305\u0306\u0307', '🛰️', 'last '];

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
    if (!p.package?.installed || p.package.state !== 'ready') return { file: '', links: [], opens: [] };
    const has = (g: string) => p.package!.installed!.grants.includes(g);
    const l = structuredClone(samples!.links);
    return { file: l.file, links: has('links') ? l.links.map((x) => ({ ...x, always: !!always.get(id)?.has(x.name) })) : [], opens: has('opens') ? l.opens : [] };
  };
  const make = (kind: string): T.PluginLinkPending => {
    const p = samples && rows().find((x) => x.package?.installed);
    if (!p || samples.ask.t !== 'ask') return { t: 'ignored' };
    const page = samples.links.links.find((l) => l.opens_page);
    const who = { id: p.id, plugin: p.name, maker: samples.ask.maker, own_id: samples.ask.own_id };
    switch (kind) {
      case 'ask':
        return { ...samples.ask, ...who, ticket: ticket++ };
      case 'many':
        return { ...samples.ask, ...who, ticket: ticket++, values: LONG.map((c, i) => ({ name: `value_number_${i + 1}_of_eight`, text: c.repeat(200).slice(0, 200) })) };
      case 'page':
        return page && !always.get(p.id)?.has(page.name) ? { t: 'ask', ticket: ticket++, ...who, link: page.name, label: page.label, values: [], opens_page: true } : { t: 'page', id: p.id };
      case 'off':
        return { t: 'off', ticket: ticket++, ...who };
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
      plugin_open: ({ req }: { req: { id: string; name: string; file: string } }): T.PluginOpened => {
        if (declared(req.id).file !== req.file) throw { code: 'invalid', message: 'The plugin was changed since this button was shown. Nothing was opened. Look at the button again.' };
        const o = declared(req.id).opens.find((x) => x.name === req.name);
        if (!o) throw { code: 'invalid', message: 'The plugin has no such button.' };
        return { screen: o.screen };
      },
    },
  };
}
