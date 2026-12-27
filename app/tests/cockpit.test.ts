// The live data's pages (docs/plans/specs/cockpit-group.md): the tabs split over Live telemetry and
// Missions & stats with each page's remembered tab (and the one-time move of an old Live value),
// the display window's monitor choice, and source checks that the pages embed the same
// components as Settings. Synthetic values only. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { PAGE_SCREEN, PAGE_TABS, TELEMETRY_TABS, TELEMETRY_TAB_KEY, TELEMETRY_TAB_KEYS, loadPageTabs, pageOfTab, parsePageTab, readPageTabs, stepTab, tabsOf } from '../src/lib/telemetry.ts';
import { DISPLAY_DEFAULT, DISPLAY_MIN, monitorLabel, monitorOf, placeOnMonitor, type MonitorInfo } from '../src/lib/display.ts';

test('the six tabs split over the two pages, each tab on exactly one', () => {
  assert.deepEqual([...PAGE_TABS.live, ...PAGE_TABS.missions].sort(), TELEMETRY_TABS.map((t) => t.id).sort());
  assert.deepEqual(tabsOf('live').map((t) => t.label), ['Now', 'Actions']);
  assert.deepEqual(tabsOf('missions').map((t) => t.label), ['Missions', 'Session', 'Stats', 'Recordings']);
  for (const t of PAGE_TABS.live) assert.equal(pageOfTab(t), 'live');
  for (const t of PAGE_TABS.missions) assert.equal(pageOfTab(t), 'missions');
  assert.deepEqual(PAGE_SCREEN, { live: 'telemetry', missions: 'tele-missions' });
  assert.equal(TELEMETRY_TAB_KEYS.live, TELEMETRY_TAB_KEY, 'Live keeps the old key');
  assert.notEqual(TELEMETRY_TAB_KEYS.missions, TELEMETRY_TAB_KEY);
});

test('arrow keys wrap within the page', () => {
  assert.equal(stepTab('now', 1, PAGE_TABS.live), 'actions');
  assert.equal(stepTab('actions', 1, PAGE_TABS.live), 'now');
  assert.equal(stepTab('missions', -1, PAGE_TABS.missions), 'recordings');
  assert.equal(stepTab('stats', 1, PAGE_TABS.missions), 'recordings');
  assert.equal(stepTab('now', 1, PAGE_TABS.missions), 'events', 'a tab of the other page counts as the first');
});

test("a stored tab of the other page, or junk, reads as the page's first tab", () => {
  assert.equal(parsePageTab('actions', 'live'), 'actions');
  assert.equal(parsePageTab('stats', 'live'), 'now');
  assert.equal(parsePageTab('stats', 'missions'), 'stats');
  assert.equal(parsePageTab('now', 'missions'), 'missions');
  assert.equal(parsePageTab(null, 'missions'), 'missions');
  assert.equal(parsePageTab('__proto__', 'live'), 'now');
});

test('an old Live value naming a moved tab moves to Missions & stats once', () => {
  assert.deepEqual(readPageTabs('stats', null), { live: 'now', missions: 'stats', migrated: { live: 'now', missions: 'stats' } });
  assert.deepEqual(readPageTabs('events', null).missions, 'events');
  // Missions & stats already remembers a tab: it wins, Live still goes back to Now.
  assert.deepEqual(readPageTabs('recordings', 'missions'), { live: 'now', missions: 'missions', migrated: { live: 'now', missions: 'missions' } });
  // Nothing to move.
  assert.deepEqual(readPageTabs('actions', 'stats'), { live: 'actions', missions: 'stats', migrated: null });
  assert.deepEqual(readPageTabs(null, null), { live: 'now', missions: 'missions', migrated: null });
  assert.deepEqual(readPageTabs('junk', 'junk'), { live: 'now', missions: 'missions', migrated: null });

  const mem = new Map<string, string>([[TELEMETRY_TAB_KEY, 'recordings']]);
  const store = { getItem: (k: string) => mem.get(k) ?? null, setItem: (k: string, v: string) => void mem.set(k, v) };
  assert.deepEqual(loadPageTabs(store), { live: 'now', missions: 'recordings' });
  assert.equal(mem.get(TELEMETRY_TAB_KEYS.live), 'now', 'written back');
  assert.equal(mem.get(TELEMETRY_TAB_KEYS.missions), 'recordings');
  assert.deepEqual(loadPageTabs(store), { live: 'now', missions: 'recordings' }, 'a second read keeps it');
});

const desk: MonitorInfo[] = [
  { name: 'MOCK-MAIN', x: 0, y: 0, width: 2560, height: 1440, scale: 1, primary: true },
  { name: 'MOCK-EDGE', x: 0, y: 1440, width: 2560, height: 720, scale: 1, primary: false },
  { name: null, x: 2560, y: 0, width: 3840, height: 2160, scale: 2, primary: false },
];

test('monitor labels name the monitor, its size and the main one', () => {
  assert.equal(monitorLabel(desk[0]!, 0), 'MOCK-MAIN, 2560 x 1440 (main)');
  assert.equal(monitorLabel(desk[1]!, 1), 'MOCK-EDGE, 2560 x 720');
  assert.equal(monitorLabel(desk[2]!, 2), 'Monitor 3, 3840 x 2160');
  // Wayland at 1.25: GTK counts by 2, the monitor has fewer.
  assert.equal(monitorLabel({ ...desk[2]!, width: 8192, height: 3456, pixel_width: 5120, pixel_height: 2160 }, 2), 'Monitor 3, 5120 x 2160');
});

test('the saved place points at the monitor holding it, else the only one of its name', () => {
  assert.equal(monitorOf(null, desk), null);
  assert.equal(monitorOf({ width: 1920, height: 540, x: 100, y: 1500, fullscreen: false, monitor: null }, desk), 1);
  assert.equal(monitorOf({ width: 1920, height: 540, x: null, y: null, fullscreen: true, monitor: 'MOCK-EDGE' }, desk), 1);
  assert.equal(monitorOf({ width: 1920, height: 540, x: null, y: null, fullscreen: false, monitor: 'GONE' }, desk), null);
  assert.equal(monitorOf({ width: 1920, height: 540, x: 99999, y: 0, fullscreen: false, monitor: null }, desk), null);
  const twins = [desk[0]!, { ...desk[1]!, name: 'MOCK-MAIN' }];
  assert.equal(monitorOf({ width: 1920, height: 540, x: null, y: null, fullscreen: false, monitor: 'MOCK-MAIN' }, twins), null, 'two of one name: unknown');
});

test('a monitor pick centres the saved size on it, never larger than it', () => {
  const never = placeOnMonitor(null, desk[1]!);
  assert.deepEqual(never, { width: DISPLAY_DEFAULT.width, height: DISPLAY_DEFAULT.height, x: 320, y: 1530, fullscreen: false, monitor: 'MOCK-EDGE' });
  const big = placeOnMonitor({ width: 4000, height: 2000, x: 5, y: 5, fullscreen: true, monitor: 'MOCK-MAIN' }, desk[1]!);
  assert.equal(big.width, 2560);
  assert.equal(big.height, 720);
  assert.equal(big.x, 0);
  assert.equal(big.y, 1440);
  assert.equal(big.fullscreen, true, 'fullscreen as saved, now on this monitor');
  // A 2x monitor: logical size, physical position.
  const hi = placeOnMonitor({ width: 1600, height: 600, x: null, y: null, fullscreen: false, monitor: null }, desk[2]!);
  assert.deepEqual([hi.width, hi.height, hi.x, hi.y, hi.monitor], [1600, 600, 2560 + 320, 480, null]);
  assert.equal(monitorOf(hi, desk), 2, 'the place lands on the picked monitor');
  // A tiny monitor: never under the window's minimum.
  const tiny = placeOnMonitor(null, { name: 'TINY', x: 0, y: 0, width: 320, height: 200, scale: 1, primary: false });
  assert.deepEqual([tiny.width, tiny.height], [DISPLAY_MIN.width, DISPLAY_MIN.height]);
});

const src = (p: string) => readFileSync(new URL(`../src/${p}`, import.meta.url), 'utf8');

test('each way of sharing has the same section as Settings, on a page of its own', () => {
  const sharing = src('components/screens/SharePage.svelte');
  // The Sharing page itself is the four rows: no settings on it.
  assert.ok(!/<(Bridge|Relay|Lan|Overlay)\w*(Section|Panel)/.test(src('components/screens/SharingScreen.svelte')));
  const settings = src('components/settings/TelemetryCategory.svelte');
  // Sharing's LAN view card hands its pairing to the page's "Pair a device" drawer (`drawer`).
  assert.ok(sharing.includes('<LanSection drawer />') && settings.includes('<LanSection />'));
  assert.ok(sharing.includes('<BridgeSection />') && src('components/settings/plugins/BridgePluginPage.svelte').includes('<BridgeSection />'), 'the bridge’s own page has the same sections');
  assert.ok(sharing.includes('<RelayPanel />') && src('components/settings/plugins/RelayPluginPage.svelte').includes('<RelayPanel />'));
  // The drawer leaves the reconnect question to the Live page itself (shown once, not twice).
  assert.ok(src('components/telemetry/RelayDrawer.svelte').includes('<RelayPanel notice={false} />'), 'the drawer keeps it too');
  assert.ok(sharing.includes('<OverlaySection page />'));
  const overlayCard = src('components/settings/OverlaySection.svelte');
  assert.ok(overlayCard.includes('Not part of this build.'), 'a build without the overlay says so');
  assert.ok(!/later release/i.test(overlayCard), 'every shipped build has the overlay: no "later release"');
  assert.ok(sharing.includes('{#if relay.on}') && sharing.includes('{#if lan.available}'));
});

test('the display mode is one component in both places; the open state is one store', () => {
  assert.ok(src('components/telemetry/displays/DisplaySettings.svelte').includes('<DisplayModeSetting label="Window mode" {slot} />'));
  assert.ok(src('components/settings/TelemetrySection.svelte').includes('<DisplayModeSetting label={'));
  for (const f of ['components/screens/TelemetryScreen.svelte', 'components/telemetry/QuickSettingsPanel.svelte']) {
    const s = src(f);
    assert.ok(s.includes('<DisplayButton'), `${f}: the one button`);
    assert.ok(!s.includes('Open cockpit</'), f);
    assert.ok(!s.includes('telemetryApi.displayOpen'), `${f} opens through the store`);
  }
});

test('Live telemetry and Missions & stats share one mounted screen', () => {
  const app = src('App.svelte');
  assert.ok(app.includes('{:else if isTelemetryScreen(screen)}'));
  assert.equal((app.match(/<TelemetryScreen /g) ?? []).length, 1, 'one place mounts it');
});
