// Which control takes the place of one that is gone (lib/focusKeeper.ts); the rest is the browser's.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { placeOf } from '../src/lib/focusKeeper.ts';

test('the next one moves up into the place, the last row falls back to the one before, none: the page', () => {
  assert.equal(placeOf(2, 5), 2);
  assert.equal(placeOf(4, 4), 3);
  assert.equal(placeOf(-1, 3), 0);
  assert.equal(placeOf(0, 0), null);
});
