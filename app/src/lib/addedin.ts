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

/** Oldest first: by first build, "or earlier" before a real first sighting of the same build. */
export function addedCmp(a: AddedIn, b: AddedIn): number {
  return versionCmp(a.at_or_before ? a.version : a.build, b.at_or_before ? b.version : b.build) || Number(b.at_or_before) - Number(a.at_or_before);
}

/** The chip's text: `Added in 5.0`, or `4.10 or earlier`. */
export function addedLabel(a: AddedIn): string {
  return a.at_or_before ? `${a.version} or earlier` : `Added in ${a.version}`;
}

/** The "New in" filter value of an entry: its version, or null for "or earlier" ones. */
export const addedId = (a: AddedIn | null | undefined): string | null => (a && !a.at_or_before ? a.version : null);

/** Facet label of a "New in" value. */
export const newInLabel = (v: string) => `New in ${v}`;

/** One short line for a fact list: `5.0`, `5.0, PTU only so far`, `4.10 or earlier`. */
export function addedShort(a: AddedIn): string {
  const bits = [a.at_or_before ? `${a.version} or earlier` : a.version];
  if (a.ptu_only) bits.push('PTU only so far');
  if (a.removed) bits.push('removed since');
  return bits.join(', ');
}

/** The details, one sentence each: first build, first LIVE build, not on LIVE yet, removed, where it comes from. */
export function addedLines(a: AddedIn): string[] {
  const out: string[] = [];
  if (a.at_or_before) out.push(`Already in the oldest build known, so added in ${a.version} or earlier.`);
  else out.push(`First seen in build ${a.build}.`);
  if (a.earlier) out.push(`Builds before it were not published for this, so it may date from build ${a.earlier}.`);
  if (a.ptu_only) out.push('PTU only so far: not on a LIVE build yet.');
  else if (a.live && a.live !== a.build) out.push(`On LIVE from build ${a.live}.`);
  if (a.removed) out.push(a.removed.startsWith('after ') ? `Removed ${a.removed}.` : `Removed in build ${a.removed}.`);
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
