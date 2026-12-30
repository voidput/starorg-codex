// The one offer of setup on Home: for people who had the app before it, once, never on a new install.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { SETUP_OFFER, SETUP_OFFER_KEY, setupOfferAtStart } from '../src/lib/setupOffer.ts';
import { SETUP_DONE_KEY } from '../src/lib/setupDone.ts';
import { WHATS_NEW_KEY } from '../src/lib/whatsNew.ts';

test('shown once to someone who has the app set up already', () => {
  assert.equal(setupOfferAtStart(false, false, false), 'show');
  assert.equal(setupOfferAtStart(false, false, true), 'none');
});

test('a first run, or a setup finished since, marks it seen; unknown does nothing', () => {
  assert.equal(setupOfferAtStart(true, false, false), 'mark');
  assert.equal(setupOfferAtStart(true, true, false), 'mark');
  assert.equal(setupOfferAtStart(false, true, false), 'mark');
  for (const done of [true, false]) assert.equal(setupOfferAtStart(null, done, false), 'none');
});

test('it has its own place in storage and says that only the player changes things', () => {
  assert.equal(new Set([SETUP_OFFER_KEY, SETUP_DONE_KEY, WHATS_NEW_KEY]).size, 3);
  assert.match(SETUP_OFFER.text, /changes only what you change\.$/);
});
