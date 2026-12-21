// Settings page model (src/lib/settings.ts): categories, search, section jumps, summaries. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  SETTINGS_CATEGORIES,
  SETTINGS_INDEX,
  advancedSummary,
  categoryOfSection,
  downloadRows,
  downloadsSummary,
  gameSummary,
  hiddenDevCount,
  hiddenDevMatchText,
  hiddenDevText,
  isFindKey,
  isSettingsCat,
  lookSummary,
  markParts,
  resultsTitle,
  searchSettings,
  stepCategory,
  storageSummary,
} from '../src/lib/settings.ts';

const base = {
  network: { check_updates: false, published_dumps: false, starorg: false, uex: false },
  data: { prebuilt_dumps: true },
  patch_repos: { download: true },
  starorg: { environment: 'production' },
  advanced: { developer_mode: false },
};

test('five categories, each with entries, ids unique', () => {
  assert.deepEqual(
    SETTINGS_CATEGORIES.map((c) => c.id),
    ['game', 'look', 'online', 'storage', 'advanced'],
  );
  for (const c of SETTINGS_CATEGORIES) assert.ok(SETTINGS_INDEX.some((e) => e.cat === c.id), c.id);
  assert.equal(new Set(SETTINGS_INDEX.map((e) => e.id)).size, SETTINGS_INDEX.length);
  assert.ok(isSettingsCat('online'));
  assert.ok(!isSettingsCat('network'));
});

test('every entry has one short sentence (no walls of text)', () => {
  for (const e of SETTINGS_INDEX) {
    assert.ok(e.one.length <= 100, `${e.id}: ${e.one.length} chars`);
    assert.ok(!/\s{2}/.test(e.one), e.id);
  }
});

test('sections other screens jump to land in the right category', () => {
  assert.equal(categoryOfSection('network'), 'online');
  assert.equal(categoryOfSection('experimental'), 'advanced');
  assert.equal(categoryOfSection('game-data'), 'game');
  assert.equal(categoryOfSection('diagnostics'), 'storage');
  assert.equal(categoryOfSection('starorg'), 'online');
  assert.equal(categoryOfSection('telemetry-bridge'), 'advanced');
  assert.equal(categoryOfSection('net-uex'), 'online');
  assert.equal(categoryOfSection('nope'), null);
  assert.equal(categoryOfSection(null), null);
});

test('search: the old section names still find the settings', () => {
  assert.ok(searchSettings('network', false).hits.some((e) => e.id === 'uex'));
  assert.ok(searchSettings('privacy', false).hits.some((e) => e.id === 'updates'));
  assert.deepEqual(
    searchSettings('market data', false).hits.map((e) => e.id),
    ['uex'],
  );
});

test('search: every word must match, label hits first, case and accents ignored', () => {
  const r = searchSettings('TRAY', false);
  assert.deepEqual(
    r.hits.map((e) => e.id),
    ['close-tray', 'min-tray'],
  );
  assert.equal(searchSettings('', false).hits.length, 0);
  assert.equal(searchSettings('   ', false).hits.length, 0);
  const both = searchSettings('blueprints push', false).hits.map((e) => e.id);
  assert.ok(both.includes('sync-push'));
  assert.ok(!both.includes('sync-pull'));
  // A label hit ranks above a hit in the sentence only.
  const upd = searchSettings('update', false).hits.map((e) => e.id);
  assert.equal(upd[0], 'updates');
});

test('search hides developer settings unless Developer mode is on, and counts them', () => {
  const off = searchSettings('diff', false);
  assert.ok(!off.hits.some((e) => e.dev));
  assert.ok(off.hiddenDev >= 1);
  const on = searchSettings('diff', true);
  assert.ok(on.hits.some((e) => e.id === 'dumps'));
  assert.equal(on.hiddenDev, 0);
  assert.equal(searchSettings('zzzz', false).hits.length, 0);
});

test('hidden developer counts per category', () => {
  assert.equal(hiddenDevCount('online', false), 2);
  assert.equal(hiddenDevCount('online', true), 0);
  assert.equal(hiddenDevCount('look', false), 0);
  assert.equal(hiddenDevText(1), '1 developer setting hidden here.');
  assert.equal(hiddenDevText(2), '2 developer settings hidden here.');
  assert.equal(hiddenDevMatchText(1), '1 more match with Developer mode on.');
  assert.equal(hiddenDevMatchText(3), '3 more matches with Developer mode on.');
  assert.equal(resultsTitle(1, ' tray '), '1 setting match "tray"');
});

test('markParts splits on every query word, safe with regex characters', () => {
  assert.deepEqual(markParts('Close to tray', 'tray'), [
    { text: 'Close to ', hit: false },
    { text: 'tray', hit: true },
  ]);
  assert.deepEqual(markParts('a.b', '.'), [
    { text: 'a', hit: false },
    { text: '.', hit: true },
    { text: 'b', hit: false },
  ]);
  assert.deepEqual(markParts('x', ''), [{ text: 'x', hit: false }]);
});

test('downloads: every switch that reaches the internet, with its host', () => {
  const rows = downloadRows(base);
  assert.deepEqual(
    rows.map((r) => r.id),
    ['net-updates', 'net-patch-repos', 'net-uex', 'net-starorg', 'data-prebuilt'],
  );
  assert.equal(downloadsSummary(rows), '2 of 5 downloads on');
  // Store builds ask the Microsoft Store with the same switch; dev mode adds published builds; dev environment changes the host.
  assert.equal(downloadRows(base, { storeManaged: true }).find((r) => r.id === 'net-updates')?.host, 'Microsoft Store (through Windows)');
  const dev = downloadRows({ ...base, advanced: { developer_mode: true }, starorg: { environment: 'dev' } });
  assert.ok(dev.some((r) => r.id === 'net-dumps'));
  assert.equal(dev.find((r) => r.id === 'net-starorg')?.host, 'dev.starorg.tools');
  // On with Developer mode off: still listed, so nothing online is out of view.
  assert.ok(downloadRows({ ...base, network: { ...base.network, published_dumps: true } }).some((r) => r.id === 'net-dumps'));
});

test('summary lines', () => {
  assert.equal(lookSummary('dark', 'void', 100), 'Dark · Void · 100%');
  assert.equal(lookSummary('light', 'black', 125), 'Light · Black · 125%');
  assert.equal(
    gameSummary([
      { channel: 'LIVE', set_up: true },
      { channel: 'HOTFIX', set_up: true },
      { channel: 'PTU', set_up: false },
    ]),
    'LIVE, HOTFIX set up',
  );
  assert.equal(gameSummary([]), 'No channel set up yet');
  assert.equal(gameSummary(['A', 'B', 'C', 'D'].map((channel) => ({ channel, set_up: true }))), '4 channels set up');
  assert.equal(storageSummary(null, String), 'Sizes not measured yet');
  assert.equal(storageSummary(5, (n) => `${n} B`), '5 B on this PC');
  assert.equal(advancedSummary(true), 'Developer mode on');
});

test('keys: "/" finds unless typing; arrows step and wrap', () => {
  const k = (key: string, mods: Partial<{ ctrlKey: boolean; metaKey: boolean; altKey: boolean }> = {}) => ({ key, ctrlKey: false, metaKey: false, altKey: false, ...mods });
  assert.ok(isFindKey(k('/'), 'BUTTON', false));
  assert.ok(!isFindKey(k('/'), 'INPUT', false));
  assert.ok(!isFindKey(k('/'), 'DIV', true));
  assert.ok(!isFindKey(k('/', { ctrlKey: true }), 'DIV', false));
  assert.ok(!isFindKey(k('a'), 'DIV', false));
  assert.equal(stepCategory('game', 'ArrowDown'), 'look');
  assert.equal(stepCategory('game', 'ArrowUp'), 'advanced');
  assert.equal(stepCategory('advanced', 'ArrowDown'), 'game');
  assert.equal(stepCategory('online', 'Home'), 'game');
  assert.equal(stepCategory('online', 'End'), 'advanced');
  assert.equal(stepCategory('online', 'x'), null);
});

test('storage areas: one sentence each, asset exports developer-only', async () => {
  const { AREA_ONE, DEV_AREAS } = await import('../src/lib/settings.ts');
  for (const [id, t] of Object.entries(AREA_ONE)) assert.ok(t.length <= 90 && t.endsWith('.'), id);
  assert.deepEqual(DEV_AREAS, ['asset-exports']);
});
