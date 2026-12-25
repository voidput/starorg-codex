// Open links (starorg-codex://open/<screen>?q=): the link screen -> sidebar screen map, the
// payload guard, the one-screen search hand-off, and the watcher that takes the waiting link
// on start and each event after it.
// Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { MAX_OPEN_QUERY, OPEN_SCREEN_ID, openRequestOf, searchFor, watchOpenLinks, type OpenLinkSource } from '../src/lib/openlink.ts';
import { isScreen } from '../src/lib/nav.ts';
import type { OpenLink } from '../src/lib/contract/open.ts';

const flush = () => new Promise((r) => setTimeout(r, 0));

test('every link screen is a sidebar screen; missions is Missions & stats', () => {
  for (const id of Object.values(OPEN_SCREEN_ID)) assert.ok(isScreen(id), id);
  assert.equal(OPEN_SCREEN_ID.missions, 'tele-missions');
  assert.equal(OPEN_SCREEN_ID.mining, 'mining');
  assert.equal(OPEN_SCREEN_ID.commodities, 'commodities');
});

test('a payload becomes a request; anything malformed is dropped', () => {
  assert.deepEqual(openRequestOf({ screen: 'blueprints', q: '  P8-AR Rifle ' }), { screen: 'blueprints', q: 'P8-AR Rifle' });
  assert.deepEqual(openRequestOf({ screen: 'missions', q: '' }), { screen: 'tele-missions', q: '' });
  assert.deepEqual(openRequestOf({ screen: 'loot' }), { screen: 'loot', q: '' });
  for (const bad of [null, undefined, 'blueprints', 3, {}, { screen: 'settings', q: 'x' }, { screen: 'tele-missions' }, { screen: 'toString' }, { screen: '__proto__' }]) {
    assert.equal(openRequestOf(bad), null, JSON.stringify(bad));
  }
  // Cut to the backend's limit, in characters.
  const long = openRequestOf({ screen: 'shops', q: 'é'.repeat(MAX_OPEN_QUERY + 5) });
  assert.equal(Array.from(long!.q).length, MAX_OPEN_QUERY);
});

test('only the named screen takes the search', () => {
  const req = { screen: 'loot' as const, q: 'Compboard' };
  assert.equal(searchFor(req, 'loot'), 'Compboard');
  assert.equal(searchFor(req, 'shops'), null);
  assert.equal(searchFor(null, 'loot'), null);
  assert.equal(searchFor({ screen: 'mining', q: '' }, 'mining'), '');
});

function source(initial: OpenLink | null) {
  let pending = initial;
  let cb: ((l: OpenLink) => void) | null = null;
  let takes = 0;
  const src: OpenLinkSource = {
    async pendingLink() {
      takes++;
      const p = pending;
      pending = null;
      return p;
    },
    async onOpenLink(f) {
      cb = f;
      return () => {
        cb = null;
      };
    },
  };
  return {
    src,
    takes: () => takes,
    /** The backend: hold the link, then emit it. */
    arrive(l: OpenLink) {
      pending = l;
      cb?.(l);
    },
    listening: () => cb !== null,
  };
}

test('a cold start opens the waiting link once', async () => {
  const s = source({ screen: 'mining', q: 'Quantainium' });
  const seen: OpenLink[] = [];
  const stop = watchOpenLinks(s.src, (l) => seen.push(l));
  await flush();
  await flush();
  assert.deepEqual(seen, [{ screen: 'mining', q: 'Quantainium' }]);
  assert.equal(await s.src.pendingLink(), null, 'taken');
  stop();
});

test('each event opens its link and takes it, so a restart does not open it again', async () => {
  const s = source(null);
  const seen: OpenLink[] = [];
  const stop = watchOpenLinks(s.src, (l) => seen.push(l));
  await flush();
  await flush();
  assert.ok(s.listening());
  assert.deepEqual(seen, []);
  s.arrive({ screen: 'loot', q: 'Compboard' });
  await flush();
  assert.deepEqual(seen, [{ screen: 'loot', q: 'Compboard' }]);
  assert.equal(await s.src.pendingLink(), null, 'taken by the event');
  // The same link clicked again arrives again.
  s.arrive({ screen: 'loot', q: 'Compboard' });
  await flush();
  assert.equal(seen.length, 2);
  stop();
  await flush();
  assert.ok(!s.listening(), 'stopped listening');
  s.arrive({ screen: 'shops', q: 'x' });
  await flush();
  assert.equal(seen.length, 2, 'nothing after stop');
});

test('a failing take still opens the event link and reports the error', async () => {
  const errors: unknown[] = [];
  const seen: OpenLink[] = [];
  let cb: ((l: OpenLink) => void) | null = null;
  const src: OpenLinkSource = {
    pendingLink: async () => {
      throw new Error('boom');
    },
    onOpenLink: async (f) => {
      cb = f;
      return () => {};
    },
  };
  const stop = watchOpenLinks(src, (l) => seen.push(l), (e) => errors.push(e));
  await flush();
  await flush();
  assert.equal(errors.length, 1, 'the start-up take failed');
  cb!({ screen: 'wikelo', q: 'Ruto' });
  await flush();
  await flush();
  assert.deepEqual(seen, [{ screen: 'wikelo', q: 'Ruto' }]);
  stop();
});
