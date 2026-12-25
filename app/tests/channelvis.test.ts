// Older channels hidden from the switcher and pickers (lib/channelvis.ts). Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { compareGameVersions, hiddenOlder, hiddenReason, olderThanLive, sameAsLive, visibleChannels, type VisChannel } from '../src/lib/channelvis.ts';

const ch = (channel: string, game_version: string | null, change: number | null = null): VisChannel => ({ channel, build: { game_version, change } });
const names = (l: VisChannel[]) => l.map((c) => c.channel);

test('compareGameVersions compares numeric dotted parts, not text', () => {
  assert.equal(compareGameVersions('4.10.201', '5.0.205'), -1);
  assert.equal(compareGameVersions('4.10.0', '4.9.1'), 1);
  assert.equal(compareGameVersions('4.10.0', '4.10.0'), 0);
  assert.equal(compareGameVersions('5.0', '5.0.0'), 0);
  assert.equal(compareGameVersions(' 4.2.0 ', '4.10.0'), -1);
  assert.equal(compareGameVersions(null, '4.10.0'), null);
  assert.equal(compareGameVersions('4.10.0', ''), null);
  assert.equal(compareGameVersions('4.10-ptu', '4.10.0'), null);
});

test('a non-LIVE channel with a lower game version is hidden; same or newer is shown', () => {
  const list = [ch('LIVE', '5.0.205', 200), ch('HOTFIX', '5.0.205', 210), ch('PTU', '4.10.201', 300), ch('EPTU', '5.1.0', 100), ch('TECH-PREVIEW', '4.9.0', 50)];
  assert.deepEqual(names(visibleChannels(list, false)), ['LIVE', 'HOTFIX', 'EPTU']);
  assert.deepEqual(names(visibleChannels(list, true)), ['LIVE', 'HOTFIX', 'PTU', 'EPTU', 'TECH-PREVIEW']);
  assert.deepEqual(hiddenOlder(list), [
    { channel: 'PTU', version: '4.10.201', change: 300, live: '5.0.205', liveChange: 200 },
    { channel: 'TECH-PREVIEW', version: '4.9.0', change: 50, live: '5.0.205', liveChange: 200 },
  ]);
});

test('equal versions: the build number breaks the tie, equal builds are shown', () => {
  const live = ch('LIVE', '4.10.0', 13_165_946);
  assert.equal(olderThanLive(ch('HOTFIX', '4.10.0', 13_150_002), live), true);
  assert.equal(olderThanLive(ch('HOTFIX', '4.10.0', 13_172_004), live), false);
  assert.equal(olderThanLive(ch('HOTFIX', '4.10.0', 13_165_946), live), false);
  assert.equal(olderThanLive(ch('HOTFIX', '4.10.0', null), live), false);
  assert.equal(olderThanLive(ch('HOTFIX', '4.10.0', 1), ch('LIVE', '4.10.0', null)), false);
});

test('a HOTFIX on exactly the LIVE build is hidden, and comes back when it moves ahead', () => {
  const live = ch('LIVE', '5.0.205', 13_486_822);
  const list = [live, ch('HOTFIX', '5.0.205', 13_486_822), ch('PTU', '5.0.205', 13_486_822)];
  assert.deepEqual(names(visibleChannels(list, false)), ['LIVE', 'PTU']);
  assert.deepEqual(names(visibleChannels(list, true)), ['LIVE', 'HOTFIX', 'PTU']);
  assert.equal(sameAsLive(ch('hotfix', '5.0.205', 13_486_822), live), true);
  assert.equal(sameAsLive(ch('HOTFIX', '5.0.205', 13_486_900), live), false, 'a newer hotfix is shown');
  assert.equal(sameAsLive(ch('HOTFIX', '5.0.205', null), live), false, 'an unknown build is shown');
  assert.equal(sameAsLive(ch('HOTFIX', '5.0.205', null), ch('LIVE', '5.0.205', null)), false);
  assert.equal(hiddenReason(hiddenOlder(list)[0]!), 'HOTFIX hidden: same version as LIVE (5.0.205)');
});

test('unknown version on either side, or no LIVE: everything is shown', () => {
  assert.deepEqual(hiddenOlder([ch('LIVE', null, 5), ch('PTU', '1.0.0', 1)]), []);
  assert.deepEqual(hiddenOlder([ch('LIVE', '5.0.0'), ch('PTU', null)]), []);
  assert.deepEqual(hiddenOlder([ch('PTU', '1.0.0'), ch('HOTFIX', '9.0.0')]), []);
  assert.deepEqual(names(visibleChannels([], false)), []);
});

test('LIVE itself is never hidden', () => {
  const list = [ch('live', '4.0.0'), ch('LIVE', '5.0.0')];
  assert.equal(olderThanLive(list[0]!, list[1]!), false);
});

test('visibleChannels keeps the order and returns a new list', () => {
  const list = [ch('PTU', '5.0.0'), ch('LIVE', '4.10.0'), ch('HOTFIX', '4.10.0')];
  const v = visibleChannels(list, false);
  assert.notEqual(v, list);
  assert.deepEqual(names(v), ['PTU', 'LIVE', 'HOTFIX']);
});

test('hiddenReason names both versions, and the builds when the versions are equal', () => {
  assert.equal(hiddenReason({ channel: 'PTU', version: '4.10.201', change: 3, live: '5.0.205', liveChange: 2 }), 'PTU hidden: older than LIVE (4.10.201 < 5.0.205)');
  assert.equal(hiddenReason({ channel: 'HOTFIX', version: '4.10.0', change: 13_150_002, live: '4.10.0', liveChange: 13_165_946 }), 'HOTFIX hidden: older than LIVE (4.10.0 build 13150002 < 4.10.0 build 13165946)');
});
