/**
 * "Added in" (spec first-seen-version): when a blueprint or a mission was added to the game, as
 * the Blueprints page shows it. The backend merges the published first-seen index (with
 * Settings -> Game -> prebuilt game data on) and this install's own record; this file only words
 * it, compares versions and lists the versions for the "New in" filter. Pure, no IPC.
 *
 * Wording rules: the headline is the short version (`5.0`), the full build only in the detail;
 * something already in the oldest build known reads "`4.10` or earlier", never "added in" it.
 */
import type { AddedIn } from './contract/types';

/** Compare dotted versions or builds numerically (`4.10` after `4.9`); non-numbers sort as 0. */
export function versionCmp(a: string, b: string): number {
  const x = a.split('.').map((n) => Number.parseInt(n, 10) || 0);
  const y = b.split('.').map((n) => Number.parseInt(n, 10) || 0);
  for (let i = 0; i < Math.max(x.length, y.length); i++) {
    const d = (x[i] ?? 0) - (y[i] ?? 0);
    if (d) return d;
  }
  return 0;
}

/** A build's own numbers after its first two (`5.0.110.2` -> `110.2`): an old `1.0.191.5` of a 4.10 branch orders inside 4.10, not before everything. */
const buildTail = (b: string) => b.split('.').slice(2).join('.');

/** Oldest first: by version, "or earlier" before what a build of that version added, then by build within the version. */
export function addedCmp(a: AddedIn, b: AddedIn): number {
  return versionCmp(a.version, b.version) || Number(b.at_or_before) - Number(a.at_or_before) || (a.at_or_before ? 0 : versionCmp(buildTail(a.build), buildTail(b.build)));
}

/** The chip's text: `Added in 5.0`, or `4.10 or earlier`. */
export function addedLabel(a: AddedIn): string {
  return a.at_or_before ? `${a.version} or earlier` : `Added in ${a.version}`;
}

/** The "New in" filter value of an entry: its version, or null for "or earlier" ones. */
export const addedId = (a: AddedIn | null | undefined): string | null => (a && !a.at_or_before ? a.version : null);

/** One short line for a fact list: `5.0`, `5.0, PTU only so far`, `4.10 or earlier`. */
export function addedShort(a: AddedIn): string {
  const bits = [a.at_or_before ? `${a.version} or earlier` : a.version];
  if (a.ptu_only) bits.push('PTU only so far');
  if (a.removed) bits.push('removed since');
  return bits.join(', ');
}

/** A fact-list value with the first build (keyboard and screen readers get it without the tooltip): `5.0 (build 5.0.110.2, may date from 5.0.100.1)`. */
export function addedFact(a: AddedIn): string {
  if (a.at_or_before) return addedShort(a);
  const extra = [`build ${a.build}`, a.earlier ? `may date from ${a.earlier}` : null].filter(Boolean).join(', ');
  return `${addedShort(a)} (${extra})`;
}

/** The details, one sentence each: first build, first LIVE build, not on LIVE yet, removed, where it comes from. */
export function addedLines(a: AddedIn): string[] {
  const out: string[] = [];
  if (a.at_or_before) out.push(`Already in the oldest build known, so added in ${a.version} or earlier.`);
  else out.push(`First seen in build ${a.build}.`);
  if (a.earlier) out.push(`Builds before it were not published for this, so it may date from build ${a.earlier}.`);
  if (a.ptu_only) out.push('PTU only so far: not on a LIVE build yet.');
  // Never for "or earlier": it was there before the oldest build known, LIVE or not.
  else if (!a.at_or_before && a.live && a.live !== a.build) out.push(`On LIVE from build ${a.live}.`);
  if (a.removed) out.push(a.removed.startsWith('after ') ? `Removed after build ${a.removed.slice(6)}.` : `Removed in build ${a.removed}.`);
  out.push(a.origin === 'index' ? 'From the published first-seen index.' : 'From the builds this app has read on this computer.');
  return out;
}

/** The chip's tooltip and accessible description. */
export const addedHint = (a: AddedIn) => addedLines(a).join(' ');

/** The versions of the entries that are new somewhere (not "or earlier"), newest first. */
export function addedVersions(list: readonly (AddedIn | null | undefined)[]): string[] {
  const s = new Set<string>();
  for (const a of list) {
    const v = addedId(a);
    if (v) s.add(v);
  }
  return [...s].sort((a, b) => versionCmp(b, a));
}

/** While the first-seen index downloads in the background (`added_refreshing`), the page asks again every `ms`, at most `max` times per channel and scope, so a new copy shows without leaving the page. */
export const ADDED_RETRY = { ms: 4000, max: 8 } as const;

/** Whether the Blueprints page should ask for the finder again: the answer says a download is in flight and the tries are not used up. */
export const askAgainForAdded = (d: { added_refreshing?: boolean } | null | undefined, tries: number): boolean => !!d?.added_refreshing && tries < ADDED_RETRY.max;
