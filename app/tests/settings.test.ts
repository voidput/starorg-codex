// Settings page model (src/lib/settings.ts): categories, search, section jumps, summaries. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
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
  revealChain,
  parseTreeState,
  stepTree,
  telemetrySummary,
  visibleChildren,
  visibleNodes,
  TREE_KEY,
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

test('seven categories, each with entries, ids unique', () => {
  assert.deepEqual(
    SETTINGS_CATEGORIES.map((c) => c.id),
    ['game', 'telemetry', 'look', 'online', 'addons', 'storage', 'advanced'],
  );
  assert.equal(SETTINGS_CATEGORIES.find((c) => c.id === 'telemetry')?.badge, 'Experimental');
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
  // The MCP server's old card id lands on its row in Plugins.
  assert.equal(categoryOfSection('experimental'), 'addons');
  assert.equal(categoryOfSection('mcp-server'), 'addons');
  assert.deepEqual(revealChain('experimental'), ['mcp-server', 'plugins']);
  assert.equal(categoryOfSection('game-data'), 'game');
  assert.equal(categoryOfSection('diagnostics'), 'storage');
  assert.equal(categoryOfSection('starorg'), 'online');
  assert.equal(categoryOfSection('telemetry-bridge'), 'telemetry');
  // Older Live telemetry ids still land in its own branch now.
  for (const id of ['live-telemetry', 'telemetry-on', 'telemetry-notifications', 'tele-sounds-h', 'tele-relay', 'telemetry', 'telemetry-alerts', 'tele-more', 'tele-fix-port', 'bridge-keys'])
    assert.equal(categoryOfSection(id), 'telemetry', id);
  assert.equal(categoryOfSection('dev-mode'), 'advanced');
  assert.equal(categoryOfSection('cli'), 'advanced');
  // The relay drawer's own id is a Live telemetry page id, not a Settings one.
  assert.equal(categoryOfSection('telemetry-relay'), null);
  assert.equal(categoryOfSection('net-uex'), 'online');
  assert.equal(categoryOfSection('nope'), null);
  assert.equal(categoryOfSection(null), null);
});

test('every section id of the old flat map still lands, Live telemetry ones in its own branch', () => {
  // The whole SECTION_CATS table before the tree (8c48a61), with where each id goes now.
  const OLD: Record<string, string> = {
    game: 'game',
    hooks: 'game',
    'game-data': 'game',
    appearance: 'look',
    window: 'look',
    network: 'online',
    starorg: 'online',
    storage: 'storage',
    diagnostics: 'storage',
    advanced: 'advanced',
    // Advanced > Experimental held Live telemetry too, then the MCP server only; 2.0 moved
    // the MCP server to its row in Add-ons > Plugins.
    experimental: 'addons',
    cli: 'advanced',
    'live-telemetry': 'telemetry',
    'telemetry-on': 'telemetry',
    'telemetry-notifications': 'telemetry',
    'telemetry-bridge': 'telemetry',
  };
  for (const [id, cat] of Object.entries(OLD)) assert.equal(categoryOfSection(id), cat, id);
  assert.equal(SETTINGS_CATEGORIES.find((c) => c.id === 'addons')!.children.find((ch) => ch.anchor === 'mcp-server')?.id, 'mcp');
});

test('tree: child ids unique per category, anchors unique overall', () => {
  const anchors = SETTINGS_CATEGORIES.flatMap((c) => c.children.map((ch) => ch.anchor));
  assert.equal(new Set(anchors).size, anchors.length);
  for (const c of SETTINGS_CATEGORIES) {
    const ids = c.children.map((ch) => ch.id);
    assert.equal(new Set(ids).size, ids.length, c.id);
    assert.ok(ids.length >= 2, c.id);
  }
  assert.deepEqual(
    SETTINGS_CATEGORIES.find((c) => c.id === 'telemetry')!.children.map((ch) => ch.label),
    ['Connection', 'Data and recording', 'Display window', 'Relay', 'Alerts and sounds', 'Bridge', 'LAN view', 'Stream overlay'],
  );
});

test('tree: every index entry sits in a section of its category, and every section has an entry', () => {
  for (const e of SETTINGS_INDEX) {
    const c = SETTINGS_CATEGORIES.find((x) => x.id === e.cat)!;
    assert.ok(
      c.children.some((ch) => ch.label === e.sec),
      `${e.id}: "${e.sec}" is not a section of ${e.cat}`,
    );
  }
  for (const c of SETTINGS_CATEGORIES)
    for (const ch of c.children) assert.ok(SETTINGS_INDEX.some((e) => e.cat === c.id && e.sec === ch.label), `${c.id}/${ch.id} has no entry`);
});

test('tree: the relay section only in a build with the relay', () => {
  assert.ok(!visibleChildren('telemetry', false).some((ch) => ch.id === 'relay'));
  assert.ok(visibleChildren('telemetry', true).some((ch) => ch.id === 'relay'));
  assert.ok(!searchSettings('relay', false, false).hits.some((e) => e.id === 'relay'));
  assert.ok(searchSettings('relay', false, true).hits.some((e) => e.id === 'relay'));
});

test('tree: the LAN view section and its entries only in a build with LAN view', () => {
  assert.ok(!visibleChildren('telemetry', true).some((ch) => ch.id === 'lan'));
  assert.equal(visibleChildren('telemetry', false, true).find((ch) => ch.id === 'lan')?.anchor, 'lan-view');
  assert.ok(!visibleNodes(['telemetry'], true).includes('telemetry/lan'));
  assert.ok(visibleNodes(['telemetry'], false, true).includes('telemetry/lan'));
  assert.equal(categoryOfSection('lan-view'), 'telemetry');
  for (const q of ['lan view', 'pair a device', 'phone']) {
    assert.ok(!searchSettings(q, true, true, false).hits.some((e) => e.sec === 'LAN view'), q);
    assert.ok(searchSettings(q, false, false, true).hits.some((e) => e.sec === 'LAN view'), q);
  }
  // Not a Developer mode setting: a build without LAN view never counts it as hidden.
  assert.equal(hiddenDevCount('telemetry', false), 0);
});

test('tree: the stream overlay is a Live telemetry section in every build, reached by search and deep links', () => {
  // Shown with or without the relay and LAN view: its card says "Not part of this build" itself.
  for (const [relay, lan] of [[false, false], [true, true]] as const) {
    assert.equal(visibleChildren('telemetry', relay, lan).find((ch) => ch.id === 'overlay')?.anchor, 'stream-overlay');
    assert.ok(visibleNodes(['telemetry'], relay, lan).includes('telemetry/overlay'));
  }
  assert.equal(categoryOfSection('stream-overlay'), 'telemetry');
  assert.equal(categoryOfSection('overlay-on'), 'telemetry');
  // The switch first; the card when the switch is not shown (a build without the overlay).
  assert.deepEqual(revealChain('overlay-on'), ['overlay-on', 'stream-overlay']);
  for (const q of ['obs', 'stream overlay', 'browser source', 'crimestat']) {
    const hits = searchSettings(q, false, false, false).hits;
    assert.ok(hits.some((e) => e.sec === 'Stream overlay'), q);
  }
  assert.equal(searchSettings('obs', false).hits[0]?.id, 'overlay', 'the switch ranks first');
  assert.ok(!SETTINGS_INDEX.some((e) => e.sec === 'Stream overlay' && (e.dev || e.lan || e.relay)), 'no build flag: every shipped build has it');
});

test('reveal: a search result lands on its own control first, then its fallbacks', () => {
  // The "Live telemetry" result goes to its on switch, not the Connection card (id="telemetry").
  assert.deepEqual(revealChain('telemetry-on'), ['telemetry-on', 'telemetry']);
  // The rail's Connection child still goes to the card.
  assert.deepEqual(revealChain('telemetry'), ['telemetry', 'telemetry-on']);
  // Nested rows fall back to their parent, then the card.
  assert.deepEqual(revealChain('tele-people'), ['tele-people', 'tele-more', 'telemetry', 'telemetry-on']);
  // Every entry: what a search result reveals starts at its anchor and ends somewhere known.
  for (const e of SETTINGS_INDEX) {
    const chain = revealChain(e.anchor);
    assert.equal(chain[0], e.anchor, e.id);
    if (e.fallback) assert.ok(chain.includes(e.fallback), `${e.id}: ${chain.join(' > ')}`);
  }
  // An id no entry or section knows is tried as it is.
  assert.deepEqual(revealChain('nope'), ['nope']);
});

test('tree: saved expansion is read defensively', () => {
  assert.equal(TREE_KEY, 'starorg:settings-tree');
  assert.deepEqual(parseTreeState(null, 'game'), ['game']);
  assert.deepEqual(parseTreeState('', 'online'), ['online']);
  assert.deepEqual(parseTreeState('{not json', 'game'), ['game']);
  assert.deepEqual(parseTreeState('{"a":1}', 'game'), ['game']);
  assert.deepEqual(parseTreeState('"telemetry"', 'game'), ['game']);
  assert.deepEqual(parseTreeState('["telemetry","bogus",3,"telemetry","look"]', 'game'), ['telemetry', 'look']);
  // An empty list is a choice (everything collapsed), not junk.
  assert.deepEqual(parseTreeState('[]', 'game'), []);
});

test('tree keys: Up/Down wrap, Right expands or enters, Left collapses or goes up, Home/End', () => {
  const collapsed = visibleNodes(['game'], false);
  assert.deepEqual(collapsed.slice(0, 5), ['game', 'game/install', 'game/hooks', 'game/game-data', 'telemetry']);
  assert.deepEqual(stepTree(collapsed, 'game', 'ArrowUp'), { focus: 'advanced' });
  assert.deepEqual(stepTree(collapsed, 'advanced', 'ArrowDown'), { focus: 'game' });
  assert.deepEqual(stepTree(collapsed, 'game/hooks', 'ArrowDown'), { focus: 'game/game-data' });
  assert.deepEqual(stepTree(collapsed, 'telemetry', 'ArrowRight'), { expand: 'telemetry' });
  assert.deepEqual(stepTree(collapsed, 'game', 'ArrowRight'), { focus: 'game/install' });
  assert.deepEqual(stepTree(collapsed, 'game', 'ArrowLeft'), { collapse: 'game' });
  assert.equal(stepTree(collapsed, 'telemetry', 'ArrowLeft'), null);
  assert.deepEqual(stepTree(collapsed, 'game/hooks', 'ArrowLeft'), { focus: 'game' });
  assert.equal(stepTree(collapsed, 'game/hooks', 'ArrowRight'), null);
  assert.deepEqual(stepTree(collapsed, 'look', 'Home'), { focus: 'game' });
  assert.deepEqual(stepTree(collapsed, 'look', 'End'), { focus: 'advanced' });
  assert.equal(stepTree(collapsed, 'look', 'x'), null);
  const tele = visibleNodes(['telemetry'], true);
  assert.ok(tele.includes('telemetry/relay'));
  assert.ok(!visibleNodes(['telemetry'], false).includes('telemetry/relay'));
  assert.deepEqual(stepTree(tele, 'telemetry/bridge', 'ArrowDown'), { focus: 'telemetry/overlay' }, 'no LAN view in this build');
  assert.deepEqual(stepTree(tele, 'telemetry/overlay', 'ArrowDown'), { focus: 'look' });
});

test('search: telemetry settings open the Live telemetry branch', () => {
  for (const [q, id] of [
    ['volume', 'tele-volume'],
    ['bridge key', 'bridge-keys'],
    ['mute', 'tele-mute'],
    ['shard history', 'tele-sessions'],
  ] as const) {
    const hit = searchSettings(q, false).hits.find((e) => e.id === id);
    assert.ok(hit, q);
    assert.equal(hit.cat, 'telemetry', q);
  }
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
  assert.equal(hiddenDevCount('telemetry', false), 0);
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
  assert.equal(telemetrySummary(false, true, 'relay.example'), 'Off');
  assert.equal(telemetrySummary(true, false, null), 'Metrics · on this PC only');
  assert.equal(telemetrySummary(true, true, 'relay.example'), 'Metrics + actions · relay sharing to relay.example');
  assert.equal(telemetrySummary(true, false, null, true), 'Metrics · paired devices on your network (LAN view)', 'never "on this PC only" while LAN view listens');
  assert.equal(telemetrySummary(true, false, 'relay.example', true), 'Metrics · relay sharing to relay.example · paired devices on your network (LAN view)');
  assert.equal(telemetrySummary(false, false, null, true), 'Off');
});

test('keys: "/" finds unless typing; arrows step and wrap', () => {
  const k = (key: string, mods: Partial<{ ctrlKey: boolean; metaKey: boolean; altKey: boolean }> = {}) => ({ key, ctrlKey: false, metaKey: false, altKey: false, ...mods });
  assert.ok(isFindKey(k('/'), 'BUTTON', false));
  assert.ok(!isFindKey(k('/'), 'INPUT', false));
  assert.ok(!isFindKey(k('/'), 'DIV', true));
  assert.ok(!isFindKey(k('/', { ctrlKey: true }), 'DIV', false));
  assert.ok(!isFindKey(k('a'), 'DIV', false));
  assert.equal(stepCategory('game', 'ArrowDown'), 'telemetry');
  assert.equal(stepCategory('game', 'ArrowRight'), 'telemetry');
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

test('search finds the merged-in Live telemetry rows: Remember passphrase and the display window', () => {
  for (const q of ['remember passphrase', 'passphrase', 'keyring'])
    assert.ok(searchSettings(q, false).hits.some((e) => e.id === 'tele-remember'), q);
  assert.equal(categoryOfSection('tele-remember'), 'telemetry');
  assert.equal(SETTINGS_INDEX.find((e) => e.id === 'tele-remember')?.sec, 'Connection');
  for (const q of ['windowed', 'borderless', 'fullscreen', 'display window'])
    assert.ok(searchSettings(q, false).hits.some((e) => e.id === 'tele-display-mode'), q);
  assert.equal(categoryOfSection('tele-display-mode'), 'telemetry');
  assert.equal(visibleChildren('telemetry', false).find((ch) => ch.id === 'display')?.anchor, 'tele-display-mode');
  assert.deepEqual(revealChain('tele-display-mode'), ['tele-display-mode', 'telemetry', 'telemetry-on']);
  assert.deepEqual(revealChain('tele-remember'), ['tele-remember', 'telemetry', 'telemetry-on']);
});

test('search finds "Follow what I\'m doing", a row of Settings > Live telemetry', () => {
  for (const q of ['follow', 'follow what', 'auto switch'])
    assert.ok(searchSettings(q, false).hits.some((e) => e.id === 'tele-follow'), q);
  assert.equal(categoryOfSection('tele-follow'), 'telemetry');
  assert.deepEqual(revealChain('tele-follow'), ['tele-follow', 'telemetry', 'telemetry-on']);
  const section = readFileSync(new URL('../src/components/settings/TelemetrySection.svelte', import.meta.url), 'utf8');
  assert.match(section, /id="tele-follow" data-setting-row/);
  assert.match(section, /checked=\{followSetting\.on\}/, 'the one shared switch');
});

test('search: "qr" finds LAN view pairing only in a build with LAN view', () => {
  assert.ok(searchSettings('qr', false, false, true).hits.some((e) => e.id === 'lan-pair'));
  assert.deepEqual(searchSettings('qr', false, false, false).hits, []);
});
