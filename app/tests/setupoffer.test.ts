// The one offer of setup on Home: for people who had the app before it, once, never on a new install.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { SETUP_OFFER, SETUP_OFFER_KEY, setupOfferAtStart } from '../src/lib/setupOffer.ts';
import { SETUP_DONE_KEY, SETUP_LATER_KEY, markSetupDone, markSetupLater, setupDone, setupOpensItself } from '../src/lib/setupDone.ts';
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
  assert.equal(new Set([SETUP_OFFER_KEY, SETUP_DONE_KEY, SETUP_LATER_KEY, WHATS_NEW_KEY]).size, 4);
  assert.match(SETUP_OFFER.text, /changes only what you change\.$/);
});

test('setup opens by itself on a first run until it is finished or put off, and never without one', () => {
  const kept = new Map<string, string>();
  const was = Object.getOwnPropertyDescriptor(globalThis, 'localStorage');
  Object.defineProperty(globalThis, 'localStorage', { configurable: true, value: { getItem: (k: string) => kept.get(k) ?? null, setItem: (k: string, v: string) => void kept.set(k, v) } });
  try {
    assert.equal(setupOpensItself(true), true);
    assert.equal(setupOpensItself(false), false);
    markSetupLater();
    assert.equal(setupOpensItself(true), false);
    assert.equal(setupDone(), false, 'put off is not finished');
    kept.clear();
    markSetupDone();
    assert.equal(setupOpensItself(true), false);
  } finally {
    if (was) Object.defineProperty(globalThis, 'localStorage', was);
    else delete (globalThis as { localStorage?: unknown }).localStorage;
  }
});
