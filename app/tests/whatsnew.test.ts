// "What is new in 2.0": once after an update, never on a new install; five lines that land somewhere.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { WHATS_NEW, whatsNewAtStart } from '../src/lib/whatsNew.ts';
import { isScreen } from '../src/lib/nav.ts';
import { categoryOfSection } from '../src/lib/settings.ts';

test('shown once after an update; a first run marks it seen; unknown does nothing', () => {
  assert.equal(whatsNewAtStart(false, false), 'show');
  assert.equal(whatsNewAtStart(false, true), 'none');
  assert.equal(whatsNewAtStart(true, false), 'mark');
  assert.equal(whatsNewAtStart(true, true), 'none');
  assert.equal(whatsNewAtStart(null, false), 'none');
});

test('at most five short lines, each to a page or a place in Settings', () => {
  assert.ok(WHATS_NEW.length <= 5);
  for (const n of WHATS_NEW) {
    assert.ok(n.text.length <= 110, `${n.label}: ${n.text.length}`);
    assert.ok('screen' in n.to ? isScreen(n.to.screen) : categoryOfSection(n.to.setting) === 'addons', n.label);
  }
});
