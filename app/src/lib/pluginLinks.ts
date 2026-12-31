/**
 * Links for sandboxed plugins (docs/plans/specs/plugin-sandbox.md, section 22.16): the example
 * link of a declaration, what a link takes in words, and the watcher that hands every arrival to
 * the store. The backend checks links; nothing here does.
 */
import type { PluginLink, PluginLinkParam, PluginLinkPending } from '@/lib/contract/pluginlinks';

/** As src-tauri/src/pluginlink.rs reads a number. */
const NUMBER = /^-?(0|[1-9]\d{0,15})(\.\d{1,6})?$/;

function exampleValue({ kind }: PluginLinkParam): string {
  switch (kind.t) {
    case 'text':
      return 'example'.slice(0, kind.max_length);
    case 'number':
      return [1, 0, Math.ceil(kind.min), kind.min, kind.max].filter((n) => n >= kind.min && n <= kind.max).map((n) => String(n + 0)).find((s) => NUMBER.test(s)) ?? String(kind.min);
    case 'bool':
      return 'true';
    case 'choice':
      return kind.choices[0] ?? '';
  }
}

/** A link that works, with every value filled in. `ownId`: the id inside the package. */
export function exampleLink(ownId: string, link: PluginLink): string {
  const query = link.params.map((p) => `${p.name}=${encodeURIComponent(exampleValue(p))}`).join('&');
  return `starorg-codex://plugin/${ownId}/${link.name}${query && `?${query}`}`;
}

/** "text, at most 20 characters", ... */
export function paramText(p: PluginLinkParam): string {
  const k = p.kind;
  const what = k.t === 'text' ? `text, at most ${k.max_length} characters` : k.t === 'number' ? `a number from ${k.min} to ${k.max}` : k.t === 'bool' ? 'true or false' : `one of ${k.choices.join(', ')}`;
  return p.required ? what : `${what}; may be left out`;
}

/** "2 links, 1 button". */
export function linksSummary(links: number, opens: number): string {
  const n = (count: number, one: string) => (count ? [`${count} ${one}${count === 1 ? '' : 's'}`] : []);
  return [...n(links, 'link'), ...n(opens, 'button')].join(', ');
}

/** Where links come from (`pluginLinksApi.pending`, `api.onPluginLink`). */
export interface PluginLinkSource {
  pending(): Promise<PluginLinkPending | null>;
  onPluginLink(cb: () => void): Promise<() => void>;
}

/** Hands on what waits already (a cold start, a reload) and each later arrival. Returns the stop function. */
export function watchPluginLinks(src: PluginLinkSource, take: (l: PluginLinkPending) => void): () => void {
  let stopped = false;
  const fetch = async () => {
    const l = await src.pending().catch(() => null);
    if (l && !stopped) take(l);
  };
  const unlisten = src.onPluginLink(() => void fetch());
  // Listen first, then look: a link arriving in between is fetched by one of the two.
  void unlisten.then(fetch, fetch);
  return () => {
    stopped = true;
    void unlisten.then((u) => u()).catch(() => {});
  };
}
