// Sidebar groups: Game is for reading the game, Cockpit holds Live telemetry and its pages (while
// it is on), App holds what the app did (Backups, Activity) and Settings. Developer mode puts Dev
// before App and moves only Settings to Alt+0.
// Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { COCKPIT_SCREENS, SHARE_SCREENS, isShareScreen, findNav, fullLabel, isCockpitScreen, isScreen, isTelemetryScreen, landingOf, navGroups, navItems, sidebarGroups, parentOf, parseOpenBranches, flatItems, shownItems, type CockpitParts, type ScreenId } from '../src/lib/nav.ts';
import { readFileSync } from 'node:fs';
import { stepTree } from '../src/lib/navTree.ts';
import { OPEN_SCREEN_ID } from '../src/lib/openlink.ts';

const DEVICES: CockpitParts = { devices: true, without: [] };
const layout = (dev: boolean, telemetry: boolean | null = null, parts?: CockpitParts) => navGroups(dev, telemetry, parts).map((g) => [g.label, g.items.map((i) => `${i.id}:${i.key}${i.children ? `(${i.children.map((c) => c.id).join(' ')})` : ''}`)]);

test('Game reads the game; Backups and Activity sit with Settings', () => {
  assert.deepEqual(layout(false), [
    [null, ['home:1']],
    ['Customize', ['enhancements:2', 'strings:3', 'patches:4', 'blueprints:5', 'ships:6']],
    ['Game', ['shops:', 'commodities:', 'mining:', 'loot:', 'wikelo:']],
    ['App', ['backups:7', 'activity:8', 'settings:9']],
  ]);
});

test('Developer mode adds Dev before App and moves only Settings to Alt+0', () => {
  const groups = navGroups(true);
  assert.deepEqual(
    groups.map((g) => g.label),
    [null, 'Customize', 'Game', 'Dev', 'App'],
  );
  assert.deepEqual(layout(true).at(-1), ['App', ['backups:7', 'activity:8', 'settings:0']]);
  const keys = navItems(true)
    .map((i) => i.key)
    .filter(Boolean);
  assert.equal(new Set(keys).size, keys.length, 'no Alt key used twice');
});

test('the Cockpit group sits between Game and Dev, one entry while Live telemetry is off, without keys', () => {
  for (const dev of [false, true]) {
    assert.ok(!navGroups(dev).some((g) => g.label === 'Cockpit'), 'nothing while its state is not read');
    assert.deepEqual(layout(dev, false, DEVICES)[3], ['Cockpit', ['telemetry:']], 'off: the one entry that says how to turn it on');
  }
  const cockpit = ['Cockpit', ['telemetry:(tele-missions)', 'tele-sharing:(share-bridge share-relay share-lan)', 'share-overlay:', 'game-overlay:', 'tele-screens:(tele-designer)', 'devices:']];
  assert.deepEqual(layout(false, true, DEVICES)[2], ['Game', ['shops:', 'commodities:', 'mining:', 'loot:', 'wikelo:']], 'Live telemetry left Game');
  assert.deepEqual(layout(false, true, DEVICES)[3], cockpit);
  assert.deepEqual(layout(false, true, DEVICES).at(-1), ['App', ['backups:7', 'activity:8', 'settings:9']]);
  const withDev = layout(true, true, DEVICES);
  assert.deepEqual(withDev.map((g) => g[0]), [null, 'Customize', 'Game', 'Cockpit', 'Dev', 'App']);
  assert.deepEqual(withDev[3], cockpit);
  assert.deepEqual(withDev.at(-1), ['App', ['backups:7', 'activity:8', 'settings:0']]);
  assert.ok(!navItems(false, true).some((i) => i.id === 'devices'), 'no Devices while its plugin is off');
  const keys = navItems(true, true).map((i) => i.key).filter(Boolean);
  assert.equal(new Set(keys).size, keys.length, 'no Alt key used twice');
});

test('Live telemetry keeps its id and Experimental badge; the pages have labels and icons-only names', () => {
  const items = navItems(false, true).filter((i) => isCockpitScreen(i.id));
  assert.deepEqual(items.map((i) => i.label), ['Live telemetry', 'Missions & stats', 'Sharing', 'Programs on this PC', 'Team relay', 'Phone or tablet', 'Stream overlay', 'Game overlay', 'Cockpits', 'Designer']);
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
  assert.equal(by('tele-designer'), 'Cockpits: Designer');
  assert.equal(by('tele-sharing'), 'Sharing');
  assert.equal(parentOf('tele-view'), 'tele-screens');
  assert.equal(parentOf('tele-sharing'), null);
});

test('a way of sharing this build does not have is left out; the others stay', () => {
  const ids = navItems(false, true, { devices: false, without: ['share-lan'] }).map((i) => i.id);
  assert.deepEqual(SHARE_SCREENS.filter((s) => ids.includes(s)), ['share-bridge', 'share-relay']);
  assert.ok(ids.includes('share-overlay'));
  assert.ok(!navItems(false, true, { devices: false, without: ['share-overlay'] }).some((i) => i.id === 'share-overlay'), 'a build without the overlay has no entry for it');
  assert.ok(isShareScreen('share-overlay'), 'its page is still drawn by SharePage');
});

test('the sidebar lists nothing that is off, but for the page on show', () => {
  const ids = (telemetry: boolean | null, off: ScreenId[], current: ScreenId | null = null, parts: CockpitParts = { devices: false, without: [] }) =>
    flatItems(sidebarGroups(false, telemetry, parts, off, current).filter((g) => g.label === 'Cockpit')).map((i) => i.id);
  const all: ScreenId[] = [...SHARE_SCREENS, 'share-overlay', 'game-overlay'];
  assert.deepEqual(ids(true, all), ['telemetry', 'tele-missions', 'tele-sharing', 'tele-screens', 'tele-designer'], 'Sharing stays: it leads to what is off');
  assert.deepEqual(ids(true, ['share-relay', 'share-overlay', 'game-overlay']), ['telemetry', 'tele-missions', 'tele-sharing', 'share-bridge', 'share-lan', 'tele-screens', 'tele-designer']);
  assert.ok(ids(true, all, 'share-overlay').includes('share-overlay'), 'turned off while its page is open: stays until you leave');
  assert.ok(ids(true, all, 'share-lan').includes('share-lan'));
  assert.ok(ids(true, all, 'game-overlay').includes('game-overlay'));
  assert.deepEqual(ids(false, all), [], 'Live telemetry off: no Cockpit group');
  assert.ok(!sidebarGroups(false, false).some((g) => g.label === 'Cockpit'), 'nor its heading');
  assert.deepEqual(ids(false, all, 'tele-sharing'), ['telemetry'], 'a page of the group on show keeps the one entry');
  assert.deepEqual(ids(false, all, null, { devices: true, joysticks: true, without: [] }), ['joysticks'], 'Joysticks does not need it');
  assert.deepEqual(ids(null, all), [], 'not known yet');
  assert.ok(navItems(false, false).some((i) => i.id === 'telemetry'), 'the palette still finds it');
  assert.deepEqual(sidebarGroups(true, true).map((g) => g.label), navGroups(true, true).map((g) => g.label), 'nothing off: the same groups');
});

test('open branches: saved ones are read defensively, the keys walk what is shown', () => {
  assert.deepEqual(parseOpenBranches(null), []);
  assert.deepEqual(parseOpenBranches('{nope'), []);
  assert.deepEqual(parseOpenBranches('["tele-screens","home","share-lan",3,"tele-sharing"]'), ['tele-sharing', 'tele-screens'], 'only pages that hold others');
  const groups = navGroups(false, true, DEVICES);
  const closed = shownItems(groups, []);
  assert.ok(!closed.some((x) => x.key === 'share-bridge'));
  assert.deepEqual(stepTree(closed, 'tele-sharing', 'ArrowRight'), { expand: 'tele-sharing' });
  assert.deepEqual(stepTree(closed, 'tele-sharing', 'ArrowDown'), { focus: 'share-overlay' });
  const open = shownItems(groups, ['tele-sharing']);
  assert.deepEqual(stepTree(open, 'tele-sharing', 'ArrowRight'), { focus: 'share-bridge' });
  assert.deepEqual(stepTree(open, 'share-lan', 'ArrowLeft'), { focus: 'tele-sharing' });
  assert.deepEqual(stepTree(open, 'tele-sharing', 'ArrowLeft'), { collapse: 'tele-sharing' });
  assert.deepEqual(stepTree(open, 'home', 'End'), { focus: 'settings' });
  assert.equal(stepTree(open, 'shops', 'ArrowRight'), null);
  // As icons only: the parents alone, and Right has nothing to open.
  const rail = shownItems(groups, ['tele-sharing'], true);
  assert.ok(!rail.some((x) => x.key === 'share-bridge'));
  assert.equal(stepTree(rail, 'tele-sharing', 'ArrowRight'), null);
});
