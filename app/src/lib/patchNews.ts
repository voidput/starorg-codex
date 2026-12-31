/**
 * Home's "What changed this patch" card (PatchNewsCard.svelte, docs/plans/specs/patch-news.md):
 * the words of its lines, and "Hide until the next build", kept per install and channel in this
 * webview's storage. Pure, so node tests read it.
 */
import type { PatchChange, PatchNews, PatchPart, PatchRow } from './contract/types';

export const PATCH_NEWS_KEY = 'starorg.patchNews.hidden';

/** The part of storage the card uses (localStorage, or a stand-in in tests). */
export interface HideStore {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

type Hidden = Record<string, string>;

function read(store: HideStore | null): Hidden {
  try {
    const v = JSON.parse(store?.getItem(PATCH_NEWS_KEY) ?? '{}');
    return v && typeof v === 'object' && !Array.isArray(v) ? (v as Hidden) : {};
  } catch {
    return {};
  }
}

const slot = (install: string, channel: string) => `${install}/${channel.toUpperCase()}`;

/** Hidden for this very build: a new build shows the card again. */
export function patchNewsHidden(store: HideStore | null, install: string, channel: string, build: string | null): boolean {
  return build !== null && read(store)[slot(install, channel)] === build;
}

/** "Hide until the next build". False when it could not be kept (storage blocked). */
export function hidePatchNews(store: HideStore | null, install: string, channel: string, build: string): boolean {
  if (!store) return false;
  const all = read(store);
  all[slot(install, channel)] = build;
  try {
    store.setItem(PATCH_NEWS_KEY, JSON.stringify(all));
    return true;
  } catch {
    return false;
  }
}

const PART_WORDS: Record<PatchPart, string> = {
  name: 'names',
  stats: 'stats',
  loadout: 'stock loadouts',
  recipe: 'recipes',
  sources: 'missions that award blueprints',
  price: 'shop prices',
};

/** `200 m/s to 210 m/s (+5%)`, `new: Guaranteed`, `gone (was 2x)`. */
export function changeText(c: PatchChange): string {
  if (c.old === null) return `new: ${c.new ?? ''}`;
  if (c.new === null) return `gone (was ${c.old})`;
  const p = c.percent;
  const pct = p !== null && Number.isFinite(p) && Math.abs(p) >= 0.5 ? ` (${p > 0 ? '+' : '-'}${Math.round(Math.abs(p))}%)` : '';
  return `${c.old} to ${c.new}${pct}`;
}

/** The closed line of a row: what happened to it, in a few words. A shop price is not in it:
 * it is the short figure beside it ({@link priceFigure}). */
export function rowSummary(r: PatchRow): string {
  if (r.state === 'added') return 'New in the game files';
  if (r.state === 'removed') return 'No longer in the game files';
  const changes = r.changes.filter((c) => c.part !== 'price');
  const n = changes.length;
  if (!n) return '';
  const labels = [...new Set(changes.map((c) => c.label))];
  const shown = labels.slice(0, 3).join(', ');
  const more = labels.length > 3 ? ` and ${labels.length - 3} more` : '';
  return `${n} ${n === 1 ? 'change' : 'changes'}: ${shown}${more}`;
}

/** The row's shop price change as one short figure (`Shop price +8%`), or null. UEX prices are
 * player-reported; the open row has both prices. */
export function priceFigure(r: PatchRow): string | null {
  const c = r.changes.find((x) => x.part === 'price');
  if (!c) return null;
  const p = c.percent;
  if (p === null || !Number.isFinite(p)) return `Shop price ${c.new ?? ''}`.trim();
  return `Shop price ${p > 0 ? '+' : '-'}${Math.max(1, Math.round(Math.abs(p)))}%`;
}

/** The card's one-line heading under the title. */
export function newsHeadline(n: PatchNews): string {
  if (n.state === 'not-read') return 'The game data of this build is not read yet. Read it to see what changed for your ships and blueprints.';
  if (n.state === 'not-kept') return `The game data of ${n.build ?? 'this build'} is read, but the app could not save what it needs to compare builds. Check that its data folder can be written and has room.`;
  if (n.state === 'no-earlier') return `This is the first build of this channel the app has read (${n.build ?? 'unknown build'}). The next game update is compared with it.`;
  const looked = `your ${n.ships} ${n.ships === 1 ? 'ship' : 'ships'} and ${n.blueprints} ${n.blueprints === 1 ? 'blueprint' : 'blueprints'}`;
  if (!n.rows.length) return `${n.build} compared with ${n.from}: nothing changed for ${looked}.`;
  return `${n.build} compared with ${n.from}: ${n.rows.length} changed among ${looked}.`;
}

/** "Not compared: recipes (one of the two builds did not have them read)." Shop prices get
 * their own plain sentence: they are not read from the game but kept from the UEX files. */
export function notComparedText(parts: PatchPart[]): string | null {
  const read = parts.filter((p) => p !== 'price');
  const out: string[] = [];
  if (read.length) out.push(`Not compared: ${read.map((p) => PART_WORDS[p]).join(', ')}. One of the two builds did not have them read.`);
  if (parts.includes('price')) out.push('Shop prices are not compared: the app had UEX prices for only one of the two builds.');
  return out.length ? out.join(' ') : null;
}
