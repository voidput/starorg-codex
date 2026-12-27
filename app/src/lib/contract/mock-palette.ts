/**
 * Ctrl+K's search in the in-browser mock: the matching of `starorg_core::palette` over the mock
 * screens' own rows. No JSON import here, so node can load it.
 */
import type * as T from './types';

export function fold(s: string): string {
  return s
    .toLowerCase()
    .replace(/[^\p{L}\p{N}]+/gu, ' ')
    .trim();
}

/** Smaller is better, null = no match. */
export function rank(text: string, query: string): number | null {
  if (!query) return null;
  if (text === query) return 0;
  if (text.startsWith(query)) return 1;
  if (text.includes(` ${query}`)) return 2;
  return query.split(' ').every((w) => text.includes(w)) ? 3 : null;
}

export function group(kind: T.HitKind, hits: T.PaletteHit[], query: string, limit: number): T.HitGroup[] {
  const q = fold(query);
  if (q.length < 2) return [];
  const found = hits
    .flatMap((h) => {
      const name = fold(h.name);
      const r = rank(name, q);
      return r === null ? [] : [{ r, name, h }];
    })
    .sort((a, b) => a.r - b.r || a.name.length - b.name.length || (a.name < b.name ? -1 : a.name > b.name ? 1 : 0));
  return found.length ? [{ kind, total: found.length, hits: found.slice(0, Math.min(limit, 20)).map((x) => x.h) }] : [];
}

export interface PaletteMockRows {
  ships: T.PaletteHit[];
  finder: T.BlueprintFinder;
  shops: T.ShopItemSearch;
  loot: T.LootList;
  records: T.PaletteHit[];
}

export function mockPalette(state: T.PaletteDataState, rows: PaletteMockRows, query: string, limit: number): T.PaletteSearch {
  const ready = state === 'ready';
  const missions: T.PaletteHit[] = rows.finder.missions.flatMap((m) =>
    m.title ? [{ name: m.title, detail: m.reputation[0] ?? 'Blueprints', target: { to: 'blueprint-mission' as const, title: m.title, record: m.record, generator: m.generator } }] : [],
  );
  const blueprints: T.PaletteHit[] = rows.finder.rows.flatMap((r) =>
    r.record ? [{ name: r.name, detail: [r.type_label ?? 'Blueprint', r.size === null ? null : `S${r.size}`, r.class, r.manufacturer_name].filter(Boolean).join(', '), target: { to: 'blueprint' as const, key: r.key } }] : [],
  );
  const shops: T.PaletteHit[] = rows.shops.items.map((i) => ({
    name: i.name,
    detail: i.sold_at === 0 ? 'Only bought by shops' : i.sold_at === 1 ? '1 shop sells it' : `${i.sold_at} shops sell it`,
    target: { to: 'shop-item', key: i.key },
  }));
  return {
    game_data: state,
    shops: rows.shops.state,
    loot: rows.loot.state,
    groups: [
      ...(ready ? group('ship', rows.ships, query, limit) : []),
      ...(ready ? group('mission', missions, query, limit) : []),
      ...(ready ? group('blueprint', blueprints, query, limit) : []),
      ...group('shop-item', shops, query, limit),
      ...group('loot-item', rows.loot.rows.map((r) => ({ name: r.name, detail: r.group, target: { to: 'loot-item' as const, id: r.id } })), query, limit),
      ...(ready ? group('record', rows.records, query, limit) : []),
    ],
  };
}
