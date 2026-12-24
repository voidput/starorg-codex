// Sidebar groups: Game is for reading the game, Cockpit holds Live telemetry and its pages (while
// it is on), App holds what the app did (Backups, Activity) and Settings. Developer mode puts Dev
// before App and moves only Settings to Alt+0.
// Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { COCKPIT_SCREENS, findNav, isCockpitScreen, isScreen, isTelemetryScreen, navGroups, navItems } from '../src/lib/nav.ts';

const layout = (dev: boolean, telemetry: boolean | null = null, devices = false) => navGroups(dev, telemetry, devices).map((g) => [g.label, g.items.map((i) => `${i.id}:${i.key}`)]);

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
    assert.deepEqual(layout(dev, false, true)[3], ['Cockpit', ['telemetry:']], 'off: the one entry that says how to turn it on');
  }
  const cockpit = ['Cockpit', ['telemetry:', 'tele-missions:', 'tele-sharing:', 'tele-display:', 'tele-designer:', 'tele-view:', 'devices:']];
  assert.deepEqual(layout(false, true, true)[2], ['Game', ['shops:', 'commodities:', 'mining:', 'loot:', 'wikelo:']], 'Live telemetry left Game');
  assert.deepEqual(layout(false, true, true)[3], cockpit);
  assert.deepEqual(layout(false, true, true).at(-1), ['App', ['backups:7', 'activity:8', 'settings:9']]);
  const withDev = layout(true, true, true);
  assert.deepEqual(withDev.map((g) => g[0]), [null, 'Customize', 'Game', 'Cockpit', 'Dev', 'App']);
  assert.deepEqual(withDev[3], cockpit);
  assert.deepEqual(withDev.at(-1), ['App', ['backups:7', 'activity:8', 'settings:0']]);
  assert.ok(!navItems(false, true).some((i) => i.id === 'devices'), 'no Devices while its plugin is off');
  const keys = navItems(true, true).map((i) => i.key).filter(Boolean);
  assert.equal(new Set(keys).size, keys.length, 'no Alt key used twice');
});

test('Live telemetry keeps its id and Experimental badge; the pages have labels and icons-only names', () => {
  const items = navItems(false, true).filter((i) => isCockpitScreen(i.id));
  assert.deepEqual(items.map((i) => i.label), ['Live telemetry', 'Missions & stats', 'Sharing', 'Display window', 'Designer', 'Cockpit view']);
  assert.equal(items[0]!.badge, 'Experimental');
  assert.ok(items.slice(1).every((i) => !i.badge));
  assert.ok(items.every((i) => i.description.length > 0));
  // Deep links and the palette know the screens even while they are hidden.
  for (const id of COCKPIT_SCREENS) {
    assert.ok(isScreen(id), id);
    assert.equal(findNav(id).id, id);
  }
  assert.equal(findNav('telemetry').label, 'Live telemetry');
  assert.ok(isTelemetryScreen('telemetry') && isTelemetryScreen('tele-missions'));
  assert.ok(!isTelemetryScreen('tele-sharing') && !isTelemetryScreen('tele-display'));
});
