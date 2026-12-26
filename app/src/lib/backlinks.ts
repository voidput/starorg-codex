/** "Referenced by" in the Explorer (Q-D2): how the card reads, and the mock's own lookup. */
import type { Json } from './jsontree.ts';

export const BACKLINKS_OPEN_KEY = 'starorg.dev.backlinksOpen';
/** Records listed per page; `starorg_core::dev::backlinks::MAX_PAGE` is 100. */
export const BACKLINKS_PAGE = 50;

/**
 * Where a reference sits, in words: `/_RecordValue_/Components/3/loadout` reads
 * `Components 4 > loadout` (list places count from 1).
 */
export function fieldPath(pointer: string | null): string {
  if (!pointer) return '';
  const out: string[] = [];
  for (const raw of pointer.split('/').slice(1)) {
    const s = raw.replace(/~1/g, '/').replace(/~0/g, '~');
    if (s === '_RecordValue_') continue;
    if (/^\d+$/.test(s) && out.length) out[out.length - 1] += ` ${Number(s) + 1}`;
    else out.push(s);
  }
  return out.join(' > ');
}

/** `starorg_core::dev::backlinks::places`: the first place a record names `guid`, and how many. */
export function places(v: Json, guid: string): { pointer: string | null; places: number } {
  const want = guid.toLowerCase();
  const is = (x: unknown) => typeof x === 'string' && x.toLowerCase() === want;
  let pointer: string | null = null;
  let n = 0;
  const hit = (at: string) => {
    n++;
    pointer ??= at;
  };
  const go = (x: Json, at: string): void => {
    if (is(x)) hit(at);
    else if (Array.isArray(x)) x.forEach((y, i) => go(y, `${at}/${i}`));
    else if (x && typeof x === 'object') {
      const id = '_ref' in x ? x._ref : '_RecordPath_' in x ? x._RecordId_ : undefined;
      if (id !== undefined) {
        if (is(id)) hit(at);
        return;
      }
      for (const [k, y] of Object.entries(x)) if (k !== '_RecordId_') go(y as Json, `${at}/${k.replace(/~/g, '~0').replace(/\//g, '~1')}`);
    }
  };
  go(v, '');
  return { pointer, places: n };
}
