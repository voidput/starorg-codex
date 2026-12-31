// Settings > Storage and help wording (src/lib/storage.ts) and the TS mock's storage commands. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { AREA_HINTS, areaText, backupRule, capPercent, capText, cleanedText, confirmedFolders, oldCachesText, sizeText } from '../src/lib/storage.ts';
import samples from '../src/lib/contract/samples.gen.json' with { type: 'json' };
import type { OldCaches, OldCachesCleaned, StorageStatus } from '../src/lib/contract/types.ts';

const s = samples.storage_status as StorageStatus;
const cleared = samples.storage_clear_assets as StorageStatus;
const MIB = 1024 ** 2;

test('sizes and the cap read plainly', () => {
  assert.equal(sizeText(12), '12 B');
  assert.equal(sizeText(1024 ** 3), '1 GB');
  assert.equal(sizeText(1.5 * 1024 ** 3), '1.5 GB');
  assert.equal(sizeText(120 * MIB), '120 MB');
  assert.equal(capPercent({ cache_bytes: 512 * MIB, cap_bytes: 1024 * MIB }), 50);
  assert.equal(capPercent({ cache_bytes: 3000 * MIB, cap_bytes: 1024 * MIB }), 100);
  assert.equal(capPercent({ cache_bytes: 1, cap_bytes: 0 }), 0);
  assert.equal(capText({ cache_bytes: 312 * MIB, cap_bytes: 1024 ** 3 }), '312 MB of 1 GB');
  assert.match(capText({ cache_bytes: 2 * 1024 ** 3, cap_bytes: 1024 ** 3 }), /over the cap/);
  assert.equal(areaText({ bytes: 48 * MIB, files: 1 }), '48 MB · 1 file');
});

test('the samples list every area, with a hint, and backups outside the cap', () => {
  const ids = s.areas.map((a) => a.id);
  assert.deepEqual(ids, ['game-data', 'where-to-get', 'uex', 'asset-exports', 'temporary', 'telemetry', 'telemetry-recordings', 'telemetry-sessions', 'telemetry-missions', 'telemetry-sounds', 'trade-log', 'backups']);
  for (const a of s.areas) assert.ok(AREA_HINTS[a.id], a.id);
  const backups = s.areas.find((a) => a.id === 'backups')!;
  assert.equal(backups.in_cache, false);
  const recs = s.areas.find((a) => a.id === 'telemetry-recordings')!;
  assert.equal(recs.in_cache, false);
  const sessions = s.areas.find((a) => a.id === 'telemetry-sessions')!;
  assert.equal(sessions.in_cache, false);
  const missions = s.areas.find((a) => a.id === 'telemetry-missions')!;
  assert.equal(missions.in_cache, false);
  assert.match(AREA_HINTS['telemetry-missions'], /no mission id, title \(a title can name a player\), giver or money/);
  const sounds = s.areas.find((a) => a.id === 'telemetry-sounds')!;
  assert.equal(sounds.in_cache, false);
  const trades = s.areas.find((a) => a.id === 'trade-log')!;
  assert.equal(trades.in_cache, false);
  assert.equal(s.total_bytes, s.cache_bytes + backups.bytes + recs.bytes + sessions.bytes + missions.bytes + sounds.bytes + trades.bytes);
  assert.equal(s.cap_bytes, 1024 ** 3);
  assert.equal(s.backup_keep_newest, 5);
  assert.match(backupRule(s), /5 newest.*last 3 game builds/);
});

test('clearing the asset cache frees exactly its bytes', () => {
  const a = (x: StorageStatus) => x.areas.find((y) => y.id === 'asset-exports')!.bytes;
  assert.ok(a(s) > 0);
  assert.equal(a(cleared), 0);
  assert.equal(s.cache_bytes - cleared.cache_bytes, a(s));
});

test('old game data caches are counted before and after the clean-up', () => {
  const old = samples.storage_old_caches as OldCaches;
  const done = samples.storage_clean_old_caches as OldCachesCleaned;
  assert.ok(old.rows.length > 0);
  assert.equal(old.bytes, old.rows.reduce((n, r) => n + r.bytes, 0));
  assert.match(oldCachesText(old), new RegExp(`^${old.rows.length} folders, `));
  // Empty: never "only the current and previous build are kept" (recent or held folders stay
  // too), and a separate line when no install is known (nothing is judged at all).
  const none = oldCachesText({ rows: [], bytes: 0, installs_known: true });
  assert.match(none, /^Nothing to clean up now\. Folders used in the last hour/);
  assert.doesNotMatch(none, /only the current and previous build/);
  assert.match(oldCachesText({ rows: [], bytes: 0, installs_known: false }), /no game install was found/);
  // The clean-up takes exactly the rows shown.
  assert.deepEqual(confirmedFolders(old), old.rows.map((r) => ({ channel: r.channel, folder: r.folder })));
  assert.equal(done.removed, old.rows.length);
  assert.equal(done.bytes, old.bytes);
  assert.equal(done.unconfirmed, 0);
  assert.match(cleanedText(done), /^Removed 3 folders, /);
  const z = { unconfirmed: 0, not_old: 0 };
  assert.equal(cleanedText({ removed: 1, bytes: 1024, skipped: 2, ...z }), 'Removed 1 folder, 1 KB; 2 in use by another program stay for now');
  assert.equal(cleanedText({ removed: 0, bytes: 0, skipped: 0, ...z }), 'Nothing removed');
  assert.equal(
    cleanedText({ removed: 1, bytes: 1024, skipped: 0, unconfirmed: 2, not_old: 1 }),
    'Removed 1 folder, 1 KB; 1 used since the list was shown stay; 2 more became old meanwhile and stay until the next clean-up',
  );
  assert.equal(s.cache_overridden, false);
  assert.equal(s.cache_note, null);
});
