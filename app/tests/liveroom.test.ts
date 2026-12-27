// The Live telemetry page as the control room (src/lib/liveRoom.ts): which cockpit it shows, when
// the cockpit draws in place of the standby block, its input, and the "Connected" line.
// Synthetic values only. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { LIVE_DEFAULT_DESIGN, LIVE_DESIGN_KEY, LIVE_FRAME_MAX, LIVE_FRAME_MIN, LIVE_WIN, connectedParts, liveBody, liveDefault, liveDesign, liveDesignGone, liveFrameHeight, liveInput } from '../src/lib/liveRoom.ts';
import { BUILTIN_DESIGNS } from '../src/lib/designer/builtins/designs.ts';
import { newDesign } from '../src/lib/designer/designs.ts';
import { GALLERY_THEME_KEY, VIEW_DESIGN_KEY, VIEW_THEME_KEY, viewWin } from '../src/lib/designer/viewer.ts';

test('the key sits beside the other cockpit keys and is no other window\'s', () => {
  assert.equal(LIVE_DESIGN_KEY, 'starorg.cockpit.live.design');
  assert.equal(LIVE_DESIGN_KEY, VIEW_DESIGN_KEY(LIVE_WIN));
  for (const other of ['main', viewWin(1), viewWin(2), viewWin(3), 'device', 'gallery']) assert.notEqual(LIVE_WIN, other);
  assert.notEqual(LIVE_DESIGN_KEY, GALLERY_THEME_KEY);
  assert.notEqual(LIVE_DESIGN_KEY, VIEW_THEME_KEY('main'));
});

test('the default is the ready-made Full dashboard', () => {
  const d = liveDefault();
  assert.equal(d.id, LIVE_DEFAULT_DESIGN);
  assert.equal(d.name, 'Full dashboard');
  assert.ok(BUILTIN_DESIGNS.some((b) => b.design.id === LIVE_DEFAULT_DESIGN));
});

test('nothing saved: Full dashboard, even with designs of your own', () => {
  const mine = newDesign('design-a', 'A', 'wide', 'hud');
  assert.equal(liveDesign([], null).id, LIVE_DEFAULT_DESIGN);
  assert.equal(liveDesign([mine], undefined).id, LIVE_DEFAULT_DESIGN);
  assert.equal(liveDesign([mine], '').id, LIVE_DEFAULT_DESIGN);
});

test('a saved one that is there: yours, a pack\'s (in shown) or ready-made', () => {
  const mine = newDesign('design-a', 'A', 'wide', 'hud');
  const pack = newDesign('pack:x/screen-1', 'P', 'wide', 'hud');
  assert.equal(liveDesign([mine, pack], 'design-a'), mine);
  assert.equal(liveDesign([mine, pack], 'pack:x/screen-1'), pack);
  const other = BUILTIN_DESIGNS.find((b) => b.design.id !== LIVE_DEFAULT_DESIGN)!.design;
  assert.equal(liveDesign([mine], other.id).id, other.id);
});

test('a saved one that is gone falls back to Full dashboard, and says so once loaded', () => {
  const mine = newDesign('design-a', 'A', 'wide', 'hud');
  assert.equal(liveDesign([mine], 'design-deleted').id, LIVE_DEFAULT_DESIGN);
  assert.equal(liveDesign([], 'builtin-design-renamed').id, LIVE_DEFAULT_DESIGN);
  assert.equal(liveDesignGone([mine], 'design-deleted', true), true);
  // Not read yet: not called gone (a pack read late finds it).
  assert.equal(liveDesignGone([], 'design-deleted', false), false);
  assert.equal(liveDesignGone([mine], 'design-a', true), false);
  assert.equal(liveDesignGone([mine], null, true), false);
  assert.equal(liveDesignGone([], LIVE_DEFAULT_DESIGN, true), false);
});

test('the cockpit draws with a frame and nothing winning over it', () => {
  const base = { hasFrame: true, hero: false, away: null, inShip: true } as const;
  assert.equal(liveBody(base), 'cockpit');
  assert.equal(liveBody({ ...base, inShip: false }), 'cockpit');
  // No frame (not started, starting, waiting, a replay loading): the standby block.
  assert.equal(liveBody({ ...base, hasFrame: false }), 'standby');
  // A frame but the link went (the standby has its sentence): the standby block, as before.
  assert.equal(liveBody({ ...base, hero: true }), 'standby');
  // The game closed wins over everything; the menu and loading only off a ship.
  assert.equal(liveBody({ ...base, away: 'closed' }), 'standby');
  assert.equal(liveBody({ ...base, away: 'menu' }), 'cockpit');
  assert.equal(liveBody({ ...base, away: 'menu', inShip: false }), 'standby');
  assert.equal(liveBody({ ...base, away: 'loading', inShip: false }), 'standby');
});

test('the input is view only during a replay or with Cockpit buttons off', () => {
  assert.equal(liveInput({ buttons: true, replay: true, coarse: false }), 'view');
  assert.equal(liveInput({ buttons: false, replay: false, coarse: true }), 'view');
  assert.equal(liveInput({ buttons: true, replay: false, coarse: false }), 'pointer');
  assert.equal(liveInput({ buttons: true, replay: false, coarse: true }), 'touch');
});

test('the Connected line leaves out a part whose store is not read', () => {
  assert.deepEqual(connectedParts({ windows: null, devices: null, relay: null, bridge: null }), []);
  const only = connectedParts({ windows: 0, devices: null, relay: null, bridge: null });
  assert.deepEqual(only.map((p) => p.id), ['windows']);
});

test('the Connected line in order, with its words and pages', () => {
  const parts = connectedParts({
    windows: 2,
    devices: [{ connected: true }, { connected: false }],
    relay: { sending: true, connected: true },
    bridge: { state: 'listening', streams: 1 },
  });
  assert.deepEqual(parts.map((p) => [p.id, p.label, p.value, p.active, p.screen]), [
    ['windows', 'Cockpit windows', '2 open', true, 'tele-screens'],
    ['devices', 'Phones and tablets', '1 of 2 connected', true, 'share-lan'],
    ['relay', 'Team relay', 'sharing', true, 'share-relay'],
    ['bridge', 'Programs on this PC', '1 reading', true, 'share-bridge'],
  ]);
  const idle = connectedParts({ windows: 0, devices: [], relay: { sending: false, connected: false }, bridge: { state: 'off', streams: 0 } });
  assert.deepEqual(idle.map((p) => [p.value, p.active]), [
    ['none open', false],
    ['none paired', false],
    ['not sharing', false],
    ['off', false],
  ]);
  assert.equal(connectedParts({ windows: null, devices: null, relay: { sending: true, connected: false }, bridge: null })[0]!.value, 'connecting');
  assert.equal(connectedParts({ windows: null, devices: null, relay: null, bridge: { state: 'port_in_use', streams: 0 } })[0]!.value, 'not listening');
  assert.equal(connectedParts({ windows: null, devices: null, relay: null, bridge: { state: 'listening', streams: 0 } })[0]!.value, 'none reading');
});

test('the cockpit takes the room left under it with the page at its top, within its bounds', () => {
  // 1440x900: the scroll area from 60 to 874, the frame 340 px down it.
  assert.equal(liveFrameHeight({ areaTop: 60, areaHeight: 814, scrollTop: 0, frameTop: 400, below: 12 }), 462);
  // Scrolled: the same height (measured from the page's top, not the screen's).
  assert.equal(liveFrameHeight({ areaTop: 60, areaHeight: 814, scrollTop: 200, frameTop: 200, below: 12 }), 462);
  // Little room: never under the least; a tall window: never over the most.
  assert.equal(liveFrameHeight({ areaTop: 60, areaHeight: 614, scrollTop: 0, frameTop: 407, below: 12 }), LIVE_FRAME_MIN);
  assert.equal(liveFrameHeight({ areaTop: 0, areaHeight: 2000, scrollTop: 0, frameTop: 300, below: 12 }), LIVE_FRAME_MAX);
  // Nothing measured yet.
  assert.equal(liveFrameHeight({ areaTop: 0, areaHeight: 0, scrollTop: 0, frameTop: 0, below: 0 }), null);
  assert.equal(liveFrameHeight({ areaTop: 0, areaHeight: 800, scrollTop: Number.NaN, frameTop: 0, below: 0 }), null);
});

test('the cockpit is never cut inside: a page that would scroll is lowered to a strip shown whole', () => {
  const at = { areaTop: 60, areaHeight: 814, scrollTop: 0, frameTop: 400, below: 12 };
  // 462 high, page 1164 wide in 46 of tabs and padding: 416 high would scroll (under 480, not 3:1).
  assert.equal(liveFrameHeight({ ...at, page: { width: 1164, chrome: 46 } }), 388 + 46);
  // Room for a page of 480 and more: as it is.
  assert.equal(liveFrameHeight({ ...at, frameTop: 300, page: { width: 1164, chrome: 46 } }), 562);
  // Already a strip: as it is.
  assert.equal(liveFrameHeight({ ...at, frameTop: 500, page: { width: 1400, chrome: 46 } }), 362);
  // A strip would be under the least height: the room, as before.
  assert.equal(liveFrameHeight({ ...at, page: { width: 600, chrome: 82 } }), 462);
  // Nothing measured of the page: the room.
  assert.equal(liveFrameHeight({ ...at, page: null }), 462);
});
