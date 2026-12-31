/**
 * Settings > Storage and help wording (StorageCard.svelte): sizes, the cache folder's cap, what each
 * area is. Pure, so `npm test` covers it.
 */
import type { OldCacheRef, OldCaches, OldCachesCleaned, StorageArea, StorageAreaId, StorageStatus } from './contract/types';

/** "1.5 GB", "120 MB", "980 KB", "12 B" (binary units, as the Rust side counts). */
export function sizeText(n: number): string {
  if (n < 1024) return `${n} B`;
  const u = ['KB', 'MB', 'GB', 'TB'];
  let v = n / 1024;
  let i = 0;
  while (v >= 1024 && i < u.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v < 10 ? Number(v.toFixed(1)) : Math.round(v)} ${u[i]}`;
}

/** Share of the cap in use, 0..100 (over the cap reads 100). */
export function capPercent(s: Pick<StorageStatus, 'cache_bytes' | 'cap_bytes'>): number {
  if (s.cap_bytes <= 0) return 0;
  return Math.min(100, Math.round((s.cache_bytes / s.cap_bytes) * 100));
}

/** "312 MB of 1 GB" (+ " (over the cap; the oldest go at the next write)" when over). */
export function capText(s: Pick<StorageStatus, 'cache_bytes' | 'cap_bytes'>): string {
  const t = `${sizeText(s.cache_bytes)} of ${sizeText(s.cap_bytes)}`;
  return s.cache_bytes > s.cap_bytes ? `${t} (over the cap: the least recently used go at the next write)` : t;
}

/** What each area holds and how it is bounded. */
export const AREA_HINTS: Record<StorageAreaId, string> = {
  'game-data': 'Extracted game text and data, one entry per channel, compressed. Read again after a game patch.',
  'where-to-get': 'Datasets behind WHERE TO GET and the MCP server, the last 2 builds per channel. Older builds, stale copies and channels no longer installed go by themselves after a while, or at once with Clean up old game data caches.',
  uex: 'UEX market prices, replaced on each download.',
  'asset-exports': 'Developer mode: decoded sounds, exported models and previews.',
  temporary: 'Extraction folders, removed after each read; leftovers go after an hour.',
  telemetry: 'Live telemetry (experimental): the game service layout read from StarCitizen.exe, the last 3 builds.',
  'telemetry-recordings': 'Live telemetry sessions you recorded ("Record sessions", off by default), in the data folder: 20 files and 256 MB at most, the oldest go first. Delete them in Missions & stats > Recordings.',
  'telemetry-sessions': 'Live telemetry server and shard join history read from Game.log ("Read Game.log events", off by default), in the data folder: one file, 2000 rows and 2 MB at most, the oldest go first. Clear it in Missions & stats > Stats.',
  'telemetry-missions': 'Live telemetry contracts you finished, read from Game.log and the older logs in logbackups ("Missions", off by default), in the data folder: one file, 2000 rows and 1 MB at most, the oldest go first. Each row has the contract name and type, times and result; no mission id, title (a title can name a player), giver or money. The file also notes which older logs were read in (name and size). Clear it here; cleared runs never come back.',
  'telemetry-sounds': 'Live telemetry alert sounds you added (Settings, Notifications, Sounds): copies of the files you picked, in the data folder, 32 files of 2 MB at most. Only these copies are played; they never leave this PC. Delete them under Your sounds.',
  'trade-log': 'Trade log: what you bought and sold at commodity terminals, read from Game.log (the Trade log plugin, off by default), in the data folder: one file, 5000 trades and 2 MB at most, the oldest go first. Clear it on the Trade log page.',
  backups: 'Copies of global.ini, compressed. Not part of the cache and never removed by its cap.',
};

/** "5 newest + newest of the last 3 builds + the original" */
export function backupRule(s: Pick<StorageStatus, 'backup_keep_newest' | 'backup_keep_builds'>): string {
  return `Kept per channel: the ${s.backup_keep_newest} newest, the newest of each of the last ${s.backup_keep_builds} game builds, and the file from before StarOrg Codex.`;
}

/** "Clean up old game data caches" before it runs: "3 folders, 81 MB" (or why nothing is listed). */
export function oldCachesText(o: Pick<OldCaches, 'rows' | 'bytes' | 'installs_known'>): string {
  const n = Array.isArray(o.rows) ? o.rows.length : 0;
  if (n === 0 && !o.installs_known) return 'Nothing to clean up: no game install was found, so no game data cache is judged old.';
  if (n === 0) return 'Nothing to clean up now. Folders used in the last hour or being read by another program stay until a later clean-up.';
  return `${n} ${n === 1 ? 'folder' : 'folders'}, ${sizeText(o.bytes)}`;
}

/** The confirmed rows, as the clean-up takes them: only these may go. */
export function confirmedFolders(o: Pick<OldCaches, 'rows'>): OldCacheRef[] {
  return (Array.isArray(o.rows) ? o.rows : []).map((r) => ({ channel: r.channel, folder: r.folder }));
}

/** Its result, for the toast: "Removed 3 folders, 81 MB" (+ what stayed and why). */
export function cleanedText(c: Pick<OldCachesCleaned, 'removed' | 'bytes' | 'skipped' | 'unconfirmed' | 'not_old'>): string {
  const parts = [c.removed === 0 ? 'Nothing removed' : `Removed ${c.removed} ${c.removed === 1 ? 'folder' : 'folders'}, ${sizeText(c.bytes)}`];
  if (c.skipped > 0) parts.push(`${c.skipped} in use by another program stay for now`);
  if (c.not_old > 0) parts.push(`${c.not_old} used since the list was shown stay`);
  if (c.unconfirmed > 0) parts.push(`${c.unconfirmed} more became old meanwhile and stay until the next clean-up`);
  return parts.join('; ');
}

/** The area row's size line: "48 MB · 3 files". */
export function areaText(a: Pick<StorageArea, 'bytes' | 'files'>): string {
  return `${sizeText(a.bytes)} · ${a.files} ${a.files === 1 ? 'file' : 'files'}`;
}
