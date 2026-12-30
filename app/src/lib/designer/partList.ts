/**
 * The list of parts to add to an overlay, in groups that fold, with a search: the overlay editor's
 * Parts column and the Add panel list of Arrange on screen (docs/plans/specs/overlay-designer.md,
 * "Parts list"). Both get their rows as `{ ref, name, from }` (overlayEdit.ts `panelOffers`,
 * overlayArrange.ts `arrangeKit`); `from` says where a panel comes from ("yours", "built-in, On
 * foot", "pack: Name", "plugin: Name") and is what the groups are made of, in the list's own order. Pure; node tests
 * (tests/partlist.test.ts).
 */

/** localStorage: the folded groups of the overlay editor's Parts list (a JSON array of group ids). */
export const PARTS_FOLDED_KEY = 'starorg:overlay-parts-folded';

export interface PartRow<T> {
  it: T;
  /** What the row says under its name: only what its group's heading does not say already. */
  note: string;
}

export interface PartGroup<T> {
  /** Stable: kept in the folded list. */
  id: string;
  name: string;
  rows: PartRow<T>[];
}

type Listed = { ref: string | null; name: string; from: string };

const BUILT_IN = /^built-in, (.+)$/;
const PACK = /^(pack|plugin): (.+)$/;

/**
 * What every row of a built-in group says under its name, where that group shows differently.
 * Navigation's parts show where the player is: over the game (with Navigation's own switch), never
 * on a stream (docs/plans/specs/nav-game-overlay.md, "Over the game"). Team's parts show your
 * teammates over the game; a stream design leaves them out (overlay_design.rs `read`: no Teammates
 * switch), and only a panel overlay with its Show teammates switch on puts them on a stream.
 */
export const GROUP_NOTES: Readonly<Record<string, string>> = {
  Navigation: 'Over the game; never on a stream',
  Team: 'Over the game; on a stream only in a panel overlay with Show teammates on',
  Timers: 'Runs with Live telemetry off',
};

/** The group a row belongs in, and what is left of its sub-line. */
function groupOf(it: Listed): { id: string; name: string; note: string } {
  if (it.ref === null) return { id: 'alerts', name: 'Alerts', note: it.from };
  if (it.from === 'yours') return { id: 'yours', name: 'Your panels', note: '' };
  const b = BUILT_IN.exec(it.from);
  if (b) return { id: `built-in:${b[1]}`, name: b[1]!, note: GROUP_NOTES[b[1]!] ?? '' };
  const p = PACK.exec(it.from);
  if (p) return { id: `${p[1]}:${p[2]}`, name: `${p[1] === 'pack' ? 'Pack' : 'Plugin'}: ${p[2]}`, note: '' };
  return { id: `from:${it.from}`, name: it.from || 'Other', note: '' };
}

/** The rows in groups: the parts that are no panel first, then the player's own, then the rest in the list's order. */
export function partGroups<T extends Listed>(list: readonly T[]): PartGroup<T>[] {
  const out: PartGroup<T>[] = [];
  for (const it of list) {
    const g = groupOf(it);
    const at = out.find((x) => x.id === g.id);
    const row = { it, note: g.note };
    if (at) at.rows.push(row);
    else out.push({ id: g.id, name: g.name, rows: [row] });
  }
  const rank = (g: PartGroup<T>) => (g.id === 'alerts' ? 0 : g.id === 'yours' ? 1 : 2);
  // A stable sort: the built-in and pack groups keep their order.
  return out.map((g, i) => ({ g, i })).sort((a, b) => rank(a.g) - rank(b.g) || a.i - b.i).map((x) => x.g);
}

/** Lower case without accents, so "écran" finds "Ecran". */
export const foldText = (s: string): string => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();

/** The words typed, folded; none for an empty or blank search. */
export const searchWords = (q: string): string[] => foldText(q).split(/\s+/).filter(Boolean);

/**
 * The groups with the rows a search finds: each word in the row's name, its group's name or its
 * sub-line (today's "built-in, On foot" too). No word: every group as it is. Groups without a hit
 * are left out.
 */
export function searchParts<T extends Listed>(groups: readonly PartGroup<T>[], q: string): { groups: PartGroup<T>[]; hits: number; searching: boolean } {
  const words = searchWords(q);
  if (!words.length) return { groups: [...groups], hits: groups.reduce((n, g) => n + g.rows.length, 0), searching: false };
  const found = groups.flatMap((g) => {
    const rows = g.rows.filter((r) => {
      const text = foldText(`${r.it.name} ${g.name} ${r.it.from}`);
      return words.every((w) => text.includes(w));
    });
    return rows.length ? [{ ...g, rows }] : [];
  });
  return { groups: found, hits: found.reduce((n, g) => n + g.rows.length, 0), searching: true };
}

/** The folded groups as saved: strings only, at most 200; anything else none. */
export function parseFolded(raw: string | null | undefined): string[] {
  try {
    const v: unknown = JSON.parse(raw ?? '[]');
    return Array.isArray(v) ? v.filter((x): x is string => typeof x === 'string' && x.length <= 200).slice(0, 200) : [];
  } catch {
    return [];
  }
}

/** A group folded or opened in the saved list. */
export const toggleFolded = (folded: readonly string[], id: string): string[] => (folded.includes(id) ? folded.filter((x) => x !== id) : [...folded, id]);
