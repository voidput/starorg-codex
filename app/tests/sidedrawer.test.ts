// The side drawers' two forms (lib/sideDrawer.ts). Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { DRAWER_DOCK_MIN, drawerMode } from '../src/lib/sideDrawer.ts';

test('drawerMode docks only in a wide area', () => {
  assert.equal(drawerMode(DRAWER_DOCK_MIN), 'dock');
  assert.equal(drawerMode(1400), 'dock');
  assert.equal(drawerMode(DRAWER_DOCK_MIN - 1), 'overlay');
  assert.equal(drawerMode(700), 'overlay');
});
