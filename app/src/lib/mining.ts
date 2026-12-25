/**
 * The Commodities screen's Mining tab, as pure functions: the list search, kind filter and
 * sort, the place sort ("most common" or "best quality first"), and the labels the detail
 * shows. The data comes from `mining_list` (summaries) and `mining_detail` (one mineral),
 * typed in `starorg_mcp::mining`.
 */
import type { PlaceSummary, Difficulty, MineralSummary, MiningGrade, MiningPlace, MiningScanMatch, MiningTool, PatchSize, PlaceBody, PlaceQuality, QualityRange } from './contract/types';
import { matchesWords } from './shops.ts';

/** The kind chips: every kind of mining, then the three the rocks name. */
export type MiningKind = '' | 'hand' | 'vehicle' | 'ship';
export const KINDS: { id: MiningKind; label: string }[] = [
  { id: '', label: 'All' },
  { id: 'hand', label: 'Hand' },
  { id: 'vehicle', label: 'ROC' },
  { id: 'ship', label: 'Ship' },
];

/** "hand" -> "Hand", "vehicle" -> "ROC", "ship" -> "Ship"; a dash when unknown. */
export function kindLabel(kind: string | null | undefined): string {
  return KINDS.find((k) => k.id && k.id === kind)?.label ?? '–';
}

export type MineralSort = 'name' | 'quality';
export type PlaceSort = 'recommended' | 'common' | 'quality';

/** Rows of `kind` (all when empty) whose name, id or refined form has every word of `query`. */
export function filterMinerals(rows: MineralSummary[] | null | undefined, query: string, kind: MiningKind): MineralSummary[] {
  return (Array.isArray(rows) ? rows : []).filter((r) => (!kind || r.kinds.includes(kind)) && matchesWords(`${r.name} ${r.id} ${r.refined ?? ''}`, query));
}

/**
 * By name (the list's order), or the best chance of a high-quality roll first: minerals whose
 * best share is uncertain (a quality scale below 1, or a curve not known) after the others,
 * unknown last.
 */
export function sortMinerals(rows: MineralSummary[], by: MineralSort): MineralSummary[] {
  if (by === 'name') return rows;
  return [...rows].sort((a, b) => Number(a.best_high_uncertain) - Number(b.best_high_uncertain) || (b.best_high ?? -1) - (a.best_high ?? -1) || a.name.localeCompare(b.name));
}

/** A known curve and a full quality scale: the share compares with the others'. */
export const trusted = (q: PlaceQuality): boolean => q.full_scale && q.source !== 'unknown';

/**
 * Places most common first (the backend's order: by kind, then spawn weight), or best quality
 * first: places with a full quality scale and a known curve before the others (a scale below
 * 1 may roll lower; how much is not in the data), then the high-roll chance, the top two
 * steps' share and the curve's mean; places with nothing known last, in their common order.
 */
export function sortPlaces(places: MiningPlace[] | null | undefined, by: PlaceSort): MiningPlace[] {
  const list = Array.isArray(places) ? places : [];
  if (by === 'common') return list;
  if (by === 'recommended') return recommendedOrder(list);
  const key = (q: PlaceQuality) => [q.high ?? -1, q.top_share ?? -1, q.range.mean ?? -1] as const;
  return list
    .map((p, i) => ({ p, i }))
    .sort((a, b) => {
      const x = key(a.p.quality);
      const y = key(b.p.quality);
      return Number(trusted(b.p.quality)) - Number(trusted(a.p.quality)) || y[0] - x[0] || y[1] - x[1] || y[2] - x[2] || a.i - b.i;
    })
    .map((x) => x.p);
}

/**
 * Spawn weight of each place against the heaviest place of the same mining kind (0..1), by
 * the place's key; null when the data has no weight for it. The weights are relative: they
 * compare places of one kind, they are not a chance per rock.
 */
export function placeWeights(places: MiningPlace[] | null | undefined): Map<string, number | null> {
  const list = Array.isArray(places) ? places : [];
  const max = new Map<string, number>();
  for (const p of list) max.set(p.kind ?? '', Math.max(max.get(p.kind ?? '') ?? 0, p.spawn_share ?? 0));
  return new Map(
    list.map((p) => {
      const m = max.get(p.kind ?? '') ?? 0;
      return [placeKey(p), p.spawn_share !== null && m > 0 ? p.spawn_share / m : null];
    }),
  );
}

/**
 * A spawn weight against the top place in words: "most" for the top place, else "0.5×"
 * (half as many as the top place); a dash when not known.
 */
export function timesText(w: number | null | undefined): string {
  if (w === null || w === undefined || !Number.isFinite(w)) return '–';
  if (w >= 0.995) return 'most';
  return `${w < 0.01 ? '< 0.01' : Number(w.toFixed(2))}×`;
}

/** "10–25" rocks in a patch, "4" when it never varies; a dash when not known. */
export function patchText(s: PatchSize | null | undefined): string {
  if (!s) return '–';
  return s.min_size === s.max_size ? `${s.min_size}` : `${s.min_size}–${s.max_size}`;
}

/**
 * Expected rocks per patch that roll a quality with the given share ("≈ 1.8"), each rock
 * rolling on its own; a dash when the share or the patch size is not known.
 */
export function perPatchText(share: number | null | undefined, s: PatchSize | null | undefined): string {
  if (!s || share === null || share === undefined || !Number.isFinite(share)) return '–';
  const n = share * s.mean_size;
  if (n === 0) return '0';
  return n < 0.01 ? '< 0.01' : `≈ ${Number(n.toFixed(n < 0.1 ? 2 : 1))}`;
}

/** Chance that a patch holds at least one rock with the given quality share; null when not known. */
export function patchChance(share: number | null | undefined, s: PatchSize | null | undefined): number | null {
  if (!s || share === null || share === undefined || !Number.isFinite(share)) return null;
  return 1 - Math.pow(1 - Math.min(Math.max(share, 0), 1), s.mean_size);
}

/** One row of a mineral's places: the ore, the provider key and the rock. */
export const placeKey = (p: Pick<MiningPlace, 'ore' | 'location' | 'rock'>): string => `${p.ore}|${p.location}|${p.rock}`;

/** "Hurston · Stanton", "Lagrange A" (system not known). */
export function placeName(p: Pick<MiningPlace, 'place' | 'location' | 'system'>): string {
  const name = p.place || p.location;
  return p.system && p.system.toLowerCase() !== name.toLowerCase() ? `${name} · ${p.system}` : name;
}

/**
 * The ground a rock is on most at a place whose rocks the planet file places (Nyx I from
 * 5.0): the ground with the highest density, every one of them when several tie
 * (`granite`, or `granite, limestone`). Empty when the place has no ground data.
 */
export function groundText(p: Pick<MiningPlace, 'grounds'>): string {
  const grounds = Array.isArray(p.grounds) ? p.grounds : [];
  if (!grounds.length) return '';
  const known = grounds.filter((g) => g.density !== null && Number.isFinite(g.density));
  // No density anywhere: nothing says which is most, so every ground is named.
  const top = known.length ? known.filter((g) => g.density === Math.max(...known.map((x) => x.density as number))) : grounds;
  return [...new Set(top.map((g) => g.ground))].join(', ');
}

/** Every ground of the place with its density, densest first, for the tooltip and the detail. */
export function groundList(p: Pick<MiningPlace, 'grounds'>): string {
  const grounds = Array.isArray(p.grounds) ? p.grounds : [];
  return grounds.map((g) => `${g.ground} (${g.key}${g.density !== null ? `, density ${g.density}` : ''})`).join(' · ');
}

/** "501–1000" of a curve; a dash when unknown. */
export function rangeText(r: QualityRange | null | undefined): string {
  return r && r.min !== null && r.max !== null ? `${r.min}–${r.max}` : '–';
}

/** Where the place's curve comes from: "Pyro System override", "same as base", or not known. */
export const curveSource = (q: PlaceQuality): string =>
  q.source === 'override' && q.override_location ? `${q.override_location} override` : q.source === 'unknown' ? 'not known: system not known, an override may apply' : 'same as base';

/** "quality scale ×0.49: effect not known, share may be lower"; null at full scale. */
export function scaleNote(p: Pick<MiningPlace, 'quality_scales' | 'quality'>): string | null {
  if (p.quality.full_scale) return null;
  const below = p.quality_scales.filter((s) => s !== 1);
  return `quality scale ${below.map((s) => `×${s}`).join(', ')}: effect not known, share may be lower`;
}

export const GRADE_LABEL: Record<MiningGrade, string> = { easy: 'Easy', medium: 'Medium', hard: 'Hard' };

/** Tailwind text colour of a grade. */
export const gradeTone = (g: MiningGrade | null | undefined): string => (g === 'hard' ? 'text-destructive' : g === 'medium' ? 'text-warning' : g === 'easy' ? 'text-success' : 'text-muted-foreground');

/** "resistance 0.95 · instability 1,000 · window thinness 2.3 → 6 of 6 points" (missing inputs said). */
export function difficultyInputs(d: Difficulty): string {
  const n = (v: number) => Number(v.toFixed(3)).toLocaleString('en-US');
  const parts = [d.resistance !== null ? `resistance ${n(d.resistance)}` : null, d.instability !== null ? `instability ${n(d.instability)}` : null, d.window_thinness !== null ? `window thinness ${n(d.window_thinness)}` : null].filter(Boolean);
  const missing = d.missing.length ? ` (not known: ${d.missing.join(', ')})` : '';
  return `${parts.join(' · ')} → ${d.points} of ${d.max_points} points${missing}`;
}

export const TOOL_LABEL: Record<MiningTool, string> = { hand: 'Hand', roc: 'ROC', ship: 'Ship', unknown: 'Not known' };

/** "1,234" power figures; a dash when unknown. */
export function powerText(v: number | null | undefined): string {
  return v === null || v === undefined || !Number.isFinite(v) ? '–' : Math.round(v).toLocaleString('en-US');
}

/** "20–45 %" of a rock's ore share; a dash when unknown. */
export function shareText(min: number | null, max: number | null): string {
  if (min === null && max === null) return '–';
  const f = (v: number | null) => (v === null ? '?' : Number(v.toFixed(2)).toString());
  return `${f(min)}–${f(max)} %`;
}

const fixed = (v: number, digits: number) => Number(v.toFixed(digits)).toLocaleString('en-US');

/** Surface air pressure: "0.9 atm", "none" at 0, a dash when not known. */
export function airText(b: PlaceBody | null | undefined): string {
  const p = b?.pressure;
  if (p === null || p === undefined || !Number.isFinite(p)) return '–';
  if (p <= 0) return 'none';
  return p < 0.01 ? '< 0.01 atm' : `${fixed(p, 2)} atm`;
}

/** The Air column's tooltip. */
export function airTitle(b: PlaceBody | null | undefined): string {
  const p = b?.pressure;
  if (p === null || p === undefined || !Number.isFinite(p)) return b ? 'Not known: the game files give no air pressure for this body' : 'Not known: no planet or moon here (a belt or open space), or the body data is not read yet';
  if (p <= 0) return 'No air at the surface';
  return `Surface air pressure: ${airText(b)} (Earth at sea level is 1 atm). Read from the game files`;
}

/** Standard gravity, m/s²: what "1 g" is. */
export const STANDARD_GRAVITY = 9.81;

/** Surface gravity in g: one decimal ("1 g", "0.4 g"), two below 0.2 ("0.15 g"); a dash when not known. */
export function gravityText(b: PlaceBody | null | undefined): string {
  const g = b?.gravity;
  if (g === null || g === undefined || !Number.isFinite(g)) return '–';
  const x = Math.abs(g) / STANDARD_GRAVITY;
  return `${fixed(x, x < 0.2 ? 2 : 1)} g`;
}

/** The Gravity column's tooltip. */
export function gravityTitle(b: PlaceBody | null | undefined): string {
  const g = b?.gravity;
  if (g === null || g === undefined || !Number.isFinite(g)) return b ? 'Not known: the game files give no gravity for this body' : 'Not known: no planet or moon here (a belt or open space), or the body data is not read yet';
  return `Surface gravity: ${gravityText(b)} (${fixed(Math.abs(g), 2)} m/s²; Earth is 1 g). Read from the game files`;
}

/** Climb above the surface before quantum travel: "2 km", "7.1 km"; a dash when not known. */
export function quantumText(b: PlaceBody | null | undefined): string {
  const a = b?.quantum_altitude;
  if (a === null || a === undefined || !Number.isFinite(a)) return '–';
  return `${fixed(a / 1000, a < 10_000 ? 1 : 0)} km`;
}

/** The To quantum column's tooltip. */
export function quantumTitle(b: PlaceBody | null | undefined): string {
  const a = b?.quantum_altitude;
  if (a === null || a === undefined || !Number.isFinite(a)) return b ? 'Not known: this game data has no quantum height yet' : 'No planet or moon here (a belt or open space): nothing to climb out of';
  return `About ${quantumText(b)} above the ground before quantum travel works: the game's minimum height, or where the air gets thin enough when that is higher. An estimate`;
}

/**
 * The body's numbers for the opened row: "radius 1,000 km", "gravity 9.81 m/s²", "air up to
 * 80 km", "surface air density 0.98 kg/m³ (est.)". Only the known ones; none without a body.
 */
export function bodyFacts(b: PlaceBody | null | undefined): string[] {
  if (!b) return [];
  const ok = (v: number | null | undefined): v is number => v !== null && v !== undefined && Number.isFinite(v);
  const out: string[] = [];
  if (b.gas_giant) out.push('gas giant');
  if (ok(b.radius)) out.push(`radius ${fixed(b.radius / 1000, b.radius < 10_000 ? 1 : 0)} km`);
  if (ok(b.gravity)) out.push(`gravity ${fixed(b.gravity, 2)} m/s²`);
  if (ok(b.pressure)) out.push(b.pressure <= 0 ? 'no air' : `air ${airText(b)} at the surface`);
  if (ok(b.atmosphere_height) && b.atmosphere_height > 0 && !(ok(b.pressure) && b.pressure <= 0)) out.push(`air up to ${fixed(b.atmosphere_height / 1000, 0)} km`);
  if (ok(b.surface_density)) out.push(`surface air density ${fixed(b.surface_density, 2)} kg/m³ (est.)`);
  if (ok(b.quantum_altitude)) out.push(`climb ${quantumText(b)} before quantum travel (est.)`);
  return out;
}

// ---------------------------------------------------------------------------------------
// Recommended places: an estimate of good rocks for the time spent searching.
// ---------------------------------------------------------------------------------------

/**
 * How much flying counts against a place. These weights are a choice, not game data: the
 * files give air pressure, gravity and the quantum height but no speeds. Thick air
 * (AIR_FULL atmospheres or more) takes AIR_WEIGHT off the score, 1 g takes GRAVITY_WEIGHT
 * off, a climb of CLIMB_FULL metres or more before quantum takes CLIMB_WEIGHT off (the
 * 2 km every body asks for costs nothing). Never shown to
 * the user as a speed or a percentage: the table says "thin air", "high gravity" in words.
 */
export const AIR_WEIGHT = 0.25;
export const AIR_FULL = 1.5;
export const GRAVITY_WEIGHT = 0.1;
export const CLIMB_WEIGHT = 0.1;
export const CLIMB_FREE = 2000;
export const CLIMB_FULL = 10_000;
const G = 9.81;

/** 1 for no air and no gravity (or a place with no body: a belt), lower for harder flying. */
export function flyingFactor(b: PlaceBody | null | undefined): number {
  const air = b?.pressure ?? 0;
  const g = (b?.gravity ?? 0) / G;
  const climb = Math.min(Math.max(((b?.quantum_altitude ?? CLIMB_FREE) - CLIMB_FREE) / (CLIMB_FULL - CLIMB_FREE), 0), 1);
  return 1 - AIR_WEIGHT * Math.min(Math.max(air, 0) / AIR_FULL, 1) - GRAVITY_WEIGHT * Math.min(Math.max(g, 0), 1) - CLIMB_WEIGHT * climb;
}

/** Flying at the place in words ("thin air", "low gravity"); empty when nothing stands out or is known. */
export function flyingWords(b: PlaceBody | null | undefined): string[] {
  const out: string[] = [];
  if (!b) return out;
  if (b.pressure !== null) {
    if (b.pressure === 0) out.push('no air');
    else if (b.pressure <= 0.3) out.push('thin air');
    else if (b.pressure >= 1) out.push('thick air');
  }
  if (b.gravity !== null) {
    const g = b.gravity / G;
    if (g <= 0.4) out.push('low gravity');
    else if (g >= 0.9) out.push('high gravity');
  }
  if (b.quantum_altitude !== null) {
    if (b.quantum_altitude <= 2500) out.push('short climb to quantum');
    else if (b.quantum_altitude >= 6000) out.push('long climb to quantum');
  }
  return out;
}

export interface PlaceRank {
  /** 1 is the best place of its mining kind; places with the same score share a rank. Null: not ranked. */
  rank: number | null;
  /** Good rocks for the search time, against nothing but the other places of the kind. Null: not ranked. */
  score: number | null;
  /** Why the place is not ranked; null when it is. */
  missing: string | null;
}

/**
 * Rank a mineral's places within each mining kind. The score is how often the rock's patches
 * show up (against the best place) x rocks per patch x the share of rocks at 700 or more,
 * less a deduction for thick air and high gravity ([`flyingFactor`]). A place without a
 * spawn weight, a patch size or a trusted quality curve is not ranked.
 */
export function rankPlaces(places: MiningPlace[] | null | undefined): Map<string, PlaceRank> {
  const list = Array.isArray(places) ? places : [];
  const weights = placeWeights(list);
  const scored = list.map((p) => {
    const w = weights.get(placeKey(p)) ?? null;
    const missing =
      w === null ? 'no spawn weight in the data' : !p.patch ? 'no patch size in the data' : p.quality.high === null || p.quality.source === 'unknown' ? 'quality curve not known' : !p.quality.full_scale ? 'quality scale below 1: the real quality may be lower' : null;
    const score = missing === null ? w! * p.patch!.mean_size * p.quality.high! * flyingFactor(p.body_info) : null;
    return { p, score, missing };
  });
  const out = new Map<string, PlaceRank>();
  for (const kind of new Set(scored.map((s) => s.p.kind ?? ''))) {
    const scores = [...new Set(scored.filter((s) => (s.p.kind ?? '') === kind && s.score !== null).map((s) => Number(s.score!.toPrecision(9))))].sort((a, b) => b - a);
    for (const s of scored.filter((x) => (x.p.kind ?? '') === kind)) {
      const rank = s.score === null ? null : scores.indexOf(Number(s.score.toPrecision(9))) + 1;
      out.set(placeKey(s.p), { rank, score: s.score, missing: s.missing });
    }
  }
  return out;
}

/** Places in their mining kinds' order, each kind best rank first; unranked places last in their common order. */
function recommendedOrder(list: MiningPlace[]): MiningPlace[] {
  const ranks = rankPlaces(list);
  const kinds = [...new Set(list.map((p) => p.kind ?? ''))];
  return list
    .map((p, i) => ({ p, i, kind: kinds.indexOf(p.kind ?? ''), rank: ranks.get(placeKey(p))?.rank ?? Number.MAX_SAFE_INTEGER }))
    .sort((a, b) => a.kind - b.kind || a.rank - b.rank || a.i - b.i)
    .map((x) => x.p);
}

export interface BestPick {
  kind: string | null;
  /** The places sharing rank 1, in their common order. */
  places: MiningPlace[];
  /** Flying words every one of them shares ("thin air"). */
  flying: string[];
}

/** The rank-1 places per mining kind, for the line above the table; a kind with nothing ranked or one place only is left out. */
export function bestPicks(places: MiningPlace[] | null | undefined): BestPick[] {
  const list = Array.isArray(places) ? places : [];
  const ranks = rankPlaces(list);
  const out: BestPick[] = [];
  for (const kind of new Set(list.map((p) => p.kind ?? ''))) {
    const ofKind = list.filter((p) => (p.kind ?? '') === kind);
    const best = ofKind.filter((p) => ranks.get(placeKey(p))?.rank === 1);
    if (ofKind.length < 2 || !best.length || best.length === ofKind.length) continue;
    const words = best.map((p) => flyingWords(p.body_info));
    out.push({ kind: kind || null, places: best, flying: words[0]!.filter((w) => words.every((x) => x.includes(w))) });
  }
  return out;
}

// ---------------------------------------------------------------------------------------
// Sorting the places table by one column.
// ---------------------------------------------------------------------------------------

export type PlaceColumn = 'rank' | 'name' | 'air' | 'gravity' | 'quantum' | 'kind' | 'patches' | 'many' | 'patch' | 'quality' | 'high' | 'perPatch' | 'best' | 'difficulty';
export type SortDir = 'asc' | 'desc';

/** The direction a first click on a column gives: lowest first where low is what people look for. */
export const FIRST_DIR: Record<PlaceColumn, SortDir> = {
  rank: 'asc',
  name: 'asc',
  air: 'asc',
  gravity: 'asc',
  quantum: 'asc',
  kind: 'asc',
  patches: 'desc',
  many: 'desc',
  patch: 'desc',
  quality: 'desc',
  high: 'desc',
  perPatch: 'desc',
  best: 'desc',
  difficulty: 'asc',
};

const GRADE_ORDER: Record<MiningGrade, number> = { easy: 0, medium: 1, hard: 2 };

/** A place's value in a column; null when not known (sorted last either way). */
function columnValue(p: MiningPlace, col: PlaceColumn, weights: Map<string, number | null>, ranks: Map<string, PlaceRank>): number | string | null {
  switch (col) {
    case 'rank':
      return ranks.get(placeKey(p))?.rank ?? null;
    case 'name':
      return placeName(p).toLowerCase();
    case 'air':
      return p.body_info?.pressure ?? null;
    case 'gravity':
      return p.body_info?.gravity ?? null;
    case 'quantum':
      return p.body_info?.quantum_altitude ?? null;
    case 'kind':
      return p.kind ? Math.max(0, ['ship', 'vehicle', 'hand'].indexOf(p.kind)) : null;
    case 'patches':
      return p.patch_share;
    case 'many':
      return weights.get(placeKey(p)) ?? null;
    case 'patch':
      return p.patch?.mean_size ?? null;
    case 'quality':
      return p.quality.range?.mean ?? null;
    case 'high':
      return p.quality.high;
    case 'perPatch':
      return p.patch && p.quality.high !== null ? p.quality.high * p.patch.mean_size : null;
    case 'best':
      return p.quality.top_share;
    case 'difficulty':
      return p.difficulty ? GRADE_ORDER[p.difficulty.grade] : null;
  }
}

/**
 * `places` sorted by one column, keeping their order where the column ties (so the chosen
 * preset breaks ties). Places with no value in the column come last in both directions.
 */
export function sortByColumn(places: MiningPlace[], col: PlaceColumn, dir: SortDir, all: MiningPlace[] = places): MiningPlace[] {
  const weights = placeWeights(all);
  const ranks = rankPlaces(all);
  const sign = dir === 'asc' ? 1 : -1;
  return places
    .map((p, i) => ({ p, i, v: columnValue(p, col, weights, ranks) }))
    .sort((a, b) => {
      if (a.v === null || b.v === null) return Number(a.v === null) - Number(b.v === null) || a.i - b.i;
      const c = typeof a.v === 'string' || typeof b.v === 'string' ? String(a.v).localeCompare(String(b.v)) : a.v - b.v;
      return sign * c || a.i - b.i;
    })
    .map((x) => x.p);
}

/**
 * The places of "By place" that match the search (a word of the place, its system or any
 * resource there) and have a resource of the mining kind; each with its resources of that
 * kind only. Order kept (system, then name).
 */
export function filterPlaces(places: PlaceSummary[] | null | undefined, query: string, kind: MiningKind): PlaceSummary[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  return (Array.isArray(places) ? places : [])
    .map((p) => ({ ...p, ores: kind ? p.ores.filter((o) => o.kind === kind) : p.ores }))
    .filter((p) => p.ores.length)
    .filter((p) => {
      if (!words.length) return true;
      const hay = [p.place, p.system ?? '', ...p.ores.map((o) => o.name)].join(' ').toLowerCase();
      return words.every((w) => hay.includes(w));
    });
}

// ---- Signature lookup (MiningSignature.svelte; the answer is `mining_scan`) --------------------------

/** Highest number looked up (`SCAN_MAX` in Rust). */
export const SIGNATURE_MAX = 1_000_000;
/** Lookups kept for the session. */
export const RECENT_MAX = 6;

/** A typed signature: whole digits, thousands marks allowed ("7,170", "7 170"); null for anything else. */
export function parseSignature(text: string): number | null {
  const t = text.trim();
  if (!/^\d+$/.test(t) && !/^\d{1,3}([.,'\s]\d{3})+$/.test(t)) return null;
  const n = Number(t.replace(/\D/g, ''));
  return n > 0 && n <= SIGNATURE_MAX ? n : null;
}

/** The lookups with `n` first, each once, at most {@link RECENT_MAX}. */
export function pushRecent(recent: readonly number[], n: number): number[] {
  return [n, ...recent.filter((x) => x !== n)].slice(0, RECENT_MAX);
}

const num = (n: number) => Math.round(n).toLocaleString('en-US');
const listed = (names: string[] | null | undefined, more: number): string => {
  const l = Array.isArray(names) ? names : [];
  return l.length ? `${l.join(', ')}${more > 0 ? ` +${more} more` : ''}` : '';
};

/** One match in words: "2 x Gold (Ore)", "2 x 3,585", "off by 10 (the scan is higher)", what it can hold. */
export function scanMatchText(m: MiningScanMatch): { count: string; rock: string; sum: string; off: string; holds: string } {
  return {
    count: `${m.rocks} ×`,
    rock: listed(m.names, m.more_names) || 'A rock without a name in the data',
    sum: `${m.rocks} × ${num(m.rock_signature)} = ${num(m.rocks * m.rock_signature)}`,
    off: m.off === null ? '' : `off by ${num(Math.abs(m.off))}`,
    holds: listed(m.holds, m.more_holds),
  };
}
