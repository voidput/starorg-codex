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
  pluginOfSection,
  pluginKey,
  PLUGINS_KEY,
  railChildren,
} from '../src/lib/settings.ts';
import { stepTree } from '../src/lib/navTree.ts';
import { BRIDGE_PLUGIN, MCP_PLUGIN, RELAY_PLUGIN, TELEMETRY_PLUGIN, VIRPIL_PLUGIN, missingProvider, pluginMark, pluginParents, pluginTree, pluginsSummary } from '../src/lib/plugins.ts';
import type { PluginInfo } from '../src/lib/contract/plugins.ts';

const base = {
  network: { check_updates: false, published_dumps: false, starorg: false, uex: false, dumpers: false },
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
  // The MCP server's old card id lands on its settings, on its own page.
  assert.equal(categoryOfSection('experimental'), 'addons');
  assert.equal(revealChain('experimental')[0], 'mcp-server');
  assert.equal(categoryOfSection('game-data'), 'game');
  assert.equal(categoryOfSection('diagnostics'), 'storage');
  assert.equal(categoryOfSection('starorg'), 'online');
  assert.equal(categoryOfSection('telemetry-bridge'), 'addons');
  // Older Live telemetry ids still land, on the plugins' own pages now.
  for (const id of ['live-telemetry', 'telemetry-on', 'telemetry-notifications', 'tele-sounds-h', 'tele-relay', 'telemetry', 'telemetry-alerts', 'tele-more', 'tele-fix-port', 'bridge-keys'])
    assert.equal(categoryOfSection(id), 'addons', id);
  assert.deepEqual(['telemetry', 'tele-people', 'telemetry-alerts', 'tele-volume'].map(pluginOfSection), Array(4).fill(TELEMETRY_PLUGIN));
  assert.deepEqual(['telemetry-bridge', 'bridge-keys', 'tele-relay', 'experimental', 'mcp-server', `plugin-${VIRPIL_PLUGIN}`].map(pluginOfSection), [BRIDGE_PLUGIN, BRIDGE_PLUGIN, RELAY_PLUGIN, MCP_PLUGIN, MCP_PLUGIN, VIRPIL_PLUGIN]);
  for (const id of ['lan-view', 'stream-overlay', 'packs', 'cli', 'nope']) assert.equal(pluginOfSection(id), null, id);
  // Developer mode's old anchor: Developer tools' page, under Add-ons.
  assert.equal(categoryOfSection('dev-mode'), 'addons');
  assert.equal(pluginOfSection('dev-mode'), 'tools.starorg.devtools');
  assert.equal(pluginOfSection('memory-limit'), 'tools.starorg.devtools');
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
    // The plugins' settings moved to their own pages under Add-ons.
    experimental: 'addons',
    cli: 'advanced',
    'live-telemetry': 'addons',
    'telemetry-on': 'addons',
    'telemetry-notifications': 'addons',
    'telemetry-bridge': 'addons',
  };
  for (const [id, cat] of Object.entries(OLD)) assert.equal(categoryOfSection(id), cat, id);
});

test('tree: child ids unique per category, anchors unique overall', () => {
  const anchors = SETTINGS_CATEGORIES.flatMap((c) => c.children.map((ch) => ch.anchor));
  assert.equal(new Set(anchors).size, anchors.length);
  for (const c of SETTINGS_CATEGORIES) {
    const ids = c.children.map((ch) => ch.id);
    assert.equal(new Set(ids).size, ids.length, c.id);
    assert.equal(railChildren(c.id, true).length, ids.length > 1 ? ids.length : 0, `${c.id}: a single section is no branch`);
  }
  assert.deepEqual(
    SETTINGS_CATEGORIES.find((c) => c.id === 'telemetry')!.children.map((ch) => ch.label),
    ['LAN view'],
  );
});

test('tree: every index entry sits in a section of its category, and every section has an entry', () => {
  for (const e of SETTINGS_INDEX) {
    // On a page of its own in the sidebar.
    if (e.page) continue;
    // A plugin's own settings: on its page, the last word of "Add-ons › Telemetry bridge".
    if (e.plugin) {
      assert.equal(e.cat, 'addons', e.id);
      assert.equal(pluginOfSection(e.anchor), e.plugin, e.id);
      continue;
    }
    const c = SETTINGS_CATEGORIES.find((x) => x.id === e.cat)!;
    assert.ok(
      c.children.some((ch) => ch.label === e.sec),
      `${e.id}: "${e.sec}" is not a section of ${e.cat}`,
    );
  }
  for (const c of SETTINGS_CATEGORIES)
    for (const ch of c.children) assert.ok(SETTINGS_INDEX.some((e) => e.cat === c.id && !e.plugin && e.sec === ch.label), `${c.id}/${ch.id} has no entry`);
});

test('search: the relay only in a build with the relay', () => {
  assert.ok(!searchSettings('relay', false, false).hits.some((e) => e.id === 'relay'));
  assert.ok(searchSettings('relay', false, true).hits.some((e) => e.id === 'relay'));
});

test('tree: the LAN view section and its entries only in a build with LAN view', () => {
  assert.ok(!visibleChildren('telemetry', false).some((ch) => ch.id === 'lan'));
  assert.equal(visibleChildren('telemetry', true).find((ch) => ch.id === 'lan')?.anchor, 'lan-view');
  // One section: the category is the entry, no branch under it.
  assert.deepEqual(visibleNodes(['telemetry'], true).filter((n) => n.key.startsWith('telemetry')), [{ key: 'telemetry', parent: null, kids: false }]);
  assert.equal(categoryOfSection('lan-view'), 'telemetry');
  for (const q of ['lan view', 'pair a device', 'phone']) {
    assert.ok(!searchSettings(q, true, true, false).hits.some((e) => e.sec === 'LAN view'), q);
    assert.ok(searchSettings(q, false, false, true).hits.some((e) => e.sec === 'LAN view'), q);
  }
  // Not a Developer mode setting: a build without LAN view never counts it as hidden.
  assert.equal(hiddenDevCount('telemetry', false), 0);
});

test('the game overlay is found by what players call it, and search leads to its page', () => {
  for (const q of ['overlay in game', 'open overlay', 'hud over the game', 'game overlay']) {
    const hit = searchSettings(q, false).hits.find((e) => e.id === 'game-overlay');
    assert.equal(hit?.page, 'game-overlay', q);
  }
  for (const q of ['arrange', 'arrange on screen', 'arrange overlay']) assert.equal(searchSettings(q, false).hits[0]?.id, 'game-overlay-arrange', q);
  assert.equal(searchSettings('show in game', false).hits[0]?.id, 'game-overlay');
  assert.ok(SETTINGS_INDEX.filter((e) => e.sec === 'Game overlay').every((e) => e.page === 'game-overlay'));
});

test('the stream overlay is not in Settings: search leads to its own page', () => {
  assert.ok(!SETTINGS_CATEGORIES.some((c) => c.children.some((ch) => ch.anchor === 'stream-overlay')));
  assert.equal(categoryOfSection('stream-overlay'), null);
  assert.ok(SETTINGS_INDEX.filter((e) => e.sec === 'Stream overlay').every((e) => e.page === 'share-overlay'));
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
  // The Connection section, then the switch in it.
  assert.deepEqual(revealChain('telemetry'), ['telemetry', 'telemetry-on']);
  // Nested rows fall back to their parent, then the card.
  assert.deepEqual(revealChain('tele-people'), ['tele-people', 'tele-more']);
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
  // Branches under a category, and a plugin's; not a section, not a made-up path.
  assert.deepEqual(parseTreeState(`["addons","${PLUGINS_KEY}","${pluginKey(TELEMETRY_PLUGIN)}","addons/packs","addons/plugins/<x>"]`, 'game'), ['addons', PLUGINS_KEY, pluginKey(TELEMETRY_PLUGIN)]);
  // An empty list is a choice (everything collapsed), not junk.
  assert.deepEqual(parseTreeState('[]', 'game'), []);
});

const keys = (n: { key: string }[]) => n.map((x) => x.key);

test('tree keys: Up/Down wrap, Right opens or enters, Left closes or goes up, Home/End', () => {
  const t = visibleNodes(['game']);
  assert.deepEqual(keys(t).slice(0, 5), ['game', 'game/install', 'game/hooks', 'game/game-data', 'telemetry']);
  assert.deepEqual(stepTree(t, 'game', 'ArrowUp'), { focus: 'advanced' });
  assert.deepEqual(stepTree(t, 'advanced', 'ArrowDown'), { focus: 'game' });
  assert.deepEqual(stepTree(t, 'game/hooks', 'ArrowDown'), { focus: 'game/game-data' });
  assert.deepEqual(stepTree(t, 'look', 'ArrowRight'), { expand: 'look' });
  assert.equal(stepTree(t, 'telemetry', 'ArrowRight'), null, 'one section: no branch');
  assert.deepEqual(stepTree(t, 'game', 'ArrowRight'), { focus: 'game/install' });
  assert.deepEqual(stepTree(t, 'game', 'ArrowLeft'), { collapse: 'game' });
  assert.equal(stepTree(t, 'telemetry', 'ArrowLeft'), null);
  assert.deepEqual(stepTree(t, 'game/hooks', 'ArrowLeft'), { focus: 'game' });
  assert.equal(stepTree(t, 'game/hooks', 'ArrowRight'), null);
  assert.deepEqual(stepTree(t, 'look', 'Home'), { focus: 'game' });
  assert.deepEqual(stepTree(t, 'look', 'End'), { focus: 'advanced' });
  assert.equal(stepTree(t, 'look', 'x'), null);
  assert.equal(stepTree(t, 'gone', 'ArrowDown'), null);
});

const row = (id: string, name: string, enabled: boolean, requires: string[] = [], state: PluginInfo['state'] = enabled ? { state: 'running' } : { state: 'off' }): PluginInfo => ({ id, name, description: '', version: '1', kinds: [], experimental: false, session_only: false, tier: 'Built-in', enabled, state, activity: null, requires: requires.map((r) => ({ id: r, name: r })), optional: [], used_by: [], held_by: [], grants: [], setup: null, note: null });
const needsTele = (on: boolean): PluginInfo['state'] => (on ? { state: 'waiting', cause: { kind: 'provider', id: TELEMETRY_PLUGIN, name: 'Live telemetry', state: 'off', reason: null } } : { state: 'off' });

test('plugins: the tree comes from what each needs, in the host’s order', () => {
  const rows = [row(TELEMETRY_PLUGIN, 'Live telemetry', true), row(BRIDGE_PLUGIN, 'Telemetry bridge', false, [TELEMETRY_PLUGIN]), row(MCP_PLUGIN, 'Local MCP server', false), row(RELAY_PLUGIN, 'Telemetry relay', true, [TELEMETRY_PLUGIN]), row('com.example.deep', 'Deep', true, [RELAY_PLUGIN])];
  const tree = pluginTree(rows);
  assert.deepEqual(tree.map((n) => [n.plugin.name, n.kids.map((k) => k.plugin.name)]), [['Live telemetry', ['Telemetry bridge', 'Telemetry relay']], ['Local MCP server', []]]);
  assert.deepEqual(pluginParents(tree, 'com.example.deep'), [TELEMETRY_PLUGIN, RELAY_PLUGIN]);
  assert.deepEqual(pluginParents(tree, MCP_PLUGIN), []);
  // One it needs is not in the list, or a circle the host would have refused: still shown, at the top.
  assert.equal(pluginTree([row('a.a', 'A', true, ['b.gone'])]).length, 1);
  assert.equal(pluginTree([row('a.a', 'A', true, ['b.b']), row('b.b', 'B', true, ['a.a'])]).length, 2);

  const open = visibleNodes(['addons', PLUGINS_KEY, pluginKey(TELEMETRY_PLUGIN)], false, tree);
  const at = keys(open).indexOf('addons');
  assert.deepEqual(keys(open).slice(at, at + 8), ['addons', PLUGINS_KEY, ...[TELEMETRY_PLUGIN, BRIDGE_PLUGIN, RELAY_PLUGIN, MCP_PLUGIN].map(pluginKey), 'addons/packs', 'addons/pack-export']);
  assert.deepEqual(stepTree(open, pluginKey(BRIDGE_PLUGIN), 'ArrowLeft'), { focus: pluginKey(TELEMETRY_PLUGIN) });
  assert.deepEqual(stepTree(open, pluginKey(TELEMETRY_PLUGIN), 'ArrowLeft'), { collapse: pluginKey(TELEMETRY_PLUGIN) });
  assert.deepEqual(stepTree(open, pluginKey(RELAY_PLUGIN), 'ArrowRight'), { expand: pluginKey(RELAY_PLUGIN) });
  assert.deepEqual(stepTree(open, PLUGINS_KEY, 'ArrowRight'), { focus: pluginKey(TELEMETRY_PLUGIN) });
  assert.deepEqual(stepTree(open, pluginKey(MCP_PLUGIN), 'ArrowLeft'), { focus: PLUGINS_KEY });
});

test('plugins: on, off and needs attention are said in words; one without its provider keeps its switch', () => {
  const tele = row(TELEMETRY_PLUGIN, 'Live telemetry', false);
  const bridge = row(BRIDGE_PLUGIN, 'Telemetry bridge', true, [TELEMETRY_PLUGIN], needsTele(true));
  const rows = [tele, bridge];
  assert.equal(missingProvider(bridge, rows), tele);
  assert.deepEqual(pluginMark(bridge, rows), { mark: 'off', words: 'on, but needs Live telemetry' });
  assert.ok(bridge.enabled);
  assert.deepEqual(pluginMark(tele, rows), { mark: 'off', words: 'off' });
  const on = { ...tele, enabled: true, state: { state: 'running' as const } };
  const own = (code: string): PluginInfo['state'] => ({ state: 'waiting', cause: { kind: 'own', reason: { code, text: '', fix: null } } });
  assert.equal(missingProvider(bridge, [on, bridge]), null);
  assert.equal(pluginMark({ ...bridge, state: own('port_in_use') }, [on]).mark, 'attention');
  assert.equal(pluginMark({ ...bridge, state: { state: 'failed', text: '' } }, [on]).mark, 'attention');
  assert.equal(pluginMark({ ...bridge, state: own('connecting') }, [on]).mark, 'on', 'nothing for the user to do');
  assert.equal(pluginMark(row(VIRPIL_PLUGIN, 'Virpil LEDs', false, [], { state: 'unavailable', why: 'store_build', provider: null }), []).words, 'not in this version');
  assert.equal(pluginsSummary([on, bridge, row(MCP_PLUGIN, 'x', false), row(VIRPIL_PLUGIN, 'v', false, [], { state: 'unavailable', why: 'store_build', provider: null })]), '2 of 3 plugins on');
});

test('search: telemetry settings open their plugin’s own page', () => {
  for (const [q, id] of [
    ['volume', 'tele-volume'],
    ['bridge key', 'bridge-keys'],
    ['mute', 'tele-mute'],
    ['shard history', 'tele-sessions'],
  ] as const) {
    const hit = searchSettings(q, false).hits.find((e) => e.id === id);
    assert.ok(hit, q);
    assert.ok(hit.plugin === TELEMETRY_PLUGIN || hit.plugin === BRIDGE_PLUGIN, q);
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
  assert.equal(hiddenDevMatchText(1), '1 more match with Developer tools on.');
  assert.equal(hiddenDevMatchText(3), '3 more matches with Developer tools on.');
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
    ['net-updates', 'net-patch-repos', 'net-uex', 'net-dumpers', 'net-starorg', 'data-prebuilt'],
  );
  assert.equal(downloadsSummary(rows), '2 of 6 connections on', 'an upload is in the list too, so not "downloads"');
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
  assert.equal(advancedSummary(), 'Command line');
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
  assert.equal(categoryOfSection('tele-remember'), 'addons');
  assert.equal(SETTINGS_INDEX.find((e) => e.id === 'tele-remember')?.sec, 'Live telemetry');
  for (const q of ['windowed', 'borderless', 'fullscreen', 'display window'])
    assert.ok(searchSettings(q, false).hits.some((e) => e.id === 'tele-display-mode'), q);
  assert.equal(categoryOfSection('tele-display-mode'), 'addons');
  assert.deepEqual(revealChain('tele-display-mode'), ['tele-display-mode', 'telemetry', 'telemetry-on']);
  assert.deepEqual(revealChain('tele-remember'), ['tele-remember', 'telemetry', 'telemetry-on']);
});

test('search finds "Follow what I\'m doing", a row on Live telemetry’s own page', () => {
  for (const q of ['follow', 'follow what', 'auto switch'])
    assert.ok(searchSettings(q, false).hits.some((e) => e.id === 'tele-follow'), q);
  assert.equal(categoryOfSection('tele-follow'), 'addons');
  assert.deepEqual(revealChain('tele-follow'), ['tele-follow', 'telemetry', 'telemetry-on']);
  const section = readFileSync(new URL('../src/components/settings/TelemetrySection.svelte', import.meta.url), 'utf8');
  assert.match(section, /id="tele-follow" data-setting-row/);
  assert.match(section, /checked=\{followSetting\.on\}/, 'the one shared switch');
});

test('search: "qr" finds LAN view pairing only in a build with LAN view', () => {
  assert.ok(searchSettings('qr', false, false, true).hits.some((e) => e.id === 'lan-pair'));
  assert.deepEqual(searchSettings('qr', false, false, false).hits, []);
});

test('search: Show internal names is a Look setting for everyone, not a developer one', () => {
  for (const q of ['internal names', 'class name', 'guid']) {
    const hits = searchSettings(q, false, false, false).hits;
    const e = hits.find((x) => x.id === 'internal-names');
    assert.ok(e, q);
    assert.equal(e.cat, 'look');
    assert.ok(!e.dev && !e.plugin);
  }
  // Developer mode's old words find Developer tools, under Add-ons.
  assert.ok(searchSettings('developer mode', false, false, false).hits.some((x) => x.id === 'devtools' && x.plugin === 'tools.starorg.devtools'));
});

test("Find a setting finds Dumper's Repo, its key and Sync now, on its plugin page", () => {
  for (const q of ['Dumper', 'dumpers', "Dumper's Repo", 'dumpers repo']) {
    const hits = searchSettings(q, false, false).hits;
    assert.ok(hits.some((e) => e.id === 'dumpers' && e.cat === 'addons' && e.plugin === 'tools.starorg.dumpers'), q);
  }
  assert.ok(searchSettings('dumper sync', false, false).hits.some((e) => e.id === 'dumpers-sync'));
  assert.ok(searchSettings('dumpers key', false, false).hits.some((e) => e.id === 'dumpers-key'));
  // Its old place says where it went.
  assert.ok(searchSettings('upload blueprints dumper', false, false).hits.some((e) => e.id === 'dumpers-moved' && e.anchor === 'net-dumpers'));
});
