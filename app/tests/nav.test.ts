// Sidebar groups by task (docs/plans/specs/cockpit-group.md): the layout, what is left out while it
// is off, the two overlays that stay and say "off", folding, and the keys. Developer mode puts Dev
// before App and moves only Settings to Alt+0.
// Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { COCKPIT_SCREENS, GROUP_IDS, NAV_FOLDED_KEY, NAV_OPEN_KEY, SHARE_SCREENS, isShareScreen, findNav, fullLabel, groupKey, groupOf, groupOfKey, isCockpitScreen, isScreen, isTelemetryScreen, landingOf, navGroups, navItems, sidebarGroups, parentOf, parseFoldedGroups, parseOpenBranches, flatItems, shownItems, titleOf, type NavParts, type ScreenId } from '../src/lib/nav.ts';
import { readFileSync } from 'node:fs';
import { stepTree } from '../src/lib/navTree.ts';
import { OPEN_SCREEN_ID } from '../src/lib/openlink.ts';

const DEVICES: NavParts = { devices: true, without: [] };
const EVERYTHING: NavParts = { devices: true, joysticks: true, nav: true, trades: true, without: [] };
const layout = (dev: boolean, telemetry: boolean | null = null, parts?: NavParts) => navGroups(dev, telemetry, parts).map((g) => [g.label, g.items.map((i) => `${i.id}:${i.key}${i.children ? `(${i.children.map((c) => c.id).join(' ')})` : ''}`)]);

const TEXT = ['Game text', ['enhancements:2', 'strings:3', 'patches:4', 'backups:7']];
const MINE = ['My stuff', ['ships:6', 'blueprints:5']];
const DATA = ['Game data', ['shops:', 'commodities:', 'mining:', 'loot:', 'wikelo:', 'timers:']];
const LIVE = ['Live', ['telemetry:', 'tele-missions:', 'tele-sharing:(share-bridge share-relay share-lan)']];
const SCREENS = ['Overlays & screens', ['tele-designer:', 'game-overlay:', 'share-overlay:', 'tele-screens:']];
const APP = ['App', ['activity:8', 'settings:9']];

test('without Live telemetry read, a plugin or Developer mode: the text, your things, the data, the app', () => {
  assert.deepEqual(layout(false), [[null, ['home:1']], TEXT, MINE, DATA, APP]);
});

test('with everything on: the groups in the owner’s order, no Alt key used twice', () => {
  assert.deepEqual(layout(true, true, EVERYTHING), [
    [null, ['home:1']],
    TEXT,
    ['My stuff', ['ships:6', 'blueprints:5', 'trades:']],
    ['Game data', ['shops:', 'commodities:', 'mining:', 'loot:', 'wikelo:', 'timers:', 'nav:']],
    LIVE,
    SCREENS,
    ['Devices', ['devices:', 'joysticks:']],
    ['Dev', ['explorer:9', 'datasets:', 'diff:', 'files:']],
    ['App', ['activity:8', 'settings:0']],
  ]);
  assert.deepEqual(navGroups(true, true, EVERYTHING).map((g) => g.id), [null, ...GROUP_IDS]);
  for (const dev of [false, true]) {
    const keys = navItems(dev, true, EVERYTHING).map((i) => i.key).filter(Boolean);
    assert.equal(new Set(keys).size, keys.length, 'no Alt key used twice');
    assert.deepEqual(keys.sort().join(''), dev ? '0123456789' : '123456789');
  }
});

test('Developer mode adds Dev before App and moves only Settings to Alt+0', () => {
  assert.deepEqual(navGroups(true).map((g) => g.label), [null, 'Game text', 'My stuff', 'Game data', 'Dev', 'App']);
  assert.deepEqual(layout(true).at(-1), ['App', ['activity:8', 'settings:0']]);
  const at = (dev: boolean, id: string) => navItems(dev).find((i) => i.id === id)?.key;
  assert.deepEqual([at(false, 'settings'), at(true, 'settings'), at(true, 'explorer'), at(true, 'backups')], ['9', '0', '9', '7']);
});

test('Live and Overlays & screens come with Live telemetry; off, the palette keeps the one entry', () => {
  for (const dev of [false, true]) {
    assert.ok(!navGroups(dev, null, EVERYTHING).some((g) => ['live', 'screens', 'devices'].includes(g.id ?? '')), 'nothing while its state is not read');
    assert.deepEqual(layout(dev, false, DEVICES)[4], ['Live', ['telemetry:']], 'off: the one entry that says how to turn it on');
    assert.ok(!navGroups(dev, false, DEVICES).some((g) => g.id === 'screens' || g.id === 'devices'));
  }
  assert.deepEqual(layout(false, true, DEVICES).slice(4), [LIVE, SCREENS, ['Devices', ['devices:']], APP]);
  assert.deepEqual(layout(false, true).slice(4), [LIVE, SCREENS, APP], 'no Devices group while both plugins are off');
});

test('Live telemetry keeps its id and Experimental badge; the pages have labels and icons-only names', () => {
  const items = navItems(false, true).filter((i) => isCockpitScreen(i.id));
  assert.deepEqual(items.map((i) => i.label), ['Live telemetry', 'Missions & stats', 'Sharing', 'Programs on this PC', 'Team relay', 'Phone or tablet', 'Designer', 'Game overlay', 'Stream overlay', 'Cockpits']);
  assert.equal(items[0]!.badge, 'Experimental');
  assert.deepEqual(items.slice(1).filter((i) => i.badge).map((i) => i.id), ['game-overlay']);
  assert.ok(items.every((i) => i.description.length > 0));
  // Deep links and the palette know the screens even while they are hidden.
  for (const id of COCKPIT_SCREENS) {
    assert.ok(isScreen(id), id);
    assert.equal(findNav(id).id, id);
  }
  assert.equal(findNav('telemetry').label, 'Live telemetry');
  assert.ok(isTelemetryScreen('telemetry') && isTelemetryScreen('tele-missions'));
  assert.ok(!isTelemetryScreen('tele-sharing') && !isTelemetryScreen('tele-screens'));
});

test('every older page id still names a page, and an open link’s screens too', () => {
  for (const id of ['telemetry', 'tele-missions', 'tele-sharing', 'tele-screens', 'tele-designer', 'tele-view', 'devices', ...Object.values(OPEN_SCREEN_ID)]) {
    assert.ok(isScreen(id), id);
    assert.equal(findNav(id).id, id);
  }
  assert.ok(!isScreen('sharing') && !isScreen(null));
});

test('the pages Cockpits took in: Display window lands on it with the settings open, Cockpit view stays a page under it', () => {
  assert.deepEqual(landingOf('tele-display'), { screen: 'tele-screens', settings: true });
  assert.deepEqual(landingOf('tele-screens'), { screen: 'tele-screens', settings: false });
  assert.deepEqual(landingOf('tele-view'), { screen: 'tele-view', settings: false });
  assert.equal(landingOf('nope'), null);
  assert.equal(landingOf(null), null);
  assert.ok(!navItems(true, true).some((i) => i.id === 'tele-view'), 'not in the sidebar or the palette');
  assert.equal(findNav('tele-view').label, 'Cockpit view');
  // The address (?screen=), every link in the app and the sidebar's highlight go through it.
  const read = (f: string) => readFileSync(new URL(`../src/${f}`, import.meta.url), 'utf8');
  const app = read('lib/stores/app.svelte.ts');
  assert.match(app, /landingOf\(new URLSearchParams\(window\.location\.search\)\.get\('screen'\)\)/);
  assert.match(app, /const \{ screen: s, settings \} = landingOf\(to\)!;\s*if \(settings\) this\.displaySettings = true;/);
  assert.match(read('App.svelte'), /screen === 'tele-view' \? 'tele-screens' : screen/);
  assert.match(read('components/screens/CockpitViewScreen.svelte'), /app\.go\('tele-screens'\)\}><ArrowLeft[^>]*\/> Back to Cockpits/);
});

test('the palette names the page a page is under', () => {
  const by = (id: string) => fullLabel(navItems(false, true).find((i) => i.id === id)!);
  assert.equal(by('share-overlay'), 'Stream overlay');
  assert.equal(by('share-relay'), 'Sharing: Team relay');
  assert.equal(by('tele-designer'), 'Designer');
  assert.equal(by('tele-missions'), 'Missions & stats');
  assert.equal(by('tele-sharing'), 'Sharing');
  assert.equal(parentOf('tele-view'), 'tele-screens');
  assert.equal(parentOf('tele-sharing'), null);
  assert.equal(parentOf('share-lan'), 'tele-sharing');
  assert.equal(parentOf('tele-designer'), null);
});

test('Lights in the sidebar is the page titled Devices, and the palette says both', () => {
  const lights = navItems(false, true, DEVICES).find((i) => i.id === 'devices')!;
  assert.deepEqual([lights.label, titleOf(lights), fullLabel(lights)], ['Lights', 'Devices', 'Devices: Lights']);
  assert.equal(titleOf(findNav('devices')), 'Devices');
  assert.equal(titleOf(findNav('joysticks')), 'Joysticks');
});

test('a way of sharing this build does not have is left out; the others stay', () => {
  const ids = navItems(false, true, { devices: false, without: ['share-lan'] }).map((i) => i.id);
  assert.deepEqual(SHARE_SCREENS.filter((s) => ids.includes(s)), ['share-bridge', 'share-relay']);
  assert.ok(ids.includes('share-overlay'));
  assert.ok(!navItems(false, true, { devices: false, without: ['share-overlay'] }).some((i) => i.id === 'share-overlay'), 'a build without the overlay has no entry for it');
  assert.ok(isShareScreen('share-overlay'), 'its page is still drawn by SharePage');
});

test('the sidebar lists nothing that is off, but for the page on show and the two overlays', () => {
  const NONE: NavParts = { devices: false, without: [] };
  const live = (telemetry: boolean | null, off: ScreenId[], current: ScreenId | null = null, parts = NONE, unread: ScreenId[] = []) =>
    flatItems(sidebarGroups(false, telemetry, parts, { off, unread }, current).filter((g) => ['live', 'screens', 'devices'].includes(g.id ?? '')));
  const ids = (...a: Parameters<typeof live>) => live(...a).map((i) => i.id);
  const saysOff = (...a: Parameters<typeof live>) => live(...a).filter((i) => i.off).map((i) => i.id);
  const all: ScreenId[] = [...SHARE_SCREENS, 'share-overlay', 'game-overlay'];
  const screens: ScreenId[] = ['tele-designer', 'game-overlay', 'share-overlay', 'tele-screens'];
  assert.deepEqual(ids(true, all), ['telemetry', 'tele-missions', 'tele-sharing', ...screens], 'Sharing stays: it leads to what is off');
  assert.deepEqual(ids(true, ['share-relay']), ['telemetry', 'tele-missions', 'tele-sharing', 'share-bridge', 'share-lan', ...screens]);
  assert.ok(ids(true, all, 'share-lan').includes('share-lan'), 'turned off while its page is open: stays until you leave');
  // The exception (owner, 2026-12-26): listed, and saying so; nothing else ever does.
  assert.deepEqual(saysOff(true, all), ['game-overlay', 'share-overlay']);
  assert.deepEqual(saysOff(true, ['game-overlay']), ['game-overlay']);
  assert.deepEqual(saysOff(true, all, 'share-lan'), ['game-overlay', 'share-overlay']);
  assert.deepEqual(saysOff(true, []), []);
  // Not read yet: no entry, and never "off", the page on show included.
  assert.deepEqual(ids(true, [], null, NONE, all), ['telemetry', 'tele-missions', 'tele-sharing', 'tele-designer', 'tele-screens']);
  assert.ok(ids(true, [], 'share-overlay', NONE, all).includes('share-overlay'));
  assert.deepEqual(saysOff(true, [], 'share-overlay', NONE, all), []);
  // A build without the stream overlay has no entry, off or not.
  assert.ok(!ids(true, all, null, { devices: false, without: ['share-overlay'] }).includes('share-overlay'));
  // Live telemetry off.
  assert.deepEqual(ids(false, all), []);
  assert.ok(!sidebarGroups(false, false).some((g) => g.id === 'live' || g.id === 'screens'), 'nor a heading');
  // The page on show stays in its own group, so a tab of the top bar is marked and the sidebar lists it.
  for (const id of ['tele-sharing', 'tele-designer', 'game-overlay', 'tele-screens'] as const) assert.deepEqual(ids(false, all, id), ['telemetry', id], `${id} on show`);
  assert.deepEqual(ids(false, all, 'share-lan'), ['telemetry', 'tele-sharing', 'share-lan']);
  assert.deepEqual(ids(false, all, 'tele-view'), ['telemetry', 'tele-screens'], 'a cockpit view is under Cockpits');
  assert.deepEqual(ids(false, all, 'telemetry'), ['telemetry']);
  assert.deepEqual(sidebarGroups(false, false, NONE, undefined, 'tele-designer').filter((g) => g.id === 'live' || g.id === 'screens').map((g) => [g.id, g.items.length]), [['live', 1], ['screens', 1]]);
  assert.deepEqual(ids(false, all, null, EVERYTHING), ['joysticks'], 'Joysticks does not need it');
  assert.deepEqual(ids(null, all), [], 'not known yet');
  assert.ok(navItems(false, false).some((i) => i.id === 'telemetry'), 'the palette still finds it');
  assert.deepEqual(sidebarGroups(true, true).map((g) => g.label), navGroups(true, true).map((g) => g.label), 'nothing off: the same groups');
});

test('the app tells off from not read yet', () => {
  const read = (f: string) => readFileSync(new URL(`../src/${f}`, import.meta.url), 'utf8');
  const app = read('App.svelte');
  assert.match(app, /off: \[\.\.\.share\.off, \.\.\.\(gameOverlay\.status && !gameOverlay\.on/);
  assert.match(app, /unread: \[\.\.\.share\.unread, \.\.\.\(gameOverlay\.status \? \[\] :/);
  assert.match(read('components/shell/Sidebar.svelte'), /\{#if item\.off\}<span[^>]*>off<\/span>/, 'a word, not the colour alone');
});

test('open branches: saved ones are read defensively, an older version’s are kept, the keys walk what is shown', () => {
  assert.equal(NAV_OPEN_KEY, 'starorg:nav-open');
  assert.deepEqual(parseOpenBranches(null), []);
  assert.deepEqual(parseOpenBranches('{nope'), []);
  assert.deepEqual(parseOpenBranches('["tele-screens","home","share-lan",3,"tele-sharing"]'), ['tele-sharing', 'tele-screens'], 'only pages that hold others, now or up to 2.1');
  const groups = navGroups(false, true, DEVICES);
  const closed = shownItems(groups, ['telemetry', 'tele-screens', 'devices']);
  assert.ok(!closed.some((x) => x.key === 'share-bridge'));
  assert.deepEqual(stepTree(closed, 'tele-sharing', 'ArrowRight'), { expand: 'tele-sharing' });
  assert.deepEqual(stepTree(closed, 'tele-sharing', 'ArrowDown'), { focus: 'group:screens' });
  const open = shownItems(groups, ['tele-sharing']);
  assert.deepEqual(stepTree(open, 'tele-sharing', 'ArrowRight'), { focus: 'share-bridge' });
  assert.deepEqual(stepTree(open, 'share-lan', 'ArrowLeft'), { focus: 'tele-sharing' });
  assert.deepEqual(stepTree(open, 'tele-sharing', 'ArrowLeft'), { collapse: 'tele-sharing' });
  assert.deepEqual(stepTree(open, 'home', 'End'), { focus: 'settings' });
  assert.equal(stepTree(open, 'shops', 'ArrowRight'), null);
  // As icons only: every top page, no heading, nothing folded, and Right has nothing to open.
  const rail = shownItems(groups, ['tele-sharing'], true, ['live', 'text']);
  assert.deepEqual(rail.map((x) => x.key), groups.flatMap((g) => g.items.map((i) => i.id)));
  assert.equal(stepTree(rail, 'tele-sharing', 'ArrowRight'), null);
});

test('groups fold: all open at first, the folded ones are kept apart, a heading takes the keys of a branch', () => {
  assert.notEqual(NAV_FOLDED_KEY, NAV_OPEN_KEY);
  assert.deepEqual([parseFoldedGroups(null), parseFoldedGroups('{nope'), parseFoldedGroups('"live"')], [[], [], []]);
  assert.deepEqual(parseFoldedGroups('["app","cockpit",3,"text"]'), ['text', 'app']);
  const groups = navGroups(false, true, DEVICES);
  const open = shownItems(groups, []);
  assert.deepEqual(open.slice(0, 3).map((x) => x.key), ['home', 'group:text', 'enhancements'], 'Home has no heading');
  assert.deepEqual(stepTree(open, 'group:text', 'ArrowRight'), { focus: 'enhancements' });
  assert.deepEqual(stepTree(open, 'enhancements', 'ArrowLeft'), { focus: 'group:text' });
  assert.deepEqual(stepTree(open, 'group:text', 'ArrowLeft'), { collapse: 'group:text' });
  const folded = shownItems(groups, ['tele-sharing'], false, ['text', 'live']);
  assert.ok(!folded.some((x) => ['strings', 'tele-sharing', 'share-lan'].includes(x.key)));
  assert.deepEqual(stepTree(folded, 'group:text', 'ArrowRight'), { expand: 'group:text' });
  assert.deepEqual(stepTree(folded, 'group:text', 'ArrowDown'), { focus: 'group:mine' });
  for (const id of GROUP_IDS) assert.equal(groupOfKey(groupKey(id)), id);
  assert.equal(groupOfKey('tele-sharing'), null);
});

test('scoped sidebar: no heading key, so Home, Up, Down and Left land on a drawn page or do nothing', () => {
  // As Sidebar.svelte scopes it: the open page's group only; its name is the bar above the list.
  const scope = navGroups(false, true, DEVICES).filter((g) => g.id === 'live');
  const list = shownItems(scope, [], false, [], false);
  assert.ok(list.length > 2);
  assert.ok(!list.some((x) => x.key.startsWith('group:')), 'no heading key');
  assert.ok(list.every((x) => x.parent === null || !x.parent.startsWith('group:')), 'top pages sit at the top');
  const first = list[0]!.key;
  const last = list[list.length - 1]!.key;
  assert.deepEqual(stepTree(list, list[1]!.key, 'Home'), { focus: first });
  assert.deepEqual(stepTree(list, first, 'ArrowUp'), { focus: last }, 'wraps as the unscoped list does');
  assert.deepEqual(stepTree(list, last, 'ArrowDown'), { focus: first }, 'wraps as the unscoped list does');
  assert.equal(stepTree(list, first, 'ArrowLeft'), null, 'a top page has no parent to go to: the key is not taken');
  // With headings (the unscoped sidebar) the heading key is still there.
  assert.equal(shownItems(scope, [])[0]!.key, 'group:live');
});

test('every page knows its group, so going to it unfolds that', () => {
  const at = (...ids: ScreenId[]) => ids.map(groupOf);
  assert.deepEqual(at('home', 'backups', 'blueprints', 'nav', 'share-lan', 'tele-designer', 'tele-view', 'joysticks', 'files', 'settings'), [null, 'text', 'mine', 'data', 'live', 'screens', 'screens', 'devices', 'dev', 'app']);
  const side = readFileSync(new URL('../src/components/shell/Sidebar.svelte', import.meta.url), 'utf8');
  assert.match(side, /if \(g\) setFolded\(g, false\);\s*const p = branchOf\(id\);/);
  assert.match(side, /aria-expanded=\{!shut\}\s*aria-controls="nav-group-\{id\}"/);
});
