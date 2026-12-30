// The overlay editor's cockpit guides (src/lib/designer/cockpitZones.ts): the table, the field of
// view, where the zones land on a canvas, and that they stay out of designs and drawn overlays.
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { test } from 'node:test';
import type { ArrangeStart, GameOverlayMessage } from '../src/lib/contract/gameOverlay.ts';
import { COCKPIT_SHIPS, cockpitArea, cockpitScale, cockpitZones, coversZone, fovHint, fovLimits, fovShown, fovStored, isFov, readCockpit, readFov } from '../src/lib/designer/cockpitZones.ts';
import { arrangeKit, readStart } from '../src/lib/designer/overlayArrange.ts';
import { blankOverlay, parseOverlay } from '../src/lib/designer/overlayDesigns.ts';

const FHD = { w: 1920, h: 1080 };
const ULTRA = { w: 3840, h: 1080 };
const near = (a: number, b: number, by = 1e-6) => assert.ok(Math.abs(a - b) <= by, `${a} is not ${b}`);
const src = (p: string) => readFileSync(new URL(`../src/${p}`, import.meta.url), 'utf8');

test('every ship has a name and zones that lie on the screen', () => {
  const ships = Object.values(COCKPIT_SHIPS);
  assert.equal(ships.length, 20);
  assert.equal(new Set(ships.map((s) => s.name)).size, 20);
  for (const s of ships) {
    assert.ok(s.zones.length >= 5, s.name);
    for (const [x, y, w, h] of s.zones) assert.ok(x >= 0 && y >= 0 && w > 0 && h > 0 && x + w <= 1.0001 && y + h <= 1.0001, `${s.name}: ${[x, y, w, h]}`);
  }
});

test('the game’s number and the one in its file, on the shape of the screen', () => {
  assert.equal(fovShown(54.5364, FHD), 85);
  assert.equal(fovShown(83.98, FHD), 116);
  near(fovStored(85, FHD)!, 54.5364, 0.02);
  assert.equal(fovShown(fovStored(105, ULTRA)!, ULTRA), 105);
  assert.ok(fovShown(54.5364, ULTRA) > 100, 'wider from side to side on a wider screen');
  assert.equal(fovShown(54.5364, { w: 1080, h: 1920 }), 85, 'an upright canvas is no game screen');
  for (const bad of [0, -5, 180, 500, Number.NaN, 5]) assert.equal(fovStored(bad, FHD), null, String(bad));
  assert.deepEqual([19.9, 20, 150, 150.1, Number.NaN, '60', null].map(isFov), [false, true, true, false, false, false, false]);
});

test('the numbers offered to type are the ones taken, and a refused one is answered with them', () => {
  for (const s of [FHD, ULTRA, { w: 3440, h: 1440 }, { w: 1920, h: 1200 }, { w: 1600, h: 1200 }, { w: 1080, h: 1920 }]) {
    const [lo, hi] = fovLimits(s);
    assert.ok(fovStored(lo, s) !== null && fovStored(hi, s) !== null, `${lo} ${hi}`);
    assert.ok(fovStored(lo - 1, s) === null && fovStored(hi + 1, s) === null, `${lo} ${hi}`);
  }
  assert.deepEqual(fovLimits(FHD), [35, 162]);
  assert.match(fovHint({ unread: false, refused: true, screen: FHD }), /from 35 to 162/);
});

test('a settings file that could not be read is not said to hold no field of view', async () => {
  assert.deepEqual(await readFov(Promise.resolve({ vertical: 60 })), { fov: 60, unread: false });
  for (const vertical of [null, 500]) assert.deepEqual(await readFov(Promise.resolve({ vertical })), { fov: null, unread: false });
  assert.deepEqual(await readFov(Promise.reject(new Error('gone'))), { fov: null, unread: true });
  assert.deepEqual(await readFov(null), { fov: null, unread: true }, 'no channel');
  assert.match(fovHint({ unread: false, refused: false, screen: FHD }), /file gives none/);
  assert.match(fovHint({ unread: true, refused: false, screen: FHD }), /could not be read/);
});

test('the number is for the shape of the monitor, not of the canvas', () => {
  const wide = { w: 3440, h: 1440 };
  assert.equal(fovShown(72.4877, wide), 121);
  near(cockpitScale(fovStored(121, wide)), cockpitScale(72.4877), 0.01);
  assert.ok(cockpitScale(fovStored(121, FHD)) < 0.7, 'by the shape of a 16:9 canvas it would be far off');
  const picker = src('components/designer/CockpitPicker.svelte');
  assert.match(picker, /screen = \$derived\(g\.screen \?\? canvas\)/);
  assert.doesNotMatch(picker, /fov(Shown|Stored|Limits)\([^;]*canvas/);
});

test('the cockpit is as in the pictures at 100, larger below, smaller above, and never narrower than 60', () => {
  near(cockpitScale(fovStored(100, FHD)), 1);
  assert.equal(cockpitScale(null), 1);
  assert.ok(cockpitScale(83.98) < 1);
  near(cockpitScale(60), Math.tan((50 * Math.PI) / 180) * (9 / 16) / Math.tan(Math.PI / 6));
  assert.equal(cockpitScale(54.5364), cockpitScale(60));
});

test('zones as measured without a field of view; the flat HUD stays while the cockpit scales', () => {
  const ship = 'aegis-gladius';
  const table = COCKPIT_SHIPS[ship]!.zones;
  const plain = cockpitZones(ship, null, FHD);
  plain.forEach((z, i) => [z.x, z.y, z.w, z.h].forEach((n, k) => near(n, table[i]![k]!)));
  const wide = cockpitZones(ship, 83.98, FHD);
  const s = cockpitScale(83.98);
  table.forEach(([x, y, w, h], i) => {
    const z = wide[i]!;
    if (y < 0.5) return assert.deepEqual(z, plain[i], 'flat HUD');
    near(z.x, 0.5 + (x - 0.5) * s);
    near(z.y, 0.5 + (y - 0.5) * s);
    near(z.w, w * s);
    near(z.h, h * s);
  });
});

test('what leaves the screen is cut off, for every ship and shape', () => {
  for (const id of Object.keys(COCKPIT_SHIPS))
    for (const c of [FHD, ULTRA, { w: 1920, h: 1200 }, { w: 1080, h: 1920 }])
      for (const v of [null, 20, 60, 90, 150])
        for (const z of cockpitZones(id, v, c)) assert.ok(z.x >= 0 && z.y >= 0 && z.w > 0.005 && z.h > 0.005 && z.x + z.w <= 1 + 1e-9 && z.y + z.h <= 1 + 1e-9, `${id} ${v}`);
  assert.deepEqual(cockpitZones(null, 60, FHD), []);
  assert.deepEqual(cockpitZones('toString', 60, FHD), []);
});

test('the cockpit has the full height of a screen: a wider one shows more at the sides, a taller one less', () => {
  assert.deepEqual(cockpitArea(FHD), { x: 0, y: 0, w: 1, h: 1 });
  assert.deepEqual(cockpitArea(ULTRA), { x: 0.25, y: 0, w: 0.5, h: 1 });
  for (const c of [{ w: 1920, h: 1200 }, { w: 1600, h: 1200 }])
    for (const v of [null, 72.49]) {
      const at = cockpitZones('aegis-gladius', v, c);
      cockpitZones('aegis-gladius', v, FHD).forEach((z, i) => {
        near(at[i]!.y, z.y);
        near(at[i]!.h, z.h);
        near(at[i]!.w * c.w, (z.w * 1920 * c.h) / 1080, 1e-6);
      });
    }
  // Cut at the sides, not squeezed in.
  assert.ok(cockpitArea({ w: 1600, h: 1200 }).x < 0);
  const upright = cockpitArea({ w: 1080, h: 1920 });
  assert.deepEqual([upright.x, upright.w], [0, 1], 'no game screen: whole');
  const a = cockpitZones('drake-corsair', null, FHD);
  cockpitZones('drake-corsair', null, ULTRA).forEach((z, i) => {
    near(z.x, 0.25 + a[i]!.x / 2);
    near(z.w, a[i]!.w / 2);
    near(z.y, a[i]!.y);
  });
});

test('a part over a zone is told, a touch at its edge is not', () => {
  const zones = [{ x: 0.4, y: 0.6, w: 0.2, h: 0.2 }];
  assert.equal(coversZone({ x: 0.45, y: 0.65, w: 0.02, h: 0.02 }, zones), true, 'small, inside');
  assert.equal(coversZone({ x: 0, y: 0, w: 1, h: 1 }, zones), true, 'over all of it');
  assert.equal(coversZone({ x: 0.2, y: 0.6, w: 0.2, h: 0.2 }, zones), false, 'side by side');
  assert.equal(coversZone({ x: 0.21, y: 0.6, w: 0.2, h: 0.2 }, zones), false, 'a sliver');
  assert.equal(coversZone({ x: 0.3, y: 0.6, w: 0.2, h: 0.2 }, zones), true, 'half');
  assert.equal(coversZone({ x: 0, y: 0, w: 1, h: 1 }, []), false);
});

test('Build on screen is handed them beside the design, and takes only what it knows', () => {
  const start = (JSON.parse(src('../../fixtures/game-overlay-arrange.json')).to_page as GameOverlayMessage[]).find((m) => m.kind === 'arrange')!.data as ArrangeStart;
  const none = { own: {}, panels: {}, looks: {}, packs: [] };
  const kit = arrangeKit(blankOverlay('overlay-2'), none, null, undefined, { ship: 'aegis-gladius', fov: 60 });
  assert.ok(!JSON.stringify(kit.design).includes('gladius'));
  const a = readStart({ ...start, kit })!;
  assert.deepEqual(a.cockpit, { ship: 'aegis-gladius', fov: 60 });
  assert.ok(!JSON.stringify(a.start).includes('gladius'));
  assert.ok(!('cockpit' in arrangeKit(blankOverlay('overlay-2'), none, null)));
  assert.equal(readStart(start)!.cockpit, null, 'a kit without them');
  for (const bad of [null, 'aegis-gladius', { ship: 'nope', fov: 60 }, { ship: '__proto__' }, { fov: 60 }]) assert.equal(readCockpit(bad), null);
  assert.deepEqual(readCockpit({ ship: 'aegis-gladius', fov: 500 }), { ship: 'aegis-gladius', fov: null });
});

test('a design never holds them, and nothing that draws an overlay for real knows them', () => {
  const d = parseOverlay({ ...blankOverlay('overlay-2'), cockpit: { ship: 'aegis-gladius', fov: 60 } }, 'overlay-2')!.design;
  assert.ok(!JSON.stringify(d).includes('cockpit'));
  // All of src: the pages that draw overlays for real (GameOverlayApp, DesignOverlayApp, ...) are at its root.
  const files = readdirSync(new URL('../src', import.meta.url), { recursive: true, encoding: 'utf8' }).map((f) => f.replaceAll('\\', '/'));
  assert.ok(files.includes('GameOverlayApp.svelte') && files.includes('DesignOverlayApp.svelte'));
  const users = files.filter((f) => /\.(svelte|ts|css)$/.test(f) && /cockpitZones|cockpitGuide|oc-zone/.test(src(f)));
  assert.deepEqual(users.filter((f) => f !== 'lib/designer/cockpitZones.ts').sort(), [
    ...['ArrangeLayer', 'CockpitPicker', 'OverlayCanvas', 'OverlayEditor'].map((n) => `components/designer/${n}.svelte`),
    ...['contract/gameOverlay.ts', 'contract/mock-arrange.ts', 'designer/overlayArrange.ts', 'stores/cockpitGuide.svelte.ts', 'stores/gameOverlay.svelte.ts'].map((f) => `lib/${f}`),
  ]);
});
