// Diff's first A and B: the channel's previous cached build against its current one when
// there is one, else the first two sources. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { defaultPair, dumpId, fetchCount, fetchTag, keepPair, pickOptions, sourceChannel, visibleSources } from '../src/lib/diffpick.ts';
import type { DevSource, DumpRelease } from '../src/lib/contract/dev.ts';

const src = (id: string, kind: DevSource['kind'], state: DevSource['state'] = 'ready', build: string | null = null, files: string[] = ['game-weapons.json']): DevSource => ({
  id,
  kind,
  label: id,
  build,
  state,
  detail: null,
  datasets: files.map((file) => ({ file, bytes: 1, tables: 1, rows: 1 })),
});

test('a cached build with no dataset in common with the current one is not the default', () => {
  // Right after a game update: the current build has only GameData read so far.
  const list = [src('build:LIVE', 'build', 'ready', '4.10.200.1', ['gamedata.json']), src('cached:LIVE:4.10.197.2-0a1b2c3d', 'cached', 'ready', '4.10.197.2'), src('build:PTU', 'build')];
  assert.deepEqual(defaultPair(list, 'LIVE'), { a: 'build:LIVE', b: 'build:PTU' });
});

test('the previous cached build is A, the current build B', () => {
  const list = [src('build:PTU', 'build'), src('cached:PTU:5.0.201.1-0a1b2c3d', 'cached'), src('cached:PTU:5.0.200.1-0a1b2c3e', 'cached'), src('build:LIVE', 'build')];
  assert.deepEqual(defaultPair(list, 'PTU'), { a: 'cached:PTU:5.0.201.1-0a1b2c3d', b: 'build:PTU' });
});

test("another channel's cached build or an error one does not count", () => {
  const list = [src('build:LIVE', 'build'), src('cached:LIVE:4.9.0.1-00000000', 'cached', 'error'), src('build:PTU', 'build'), src('cached:PTU:5.0.0.1-00000000', 'cached')];
  assert.deepEqual(defaultPair(list, 'LIVE'), { a: 'build:LIVE', b: 'build:PTU' });
});

test('without a ready build: the first two ready sources, or none', () => {
  const list = [src('build:LIVE', 'build', 'missing'), src('cached:LIVE:4.9.0.1-00000000', 'cached'), src('folder:0', 'folder')];
  assert.deepEqual(defaultPair(list, 'LIVE'), { a: 'cached:LIVE:4.9.0.1-00000000', b: 'folder:0' });
  assert.deepEqual(defaultPair([src('folder:0', 'folder')], 'LIVE'), { a: 'folder:0', b: null });
  assert.deepEqual(defaultPair(null, 'LIVE'), { a: null, b: null });
});

test('the same game version read again is skipped for one that differs', () => {
  const list = [
    src('build:LIVE', 'build', 'ready', '4.10.200.1'),
    src('cached:LIVE:4.10.200.1-deadbeef', 'cached', 'ready', '4.10.200.1'),
    src('cached:LIVE:4.10.197.2-0a1b2c3d', 'cached', 'ready', '4.10.197.2'),
  ];
  assert.deepEqual(defaultPair(list, 'LIVE'), { a: 'cached:LIVE:4.10.197.2-0a1b2c3d', b: 'build:LIVE' });
  // Only the same version kept: still that one, it is the build read before.
  assert.deepEqual(defaultPair(list.slice(0, 2), 'LIVE'), { a: 'cached:LIVE:4.10.200.1-deadbeef', b: 'build:LIVE' });
});

test('keepPair keeps listed picks and replaces a pruned one', () => {
  const list = [src('build:LIVE', 'build'), src('cached:LIVE:4.9.0.1-00000000', 'cached'), src('folder:0', 'folder')];
  assert.deepEqual(keepPair(list, 'LIVE', { a: 'folder:0', b: 'build:LIVE' }), { a: 'folder:0', b: 'build:LIVE' });
  assert.deepEqual(keepPair(list, 'LIVE', { a: null, b: null }), { a: 'cached:LIVE:4.9.0.1-00000000', b: 'build:LIVE' });
  // A pruned older build as A: the default pair again.
  assert.deepEqual(keepPair(list, 'LIVE', { a: 'cached:LIVE:4.8.0.1-00000000', b: 'build:LIVE' }), { a: 'cached:LIVE:4.9.0.1-00000000', b: 'build:LIVE' });
  // A pruned B: another source, never A itself.
  assert.deepEqual(keepPair(list, 'LIVE', { a: 'build:LIVE', b: 'cached:LIVE:4.8.0.1-00000000' }), { a: 'build:LIVE', b: 'cached:LIVE:4.9.0.1-00000000' });
  // B kept and the default A is B: A is another one.
  assert.deepEqual(keepPair(list, 'LIVE', { a: 'gone', b: 'cached:LIVE:4.9.0.1-00000000' }), { a: 'build:LIVE', b: 'cached:LIVE:4.9.0.1-00000000' });
  assert.deepEqual(keepPair(null, 'LIVE', { a: 'x', b: 'y' }), { a: null, b: null });
});

const rel = (tag: string, cached = false): DumpRelease => ({ tag, title: `LIVE ${tag}`, channel: 'LIVE', branch: null, published: null, cached });

test('published builds not downloaded yet follow the sources while the switch is on', () => {
  const list = [src('build:LIVE', 'build'), src('dump:4.10.197.2', 'dump'), src('build:PTU', 'build', 'missing')];
  const releases = [rel('4.10.201.1'), rel('4.10.197.2', true), rel('4.10.200.5')];
  const opts = pickOptions(list, releases, true);
  assert.deepEqual(
    opts.map((o) => o.id),
    ['build:LIVE', 'dump:4.10.197.2', 'fetch:4.10.201.1', 'fetch:4.10.200.5'],
  );
  assert.equal(opts[2]!.label, 'LIVE 4.10.201.1 · published, download');
  assert.equal(fetchCount(opts), 2);
});

test('switch off: no download options, the downloaded builds stay as sources', () => {
  const list = [src('build:LIVE', 'build'), src('dump:4.10.197.2', 'dump')];
  const opts = pickOptions(list, [rel('4.10.201.1'), rel('4.10.197.2', true)], false);
  assert.deepEqual(
    opts.map((o) => o.id),
    ['build:LIVE', 'dump:4.10.197.2'],
  );
  assert.equal(fetchCount(opts), 0);
});

test('a release already listed as a source is not offered twice, odd answers give no options', () => {
  const list = [src('dump:4.10.201.1', 'dump')];
  // The release list read before the download finished still says not cached.
  assert.deepEqual(
    pickOptions(list, [rel('4.10.201.1')], true).map((o) => o.id),
    ['dump:4.10.201.1'],
  );
  assert.deepEqual(pickOptions(null, null, true), []);
  assert.deepEqual(pickOptions(list, { releases: [] } as unknown as DumpRelease[], true).map((o) => o.id), ['dump:4.10.201.1']);
});

test('a download option maps to its tag and the tag to its source id', () => {
  const [opt] = pickOptions([], [rel('4.10.201.1')], true);
  const tag = fetchTag(opt!.id);
  assert.equal(tag, '4.10.201.1');
  assert.equal(dumpId(tag!), 'dump:4.10.201.1');
  assert.equal(fetchTag('dump:4.10.201.1'), null);
  assert.equal(fetchTag('build:LIVE'), null);
  assert.equal(fetchTag('fetch:'), null);
  assert.equal(fetchTag(null), null);
  // A download option is never kept as a pick: it is not a source.
  const list = [src('build:LIVE', 'build'), src('build:PTU', 'build')];
  assert.deepEqual(keepPair(list, 'LIVE', { a: 'fetch:4.10.201.1', b: 'build:PTU' }), { a: 'build:LIVE', b: 'build:PTU' });
});

test('a hidden older channel offers neither its build nor its cached builds', () => {
  const list = [src('build:LIVE', 'build'), src('build:PTU', 'build'), src('cached:PTU:4.9.1.0-0a1b', 'cached'), src('folder:dumps', 'folder'), src('dump:4.10.0', 'dump')];
  assert.equal(sourceChannel(list[2]!), 'PTU');
  assert.equal(sourceChannel(list[3]!), null);
  assert.deepEqual(
    visibleSources(list, ['PTU']).map((s) => s.id),
    ['build:LIVE', 'folder:dumps', 'dump:4.10.0'],
  );
  assert.equal(visibleSources(list, []).length, list.length);
});
